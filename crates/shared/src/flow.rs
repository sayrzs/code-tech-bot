//! How a ticket moves through a team: claim privacy, hours, moving, merging, close requests and tags.
use crate::{
    App, Error, Result, Text, denied, invalid, now,
    perms::{self, Guild},
    questions, snowflake, text_in,
    tickets::{BOT_ACCESS, MEMBER_ACCESS, Ticket, TicketType, closed_state, is_staff, overwrite},
};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use tidewire::components as ui;

/// Per type behaviour, stored as JSON. Missing keys take the defaults, so older rows keep working.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(default)]
pub struct TypeOptions {
    /// What a claim does to the rest of the team: `open`, `read` or `private`.
    pub claim_mode: String,
    /// Shown at the top of a new ticket. Empty uses the standard line.
    pub welcome: String,
    /// `{number}`, `{user}` and `{type}` are filled in.
    pub channel_name: String,
    /// Mention the support roles when a ticket opens.
    pub ping: bool,
    /// Support hours as `HH:MM`, both empty for always.
    pub hours_from: String,
    pub hours_to: String,
    /// Minutes east of UTC.
    pub utc_offset: i32,
    /// Working days, 0 is Monday. Empty means every day.
    pub days: Vec<i32>,
    /// Refuse new tickets outside the hours instead of only saying so.
    pub hours_strict: bool,
    /// The opener may close without staff.
    pub member_close: bool,
    pub close_on_leave: bool,
    /// Send the opener a closing message with the rating and transcript buttons.
    pub dm: bool,
    /// Post the transcript file to the log channel on close.
    pub save_transcript: bool,
    /// Keep copies of images, because Discord's links stop working.
    pub keep_images: bool,
    /// Ratings at or below `low_rating` are reported here.
    pub review_channel: Option<String>,
    pub low_rating: i32,
    /// Delete the channel this long after closing. 0 keeps it.
    pub delete_hours: i32,
    /// Open tickets as private threads in this channel instead of as channels.
    pub thread_channel: Option<String>,
    /// Give new tickets to someone on duty.
    pub auto_assign: bool,
    /// Staff replies sent through the bot do not name the sender.
    pub anonymous: bool,
}

impl Default for TypeOptions {
    fn default() -> Self {
        Self {
            claim_mode: "open".into(),
            welcome: String::new(),
            channel_name: "ticket-{number}".into(),
            ping: false,
            hours_from: String::new(),
            hours_to: String::new(),
            utc_offset: 0,
            days: vec![],
            hours_strict: false,
            member_close: true,
            close_on_leave: false,
            dm: true,
            save_transcript: false,
            keep_images: false,
            review_channel: None,
            low_rating: 2,
            delete_hours: 0,
            thread_channel: None,
            auto_assign: false,
            anonymous: false,
        }
    }
}

/// Minutes since midnight in `HH:MM`.
fn clock(text: &str) -> Option<i64> {
    let (h, m) = text.split_once(':')?;
    let (h, m): (i64, i64) = (h.parse().ok()?, m.parse().ok()?);
    ((0..24).contains(&h) && (0..60).contains(&m)).then_some(h * 60 + m)
}

impl TypeOptions {
    pub(crate) fn check(mut self) -> Result<Self> {
        self.welcome = text_in(&self.welcome, 0, 1000)?;
        self.channel_name = text_in(&self.channel_name, 1, 60)?;
        let hours_ok = match (self.hours_from.as_str(), self.hours_to.as_str()) {
            ("", "") => true,
            (from, to) => clock(from).is_some() && clock(to).is_some() && from != to,
        };
        if !hours_ok {
            return Err(invalid(
                "Enter both support hours, such as 09:00 and 17:00.",
                "أدخل وقتي الدعم كاملين، مثل 09:00 و17:00.",
            ));
        }
        // Discord has no permissions per thread, so a claim there cannot shut the team out.
        if self.thread_channel.is_some() && self.claim_mode != "open" {
            return Err(invalid(
                "In threads the whole team can always reply. Choose that for claims, or use channels.",
                "في الثريدات يمكن للفريق كله الرد دائما. اختر ذلك للاستلام أو استخدم القنوات.",
            ));
        }
        self.days.sort_unstable();
        self.days.dedup();
        if !matches!(self.claim_mode.as_str(), "open" | "read" | "private")
            || !(-720..=840).contains(&self.utc_offset)
            || self.days.iter().any(|d| !(0..7).contains(d))
            || !(0..=5).contains(&self.low_rating)
            || !(0..=720).contains(&self.delete_hours)
        {
            return Err(invalid(
                "One of the limits is out of range.",
                "أحد الحدود خارج النطاق المسموح.",
            ));
        }
        Ok(self)
    }

