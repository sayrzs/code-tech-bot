//! The support desk around a ticket: priority, staff notes, replies, history and the block list.
use crate::{
    App, Error, Result, Text, denied, invalid, now,
    perms::{Guild, Member},
    text_in,
    tickets::{Ticket, TicketType, leads, require_staff},
};
use tidewire::components as ui;

/// Index is the stored value.
pub const PRIORITIES: [Text; 4] = [
    Text::new("Low", "منخفضة"),
    Text::new("Normal", "عادية"),
    Text::new("High", "عالية"),
    Text::new("Urgent", "عاجلة"),
];

#[derive(sqlx::FromRow, Debug)]
pub struct Note {
    pub author_id: String,
    pub body: String,
    pub at: i64,
}

#[derive(sqlx::FromRow, Debug)]
pub struct Event {
    pub actor_id: String,
    pub en: String,
    pub ar: String,
    pub at: i64,
}

#[derive(sqlx::FromRow, Debug)]
pub struct SavedReply {
    pub id: i64,
    pub name: String,
    pub body: String,
}

#[derive(sqlx::FromRow, Debug)]
pub struct Block {
    pub user_id: String,
    pub reason: String,
    pub actor_id: String,
    pub at: i64,
}

impl App {
    /// The ticket and its type, only if `actor` may handle it.
    pub(crate) async fn team_ticket(
        &self,
        guild: &str,
        id: i64,
        actor: &str,
    ) -> Result<(Ticket, TicketType, Member)> {
        let ticket = self.ticket(guild, id).await?;
        let kind = self.ticket_type(guild, ticket.type_id).await?;
        let member = Guild::load(self, guild)
            .await?
            .require_member(self, actor)
            .await?;
        require_staff(&kind, &ticket, &member)?;
        Ok((ticket, kind, member))
    }

    pub(crate) async fn ticket_event(&self, ticket: i64, actor: &str, event: Text) -> Result<()> {
        sqlx::query(
            "INSERT INTO ticket_events (ticket_id, actor_id, en, ar, at) VALUES ($1,$2,$3,$4,$5)",
        )
        .bind(ticket)
        .bind(actor)
        .bind(event.en)
        .bind(event.ar)
        .bind(now())
        .execute(&self.db)
        .await?;
        Ok(())
    }

    pub async fn ticket_events(&self, ticket: i64) -> Result<Vec<Event>> {
        Ok(sqlx::query_as("SELECT actor_id, en, ar, at FROM ticket_events WHERE ticket_id=$1 ORDER BY id LIMIT 200")
            .bind(ticket)
            .fetch_all(&self.db)
            .await?)
    }

    pub async fn set_priority(
        &self,
        guild: &str,
        id: i64,
        actor: &str,
        priority: i32,
    ) -> Result<()> {
        if !(0..=3).contains(&priority) {
            return Err(invalid("Choose a priority.", "اختر أولوية."));
        }
        self.team_ticket(guild, id, actor).await?;
        sqlx::query("UPDATE tickets SET priority=$2 WHERE id=$1")
            .bind(id)
            .bind(priority)
            .execute(&self.db)
            .await?;
        let text = match priority {
            0 => Text::new("priority set to low", "الأولوية: منخفضة"),
            1 => Text::new("priority set to normal", "الأولوية: عادية"),
            2 => Text::new("priority set to high", "الأولوية: عالية"),
            _ => Text::new("priority set to urgent", "الأولوية: عاجلة"),
        };
        self.ticket_event(id, actor, text).await
    }

    /// Notes are for the team only and are never posted to Discord.
    pub async fn add_note(&self, guild: &str, id: i64, actor: &str, body: &str) -> Result<()> {
        let body = text_in(body, 1, 1500)?;
        self.team_ticket(guild, id, actor).await?;
        sqlx::query(
            "INSERT INTO ticket_notes (ticket_id, author_id, body, at) VALUES ($1,$2,$3,$4)",
        )
        .bind(id)
        .bind(actor)
        .bind(body)
        .bind(now())
        .execute(&self.db)
        .await?;
        Ok(())
    }

    pub async fn notes(&self, guild: &str, id: i64, actor: &str) -> Result<Vec<Note>> {
        self.team_ticket(guild, id, actor).await?;
        Ok(sqlx::query_as(
            "SELECT author_id, body, at FROM ticket_notes WHERE ticket_id=$1 ORDER BY id LIMIT 200",
        )
        .bind(id)
        .fetch_all(&self.db)
        .await?)
    }

