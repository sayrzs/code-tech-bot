//! Routing by command name and persistent custom ID. No state lives in this process.
mod applications;
mod community;
mod config;
mod moderation;
mod tickets;

use crate::Reply;
use guild_shared::{App, Error, Lang, Result, denied, invalid, perms, snowflake};
use tidewire::{
    Value,
    bot::Context,
    components::{self as ui, ComponentExt},
};

/// One interaction with its guild, member and language resolved.
pub(crate) struct In<'a> {
    pub app: &'a App,
    pub ctx: &'a Context,
    pub guild: &'a str,
    pub user: &'a str,
    pub lang: Lang,
}

impl<'a> In<'a> {
    pub fn channel(&self) -> &'a str {
        self.ctx.event.data["channel_id"]
            .as_str()
            .unwrap_or_default()
    }
    pub fn key(&self) -> &'a str {
        self.ctx.event.data["id"].as_str().unwrap_or_default()
    }
    pub fn roles(&self) -> Vec<String> {
        self.ctx.event.data["member"]["roles"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(|r| r.as_str().map(str::to_owned))
            .collect()
    }
    /// Permissions Discord computed for this member on this very interaction.
    pub fn permissions(&self) -> u64 {
        self.ctx.event.data["member"]["permissions"]
            .as_str()
            .and_then(|p| p.parse().ok())
            .unwrap_or(0)
    }
    pub fn has(&self, permission: u64) -> bool {
        self.permissions() & (perms::ADMINISTRATOR | permission) != 0
    }
    pub fn require(&self, permission: u64) -> Result<()> {
        if self.has(permission) {
            Ok(())
        } else {
            Err(denied(
                "You lack the permission for this.",
                "لا تملك الصلاحية لهذا.",
            ))
        }
    }
    pub fn t(&self, en: &'static str, ar: &'static str) -> &'static str {
        self.lang.t(en, ar)
    }
    pub fn text_option(&self, name: &str) -> Option<&'a str> {
        self.ctx.option(name).and_then(Value::as_str)
    }
    pub fn required(&self, name: &str) -> Result<&'a str> {
        self.text_option(name)
            .ok_or_else(|| invalid("A required option is missing.", "خيار مطلوب مفقود."))
    }
    pub fn int(&self, name: &str) -> Option<i64> {
        self.ctx.option(name).and_then(Value::as_i64)
    }
    pub fn required_int(&self, name: &str) -> Result<i64> {
        self.int(name)
            .ok_or_else(|| invalid("A required option is missing.", "خيار مطلوب مفقود."))
    }
    /// A user option, or the person who ran the command.
    pub fn subject(&self) -> &'a str {
        self.text_option("user").unwrap_or(self.user)
    }
    /// A submitted modal field as text.
    pub fn field(&self, id: &str) -> &'a str {
        self.ctx
            .answer(id)
            .and_then(Value::as_str)
            .unwrap_or_default()
            .trim()
    }
    /// The values of a submitted or clicked select.
    pub fn values(&self, id: &str) -> Vec<String> {
        let values = match self.ctx.answer(id) {
            Some(v) => v.as_array().map_or(&[][..], Vec::as_slice),
            None => self.ctx.selected_values(),
        };
        values
            .iter()
            .filter_map(|v| v.as_str().map(str::to_owned))
            .collect()
    }
    pub fn done(&self, message: &str) -> Result<Reply> {
        Ok(Reply::Private(crate::note(message)?))
    }
    pub fn card(&self, blocks: Vec<Value>) -> Result<Reply> {
        Ok(Reply::Private(ui::message(vec![ui::container(
            blocks, None,
        )])?))
    }
    pub fn modal(&self, id: &str, title: &str, fields: Vec<Value>) -> Result<Reply> {
        let title: String = title.chars().take(45).collect();
        Ok(Reply::Modal(ui::modal(id, &title, fields)?))
    }
}

