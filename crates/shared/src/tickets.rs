//! Private support tickets. PostgreSQL owns the state; Discord channels follow it.
use crate::{
    App, Error, Result, Text, denied,
    discord::Upload,
    flow::{self, TypeOptions},
    invalid, now,
    perms::{self, Guild, Member},
    questions, str_of, text_in,
};
use serde_json::{Value, json};
use tidewire::components::{self as ui, ComponentExt};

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
    #[sqlx(json)]
    pub options: TypeOptions,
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
    /// Who has the next word: `staff` or `member`.
    pub waiting: String,
    pub tags: Vec<String>,
    /// Set when staff opened the ticket for the member.
    pub opened_by: Option<String>,
    pub closed_by: Option<String>,
    pub request_reason: Option<String>,
    pub close_due: Option<i64>,
    pub merged_into: Option<i64>,
    pub reopened: i32,
    pub thread: bool,
}

impl TicketType {
    /// In a private thread the mention is also what lets the team in.
    pub(crate) fn pings(&self) -> bool {
        self.options.ping || self.options.thread_channel.is_some()
    }
}

/// The chat message a ticket is about. A `quote` stands in for the intake questions.
pub struct Source<'a> {
    pub link: &'a str,
    pub quote: Option<&'a str>,
}

#[derive(Debug)]
pub enum Opened {
    New(String),
    Existing(Option<String>),
}

pub(crate) const MEMBER_ACCESS: u64 =
    perms::VIEW_CHANNEL | perms::SEND_MESSAGES | perms::READ_MESSAGE_HISTORY | perms::ATTACH_FILES;
pub(crate) const BOT_ACCESS: u64 =
    MEMBER_ACCESS | perms::MANAGE_CHANNELS | perms::MANAGE_MESSAGES | perms::EMBED_LINKS;

pub(crate) fn overwrite(id: &str, kind: u8, allow: u64, deny: u64) -> Value {
    json!({"id": id, "type": kind, "allow": allow.to_string(), "deny": deny.to_string()})
}

pub(crate) fn reference(number: i64) -> String {
    format!("ticket-{number:04}")
}

/// The channel or thread name. A thread always carries the number, which is how it is found again.
fn channel_name(kind: &TicketType, ticket: &Ticket, opener: &str) -> String {
    let number = format!("{:04}", ticket.number);
    let mut name = kind
        .options
        .channel_name
        .replace("{number}", &number)
        .replace("{user}", opener)
        .replace("{type}", &kind.name);
    if kind.options.thread_channel.is_some() && !kind.options.channel_name.contains("{number}") {
        name = format!("{number}-{name}");
    }
    flow::slug(&name)
}

/// How a channel is recognised when Discord's answer to its creation was lost.
fn topic(ticket: &Ticket) -> String {
    format!("Ticket {:04}", ticket.number)
}

pub(crate) fn closed_state() -> Error {
    denied(
        "This ticket is not in a state that allows that.",
        "حالة التذكرة لا تسمح بذلك.",
    )
}

pub fn is_staff(kind: &TicketType, member: &Member) -> bool {
    member.manages_guild() || member.in_any(&kind.staff_roles)
}

/// Staff of this ticket's team. In a private claim that is only the assignee and server managers.
pub(crate) fn require_staff(kind: &TicketType, ticket: &Ticket, member: &Member) -> Result<()> {
    if !is_staff(kind, member) {
        return Err(denied(
            "Only this ticket's support team can do that.",
            "هذا الإجراء لفريق الدعم المسؤول عن التذكرة فقط.",
        ));
    }
    if kind.options.claim_mode == "private" && !leads(ticket, member) {
        return Err(denied(
            "This ticket is private to its assignee.",
            "هذه التذكرة خاصة بمن استلمها.",
        ));
    }
    Ok(())
}