    /// Post a staff reply into the ticket channel.
    pub async fn reply_ticket(&self, guild: &str, id: i64, actor: &str, body: &str) -> Result<()> {
        let body = text_in(body, 1, 1800)?;
        let (ticket, kind, member) = self.team_ticket(guild, id, actor).await?;
        if kind.options.claim_mode != "open" && !leads(&ticket, &member) {
            return Err(denied(
                "Only the assignee replies in this ticket.",
                "يرد في هذه التذكرة من استلمها فقط.",
            ));
        }
        let channel = ticket
            .channel_id
            .as_deref()
            .filter(|_| ticket.status == "open")
            .ok_or_else(|| denied("The ticket is not open.", "التذكرة غير مفتوحة."))?;
        let signature = if kind.options.anonymous {
            self.lang(guild)
                .await?
                .t("Support team", "فريق الدعم")
                .to_owned()
        } else {
            format!("<@{actor}>")
        };
        let card = ui::message(vec![ui::container(
            vec![ui::text(&format!("{body}\n-# {signature}"))],
            Some(kind.accent as u32),
        )])?;
        self.discord.send(channel, card, vec![]).await?;
        sqlx::query("UPDATE tickets SET first_response_at=coalesce(first_response_at,$2), last_activity_at=$2, warned_at=NULL, waiting='member' WHERE id=$1")
            .bind(id)
            .bind(now())
            .execute(&self.db)
            .await?;
        self.ticket_event(id, actor, Text::new("replied", "رد"))
            .await
    }

    pub async fn saved_replies(&self, guild: &str) -> Result<Vec<SavedReply>> {
        Ok(sqlx::query_as(
            "SELECT id, name, body FROM saved_replies WHERE guild_id=$1 ORDER BY name",
        )
        .bind(guild)
        .fetch_all(&self.db)
        .await?)
    }

    /// Creates the reply, or replaces the one with the same name.
    pub async fn save_reply(&self, guild: &str, actor: &str, name: &str, body: &str) -> Result<()> {
        let (name, body) = (text_in(name, 1, 40)?, text_in(body, 1, 1800)?);
        self.require_manager(guild, actor).await?;
        let others: i64 =
            sqlx::query_scalar("SELECT count(*) FROM saved_replies WHERE guild_id=$1 AND name<>$2")
                .bind(guild)
                .bind(&name)
                .fetch_one(&self.db)
                .await?;
        if others >= 50 {
            return Err(invalid(
                "A server can keep 50 saved replies.",
                "يمكن حفظ 50 ردا لكل خادم.",
            ));
        }
        sqlx::query(
            "INSERT INTO saved_replies (guild_id, name, body) VALUES ($1,$2,$3)
                     ON CONFLICT (guild_id, name) DO UPDATE SET body=$3",
        )
        .bind(guild)
        .bind(&name)
        .bind(body)
        .execute(&self.db)
        .await?;
        self.audit(guild, actor, "ticket.reply_saved", &name).await
    }

    pub async fn delete_reply(&self, guild: &str, actor: &str, id: i64) -> Result<()> {
        self.require_manager(guild, actor).await?;
        let done = sqlx::query("DELETE FROM saved_replies WHERE guild_id=$1 AND id=$2")
            .bind(guild)
            .bind(id)
            .execute(&self.db)
            .await?;
        if done.rows_affected() == 0 {
            return Err(Error::NotFound);
        }
        self.audit(guild, actor, "ticket.reply_deleted", &id.to_string())
            .await
    }

    pub async fn blocks(&self, guild: &str) -> Result<Vec<Block>> {
        Ok(sqlx::query_as("SELECT user_id, reason, actor_id, at FROM ticket_blocks WHERE guild_id=$1 ORDER BY at DESC LIMIT 200")
            .bind(guild)
            .fetch_all(&self.db)
            .await?)
    }

    /// Stop a member from opening new tickets. Existing ones are untouched.
    pub async fn block_member(
        &self,
        guild: &str,
        actor: &str,
        user: &str,
        reason: &str,
    ) -> Result<()> {
        let reason = text_in(reason, 1, 300)?;
        let user = crate::snowflake(user)?;
        self.require_manager(guild, actor).await?;
        sqlx::query(
            "INSERT INTO ticket_blocks VALUES ($1,$2,$3,$4,$5)
                     ON CONFLICT (guild_id, user_id) DO UPDATE SET reason=$3, actor_id=$4, at=$5",
        )
        .bind(guild)
        .bind(user)
        .bind(reason)
        .bind(actor)
        .bind(now())
        .execute(&self.db)
        .await?;
        self.audit(guild, actor, "ticket.block", user).await
    }

    pub async fn unblock_member(&self, guild: &str, actor: &str, user: &str) -> Result<()> {
        self.require_manager(guild, actor).await?;
        let done = sqlx::query("DELETE FROM ticket_blocks WHERE guild_id=$1 AND user_id=$2")
            .bind(guild)
            .bind(user)
            .execute(&self.db)
            .await?;
        if done.rows_affected() == 0 {
            return Err(Error::NotFound);
        }
        self.audit(guild, actor, "ticket.unblock", user).await
    }

    pub(crate) async fn require_not_blocked(&self, guild: &str, user: &str) -> Result<()> {
        let blocked: bool = sqlx::query_scalar(
            "SELECT EXISTS(SELECT 1 FROM ticket_blocks WHERE guild_id=$1 AND user_id=$2)",
        )
        .bind(guild)
        .bind(user)
        .fetch_one(&self.db)
        .await?;
        if blocked {
            return Err(denied(
                "You cannot open tickets on this server.",
                "لا يمكنك فتح تذاكر في هذا الخادم.",
            ));
        }
        Ok(())
    }
}
