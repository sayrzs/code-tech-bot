//! Gateway events and interactions.
pub mod events;
pub mod handlers;
pub mod manifest;
pub mod run;

use guild_shared::{App, Error, Lang, discord::Upload};
use std::time::Duration;
use tidewire::{Value, bot::Context, components, interactions, json};

/// What a handler wants shown. The dispatcher decides how to deliver it.
#[derive(Debug)]
pub enum Reply {
    /// A message only the member sees.
    Private(Value),
    Public(Value),
    PublicFile(Value, Upload),
    PrivateFile(Value, Upload),
    /// Replace the card that was clicked.
    Update(Value),
    Modal(Value),
}

impl Reply {
    pub fn body(&self) -> &Value {
        match self {
            Self::Private(v) | Self::Public(v) | Self::Update(v) | Self::Modal(v) => v,
            Self::PublicFile(v, _) | Self::PrivateFile(v, _) => v,
        }
    }
}

pub fn note(text: &str) -> tidewire::Result<Value> {
    components::message(vec![components::text(text)])
}

fn failure(app_error: &Error, lang: Lang) -> Value {
    note(&app_error.message(lang)).unwrap_or_else(|_| json!({"content": "Error"}))
}

/// Commands whose answer everyone in the channel may see.
fn public(ctx: &Context) -> bool {
    matches!(
        ctx.event.data["data"]["name"].as_str(),
        Some("rank" | "leaderboard" | "serverinfo" | "userinfo" | "avatar" | "guide")
    )
}

/// Acknowledge within Discord's three seconds, deferring when the work runs long.
pub async fn interaction(app: &App, mut ctx: Context) -> tidewire::Result<()> {
    let mut guild = ctx.event.data["guild_id"].as_str().map(str::to_owned);
    if guild.is_none() {
        guild = handlers::home(app, &ctx).await.unwrap_or_default();
        ctx.event.data["guild_id"] = json!(guild);
    }
    let Some(guild) = guild else {
        return ctx.private("Use this inside a server.").await;
    };
    let id = ctx.event.data["id"].as_str().unwrap_or_default();
    match app.once(&format!("interaction:{id}")).await {
        Ok(false) => return Ok(()),
        Ok(true) => {}
        Err(error) => tracing::error!(%error, "deduplication unavailable"),
    }
    let lang = app.lang(&guild).await.unwrap_or_default();
    let work = handlers::handle(app, &ctx);
    tokio::pin!(work);
    let (result, deferred) = tokio::select! {
        result = &mut work => (result, false),
        () = tokio::time::sleep(Duration::from_millis(1800)) => {
            let custom = ctx.event.data["data"]["custom_id"].as_str().unwrap_or_default();
            let body = if custom.starts_with("s:") { json!({"type": 6}) } else { interactions::defer(!public(&ctx)) };
            ctx.respond(body).await?;
            (work.await, true)
        }
    };
    let reply = result.unwrap_or_else(|error| {
        if !error.is_expected() {
            tracing::error!(%guild, %error, "interaction failed");
        }
        Reply::Private(failure(&error, lang))
    });
    deliver(&ctx, reply, deferred).await
}

async fn deliver(ctx: &Context, reply: Reply, deferred: bool) -> tidewire::Result<()> {
    if !deferred {
        return match reply {
            Reply::Private(body) => ctx.respond(interactions::reply(body, true)).await,
            Reply::Public(body) => ctx.respond(interactions::reply(body, false)).await,
            Reply::Update(body) => ctx.respond(interactions::update(body)).await,
            Reply::Modal(body) => ctx.respond(body).await,
            // Files go through the webhook so the initial response stays JSON.
            Reply::PublicFile(..) => {
                ctx.defer(false).await?;
                Box::pin(deliver(ctx, reply, true)).await
            }
            Reply::PrivateFile(..) => {
                ctx.defer(true).await?;
                Box::pin(deliver(ctx, reply, true)).await
            }
        };
    }
    match reply {
        Reply::Private(body) | Reply::Public(body) | Reply::Update(body) => {
            ctx.edit_reply(body).await
        }
        Reply::PublicFile(body, (name, data)) | Reply::PrivateFile(body, (name, data)) => {
            let token = ctx.event.data["token"].as_str().unwrap_or_default();
            let application = ctx.event.data["application_id"]
                .as_str()
                .unwrap_or_default();
            ctx.http
                .update_original_webhook_message(application, token)
                .json(body)
                .file(&name, data)
                .discard()
                .await
        }
        // A modal cannot follow a deferral; handlers that open one only read the database.
        Reply::Modal(_) => ctx.edit_reply(note("Please try again.")?).await,
    }
}