/// Nobody else holds the claim, or this member may overrule it.
pub(crate) fn leads(ticket: &Ticket, member: &Member) -> bool {
    member.manages_guild() || ticket.claimed_by.as_ref().is_none_or(|c| *c == member.id)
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
    pub options: TypeOptions,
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
        let options = input.options.check()?;
        if let Some(parent) = &options.thread_channel {
            if !is_kind(parent, 0) {
                return Err(invalid(
                    "Choose a text channel for the threads.",
                    "اختر قناة نصية للثريدات.",
                ));
            }
            let mentionable = snapshot.bot.has(perms::MENTION_EVERYONE)
                || input.staff_roles.iter().all(|id| {
                    snapshot
                        .role(id)
                        .is_some_and(|role| role["mentionable"] == true)
                });
            if !mentionable {
                return Err(invalid(
                    "Threads let the team in by mentioning it. Give the bot Mention Everyone, or make the support roles mentionable.",
                    "ينضم الفريق للثريد بالإشارة إليه. امنح البوت صلاحية الإشارة للجميع أو اجعل رتب الدعم قابلة للإشارة.",
                ));
            }
            if snapshot.bot.permissions & perms::THREAD_NEEDS != perms::THREAD_NEEDS
                && !snapshot.bot.has(perms::ADMINISTRATOR)
            {
                return Err(invalid(
                    "The bot needs Create Private Threads, Manage Threads and Send Messages in Threads.",
                    "يحتاج البوت صلاحيات إنشاء ثريدات خاصة وإدارتها والإرسال فيها.",
                ));
            }
        } else if !is_kind(&input.category_id, 4) {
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
        if options
            .review_channel
            .as_deref()
            .is_some_and(|id| !is_kind(id, 0) && !is_kind(id, 5))
        {
            return Err(invalid(
                "Choose a rating channel from this server.",
                "اختر قناة تقييمات من هذا الخادم.",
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
        let questions = questions::tidy(&input.questions, 5)?;
        if !(1..=5).contains(&input.max_open)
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
        let before = match existing {
            Some((id, _)) => Some(self.ticket_type(guild, id).await?),
            None => None,
        };
        let sql = if existing.is_some() {
            "UPDATE ticket_types SET name=$2, description=$3, category_id=$4, staff_roles=$5, log_channel_id=$6,
             accent=$7, questions=$8, enabled=$9, max_open=$10, cooldown_secs=$11, inactivity_hours=$12,
             retention_days=$13, options=$14, revision=revision+1 WHERE guild_id=$1 AND id=$15 AND revision=$16 RETURNING id"
        } else {
            "INSERT INTO ticket_types (guild_id, name, description, category_id, staff_roles, log_channel_id, accent,
             questions, enabled, max_open, cooldown_secs, inactivity_hours, retention_days, options)
             VALUES ($1,$2,$3,$4,$5,$6,$7,$8,$9,$10,$11,$12,$13,$14) RETURNING id"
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
            .bind(input.retention_days)
            .bind(sqlx::types::Json(options));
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
        if let Some(old) = before {
            self.refresh_access(&old, &self.ticket_type(guild, id).await?)
                .await?;
        }
        Ok(id)
    }

    /// New support roles or claim rules also apply to tickets that are already open.
    async fn refresh_access(&self, old: &TicketType, new: &TicketType) -> Result<()> {
        let claims = old.options.claim_mode != new.options.claim_mode;
        if !claims && old.staff_roles == new.staff_roles {
            return Ok(());
        }
        let open: Vec<Ticket> =
            sqlx::query_as("SELECT * FROM tickets WHERE type_id=$1 AND status='open'")
                .bind(new.id)
                .fetch_all(&self.db)
                .await?;
        for ticket in open {
            if let (true, Some(thread)) = (ticket.thread, ticket.channel_id.as_deref()) {
                let mut card = ui::message(vec![ui::text(&flow::mentions(new))])?;
                flow::allow_ping(&mut card, new, None);
                if let Err(error) = self.discord.send(thread, card, vec![]).await {
                    tracing::warn!(guild = ticket.guild_id, %error, "new team not added to thread");
                }
                continue;
            }
            let mut drop = old.staff_roles.clone();
            drop.extend(ticket.claimed_by.clone());
            if let Err(error) = self.sync_access(new, &ticket, &drop, json!({})).await {
                tracing::warn!(guild = ticket.guild_id, %error, "ticket access not refreshed");
            }
        }
        Ok(())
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
        self.open_ticket_as(guild, user, user, type_id, answers, None, key)
            .await
    }

    /// `actor` differs from `user` when staff open a ticket for a member. `about` is the message it started from.
    #[allow(clippy::too_many_arguments)]
    pub async fn open_ticket_as(
        &self,
        guild: &str,
        actor: &str,
        user: &str,
        type_id: i64,
        answers: Vec<String>,
        about: Option<Source<'_>>,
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
        if actor == user {
            self.require_not_blocked(guild, user).await?;
            if kind.options.hours_strict && kind.options.away(now()) {
                return Err(denied(
                    "The team is away. Try again during support hours.",
                    "الفريق غير متاح الآن. حاول خلال ساعات الدعم.",
                ));
            }
        } else {
            let snapshot = Guild::load(self, guild).await?;
            if !is_staff(&kind, &snapshot.require_member(self, actor).await?) {
                return Err(denied(
                    "Only this ticket type's team can open one for a member.",
                    "يفتحها للعضو فريق هذا النوع فقط.",
                ));
            }
            snapshot.require_member(self, user).await?;
        }
        let quote = about.as_ref().and_then(|a| a.quote);
        let mut answers: Vec<Value> = if let Some(quote) = quote {
            vec![json!([lang.t("Message", "الرسالة"), quote])]
        } else if kind.questions.is_empty() {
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
                .map(|(line, answer)| {
                    let question = questions::Question::parse(line)?;
                    let answer = question.check(answer)?;
                    Ok(json!([question.label, answer]))
                })
                .collect::<Result<_>>()?
        };
        if let Some(source) = about {
            answers.push(json!([
                lang.t("About this message", "عن هذه الرسالة"),
                source.link
            ]));
        }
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
        if actor == user && last.is_some_and(|at| now() - at < i64::from(kind.cooldown_secs)) {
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
            "INSERT INTO tickets (guild_id, number, type_id, opener_id, status, slot, answers, created_at, last_activity_at, opened_by)
             VALUES ($1,$2,$3,$4,'pending',$5,$6,$7,$7,$8) RETURNING id",
        )
        .bind(guild)
        .bind(number)
        .bind(type_id)
        .bind(user)
        .bind(slot)
        .bind(Value::Array(answers))
        .bind(now())
        .bind((actor != user).then_some(actor))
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
                    Error::Discord(tidewire::Error::Disconnected | tidewire::Error::Http(_))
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
        if let Some(parent) = kind.options.thread_channel.as_deref() {
            return self
                .create_ticket_thread(&guild, kind, ticket, parent)
                .await;
        }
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
        let overwrites = Self::ticket_access(
            &guild,
            kind,
            ticket,
            std::slice::from_ref(&ticket.opener_id),
        );
        let opener = guild.require_member(self, &ticket.opener_id).await?.name;
        let name = channel_name(kind, ticket, &opener);
        let body = json!({
            "name": name, "type": 0, "parent_id": kind.category_id,
            "topic": topic(ticket), "permission_overwrites": overwrites,
        });
        let created = self
            .discord
            .create_channel(&ticket.guild_id, body, "Ticket opened")
            .await?;
        let channel = str_of(&created, "id").to_owned();
        self.adopt_channel(kind, ticket, &channel).await?;
        Ok(channel)
    }

    async fn create_ticket_thread(
        &self,
        guild: &Guild,
        kind: &TicketType,
        ticket: &Ticket,
        parent: &str,
    ) -> Result<String> {
        for need in [
            perms::CREATE_PRIVATE_THREADS,
            perms::MANAGE_THREADS,
            perms::SEND_MESSAGES_IN_THREADS,
        ] {
            guild.require_bot(need)?;
        }
        let home = self.discord.channel(parent).await?;
        let opener = guild.require_member(self, &ticket.opener_id).await?;
        let needed = perms::VIEW_CHANNEL | perms::SEND_MESSAGES_IN_THREADS;
        if home["guild_id"] != ticket.guild_id.as_str()
            || guild.channel_permissions(&opener, &home) & needed != needed
        {
            return Err(denied(
                "Members cannot use threads in the ticket channel. Ask an administrator to check it.",
                "لا يستطيع الأعضاء استخدام الثريدات في قناة التذاكر. اطلب من مسؤول التحقق منها.",
            ));
        }
        let body = json!({
            "name": channel_name(kind, ticket, &opener.name), "type": 12, "invitable": false, "auto_archive_duration": 10080,
        });
        let created = self
            .discord
            .create_thread(parent, body, "Ticket opened")
            .await?;
        let thread = str_of(&created, "id").to_owned();
        self.adopt_channel(kind, ticket, &thread).await?;
        Ok(thread)
    }

    /// Verify privacy, mark the ticket open and only then post the member's answers.
    async fn adopt_channel(&self, kind: &TicketType, ticket: &Ticket, channel: &str) -> Result<()> {
        let data = self.discord.channel(channel).await?;
        let thread = data["type"] == 12;
        let private = thread
            || data["permission_overwrites"]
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
        sqlx::query("UPDATE tickets SET channel_id=$2, status='open', thread=$3 WHERE id=$1")
            .bind(ticket.id)
            .bind(channel)
            .bind(thread)
            .execute(&self.db)
            .await?;
        if thread {
            self.discord
                .set_thread_member(channel, &ticket.opener_id, true)
                .await?;
        }
        let lang = self.lang(&ticket.guild_id).await?;
        let picture = self.avatar(&ticket.guild_id, &ticket.opener_id).await;
        let options = &kind.options;
        let mut welcome = if options.welcome.is_empty() {
            format!(
                "-# {}",
                lang.t(
                    "A staff member will be with you soon. Add anything that helps.",
                    "سيكون معك أحد أفراد الطاقم قريبا. أضف ما يساعد."
                )
            )
        } else {
            options
                .welcome
                .replace("{user}", &format!("<@{}>", ticket.opener_id))
        };
        if options.away(now()) {
            welcome.push_str(&format!(
                "\n-# {}{}",
                lang.t(
                    "The team is away now and will reply during support hours.",
                    "الفريق غير متاح الآن وسيرد خلال ساعات الدعم."
                ),
                options.hours_line()
            ));
        }
        let mut blocks = vec![crate::heading(
            &format!(
                "## {} {:04}\n<@{}> · <t:{}:R>\n{welcome}{}",
                kind.name,
                ticket.number,
                ticket.opener_id,
                ticket.created_at,
                flow::mentions(kind)
            ),
            picture.as_deref(),
        )];
        blocks.extend(questions::blocks(&ticket.answers));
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
        let mut card = ui::message(vec![ui::container(blocks, Some(kind.accent as u32))])?;
        flow::allow_ping(&mut card, kind, Some(&ticket.opener_id));
        self.discord.send(channel, card, vec![]).await?;
        let (event, actor) = match &ticket.opened_by {
            Some(staff) => (Text::new("opened for the member by", "فتحها للعضو"), staff),
            None => (Text::new("opened", "فتحت"), &ticket.opener_id),
        };
        self.support_log(kind, ticket, event, actor).await;
        // The ticket is open either way; sorting it is a convenience.
        if let Err(error) = self.sort_ticket(kind, ticket.id).await {
            tracing::warn!(guild = ticket.guild_id, %error, "new ticket not sorted");
        }
        Ok(())
    }

    /// Find the channel of a reservation whose creation response never arrived.
    pub async fn reconcile_ticket(&self, ticket: &Ticket) -> Result<Option<String>> {
        let kind = self.ticket_type(&ticket.guild_id, ticket.type_id).await?;
        let found = if let Some(parent) = kind.options.thread_channel.as_deref() {
            let opener = self
                .discord
                .member(&ticket.guild_id, &ticket.opener_id)
                .await?
                .map_or(String::new(), |m| perms::display_name(&m));
            let name = channel_name(&kind, ticket, &opener);
            self.discord
                .active_threads(&ticket.guild_id)
                .await?
                .into_iter()
                .find(|c| c["name"] == name.as_str() && c["parent_id"] == parent)
        } else {
            let name = topic(ticket);
            self.discord
                .channels(&ticket.guild_id)
                .await?
                .into_iter()
                .find(|c| {
                    c["topic"] == name.as_str() && c["parent_id"] == kind.category_id.as_str()
                })
        };
        let Some(found) = found else { return Ok(None) };
        let channel = str_of(&found, "id").to_owned();
        self.adopt_channel(&kind, ticket, &channel).await?;
        Ok(Some(channel))
    }

    pub(crate) async fn support_log(
        &self,
        kind: &TicketType,
        ticket: &Ticket,
        event: Text,
        actor: &str,
    ) {
        self.support_log_with(kind, ticket, event, actor, None)
            .await
    }

    async fn support_log_with(
        &self,
        kind: &TicketType,
        ticket: &Ticket,
        event: Text,
        actor: &str,
        file: Option<Upload>,
    ) {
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
            let mut blocks = vec![ui::text(&line)];
            blocks.extend(file.iter().map(|(name, _)| ui::file(name)));
            self.discord
                .send(channel, ui::message(blocks)?, file.into_iter().collect())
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
        require_staff(&kind, &ticket, &member)?;
        if ticket.claimed_by.is_some() || !self.change_claim(&kind, &ticket, Some(actor)).await? {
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
        require_staff(&kind, &ticket, &member)?;
        if !leads(&ticket, &member) {
            return Err(denied(
                "Only the assignee or a server manager can change this claim.",
                "يغير الاستلام المكلف أو مدير الخادم فقط.",
            ));
        }
        if let Some(to) = to
            && !is_staff(&kind, &snapshot.require_member(self, to).await?)
        {
            return Err(denied(
                "That member is not on this ticket's team.",
                "هذا العضو ليس من فريق التذكرة.",
            ));
        }
        if !self.change_claim(&kind, &ticket, to).await? {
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
        require_staff(&kind, &ticket, &member)?;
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
            if ticket.thread {
                self.discord.set_thread_member(channel, user, true).await?;
            } else {
                self.discord
                    .set_overwrite(
                        channel,
                        user,
                        overwrite(user, 1, MEMBER_ACCESS, 0),
                        "Ticket participant",
                    )
                    .await?;
            }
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
            if ticket.thread {
                self.discord.set_thread_member(channel, user, false).await?;
            }
            // Rebuilt rather than deleted: an assignee who was also added keeps their own access.
            self.sync_access(&kind, &ticket, &[user.to_owned()], json!({}))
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
        require_staff(&kind, &ticket, &member)?;
        let channel = ticket
            .channel_id
            .as_deref()
            .filter(|_| ticket.status == "open")
            .ok_or_else(closed_state)?;
        let slug = flow::slug(&text_in(name, 1, 90)?);
        self.discord
            .update_channel(channel, json!({"name": slug}), "Ticket renamed")
            .await?;
        self.audit(guild, actor, "ticket.rename", &slug).await
    }

    pub(crate) async fn participants(&self, ticket: &Ticket) -> Result<Vec<String>> {
        let mut users: Vec<String> =
            sqlx::query_scalar("SELECT user_id FROM ticket_participants WHERE ticket_id=$1")
                .bind(ticket.id)
                .fetch_all(&self.db)
                .await?;
        users.push(ticket.opener_id.clone());
        Ok(users)
    }

    /// The opener or staff close a ticket. `actor` None is automatic closing.
    pub async fn close_ticket(
        &self,
        guild: &str,
        id: i64,
        actor: Option<&str>,
        reason: &str,
    ) -> Result<()> {
        let ticket = self.ticket(guild, id).await?;
        let kind = self.ticket_type(guild, ticket.type_id).await?;
        if let Some(actor) = actor
            && (actor != ticket.opener_id || !kind.options.member_close)
        {
            let snapshot = Guild::load(self, guild).await?;
            require_staff(&kind, &ticket, &snapshot.require_member(self, actor).await?)?;
        }
        self.finish_ticket(&ticket, &kind, actor, reason, true)
            .await
    }

    /// Lock the channel, save the conversation and tell everyone. Callers check who may do this.
    pub(crate) async fn finish_ticket(
        &self,
        ticket: &Ticket,
        kind: &TicketType,
        actor: Option<&str>,
        reason: &str,
        ask: bool,
    ) -> Result<()> {
        let (guild, id) = (ticket.guild_id.as_str(), ticket.id);
        let reason = text_in(reason, 1, 500)?;
        let done = sqlx::query(
            "UPDATE tickets SET status='closed', close_reason=$2, closed_at=$3, closed_by=$4, request_reason=NULL,
             close_due=NULL WHERE id=$1 AND status='open'",
        )
        .bind(id)
        .bind(&reason)
        .bind(now())
        .bind(actor)
        .execute(&self.db)
        .await?;
        if done.rows_affected() == 0 {
            return Err(closed_state());
        }
        let lang = self.lang(guild).await?;
        let rate = ui::button(
            &format!("t:rate:{id}"),
            lang.t("Rate support", "قيم الدعم"),
            ui::Style::Primary,
        );
        let mut file = None;
        if let Some(channel) = ticket.channel_id.as_deref() {
            if ticket.thread {
                self.discord
                    .update_channel(channel, json!({"locked": true}), "Ticket closed")
                    .await?;
            }
            for user in self.participants(ticket).await? {
                if ticket.thread {
                    break;
                }
                let read_only = overwrite(
                    &user,
                    1,
                    perms::VIEW_CHANNEL | perms::READ_MESSAGE_HISTORY,
                    perms::SEND_MESSAGES,
                );
                if let Err(error) = self
                    .discord
                    .set_overwrite(channel, &user, read_only, "Ticket closed")
                    .await
                    && self.discord.member(guild, &user).await?.is_some()
                {
                    return Err(error);
                }
            }
            self.snapshot_transcript(ticket, kind, true).await?;
            if kind.options.save_transcript {
                let now_closed = self.ticket(guild, id).await?;
                file = Some(self.stored_transcript(now_closed).await?.file("html", lang));
            }
            let mut buttons = vec![
                ui::button(
                    &format!("t:reopen:{id}"),
                    lang.t("Reopen", "إعادة فتح"),
                    ui::Style::Secondary,
                ),
                ui::button(
                    &format!("t:transcript:{id}"),
                    lang.t("Transcript", "نسخة المحادثة"),
                    ui::Style::Secondary,
                ),
                ui::button(
                    &format!("t:delete:{id}"),
                    lang.t("Delete", "حذف"),
                    ui::Style::Danger,
                ),
            ];
            if ask {
                buttons.insert(0, rate.clone());
            }
            let card = ui::message(vec![ui::container(
                vec![
                    ui::text(&format!(
                        "## {}\n{reason}",
                        lang.t("Ticket closed", "أغلقت التذكرة")
                    )),
                    ui::separator(false),
                    ui::text(&format!(
                        "-# {} <t:{}:R> · {} {}",
                        lang.t("Opened", "فتحت"),
                        ticket.created_at,
                        lang.t("Handled by", "تولاها"),
                        ticket
                            .claimed_by
                            .as_ref()
                            .map_or("-".to_owned(), |u| format!("<@{u}>"))
                    )),
                    ui::row(buttons),
                ],
                Some(kind.accent as u32),
            )])?;
            self.discord.send(channel, card, vec![]).await?;
            if ticket.thread {
                self.discord
                    .update_channel(
                        channel,
                        json!({"archived": true, "locked": true}),
                        "Ticket closed",
                    )
                    .await?;
            }
        }
        self.support_log_with(
            kind,
            ticket,
            Text::new("closed by", "أغلقها"),
            actor.unwrap_or("0"),
            file,
        )
        .await;
        if ask && kind.options.dm {
            let server: Option<String> =
                sqlx::query_scalar("SELECT name FROM guilds WHERE guild_id=$1")
                    .bind(guild)
                    .fetch_optional(&self.db)
                    .await?;
            let card = ui::message(vec![ui::container(
                vec![
                    ui::text(&format!(
                        "## {} {:04}\n{}\n{reason}\n-# {}",
                        kind.name,
                        ticket.number,
                        lang.t("Your ticket was closed.", "أغلقت تذكرتك."),
                        server.unwrap_or_default()
                    )),
                    ui::row(vec![
                        rate,
                        ui::button(
                            &format!("t:transcript:{id}"),
                            lang.t("Transcript", "نسخة المحادثة"),
                            ui::Style::Secondary,
                        ),
                    ]),
                ],
                Some(kind.accent as u32),
            )])?;
            if self.discord.dm(&ticket.opener_id, card).await.is_err() {
                let event = Text::new("closing message not delivered to", "لم تصل رسالة الإغلاق إلى");
                self.ticket_event(id, &ticket.opener_id, event).await?;
            }
        }
        Ok(())
    }

    pub async fn reopen_ticket(&self, guild: &str, id: i64, actor: &str) -> Result<()> {
        let ticket = self.ticket(guild, id).await?;
        let (kind, _, member) = self.staff_context(&ticket, actor).await?;
        require_staff(&kind, &ticket, &member)?;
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
            "UPDATE tickets SET status='open', closed_at=NULL, warned_at=NULL, last_activity_at=$2, waiting='staff', reopened=reopened+1, slot=(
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
        if ticket.thread {
            self.discord
                .update_channel(
                    channel,
                    json!({"archived": false, "locked": false}),
                    "Ticket reopened",
                )
                .await?;
        }
        for user in self.participants(&ticket).await? {
            if ticket.thread {
                break;
            }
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
        require_staff(&kind, &ticket, &member)?;
        self.remove_ticket(&ticket, &kind, actor).await
    }

    async fn remove_ticket(&self, ticket: &Ticket, kind: &TicketType, actor: &str) -> Result<()> {
        if ticket.status == "deleted" {
            return Err(closed_state());
        }
        if let Some(channel) = ticket.channel_id.as_deref() {
            let saved: bool =
                sqlx::query_scalar("SELECT EXISTS (SELECT 1 FROM transcripts WHERE ticket_id=$1)")
                    .bind(ticket.id)
                    .fetch_one(&self.db)
                    .await?;
            // Never lose the only copy.
            if ticket.status == "open" || !saved {
                self.snapshot_transcript(ticket, kind, true).await?;
            }
            match self.discord.delete_channel(channel, "Ticket deleted").await {
                Ok(()) | Err(Error::Discord(tidewire::Error::Api { status: 404, .. })) => {}
                Err(e) => return Err(e),
            }
        }
        self.set_status(ticket.id, "deleted").await?;
        self.audit(
            &ticket.guild_id,
            actor,
            "ticket.delete",
            &reference(ticket.number),
        )
        .await?;
        self.support_log(kind, ticket, Text::new("deleted by", "حذفها"), actor)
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
             AND status IN ('closed','deleted') AND merged_into IS NULL AND rating IS NULL",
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
        let ticket = self.ticket(guild, id).await?;
        let kind = self.ticket_type(guild, ticket.type_id).await?;
        self.ticket_event(id, actor, Text::new("rated by", "قيمها"))
            .await?;
        if let Some(channel) = kind.options.review_channel.as_deref()
            && rating <= kind.options.low_rating
        {
            let lang = self.lang(guild).await?;
            let agent = ticket
                .claimed_by
                .as_ref()
                .map_or("-".to_owned(), |u| format!("<@{u}>"));
            let card = ui::message(vec![ui::container(
                vec![
                    ui::text(&format!(
                        "### {} {:04} · {rating} / 5\n{}\n-# <@{actor}> · {} {agent}",
                        kind.name,
                        ticket.number,
                        ticket.rating_comment.as_deref().unwrap_or_default(),
                        lang.t("Handled by", "تولاها"),
                    )),
                    ui::row(vec![ui::link(
                        &format!("{}/guilds/{guild}/tickets/{id}", self.dashboard_url),
                        lang.t("Open ticket", "افتح التذكرة"),
                    )]),
                ],
                Some(kind.accent as u32),
            )])?;
            // The rating is stored; a missing channel only costs the notice.
            if let Err(error) = self.discord.send(channel, card, vec![]).await {
                tracing::warn!(%guild, %error, "rating notice not delivered");
            }
        }
        Ok(())
    }

    /// Record activity in a ticket channel, which postpones automatic closure.
    pub async fn ticket_activity(&self, guild: &str, channel: &str, author: &str) -> Result<()> {
        // The channel is private, so anyone but the opener and added members is staff.
        sqlx::query(
            "UPDATE tickets t SET last_activity_at=$3, warned_at=NULL,
             first_response_at=CASE WHEN a.staff THEN coalesce(t.first_response_at, $3) ELSE t.first_response_at END,
             waiting=CASE WHEN a.staff THEN 'member' WHEN t.opener_id=$4 THEN 'staff' ELSE t.waiting END,
             close_due=CASE WHEN t.opener_id=$4 THEN NULL ELSE t.close_due END
             FROM (SELECT id, opener_id <> $4 AND NOT EXISTS (
                 SELECT 1 FROM ticket_participants p WHERE p.ticket_id=tickets.id AND p.user_id=$4) AS staff
               FROM tickets WHERE guild_id=$1 AND channel_id=$2 AND status='open') a
             WHERE t.id=a.id",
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
    /// Take people out of open ticket threads once they are no longer staff, opener or added.
    async fn audit_threads(&self) -> Result<()> {
        let open: Vec<Ticket> =
            sqlx::query_as("SELECT * FROM tickets WHERE status='open' AND thread LIMIT 200")
                .fetch_all(&self.db)
                .await?;
        for ticket in open {
            let result: Result<()> = async {
                let thread = ticket.channel_id.as_deref().ok_or(Error::NotFound)?;
                let kind = self.ticket_type(&ticket.guild_id, ticket.type_id).await?;
                let guild = Guild::load(self, &ticket.guild_id).await?;
                let people = self.participants(&ticket).await?;
                for entry in self.discord.thread_members(thread).await? {
                    let user = str_of(&entry, "user_id");
                    let kept = user == guild.bot.id
                        || people.iter().any(|p| p == user)
                        || !entry["member"].is_object()
                        || is_staff(&kind, &guild.resolve(&entry["member"]));
                    if !kept {
                        self.discord.set_thread_member(thread, user, false).await?;
                    }
                }
                Ok(())
            }
            .await;
            if let Err(error) = result {
                tracing::warn!(guild = ticket.guild_id, %error, "ticket thread not checked");
            }
        }
        Ok(())
    }

    pub async fn sweep_inactive_tickets(&self) -> Result<()> {
        self.audit_threads().await?;
        let warn: Vec<(String, String, String)> = sqlx::query_as(
            "UPDATE tickets t SET warned_at=$1 FROM ticket_types k
             WHERE t.type_id=k.id AND t.status='open' AND t.waiting='member' AND t.warned_at IS NULL AND k.inactivity_hours > 0
             AND t.last_activity_at < $1 - k.inactivity_hours * 3600
             RETURNING t.opener_id, t.guild_id, t.channel_id",
        )
        .bind(now())
        .fetch_all(&self.db)
        .await?;
        for (opener, guild, channel) in warn {
            let lang = self.lang(&guild).await?;
            let note = lang.t(
                "are you still there? This ticket closes in 24 hours unless you reply.",
                "هل ما زلت هنا؟ تغلق التذكرة خلال 24 ساعة ما لم ترد.",
            );
            let mut card = ui::message(vec![ui::text(&format!("<@{opener}> {note}"))])?;
            card["allowed_mentions"] = json!({"parse": [], "users": [opener]});
            if let Err(error) = self.discord.send(&channel, card, vec![]).await {
                tracing::warn!(%guild, %error, "inactivity warning not delivered");
            }
        }
        let close: Vec<(i64, String, Option<String>)> = sqlx::query_as(
            "SELECT id, guild_id, CASE WHEN close_due < $1 THEN request_reason END FROM tickets
             WHERE status='open' AND (warned_at < $1 - 86400 OR close_due < $1) LIMIT 100",
        )
        .bind(now())
        .fetch_all(&self.db)
        .await?;
        for (id, guild, asked) in close {
            let idle = self
                .lang(&guild)
                .await?
                .t("Closed after inactivity.", "أغلقت لعدم النشاط.");
            let reason = asked.as_deref().unwrap_or(idle);
            if let Err(error) = self.close_ticket(&guild, id, None, reason).await {
                tracing::warn!(%guild, %error, "ticket not closed automatically");
            }
        }
        let old: Vec<Ticket> = sqlx::query_as(
            "SELECT t.* FROM tickets t JOIN ticket_types k ON k.id=t.type_id
             WHERE t.status='closed' AND (k.options->>'delete_hours')::int > 0
             AND t.closed_at < $1 - (k.options->>'delete_hours')::int * 3600 LIMIT 50",
        )
        .bind(now())
        .fetch_all(&self.db)
        .await?;
        for ticket in old {
            let kind = self.ticket_type(&ticket.guild_id, ticket.type_id).await?;
            if let Err(error) = self.remove_ticket(&ticket, &kind, "0").await {
                tracing::warn!(guild = ticket.guild_id, %error, "closed ticket not deleted");
            }
        }
        Ok(())
    }

    /// The panel a member sees, built from the types that are still enabled.
    #[allow(clippy::too_many_arguments)]
    pub async fn panel_card(
        &self,
        guild: &str,
        panel: i64,
        title: &str,
        body: &str,
        accent: u32,
        type_ids: &[i64],
        buttons: bool,
    ) -> Result<Value> {
        let lang = self.lang(guild).await?;
        let types = self.ticket_types(guild).await?;
        let shown: Vec<&TicketType> = types
            .iter()
            .filter(|t| t.enabled && type_ids.contains(&t.id))
            .collect();
        if shown.is_empty() {
            return Err(invalid(
                "Select at least one enabled ticket type.",
                "اختر نوع تذكرة مفعلا على الأقل.",
            ));
        }
        let picture = Guild::load(self, guild).await?.icon();
        let mut blocks = vec![
            crate::heading(&format!("## {title}\n{body}"), picture.as_deref()),
            ui::separator(false),
        ];
        if buttons {
            blocks.extend(shown.chunks(5).map(|line| {
                ui::row(
                    line.iter()
                        .map(|t| {
                            ui::button(
                                &format!("t:panel:{panel}:{}", t.id),
                                &t.name,
                                ui::Style::Secondary,
                            )
                        })
                        .collect(),
                )
            }));
        } else {
            let options = shown
                .iter()
                .map(|t| {
                    let option = ui::option(&t.name, &t.id.to_string());
                    if t.description.is_empty() {
                        option
                    } else {
                        option.description(&t.description)
                    }
                })
                .collect();
            blocks.push(ui::row(vec![
                ui::string_select(&format!("t:panel:{panel}"), options)
                    .placeholder(lang.t("Choose a topic", "اختر موضوعا")),
            ]));
        }
        Ok(ui::message(vec![ui::container(blocks, Some(accent))])?)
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
        buttons: bool,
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
        self.panel_card(guild, 0, &title, &body, accent as u32, type_ids, buttons)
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
                "UPDATE panels SET title=$4, body=$5, accent=$6, type_ids=$7, channel_id=$8, buttons=$9, revision=revision+1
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
            .bind(buttons)
            .fetch_optional(&self.db)
            .await?
            .ok_or(Error::Conflict)?,
            None => sqlx::query_scalar(
                "INSERT INTO panels (guild_id, title, body, accent, type_ids, channel_id, buttons)
                 VALUES ($1,$2,$3,$4,$5,$6,$7) RETURNING id",
            )
            .bind(guild)
            .bind(&title)
            .bind(&body)
            .bind(accent)
            .bind(type_ids)
            .bind(channel)
            .bind(buttons)
            .fetch_one(&self.db)
            .await?,
        };
        let card = self
            .panel_card(guild, id, &title, &body, accent as u32, type_ids, buttons)
            .await?;
        let message = previous
            .filter(|(_, old)| old == channel)
            .and_then(|(message, _)| message);
        let message = self.post(channel, message.as_deref(), card).await?;
        sqlx::query("UPDATE panels SET message_id=$2 WHERE id=$1")
            .bind(id)
            .bind(message)
            .execute(&self.db)
            .await?;
        self.audit(guild, actor, "panel.published", &title).await?;
        Ok(id)
    }
}