    /// Whether the team is off duty at `at`.
    pub fn away(&self, at: i64) -> bool {
        let local = at + i64::from(self.utc_offset) * 60;
        // 1 January 1970 was a Thursday.
        let mut day = (local.div_euclid(86_400) + 3).rem_euclid(7);
        let minute = local.rem_euclid(86_400) / 60;
        if let (Some(from), Some(to)) = (clock(&self.hours_from), clock(&self.hours_to)) {
            if from < to {
                if !(from..to).contains(&minute) {
                    return true;
                }
            } else if minute < to {
                // The small hours belong to the shift that started the day before.
                day = (day + 6) % 7;
            } else if minute < from {
                return true;
            }
        }
        !self.days.is_empty() && !self.days.iter().any(|d| i64::from(*d) == day)
    }

    pub(crate) fn hours_line(&self) -> String {
        if self.hours_from.is_empty() {
            return String::new();
        }
        let (sign, offset) = (
            if self.utc_offset < 0 { '-' } else { '+' },
            self.utc_offset.abs(),
        );
        format!(
            " {} - {} (UTC{sign}{}:{:02})",
            self.hours_from,
            self.hours_to,
            offset / 60,
            offset % 60
        )
    }
}

pub(crate) fn slug(name: &str) -> String {
    name.to_lowercase()
        .chars()
        .map(|c| {
            if c.is_alphanumeric() || c == '_' {
                c
            } else {
                '-'
            }
        })
        .take(90)
        .collect()
}

impl App {
    /// Every permission entry a ticket channel should have for its current type and claim.
    pub(crate) fn ticket_access(
        guild: &Guild,
        kind: &TicketType,
        ticket: &Ticket,
        people: &[String],
    ) -> Vec<Value> {
        let own = if guild.bot.has(perms::ADMINISTRATOR) {
            BOT_ACCESS
        } else {
            BOT_ACCESS & guild.bot.permissions
        };
        let mut list = vec![
            overwrite(&ticket.guild_id, 0, 0, perms::VIEW_CHANNEL),
            overwrite(&guild.bot.id, 1, own, 0),
        ];
        let mode = match &ticket.claimed_by {
            Some(_) => kind.options.claim_mode.as_str(),
            None => "open",
        };
        list.extend(kind.staff_roles.iter().map(|role| match mode {
            "private" => overwrite(role, 0, 0, perms::VIEW_CHANNEL),
            "read" => overwrite(
                role,
                0,
                perms::VIEW_CHANNEL | perms::READ_MESSAGE_HISTORY,
                perms::SEND_MESSAGES,
            ),
            _ => overwrite(role, 0, MEMBER_ACCESS, 0),
        }));
        // An entry for one member wins over the entries of their roles.
        list.extend(
            people
                .iter()
                .map(|user| overwrite(user, 1, MEMBER_ACCESS, 0)),
        );
        if let Some(agent) = ticket.claimed_by.as_ref()
            && mode != "open"
            && !people.contains(agent)
        {
            list.push(overwrite(agent, 1, MEMBER_ACCESS, 0));
        }
        list
    }

