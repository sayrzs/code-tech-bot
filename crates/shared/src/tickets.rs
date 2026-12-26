//! Private support tickets. PostgreSQL owns the state; Discord channels follow it.
use crate::{
    App, Error, Result, Text, denied, invalid, now,
    perms::{self, Guild, Member},
    str_of, text_in,
};
use cordforge::components::{self as ui, ComponentExt};
use serde_json::{Value, json};

#[derive(sqlx::FromRow, Clone, Debug)]
pub struct TicketType {
    pub id: i64,
    pub guild_id: String,
    pub name: String,
    pub description: String,
    pub category_id: String,
    pub staff_roles: Vec<String>,
    pub log_channel_id: Option<String>,
    pub accent: i32,
    pub questions: Vec<String>,
    pub enabled: bool,
    pub max_open: i32,
    pub cooldown_secs: i32,
    pub inactivity_hours: i32,
    pub retention_days: i32,
    pub revision: i32,
}

#[derive(sqlx::FromRow, Clone, Debug)]
pub struct Ticket {
    pub id: i64,
    pub guild_id: String,
    pub number: i64,
    pub type_id: i64,
    pub opener_id: String,
    pub channel_id: Option<String>,
    pub status: String,
    pub claimed_by: Option<String>,
    pub answers: Value,
    pub close_reason: Option<String>,
    pub rating: Option<i32>,
    pub rating_comment: Option<String>,
    pub created_at: i64,
    pub closed_at: Option<i64>,
    pub last_activity_at: i64,
    pub priority: i32,
}

#[derive(Debug)]
pub enum Opened {
    New(String),
    Existing(Option<String>),
}

const MEMBER_ACCESS: u64 =
    perms::VIEW_CHANNEL | perms::SEND_MESSAGES | perms::READ_MESSAGE_HISTORY | perms::ATTACH_FILES;
const BOT_ACCESS: u64 =
    MEMBER_ACCESS | perms::MANAGE_CHANNELS | perms::MANAGE_MESSAGES | perms::EMBED_LINKS;

fn overwrite(id: &str, kind: u8, allow: u64, deny: u64) -> Value {
    json!({"id": id, "type": kind, "allow": allow.to_string(), "deny": deny.to_string()})
}

fn reference(number: i64) -> String {
    format!("ticket-{number:04}")
}

fn closed_state() -> Error {
    denied(
        "This ticket is not in a state that allows that.",
        "حالة التذكرة لا تسمح بذلك.",
    )
}

pub fn is_staff(kind: &TicketType, member: &Member) -> bool {
    member.manages_guild() || member.in_any(&kind.staff_roles)
}

fn require_staff(kind: &TicketType, member: &Member) -> Result<()> {
    if is_staff(kind, member) {
        Ok(())
    } else {
        Err(denied(
            "Only this ticket's support team can do that.",
            "هذا الإجراء لفريق الدعم المسؤول عن التذكرة فقط.",
        ))
    }
}

/// What a reader sees in a message: its content, or the text blocks of a component message.
pub fn message_text(message: &Value) -> String {
    fn walk(node: &Value, out: &mut Vec<String>) {
        if node["type"] == 10
            && let Some(text) = node["content"].as_str()
        {
            out.push(text.to_owned());
        }
        for child in node["components"].as_array().into_iter().flatten() {
            walk(child, out);
        }
    }
    let content = str_of(message, "content");
    if !content.is_empty() {
        return content.to_owned();
    }
    let mut out = Vec::new();
    walk(message, &mut out);
    out.join("\n")
}

pub struct TypeInput {
    pub name: String,
    pub description: String,
    pub category_id: String,
    pub staff_roles: Vec<String>,
    pub log_channel_id: Option<String>,
    pub accent: i32,
    pub questions: Vec<String>,
    pub enabled: bool,
    pub max_open: i32,
    pub cooldown_secs: i32,
    pub inactivity_hours: i32,
    pub retention_days: i32,
}

impl App {
    pub async fn ticket_types(&self, guild: &str) -> Result<Vec<TicketType>> {
        Ok(
            sqlx::query_as("SELECT * FROM ticket_types WHERE guild_id=$1 ORDER BY id")
                .bind(guild)
                .fetch_all(&self.db)
                .await?,
        )
    }

    pub async fn ticket_type(&self, guild: &str, id: i64) -> Result<TicketType> {
        sqlx::query_as("SELECT * FROM ticket_types WHERE guild_id=$1 AND id=$2")
            .bind(guild)
            .bind(id)
            .fetch_optional(&self.db)
            .await?
            .ok_or(Error::NotFound)
    }

    pub async fn ticket(&self, guild: &str, id: i64) -> Result<Ticket> {
        sqlx::query_as("SELECT * FROM tickets WHERE guild_id=$1 AND id=$2")
            .bind(guild)
            .bind(id)
            .fetch_optional(&self.db)
            .await?
            .ok_or(Error::NotFound)
    }

    pub async fn ticket_in_channel(&self, guild: &str, channel: &str) -> Result<Ticket> {
        sqlx::query_as(
            "SELECT * FROM tickets WHERE guild_id=$1 AND channel_id=$2 AND status <> 'deleted'",
        )
        .bind(guild)
        .bind(channel)
        .fetch_optional(&self.db)
        .await?
        .ok_or_else(|| {
            denied(
                "Use this inside a ticket channel.",
                "استخدم هذا الأمر داخل قناة تذكرة.",
            )
        })
    }