/// A labeled single-line or paragraph modal input.
pub(crate) fn text_field(
    id: &str,
    title: &str,
    value: &str,
    max: u16,
    paragraph: bool,
    required: bool,
) -> Value {
    let mut input = ui::input(id, paragraph)
        .required(required)
        .with("max_length", max);
    if !value.is_empty() {
        input = input.prefill(&value.chars().take(max as usize).collect::<String>());
    }
    ui::label(title, input)
}

/// Parse the numeric tail of a custom ID.
pub(crate) fn number(part: Option<&str>) -> Result<i64> {
    part.and_then(|p| p.parse().ok()).ok_or(Error::NotFound)
}

/// The server behind a button in a closing message, for the member that message was sent to.
/// These arrive from direct messages, where Discord names no server.
pub async fn home(app: &App, ctx: &Context) -> Result<Option<String>> {
    let id = ctx.event.data["data"]["custom_id"]
        .as_str()
        .unwrap_or_default();
    let parts: Vec<&str> = id.split(':').collect();
    let ["t", "rate" | "ratesave" | "transcript", ticket] = parts[..] else {
        return Ok(None);
    };
    Ok(
        sqlx::query_scalar("SELECT guild_id FROM tickets WHERE id=$1 AND opener_id=$2")
            .bind(number(Some(ticket))?)
            .bind(ctx.user_id())
            .fetch_optional(&app.db)
            .await?,
    )
}

pub async fn handle(app: &App, ctx: &Context) -> Result<Reply> {
    let event = &ctx.event.data;
    let guild = snowflake(event["guild_id"].as_str().unwrap_or_default())?;
    let user = ctx.user_id().ok_or(Error::NotFound)?;
    let i = In {
        app,
        ctx,
        guild,
        user,
        lang: app.lang(guild).await?,
    };
    match event["type"].as_u64() {
        Some(2) => command(&i, event["data"]["name"].as_str().unwrap_or_default()).await,
        Some(3 | 5) => {
            let id = event["data"]["custom_id"].as_str().unwrap_or_default();
            let parts: Vec<&str> = id.split(':').collect();
            let (area, action, args) = (
                parts[0],
                parts.get(1).copied().unwrap_or_default(),
                parts.get(2..).unwrap_or(&[]),
            );
            match area {
                "t" => tickets::component(&i, action, args).await,
                "a" => applications::component(&i, action, args).await,
                "m" => moderation::component(&i, action, args).await,
                "c" => config::component(&i, action, args).await,
                "r" | "v" => config::roles_component(&i, action, args).await,
                "g" | "s" => community::component(&i, area, action, args).await,
                _ => Err(Error::NotFound),
            }
        }
        _ => Err(Error::NotFound),
    }
}

async fn command(i: &In<'_>, name: &str) -> Result<Reply> {
    match name {
        "ticket-setup" => tickets::setup(i).await,
        "ticket" => tickets::command(i).await,
        "Open a ticket" => tickets::about_message(i).await,
        "apply" => applications::command(i).await,
        "warn" | "warnings" | "unwarn" | "timeout" | "untimeout" | "kick" | "ban" | "unban"
        | "purge" | "lock" | "unlock" | "slowmode" | "case" | "report" | "appeal" => {
            moderation::command(i, name).await
        }
        "automod" => config::automod(i).await,
        "antinuke" => config::antinuke(i).await,
        "logs" => config::logs(i).await,
        "welcome" => config::welcome(i).await,
        "verify" => config::verify(i).await,
        "roles" => config::roles(i).await,
        "setup" => config::setup(i).await,
        "rank" | "levels" | "leaderboard" | "badges" | "giveaway" | "suggest" | "help"
        | "serverinfo" | "userinfo" | "avatar" | "guide" | "ping" | "dashboard" => {
            community::command(i, name).await
        }
        _ => Err(Error::NotFound),
    }
}