    /// Apply that access in one request. `drop` names former staff whose entries go away;
    /// entries an administrator added by hand stay.
    pub(crate) async fn sync_access(
        &self,
        kind: &TicketType,
        ticket: &Ticket,
        drop: &[String],
        mut change: Value,
    ) -> Result<()> {
        let Some(channel) = ticket.channel_id.as_deref().filter(|_| !ticket.thread) else {
            return Ok(());
        };
        let guild = Guild::load(self, &ticket.guild_id).await?;
        let people = self.participants(ticket).await?;
        let mut list = Self::ticket_access(&guild, kind, ticket, &people);
        let current = self.discord.channel(channel).await?;
        for entry in current["permission_overwrites"]
            .as_array()
            .into_iter()
            .flatten()
        {
            if !list.iter().any(|o| o["id"] == entry["id"])
                && !drop.iter().any(|id| entry["id"] == id.as_str())
            {
                list.push(entry.clone());
            }
        }
        change["permission_overwrites"] = Value::Array(list);
        self.discord
            .update_channel(channel, change, "Ticket access")
            .await
    }

    /// Store a new assignee and make the channel match. Restores the old one if Discord refuses.
    pub(crate) async fn change_claim(
        &self,
        kind: &TicketType,
        ticket: &Ticket,
        to: Option<&str>,
    ) -> Result<bool> {
        let sql = "UPDATE tickets SET claimed_by=$2 WHERE id=$1 AND status='open' AND claimed_by IS NOT DISTINCT FROM $3";
        let done = sqlx::query(sql)
            .bind(ticket.id)
            .bind(to)
            .bind(&ticket.claimed_by)
            .execute(&self.db)
            .await?;
        if done.rows_affected() == 0 {
            return Ok(false);
        }
        if let (true, Some(agent), Some(thread)) = (ticket.thread, to, ticket.channel_id.as_deref())
        {
            // They may not have joined yet. Posting in the thread still works if this fails.
            if let Err(error) = self.discord.set_thread_member(thread, agent, true).await {
                tracing::warn!(guild = ticket.guild_id, %error, "assignee not added to thread");
            }
        } else if kind.options.claim_mode != "open" {
            let next = Ticket {
                claimed_by: to.map(str::to_owned),
                ..ticket.clone()
            };
            let old: Vec<String> = ticket.claimed_by.iter().cloned().collect();
            if let Err(error) = self.sync_access(kind, &next, &old, json!({})).await {
                sqlx::query(sql)
                    .bind(ticket.id)
                    .bind(&ticket.claimed_by)
                    .bind(to)
                    .execute(&self.db)
                    .await?;
                return Err(error);
            }
        }
        Ok(true)
    }