    /// Create or edit a ticket type. `existing` carries the id and the revision the editor saw.
    pub async fn save_ticket_type(
        &self,
        guild: &str,
        actor: &str,
        existing: Option<(i64, i32)>,
        input: TypeInput,
    ) -> Result<i64> {
        let name = text_in(&input.name, 1, 45)?;
        let description = text_in(&input.description, 0, 100)?;
        let snapshot = Guild::load(self, guild).await?;
        let channels = self.discord.channels(guild).await?;
        let is_kind =
            |id: &str, kind: u64| channels.iter().any(|c| c["id"] == id && c["type"] == kind);
        if !is_kind(&input.category_id, 4) {
            return Err(invalid(
                "Choose a category from this server.",
                "اختر تصنيفا من هذا الخادم.",
            ));
        }
        if input
            .log_channel_id
            .as_deref()
            .is_some_and(|id| !is_kind(id, 0) && !is_kind(id, 5))
        {
            return Err(invalid(
                "Choose a log channel from this server.",
                "اختر قناة سجل من هذا الخادم.",
            ));
        }
        if input.staff_roles.is_empty()
            || input.staff_roles.len() > 10
            || input
                .staff_roles
                .iter()
                .any(|r| r == guild || snapshot.role(r).is_none())
        {
            return Err(invalid(
                "Choose 1 to 10 support roles.",
                "اختر من 1 إلى 10 رتب دعم.",
            ));
        }
        let questions = input
            .questions
            .iter()
            .filter(|q| !q.trim().is_empty())
            .map(|q| text_in(q, 1, 45))
            .collect::<Result<Vec<_>>>()?;
        if questions.len() > 5
            || !(1..=5).contains(&input.max_open)
            || !(0..=86_400).contains(&input.cooldown_secs)
            || !(0..=720).contains(&input.inactivity_hours)
            || !(1..=365).contains(&input.retention_days)
            || !(0..=0xff_ffff).contains(&input.accent)
        {
            return Err(invalid(
                "One of the limits is out of range.",
                "أحد الحدود خارج النطاق المسموح.",
            ));
        }
        if existing.is_none() && self.ticket_types(guild).await?.len() >= 25 {
            return Err(invalid(
                "A server can have 25 ticket types.",
                "الحد الأقصى 25 نوعا من التذاكر.",
            ));
        }
        let sql = if existing.is_some() {
            "UPDATE ticket_types SET name=$2, description=$3, category_id=$4, staff_roles=$5, log_channel_id=$6,
             accent=$7, questions=$8, enabled=$9, max_open=$10, cooldown_secs=$11, inactivity_hours=$12,
             retention_days=$13, revision=revision+1 WHERE guild_id=$1 AND id=$14 AND revision=$15 RETURNING id"
        } else {
            "INSERT INTO ticket_types (guild_id, name, description, category_id, staff_roles, log_channel_id, accent,
             questions, enabled, max_open, cooldown_secs, inactivity_hours, retention_days)
             VALUES ($1,$2,$3,$4,$5,$6,$7,$8,$9,$10,$11,$12,$13) RETURNING id"
        };
        let mut query = sqlx::query_scalar(sql)
            .bind(guild)
            .bind(&name)
            .bind(description)
            .bind(input.category_id)
            .bind(input.staff_roles)
            .bind(input.log_channel_id)
            .bind(input.accent)
            .bind(questions)
            .bind(input.enabled)
            .bind(input.max_open)
            .bind(input.cooldown_secs)
            .bind(input.inactivity_hours)
            .bind(input.retention_days);
        if let Some((id, revision)) = existing {
            query = query.bind(id).bind(revision);
        }
        let id: i64 = match query.fetch_optional(&self.db).await {
            Ok(Some(id)) => id,
            Ok(None) => return Err(Error::Conflict),
            Err(sqlx::Error::Database(e)) if e.is_unique_violation() => {
                return Err(invalid(
                    "A ticket type with that name exists.",
                    "يوجد نوع تذكرة بهذا الاسم.",
                ));
            }
            Err(e) => return Err(e.into()),
        };
        self.audit(guild, actor, "ticket_type.saved", &name).await?;
        Ok(id)
    }

    /// Reserve a ticket, create its private channel and post the intake answers.
    pub async fn open_ticket(
        &self,
        guild: &str,
        user: &str,
        type_id: i64,
        answers: Vec<String>,
        key: &str,
    ) -> Result<Opened> {
        let lang = self.lang(guild).await?;
        let kind = self.ticket_type(guild, type_id).await?;
        if !kind.enabled || !self.settings(guild, "tickets").await?.on("enabled") {
            return Err(denied(
                "Tickets of this type are closed right now.",
                "هذا النوع من التذاكر مغلق حاليا.",
            ));
        }
        self.require_not_blocked(guild, user).await?;
        let answers: Vec<Value> = if kind.questions.is_empty() {
            answers
                .first()
                .map(|a| text_in(a, 0, 1000))
                .transpose()?
                .filter(|a| !a.is_empty())
                .map(|a| vec![json!([lang.t("Details", "التفاصيل"), a])])
                .unwrap_or_default()
        } else {
            if answers.len() != kind.questions.len() {
                return Err(invalid("Answer every question.", "أجب عن كل الأسئلة."));
            }
            kind.questions
                .iter()
                .zip(&answers)
                .map(|(q, a)| Ok(json!([q, text_in(a, 1, 1000)?])))
                .collect::<Result<_>>()?
        };
        if !self.once(&format!("ticket-open:{key}")).await? {
            return Err(denied(
                "That request was already handled.",
                "تمت معالجة هذا الطلب من قبل.",
            ));
        }

        let mut tx = self.db.begin().await?;
        sqlx::query("SELECT pg_advisory_xact_lock(hashtextextended($1, 0))")
            .bind(format!("ticket:{guild}:{user}"))
            .execute(&mut *tx)
            .await?;
        let open: Vec<(i32, Option<String>)> = sqlx::query_as(
            "SELECT slot, channel_id FROM tickets
             WHERE guild_id=$1 AND opener_id=$2 AND type_id=$3 AND status IN ('pending','open','uncertain')",
        )
        .bind(guild)
        .bind(user)
        .bind(type_id)
        .fetch_all(&mut *tx)
        .await?;
        let slot = (0..kind.max_open).find(|slot| open.iter().all(|(used, _)| used != slot));
        let Some(slot) = slot else {
            return Ok(Opened::Existing(
                open.into_iter().find_map(|(_, channel)| channel),
            ));
        };
        let last: Option<i64> = sqlx::query_scalar(
            "SELECT max(created_at) FROM tickets WHERE guild_id=$1 AND opener_id=$2 AND type_id=$3 AND status <> 'failed'",
        )
        .bind(guild)
        .bind(user)
        .bind(type_id)
        .fetch_one(&mut *tx)
        .await?;
        if last.is_some_and(|at| now() - at < i64::from(kind.cooldown_secs)) {
            return Err(denied(
                "Wait a little before opening another ticket.",
                "انتظر قليلا قبل فتح تذكرة أخرى.",
            ));
        }
        let number: i64 = sqlx::query_scalar(
            "INSERT INTO counters VALUES ($1,'ticket',1)
             ON CONFLICT (guild_id, kind) DO UPDATE SET value = counters.value + 1 RETURNING value",
        )
        .bind(guild)
        .fetch_one(&mut *tx)
        .await?;
        let id: i64 = sqlx::query_scalar(
            "INSERT INTO tickets (guild_id, number, type_id, opener_id, status, slot, answers, created_at, last_activity_at)
             VALUES ($1,$2,$3,$4,'pending',$5,$6,$7,$7) RETURNING id",
        )
        .bind(guild)
        .bind(number)
        .bind(type_id)
        .bind(user)
        .bind(slot)
        .bind(Value::Array(answers))
        .bind(now())
        .fetch_one(&mut *tx)
        .await?;
        tx.commit().await?;

        let ticket = self.ticket(guild, id).await?;
        match self.create_ticket_channel(&kind, &ticket).await {
            Ok(channel) => Ok(Opened::New(channel)),
            Err(error) => {
                // A lost response may still have created the channel; anything else did not.
                let uncertain = matches!(
                    &error,
                    Error::Discord(cordforge::Error::Disconnected | cordforge::Error::Http(_))
                );
                if uncertain {
                    if let Ok(Some(channel)) = self.reconcile_ticket(&ticket).await {
                        return Ok(Opened::New(channel));
                    }
                    self.schedule(
                        "ticket_reconcile",
                        guild,
                        &format!("reconcile:{id}"),
                        id,
                        now() + 60,
                    )
                    .await?;
                }
                self.set_status(id, if uncertain { "uncertain" } else { "failed" })
                    .await?;
                Err(error)
            }
        }
    }

    async fn set_status(&self, id: i64, status: &str) -> Result<()> {
        sqlx::query("UPDATE tickets SET status=$2 WHERE id=$1")
            .bind(id)
            .bind(status)
            .execute(&self.db)
            .await?;
        Ok(())
    }

    async fn create_ticket_channel(&self, kind: &TicketType, ticket: &Ticket) -> Result<String> {
        let guild = Guild::load(self, &ticket.guild_id).await?;
        // Without both the bot cannot make a channel private, so it must not make one at all.
        guild.require_bot(perms::MANAGE_CHANNELS)?;
        guild.require_bot(perms::MANAGE_ROLES)?;
        let category = self.discord.channel(&kind.category_id).await?;
        if category["guild_id"] != ticket.guild_id.as_str() || category["type"] != 4 {
            return Err(invalid(
                "The ticket category no longer exists.",
                "تصنيف التذاكر لم يعد موجودا.",
            ));
        }
        let mut overwrites = vec![
            overwrite(&ticket.guild_id, 0, 0, perms::VIEW_CHANNEL),
            overwrite(&ticket.opener_id, 1, MEMBER_ACCESS, 0),
            overwrite(
                &guild.bot.id,
                1,
                BOT_ACCESS
                    & (guild.bot.permissions
                        | if guild.bot.has(perms::ADMINISTRATOR) {
                            u64::MAX
                        } else {
                            0
                        }),
                0,
            ),
        ];
        overwrites.extend(
            kind.staff_roles
                .iter()
                .map(|r| overwrite(r, 0, MEMBER_ACCESS, 0)),
        );
        let body = json!({
            "name": reference(ticket.number), "type": 0, "parent_id": kind.category_id,
            "topic": format!("Ticket {:04}", ticket.number), "permission_overwrites": overwrites,
        });
        let created = self
            .discord
            .create_channel(&ticket.guild_id, body, "Ticket opened")
            .await?;
        let channel = str_of(&created, "id").to_owned();
        self.adopt_channel(kind, ticket, &channel).await?;
        Ok(channel)
    }

    /// Verify privacy, mark the ticket open and only then post the member's answers.
    async fn adopt_channel(&self, kind: &TicketType, ticket: &Ticket, channel: &str) -> Result<()> {
        let data = self.discord.channel(channel).await?;
        let private = data["permission_overwrites"]
            .as_array()
            .is_some_and(|list| {
                list.iter().any(|o| {
                    o["id"] == ticket.guild_id.as_str()
                        && o["deny"]
                            .as_str()
                            .and_then(|d| d.parse::<u64>().ok())
                            .is_some_and(|d| d & perms::VIEW_CHANNEL != 0)
                })
            });
        if !private {
            self.discord
                .delete_channel(channel, "Ticket channel was not private")
                .await?;
            return Err(denied(
                "The channel could not be made private, so nothing was posted.",
                "تعذر جعل القناة خاصة، لذلك لم ينشر شيء.",
            ));
        }
        sqlx::query("UPDATE tickets SET channel_id=$2, status='open' WHERE id=$1")
            .bind(ticket.id)
            .bind(channel)
            .execute(&self.db)
            .await?;
        let lang = self.lang(&ticket.guild_id).await?;
        let mut blocks = vec![ui::text(&format!(
            "## {} {:04}\n{}: <@{}>",
            kind.name,
            ticket.number,
            lang.t("Opened by", "فتحها"),
            ticket.opener_id
        ))];
        let mut budget = 3000usize;
        for pair in ticket.answers.as_array().into_iter().flatten() {
            let answer: String = pair[1]
                .as_str()
                .unwrap_or_default()
                .chars()
                .take(budget.min(900))
                .collect();
            if answer.is_empty() {
                break;
            }
            budget = budget.saturating_sub(answer.chars().count());
            blocks.push(ui::separator(false));
            blocks.push(ui::text(&format!(
                "**{}**\n{answer}",
                pair[0].as_str().unwrap_or_default()
            )));
        }
        blocks.push(ui::row(vec![
            ui::button(
                &format!("t:claim:{}", ticket.id),
                lang.t("Claim", "استلام"),
                ui::Style::Primary,
            ),
            ui::button(
                &format!("t:close:{}", ticket.id),
                lang.t("Close", "إغلاق"),
                ui::Style::Secondary,
            ),
            ui::overflow(vec![ui::group(vec![
                ui::action(
                    &format!("t:unclaim:{}", ticket.id),
                    lang.t("Release claim", "إلغاء الاستلام"),
                ),
                ui::action(
                    &format!("t:transcript:{}", ticket.id),
                    lang.t("Transcript", "نسخة المحادثة"),
                ),
                ui::danger_action(
                    &format!("t:delete:{}", ticket.id),
                    lang.t("Delete ticket", "حذف التذكرة"),
                ),
            ])]),
        ]));
        let card = ui::message(vec![ui::container(blocks, Some(kind.accent as u32))])?;
        self.discord.send(channel, card, vec![]).await?;
        self.support_log(kind, ticket, Text::new("opened", "فتحت"), &ticket.opener_id)
            .await;
        Ok(())
    }

    /// Find the channel of a reservation whose creation response never arrived.
    pub async fn reconcile_ticket(&self, ticket: &Ticket) -> Result<Option<String>> {
        let kind = self.ticket_type(&ticket.guild_id, ticket.type_id).await?;
        let name = reference(ticket.number);
        let found = self
            .discord
            .channels(&ticket.guild_id)
            .await?
            .into_iter()
            .find(|c| c["name"] == name.as_str() && c["parent_id"] == kind.category_id.as_str());
        let Some(found) = found else { return Ok(None) };
        let channel = str_of(&found, "id").to_owned();
        self.adopt_channel(&kind, ticket, &channel).await?;
        Ok(Some(channel))
    }

    async fn support_log(&self, kind: &TicketType, ticket: &Ticket, event: Text, actor: &str) {
        if let Err(error) = self.ticket_event(ticket.id, actor, event).await {
            tracing::warn!(guild = ticket.guild_id, %error, "ticket history not stored");
        }
        let result: Result<()> = async {
            let lang = self.lang(&ticket.guild_id).await?;
            let logging = self.settings(&ticket.guild_id, "logging").await?;
            let Some(channel) = kind
                .log_channel_id
                .as_deref()
                .or_else(|| logging.id("support_channel"))
            else {
                return Ok(());
            };
            let line = format!(
                "**{} {:04}** {} <@{actor}>",
                kind.name,
                ticket.number,
                event.get(lang)
            );
            self.discord
                .send(channel, ui::message(vec![ui::text(&line)])?, vec![])
                .await?;
            Ok(())
        }
        .await;
        // A missing log channel must not undo a completed ticket action.
        if let Err(error) = result {
            tracing::warn!(guild = ticket.guild_id, %error, "support log not delivered");
        }
    }

    async fn staff_context(
        &self,
        ticket: &Ticket,
        user: &str,
    ) -> Result<(TicketType, Guild, Member)> {
        let kind = self.ticket_type(&ticket.guild_id, ticket.type_id).await?;
        let guild = Guild::load(self, &ticket.guild_id).await?;
        let member = guild.require_member(self, user).await?;
        Ok((kind, guild, member))
    }

    pub async fn claim_ticket(&self, guild: &str, id: i64, actor: &str) -> Result<()> {
        let ticket = self.ticket(guild, id).await?;
        let (kind, _, member) = self.staff_context(&ticket, actor).await?;
        require_staff(&kind, &member)?;
        let done = sqlx::query(
            "UPDATE tickets SET claimed_by=$2 WHERE id=$1 AND status='open' AND claimed_by IS NULL",
        )
        .bind(id)
        .bind(actor)
        .execute(&self.db)
        .await?;
        if done.rows_affected() == 0 {
            return Err(denied(
                "Someone already claimed this ticket, or it is closed.",
                "استلم شخص آخر هذه التذكرة أو أنها مغلقة.",
            ));
        }
        self.support_log(&kind, &ticket, Text::new("claimed by", "استلمها"), actor)
            .await;
        Ok(())
    }

    /// Release (`to` is None) or hand over a claim.
    pub async fn assign_ticket(
        &self,
        guild: &str,
        id: i64,
        actor: &str,
        to: Option<&str>,
    ) -> Result<()> {
        let ticket = self.ticket(guild, id).await?;
        let (kind, snapshot, member) = self.staff_context(&ticket, actor).await?;
        require_staff(&kind, &member)?;
        if ticket.claimed_by.as_deref().is_some_and(|c| c != actor) && !member.manages_guild() {
            return Err(denied(
                "Only the assignee or a server manager can change this claim.",
                "يغير الاستلام المكلف أو مدير الخادم فقط.",
            ));
        }
        if let Some(to) = to {
            require_staff(&kind, &snapshot.require_member(self, to).await?)?;
        }
        let done = sqlx::query(
            "UPDATE tickets SET claimed_by=$2 WHERE id=$1 AND status='open' AND claimed_by IS NOT DISTINCT FROM $3",
        )
        .bind(id)
        .bind(to)
        .bind(&ticket.claimed_by)
        .execute(&self.db)
        .await?;
        if done.rows_affected() == 0 {
            return Err(Error::Conflict);
        }
        let event = if to.is_some() {
            Text::new("transferred to", "نقلت إلى")
        } else {
            Text::new("released by", "تركها")
        };
        self.support_log(&kind, &ticket, event, to.unwrap_or(actor))
            .await;
        Ok(())
    }

    pub async fn set_participant(
        &self,
        guild: &str,
        id: i64,
        actor: &str,
        user: &str,
        add: bool,
    ) -> Result<()> {
        let ticket = self.ticket(guild, id).await?;
        let (kind, snapshot, member) = self.staff_context(&ticket, actor).await?;
        require_staff(&kind, &member)?;
        let channel = ticket
            .channel_id
            .as_deref()
            .filter(|_| ticket.status == "open")
            .ok_or_else(closed_state)?;
        if user == ticket.opener_id || user == snapshot.bot.id {
            return Err(invalid(
                "That participant cannot be changed.",
                "لا يمكن تغيير هذا المشارك.",
            ));
        }
        if add {
            snapshot.require_member(self, user).await?;
            self.discord
                .set_overwrite(
                    channel,
                    user,
                    overwrite(user, 1, MEMBER_ACCESS, 0),
                    "Ticket participant",
                )
                .await?;
            sqlx::query("INSERT INTO ticket_participants VALUES ($1,$2) ON CONFLICT DO NOTHING")
                .bind(id)
                .bind(user)
                .execute(&self.db)
                .await?;
        } else {
            let removed =
                sqlx::query("DELETE FROM ticket_participants WHERE ticket_id=$1 AND user_id=$2")
                    .bind(id)
                    .bind(user)
                    .execute(&self.db)
                    .await?;
            if removed.rows_affected() == 0 {
                return Err(Error::NotFound);
            }
            self.discord
                .delete_overwrite(channel, user, "Ticket participant removed")
                .await?;
        }
        self.audit(
            guild,
            actor,
            if add { "ticket.add" } else { "ticket.remove" },
            user,
        )
        .await
    }

    pub async fn rename_ticket(&self, guild: &str, id: i64, actor: &str, name: &str) -> Result<()> {
        let ticket = self.ticket(guild, id).await?;
        let (kind, _, member) = self.staff_context(&ticket, actor).await?;
        require_staff(&kind, &member)?;
        let channel = ticket
            .channel_id
            .as_deref()
            .filter(|_| ticket.status == "open")
            .ok_or_else(closed_state)?;
        let slug: String = text_in(name, 1, 90)?
            .to_lowercase()
            .chars()
            .map(|c| {
                if c.is_alphanumeric() || c == '_' {
                    c
                } else {
                    '-'
                }
            })
            .collect();
        self.discord
            .update_channel(channel, json!({"name": slug}), "Ticket renamed")
            .await?;
        self.audit(guild, actor, "ticket.rename", &slug).await
    }

    async fn participants(&self, ticket: &Ticket) -> Result<Vec<String>> {
        let mut users: Vec<String> =
            sqlx::query_scalar("SELECT user_id FROM ticket_participants WHERE ticket_id=$1")
                .bind(ticket.id)
                .fetch_all(&self.db)
                .await?;
        users.push(ticket.opener_id.clone());
        Ok(users)
    }

    /// The opener or staff close a ticket. `actor` None is the inactivity sweep.
    pub async fn close_ticket(
        &self,
        guild: &str,
        id: i64,
        actor: Option<&str>,
        reason: &str,
    ) -> Result<()> {
        let ticket = self.ticket(guild, id).await?;
        let kind = self.ticket_type(guild, ticket.type_id).await?;
        let reason = text_in(reason, 1, 500)?;
        if let Some(actor) = actor
            && actor != ticket.opener_id
        {
            let snapshot = Guild::load(self, guild).await?;
            require_staff(&kind, &snapshot.require_member(self, actor).await?)?;
        }
        let done = sqlx::query(
            "UPDATE tickets SET status='closed', close_reason=$2, closed_at=$3 WHERE id=$1 AND status='open'",
        )
        .bind(id)
        .bind(&reason)
        .bind(now())
        .execute(&self.db)
        .await?;
        if done.rows_affected() == 0 {
            return Err(closed_state());
        }
        let lang = self.lang(guild).await?;
        if let Some(channel) = ticket.channel_id.as_deref() {
            for user in self.participants(&ticket).await? {
                let read_only = overwrite(
                    &user,
                    1,
                    perms::VIEW_CHANNEL | perms::READ_MESSAGE_HISTORY,
                    perms::SEND_MESSAGES,
                );
                self.discord
                    .set_overwrite(channel, &user, read_only, "Ticket closed")
                    .await?;
            }
            self.snapshot_transcript(&ticket, &kind).await?;
            let card = ui::message(vec![ui::container(
                vec![
                    ui::text(&format!(
                        "## {}\n{reason}",
                        lang.t("Ticket closed", "أغلقت التذكرة")
                    )),
                    ui::row(vec![
                        ui::button(
                            &format!("t:rate:{id}"),
                            lang.t("Rate support", "قيم الدعم"),
                            ui::Style::Primary,
                        ),
                        ui::button(
                            &format!("t:reopen:{id}"),
                            lang.t("Reopen", "إعادة فتح"),
                            ui::Style::Secondary,
                        ),
                        ui::button(
                            &format!("t:delete:{id}"),
                            lang.t("Delete", "حذف"),
                            ui::Style::Danger,
                        ),
                    ]),
                ],
                Some(kind.accent as u32),
            )])?;
            self.discord.send(channel, card, vec![]).await?;
        }
        let actor = actor.unwrap_or("0");
        self.support_log(&kind, &ticket, Text::new("closed by", "أغلقها"), actor)
            .await;
        Ok(())
    }

    pub async fn reopen_ticket(&self, guild: &str, id: i64, actor: &str) -> Result<()> {
        let ticket = self.ticket(guild, id).await?;
        let (kind, _, member) = self.staff_context(&ticket, actor).await?;
        require_staff(&kind, &member)?;
        let channel = ticket
            .channel_id
            .as_deref()
            .filter(|_| ticket.status == "closed")
            .ok_or_else(closed_state)?;
        if ticket
            .closed_at
            .is_some_and(|at| now() - at > i64::from(kind.retention_days) * 86_400)
        {
            return Err(denied(
                "This ticket is too old to reopen.",
                "التذكرة قديمة ولا يمكن إعادة فتحها.",
            ));
        }
        // Take a free slot; the partial unique index rejects a second open ticket beyond the limit.
        let done = sqlx::query(
            "UPDATE tickets SET status='open', closed_at=NULL, warned_at=NULL, last_activity_at=$2, slot=(
               SELECT coalesce(min(s), 0) FROM generate_series(0, $3 - 1) s WHERE s NOT IN (
                 SELECT slot FROM tickets o WHERE o.guild_id=tickets.guild_id AND o.opener_id=tickets.opener_id
                   AND o.type_id=tickets.type_id AND o.status IN ('pending','open','uncertain')))
             WHERE id=$1 AND status='closed'",
        )
        .bind(id)
        .bind(now())
        .bind(kind.max_open)
        .execute(&self.db)
        .await;
        match done {
            Ok(done) if done.rows_affected() == 1 => {}
            Ok(_) => return Err(Error::Conflict),
            Err(sqlx::Error::Database(e)) if e.is_unique_violation() => {
                return Err(denied(
                    "The member already has the maximum open tickets.",
                    "لدى العضو الحد الأقصى من التذاكر المفتوحة.",
                ));
            }
            Err(e) => return Err(e.into()),
        }
        for user in self.participants(&ticket).await? {
            self.discord
                .set_overwrite(
                    channel,
                    &user,
                    overwrite(&user, 1, MEMBER_ACCESS, 0),
                    "Ticket reopened",
                )
                .await?;
        }
        self.support_log(
            &kind,
            &ticket,
            Text::new("reopened by", "أعاد فتحها"),
            actor,
        )
        .await;
        Ok(())
    }

    /// Confirmed deletion by staff. The stored transcript survives until it expires.
    pub async fn delete_ticket(&self, guild: &str, id: i64, actor: &str) -> Result<()> {
        let ticket = self.ticket(guild, id).await?;
        let (kind, _, member) = self.staff_context(&ticket, actor).await?;
        require_staff(&kind, &member)?;
        if ticket.status == "deleted" {
            return Err(closed_state());
        }
        if let Some(channel) = ticket.channel_id.as_deref() {
            if ticket.status == "open" {
                self.snapshot_transcript(&ticket, &kind).await?;
            }
            match self.discord.delete_channel(channel, "Ticket deleted").await {
                Ok(()) | Err(Error::Discord(cordforge::Error::Api { status: 404, .. })) => {}
                Err(e) => return Err(e),
            }
        }
        self.set_status(id, "deleted").await?;
        self.audit(guild, actor, "ticket.delete", &reference(ticket.number))
            .await?;
        self.support_log(&kind, &ticket, Text::new("deleted by", "حذفها"), actor)
            .await;
        Ok(())
    }

    pub async fn rate_ticket(
        &self,
        guild: &str,
        id: i64,
        actor: &str,
        rating: i32,
        comment: &str,
    ) -> Result<()> {
        if !(1..=5).contains(&rating) {
            return Err(invalid(
                "Choose a rating from 1 to 5.",
                "اختر تقييما من 1 إلى 5.",
            ));
        }
        let done = sqlx::query(
            "UPDATE tickets SET rating=$4, rating_comment=$5 WHERE id=$1 AND guild_id=$2 AND opener_id=$3
             AND status IN ('closed','deleted') AND rating IS NULL",
        )
        .bind(id)
        .bind(guild)
        .bind(actor)
        .bind(rating)
        .bind(text_in(comment, 0, 500)?)
        .execute(&self.db)
        .await?;
        if done.rows_affected() == 0 {
            return Err(denied(
                "Only the opener can rate a closed ticket, once.",
                "صاحب التذكرة فقط يقيمها بعد إغلاقها ولمرة واحدة.",
            ));
        }
        Ok(())
    }

    /// Store text of up to 2,000 recent messages. Attachments are listed by name, never fetched.
    async fn snapshot_transcript(&self, ticket: &Ticket, kind: &TicketType) -> Result<()> {
        let Some(channel) = ticket.channel_id.as_deref() else {
            return Ok(());
        };
        let mut lines: Vec<Value> = Vec::new();
        let mut before: Option<String> = None;
        let mut complete = true;
        for page in 0..20 {
            let batch = self.discord.messages(channel, before.as_deref()).await?;
            for message in &batch {
                let author = &message["author"];
                let content = str_of(message, "content");
                let files: Vec<&str> = message["attachments"]
                    .as_array()
                    .into_iter()
                    .flatten()
                    .filter_map(|a| a["filename"].as_str())
                    .collect();
                // Empty content from a person means the Message Content intent is unavailable.
                if content.is_empty()
                    && files.is_empty()
                    && author["bot"] != true
                    && message["components"].as_array().is_none_or(Vec::is_empty)
                {
                    complete = false;
                }
                lines.push(json!({
                    "author": author["global_name"].as_str().or_else(|| author["username"].as_str()).unwrap_or("Unknown"),
                    "at": message["timestamp"], "content": message_text(message), "files": files,
                }));
            }
            before = batch.last().map(|m| str_of(m, "id").to_owned());
            if batch.len() < 100 {
                break;
            }
            if page == 19 {
                complete = false;
            }
        }
        lines.reverse();
        sqlx::query(
            "INSERT INTO transcripts VALUES ($1,$2,$3,$4,$5)
             ON CONFLICT (ticket_id) DO UPDATE SET messages=$3, complete=$4, expires_at=$5",
        )
        .bind(ticket.id)
        .bind(&ticket.guild_id)
        .bind(Value::Array(lines))
        .bind(complete)
        .bind(now() + i64::from(kind.retention_days) * 86_400)
        .execute(&self.db)
        .await?;
        Ok(())
    }

    /// The stored transcript, for staff of the ticket's team or its opener. Access is logged.
    pub async fn transcript(
        &self,
        guild: &str,
        id: i64,
        actor: &str,
    ) -> Result<(Ticket, Value, bool)> {
        let ticket = self.ticket(guild, id).await?;
        let kind = self.ticket_type(guild, ticket.type_id).await?;
        if actor != ticket.opener_id {
            let snapshot = Guild::load(self, guild).await?;
            require_staff(&kind, &snapshot.require_member(self, actor).await?)?;
        }
        if ticket.status == "open" {
            self.snapshot_transcript(&ticket, &kind).await?;
        }
        let row: Option<(Value, bool)> = sqlx::query_as(
            "SELECT messages, complete FROM transcripts WHERE ticket_id=$1 AND expires_at > $2",
        )
        .bind(id)
        .bind(now())
        .fetch_optional(&self.db)
        .await?;
        let (messages, complete) = row.ok_or(Error::NotFound)?;
        self.audit(guild, actor, "ticket.transcript", &reference(ticket.number))
            .await?;
        Ok((ticket, messages, complete))
    }

    /// Record activity in a ticket channel, which postpones automatic closure.
    pub async fn ticket_activity(&self, guild: &str, channel: &str, author: &str) -> Result<()> {
        sqlx::query(
            "UPDATE tickets SET last_activity_at=$3, warned_at=NULL,
             first_response_at=CASE WHEN opener_id <> $4 THEN coalesce(first_response_at, $3) ELSE first_response_at END
             WHERE guild_id=$1 AND channel_id=$2 AND status='open'",
        )
        .bind(guild)
        .bind(channel)
        .bind(now())
        .bind(author)
        .execute(&self.db)
        .await?;
        Ok(())
    }

    pub async fn ticket_channel_deleted(&self, guild: &str, channel: &str) -> Result<()> {
        sqlx::query("UPDATE tickets SET status='deleted' WHERE guild_id=$1 AND channel_id=$2 AND status <> 'deleted'")
            .bind(guild)
            .bind(channel)
            .execute(&self.db)
            .await?;
        Ok(())
    }

    /// Warn idle tickets, then close them a day after the warning.
    pub async fn sweep_inactive_tickets(&self) -> Result<()> {
        let warn: Vec<(i64, String, String)> = sqlx::query_as(
            "UPDATE tickets t SET warned_at=$1 FROM ticket_types k
             WHERE t.type_id=k.id AND t.status='open' AND t.warned_at IS NULL AND k.inactivity_hours > 0
             AND t.last_activity_at < $1 - k.inactivity_hours * 3600
             RETURNING t.id, t.guild_id, t.channel_id",
        )
        .bind(now())
        .fetch_all(&self.db)
        .await?;
        for (_, guild, channel) in warn {
            let lang = self.lang(&guild).await?;
            let note = lang.t(
                "No recent activity. This ticket closes in 24 hours unless someone replies.",
                "لا يوجد نشاط مؤخرا. تغلق التذكرة خلال 24 ساعة ما لم يرد أحد.",
            );
            if let Err(error) = self
                .discord
                .send(&channel, ui::message(vec![ui::text(note)])?, vec![])
                .await
            {
                tracing::warn!(%guild, %error, "inactivity warning not delivered");
            }
        }
        let close: Vec<(i64, String)> = sqlx::query_as(
            "SELECT id, guild_id FROM tickets WHERE status='open' AND warned_at < $1 LIMIT 100",
        )
        .bind(now() - 86_400)
        .fetch_all(&self.db)
        .await?;
        for (id, guild) in close {
            let reason = self
                .lang(&guild)
                .await?
                .t("Closed after inactivity.", "أغلقت لعدم النشاط.");
            if let Err(error) = self.close_ticket(&guild, id, None, reason).await {
                tracing::warn!(%guild, %error, "inactive ticket not closed");
            }
        }
        Ok(())
    }

    /// The panel a member sees, built from the types that are still enabled.
    pub async fn panel_card(
        &self,
        guild: &str,
        panel: i64,
        title: &str,
        body: &str,
        accent: u32,
        type_ids: &[i64],
    ) -> Result<Value> {
        let lang = self.lang(guild).await?;
        let types = self.ticket_types(guild).await?;
        let options: Vec<Value> = types
            .iter()
            .filter(|t| t.enabled && type_ids.contains(&t.id))
            .map(|t| {
                let option = ui::option(&t.name, &t.id.to_string());
                if t.description.is_empty() {
                    option
                } else {
                    option.description(&t.description)
                }
            })
            .collect();
        if options.is_empty() {
            return Err(invalid(
                "Select at least one enabled ticket type.",
                "اختر نوع تذكرة مفعلا على الأقل.",
            ));
        }
        Ok(ui::message(vec![ui::container(
            vec![
                ui::text(&format!("## {title}\n{body}")),
                ui::row(vec![
                    ui::string_select(&format!("t:panel:{panel}"), options)
                        .placeholder(lang.t("Choose a topic", "اختر موضوعا")),
                ]),
            ],
            Some(accent),
        )])?)
    }

    /// Create or edit a panel and keep its Discord message in step.
    #[allow(clippy::too_many_arguments)]
    pub async fn publish_panel(
        &self,
        guild: &str,
        actor: &str,
        existing: Option<(i64, i32)>,
        title: &str,
        body: &str,
        accent: i32,
        type_ids: &[i64],
        channel: &str,
    ) -> Result<i64> {
        let title = text_in(title, 1, 100)?;
        let body = text_in(body, 1, 1500)?;
        let channels = self.discord.channels(guild).await?;
        if !channels
            .iter()
            .any(|c| c["id"] == channel && (c["type"] == 0 || c["type"] == 5))
        {
            return Err(invalid(
                "Choose a text channel from this server.",
                "اختر قناة نصية من هذا الخادم.",
            ));
        }
        // Validate the card before anything is stored.
        self.panel_card(guild, 0, &title, &body, accent as u32, type_ids)
            .await?;
        let previous: Option<(Option<String>, String)> = match existing {
            Some((id, _)) => {
                sqlx::query_as(
                    "SELECT message_id, channel_id FROM panels WHERE guild_id=$1 AND id=$2",
                )
                .bind(guild)
                .bind(id)
                .fetch_optional(&self.db)
                .await?
            }
            None => None,
        };
        let id: i64 = match existing {
            Some((id, revision)) => sqlx::query_scalar(
                "UPDATE panels SET title=$4, body=$5, accent=$6, type_ids=$7, channel_id=$8, revision=revision+1
                 WHERE guild_id=$1 AND id=$2 AND revision=$3 RETURNING id",
            )
            .bind(guild)
            .bind(id)
            .bind(revision)
            .bind(&title)
            .bind(&body)
            .bind(accent)
            .bind(type_ids)
            .bind(channel)
            .fetch_optional(&self.db)
            .await?
            .ok_or(Error::Conflict)?,
            None => sqlx::query_scalar(
                "INSERT INTO panels (guild_id, title, body, accent, type_ids, channel_id)
                 VALUES ($1,$2,$3,$4,$5,$6) RETURNING id",
            )
            .bind(guild)
            .bind(&title)
            .bind(&body)
            .bind(accent)
            .bind(type_ids)
            .bind(channel)
            .fetch_one(&self.db)
            .await?,
        };
        let card = self
            .panel_card(guild, id, &title, &body, accent as u32, type_ids)
            .await?;
        let edited = match previous {
            Some((Some(message), old)) if old == channel => {
                match self
                    .discord
                    .edit_message(channel, &message, card.clone())
                    .await
                {
                    Ok(()) => true,
                    Err(Error::Discord(cordforge::Error::Api { status: 404, .. })) => false,
                    Err(e) => return Err(e),
                }
            }
            _ => false,
        };
        if !edited {
            let sent = self.discord.send(channel, card, vec![]).await?;
            sqlx::query("UPDATE panels SET message_id=$2 WHERE id=$1")
                .bind(id)
                .bind(str_of(&sent, "id"))
                .execute(&self.db)
                .await?;
        }
        self.audit(guild, actor, "panel.published", &title).await?;
        Ok(id)
    }
}