    /// Hand a ticket to another type: its category, team, log and rules.
    pub async fn move_ticket(&self, guild: &str, id: i64, actor: &str, to: i64) -> Result<()> {
        let (ticket, kind, _) = self.team_ticket(guild, id, actor).await?;
        let target = self.ticket_type(guild, to).await?;
        if ticket.status != "open" {
            return Err(closed_state());
        }
        if target.id == kind.id || !target.enabled {
            return Err(invalid(
                "Choose a different enabled ticket type.",
                "اختر نوع تذكرة آخر مفعلا.",
            ));
        }
        if ticket.thread || target.options.thread_channel.is_some() {
            return Err(invalid(
                "Discord cannot move tickets into or out of threads.",
                "لا يستطيع ديسكورد نقل التذاكر من الثريدات أو إليها.",
            ));
        }
        // The assignee keeps the ticket only if the new team includes them.
        let snapshot = Guild::load(self, guild).await?;
        let keep = match ticket.claimed_by.as_deref() {
            Some(agent) => snapshot
                .require_member(self, agent)
                .await
                .is_ok_and(|m| is_staff(&target, &m)),
            None => false,
        };
        let next = Ticket {
            type_id: to,
            claimed_by: ticket.claimed_by.clone().filter(|_| keep),
            ..ticket.clone()
        };
        let mut old = kind.staff_roles.clone();
        old.extend(ticket.claimed_by.iter().cloned());
        self.sync_access(
            &target,
            &next,
            &old,
            json!({"parent_id": target.category_id}),
        )
        .await?;
        // A moved ticket takes any free slot, even past the new type's limit.
        let done = sqlx::query(
            "UPDATE tickets SET type_id=$2, claimed_by=$3, waiting='staff', warned_at=NULL, slot=(
               SELECT min(s) FROM generate_series(0, 200) s WHERE s NOT IN (
                 SELECT slot FROM tickets o WHERE o.guild_id=tickets.guild_id AND o.opener_id=tickets.opener_id
                   AND o.type_id=$2 AND o.status IN ('pending','open','uncertain')))
             WHERE id=$1 AND status='open' AND type_id=$4",
        )
        .bind(id)
        .bind(to)
        .bind(&next.claimed_by)
        .bind(kind.id)
        .execute(&self.db)
        .await?;
        if done.rows_affected() == 0 {
            return Err(Error::Conflict);
        }
        let lang = self.lang(guild).await?;
        let line = format!(
            "{} **{}** · <@{actor}>{}",
            lang.t("Moved to", "نقلت إلى"),
            target.name,
            mentions(&target)
        );
        let mut card = ui::message(vec![ui::container(
            vec![ui::text(&line)],
            Some(target.accent as u32),
        )])?;
        allow_ping(&mut card, &target, None);
        if let Some(channel) = ticket.channel_id.as_deref() {
            self.discord.send(channel, card, vec![]).await?;
        }
        self.support_log(
            &target,
            &next,
            Text::new("moved here by", "نقلها إلى هنا"),
            actor,
        )
        .await;
        Ok(())
    }

    /// Fold a duplicate into another open ticket of the same member, then close it.
    pub async fn merge_ticket(&self, guild: &str, id: i64, actor: &str, into: i64) -> Result<()> {
        let (ticket, kind, _) = self.team_ticket(guild, id, actor).await?;
        let target: i64 =
            sqlx::query_scalar("SELECT id FROM tickets WHERE guild_id=$1 AND number=$2")
                .bind(guild)
                .bind(into)
                .fetch_optional(&self.db)
                .await?
                .ok_or(Error::NotFound)?;
        let (target, target_kind, _) = self.team_ticket(guild, target, actor).await?;
        // Another member must never see this one's answers.
        if target.id == ticket.id || target.opener_id != ticket.opener_id {
            return Err(invalid(
                "Choose another ticket opened by the same member.",
                "اختر تذكرة أخرى فتحها العضو نفسه.",
            ));
        }
        let (Some(channel), "open", "open") = (
            target.channel_id.as_deref(),
            target.status.as_str(),
            ticket.status.as_str(),
        ) else {
            return Err(closed_state());
        };
        let lang = self.lang(guild).await?;
        let mut blocks = vec![ui::text(&format!(
            "### {} {} {:04}",
            lang.t("Merged from", "دمجت من"),
            kind.name,
            ticket.number
        ))];
        blocks.extend(questions::blocks(&ticket.answers));
        let card = ui::message(vec![ui::container(blocks, Some(target_kind.accent as u32))])?;
        self.discord.send(channel, card, vec![]).await?;
        let reason = format!(
            "{} {} {:04}",
            lang.t("Merged into", "دمجت في"),
            target_kind.name,
            target.number
        );
        self.finish_ticket(&ticket, &kind, Some(actor), &reason, false)
            .await?;
        let mut tx = self.db.begin().await?;
        sqlx::query("UPDATE tickets SET merged_into=$2 WHERE id=$1")
            .bind(id)
            .bind(target.id)
            .execute(&mut *tx)
            .await?;
        sqlx::query("UPDATE ticket_notes SET ticket_id=$2 WHERE ticket_id=$1")
            .bind(id)
            .bind(target.id)
            .execute(&mut *tx)
            .await?;
        tx.commit().await?;
        self.ticket_event(target.id, actor, Text::new("merged in by", "دمج تذكرة"))
            .await
    }

    /// Ask the opener whether the ticket is solved. With `hours` it closes by itself after a silence.
    pub async fn request_close(
        &self,
        guild: &str,
        id: i64,
        actor: &str,
        reason: &str,
        hours: i64,
    ) -> Result<()> {
        let (ticket, kind, _) = self.team_ticket(guild, id, actor).await?;
        let reason = text_in(reason, 1, 500)?;
        if !(0..=336).contains(&hours) {
            return Err(invalid("Choose 0 to 336 hours.", "اختر من 0 إلى 336 ساعة."));
        }
        let channel = ticket.channel_id.as_deref().ok_or_else(closed_state)?;
        let due = (hours > 0).then(|| now() + hours * 3600);
        let done = sqlx::query(
            "UPDATE tickets SET request_reason=$2, close_due=$3, waiting='member' WHERE id=$1 AND status='open'",
        )
        .bind(id)
        .bind(&reason)
        .bind(due)
        .execute(&self.db)
        .await?;
        if done.rows_affected() == 0 {
            return Err(closed_state());
        }
        let lang = self.lang(guild).await?;
        let mut text = format!(
            "### {}\n<@{}> · {reason}",
            lang.t("Is this solved?", "هل حلت المشكلة؟"),
            ticket.opener_id
        );
        if let Some(due) = due {
            text.push_str(&format!(
                "\n-# {} <t:{due}:R>",
                lang.t("Closes unless you reply,", "تغلق ما لم ترد،")
            ));
        }
        let mut card = ui::message(vec![ui::container(
            vec![
                ui::text(&text),
                ui::row(vec![
                    ui::button(
                        &format!("t:accept:{id}"),
                        lang.t("Yes, close it", "نعم، أغلقها"),
                        ui::Style::Success,
                    ),
                    ui::button(
                        &format!("t:keep:{id}"),
                        lang.t("Keep it open", "أبقها مفتوحة"),
                        ui::Style::Secondary,
                    ),
                ]),
            ],
            Some(kind.accent as u32),
        )])?;
        card["allowed_mentions"] = json!({"parse": [], "users": [ticket.opener_id]});
        self.discord.send(channel, card, vec![]).await?;
        self.ticket_event(id, actor, Text::new("asked to close", "طلب الإغلاق"))
            .await
    }

    /// The opener's answer to a close request. It works even where members cannot close directly.
    pub async fn answer_close(&self, guild: &str, id: i64, user: &str, accept: bool) -> Result<()> {
        let ticket = self.ticket(guild, id).await?;
        if ticket.opener_id != user {
            return Err(denied(
                "Only the member who opened this ticket can answer.",
                "يجيب صاحب التذكرة فقط.",
            ));
        }
        let reason = ticket
            .request_reason
            .clone()
            .filter(|_| ticket.status == "open")
            .ok_or_else(closed_state)?;
        if accept {
            let kind = self.ticket_type(guild, ticket.type_id).await?;
            return self
                .finish_ticket(&ticket, &kind, Some(user), &reason, true)
                .await;
        }
        sqlx::query("UPDATE tickets SET request_reason=NULL, close_due=NULL, waiting='staff', last_activity_at=$2 WHERE id=$1")
            .bind(id)
            .bind(now())
            .execute(&self.db)
            .await?;
        self.ticket_event(id, user, Text::new("kept open by", "أبقاها مفتوحة"))
            .await
    }

    pub async fn set_tags(&self, guild: &str, id: i64, actor: &str, tags: &str) -> Result<()> {
        self.team_ticket(guild, id, actor).await?;
        let mut list: Vec<String> = Vec::new();
        for tag in tags.split([',', '،']) {
            let tag = text_in(&tag.to_lowercase(), 0, 24)?;
            if !tag.is_empty() && !list.contains(&tag) {
                list.push(tag);
            }
        }
        if list.len() > 8 {
            return Err(invalid("Use up to 8 tags.", "استخدم 8 وسوم كحد أقصى."));
        }
        sqlx::query("UPDATE tickets SET tags=$2 WHERE id=$1")
            .bind(id)
            .bind(list)
            .execute(&self.db)
            .await?;
        self.ticket_event(id, actor, Text::new("tags changed by", "عدل الوسوم"))
            .await
    }

    /// A member left or lost a role: free tickets they can no longer handle.
    pub async fn release_lost_claims(&self, guild: &str, user: &str) -> Result<()> {
        snowflake(user)?;
        let held: Vec<Ticket> = sqlx::query_as(
            "SELECT * FROM tickets WHERE guild_id=$1 AND status='open' AND claimed_by=$2",
        )
        .bind(guild)
        .bind(user)
        .fetch_all(&self.db)
        .await?;
        if held.is_empty() {
            return Ok(());
        }
        let snapshot = Guild::load(self, guild).await?;
        let member = self
            .discord
            .member(guild, user)
            .await?
            .map(|raw| snapshot.resolve(&raw));
        for ticket in held {
            let kind = self.ticket_type(guild, ticket.type_id).await?;
            if member.as_ref().is_some_and(|m| is_staff(&kind, m)) {
                continue;
            }
            if self.change_claim(&kind, &ticket, None).await? {
                let event = Text::new(
                    "back in the queue, left the team:",
                    "عادت للقائمة، غادر الفريق:",
                );
                self.support_log(&kind, &ticket, event, user).await;
            }
        }
        Ok(())
    }

    /// Close the tickets of someone who left, where the type asks for it.
    pub async fn close_after_leaving(&self, guild: &str, user: &str) -> Result<()> {
        let open: Vec<Ticket> = sqlx::query_as(
            "SELECT * FROM tickets WHERE guild_id=$1 AND status='open' AND opener_id=$2",
        )
        .bind(guild)
        .bind(user)
        .fetch_all(&self.db)
        .await?;
        for ticket in open {
            let kind = self.ticket_type(guild, ticket.type_id).await?;
            if kind.options.close_on_leave {
                let reason = self
                    .lang(guild)
                    .await?
                    .t("The member left the server.", "غادر العضو الخادم.");
                self.finish_ticket(&ticket, &kind, None, reason, false)
                    .await?;
            }
        }
        Ok(())
    }
}

/// The support roles as a trailing mention line, when the type wants a ping.
pub(crate) fn mentions(kind: &TicketType) -> String {
    if !kind.pings() {
        return String::new();
    }
    let roles: Vec<String> = kind
        .staff_roles
        .iter()
        .map(|r| format!("<@&{r}>"))
        .collect();
    format!("\n-# {}", roles.join(" "))
}

pub(crate) fn allow_ping(card: &mut Value, kind: &TicketType, user: Option<&str>) {
    let roles: &[String] = if kind.pings() { &kind.staff_roles } else { &[] };
    let users: Vec<&str> = user.into_iter().collect();
    card["allowed_mentions"] = json!({"parse": [], "roles": roles, "users": users});
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn support_hours_cross_midnight_and_days() {
        let day = TypeOptions {
            hours_from: "09:00".into(),
            hours_to: "17:00".into(),
            utc_offset: 180,
            days: vec![3],
            ..Default::default()
        };
        // Thursday 1 January 1970: 06:00 UTC is 09:00 at UTC+3.
        assert!(!day.away(6 * 3600));
        assert!(day.away(6 * 3600 - 1) && day.away(14 * 3600));
        assert!(day.away(30 * 3600), "Friday is off");
        let night = TypeOptions {
            hours_from: "22:00".into(),
            hours_to: "02:00".into(),
            days: vec![3],
            ..Default::default()
        };
        assert!(!night.away(23 * 3600) && !night.away(25 * 3600));
        assert!(night.away(3600), "that shift started on Wednesday");
        assert!(night.away(12 * 3600));
        let half = TypeOptions {
            hours_from: "09:00".into(),
            ..Default::default()
        };
        assert!(half.check().is_err());
        assert!(!TypeOptions::default().away(0));
    }
}
