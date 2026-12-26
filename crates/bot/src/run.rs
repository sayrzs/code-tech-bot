//! The Gateway loop, background work, registration and the read-only check.
use crate::{events, interaction, manifest};
use cordforge::{
    Error, Http, Result, Value,
    bot::Context,
    gateway::{Event, Gateway},
    json,
};
use guild_shared::{App, now, protection::Windows, str_of};
use std::{future::Future, sync::Arc, time::Duration};
use tokio::{sync::mpsc, task::JoinSet, time};

const GUILDS: u64 = 1;
const MEMBERS: u64 = 1 << 1;
const MODERATION: u64 = 1 << 2;
const MESSAGES: u64 = 1 << 9;
const CONTENT: u64 = 1 << 15;

/// Request privileged intents only when the application has them enabled in the portal.
async fn intents(http: &Http) -> Result<u64> {
    let application = http.get_my_application().send().await?;
    let flags = application["flags"].as_u64().unwrap_or(0);
    let mut intents = GUILDS | MODERATION | MESSAGES;
    if flags & (1 << 14 | 1 << 15) != 0 {
        intents |= MEMBERS;
    } else {
        tracing::warn!(
            "Server Members intent is off: joins, leaves, automatic roles and anti-raid are inactive"
        );
    }
    if flags & (1 << 18 | 1 << 19) != 0 {
        intents |= CONTENT;
    } else {
        tracing::warn!(
            "Message Content intent is off: transcripts and duplicate detection are limited"
        );
    }
    Ok(intents)
}

/// Shards this process runs. None means every shard Discord recommends.
pub struct Sharding {
    pub ids: Vec<u32>,
    pub total: u32,
}

/// Shown under the bot's name in the member list.
fn presence() -> Value {
    json!({"since": null, "status": "online", "afk": false,
           "activities": [{"name": "Custom Status", "type": 4, "state": "Open a ticket with /ticket open"}]})
}

async fn gateway(
    http: Http,
    intents: u64,
    sharding: Option<Sharding>,
    events: mpsc::Sender<Event>,
) -> Result<()> {
    let Some(Sharding { ids, total }) = sharding else {
        return Gateway::new(http, intents)
            .presence(presence())
            .run_all(events)
            .await;
    };
    let mut shards = JoinSet::new();
    for (position, id) in ids.into_iter().enumerate() {
        let shard = Gateway::new(http.clone(), intents)
            .presence(presence())
            .shard(id, total)?;
        let events = events.clone();
        shards.spawn(async move {
            // Separate instances do not share an Identify schedule, so stagger them.
            time::sleep(Duration::from_millis(5500 * position as u64)).await;
            shard.run(events).await
        });
    }
    while let Some(outcome) = shards.join_next().await {
        outcome.map_err(|_| Error::Disconnected)??;
    }
    Ok(())
}

async fn maintenance(app: App, intents: u64, shards: i32) {
    let watcher = app.clone();
    let watch = async move {
        loop {
            if let Err(error) = watcher.watch_settings().await {
                tracing::warn!(%error, "settings listener restarting");
            }
            time::sleep(Duration::from_secs(5)).await;
        }
    };
    let jobs = async {
        let mut tick = time::interval(Duration::from_secs(5));
        let mut count = 0u64;
        loop {
            tick.tick().await;
            if let Err(error) = app.run_due_jobs().await {
                tracing::warn!(%error, "job queue unavailable");
            }
            if count.is_multiple_of(6) {
                let beat = sqlx::query(
                    "INSERT INTO bot_status VALUES (1,$1,$2,$3)
                     ON CONFLICT (id) DO UPDATE SET shards=$1, intents=$2, heartbeat_at=$3",
                )
                .bind(shards)
                .bind(intents as i64)
                .bind(now())
                .execute(&app.db)
                .await;
                if let Err(error) = beat {
                    tracing::warn!(%error, "heartbeat not stored");
                }
            }
            if count.is_multiple_of(60)
                && let Err(error) = app.sweep().await
            {
                tracing::warn!(%error, "sweep failed");
            }
            count += 1;
        }
    };
    tokio::join!(watch, jobs);
}

/// Run until `shutdown` resolves, then let in-flight handlers finish.
pub async fn run(
    app: App,
    http: Http,
    sharding: Option<Sharding>,
    shutdown: impl Future<Output = ()>,
) -> Result<()> {
    let intents = intents(&http).await?;
    let shards = match &sharding {
        Some(s) => s.total,
        None => http.get_bot_gateway().send().await?["shards"]
            .as_u64()
            .unwrap_or(1) as u32,
    };
    let background = tokio::spawn(maintenance(app.clone(), intents, shards as i32));
    let windows = Arc::new(Windows::default());
    let (sender, mut events) = mpsc::channel::<Event>(1024);
    let connection = gateway(http.clone(), intents, sharding, sender);
    tokio::pin!(connection, shutdown);
    let mut jobs = JoinSet::new();
    let result = loop {
        tokio::select! {
            result = &mut connection => break result,
            () = &mut shutdown => break Ok(()),
            Some(event) = events.recv(), if jobs.len() < 128 => {
                let (app, windows, http) = (app.clone(), windows.clone(), http.clone());
                jobs.spawn(async move {
                    if event.name == "INTERACTION_CREATE" {
                        if let Err(error) = interaction(&app, Context { http, event }).await {
                            tracing::warn!(%error, "interaction response not delivered");
                        }
                    } else if let Err(error) = events::dispatch(&app, &windows, &event.name, &event.data).await {
                        tracing::warn!(event = event.name, guild = str_of(&event.data, "guild_id"), %error, "event failed");
                    }
                });
            }
            Some(outcome) = jobs.join_next(), if !jobs.is_empty() => {
                if let Err(error) = outcome {
                    tracing::error!(%error, "handler panicked");
                }
            }
        }
    };
    if time::timeout(Duration::from_secs(15), async {
        while jobs.join_next().await.is_some() {}
    })
    .await
    .is_err()
    {
        tracing::warn!("shutting down with unfinished handlers");
    }
    background.abort();
    result
}

async fn application_id(http: &Http, configured: Option<&str>) -> Result<String> {
    let application = http.get_my_application().send().await?;
    let id = application["id"]
        .as_str()
        .ok_or(Error::Invalid("application ID"))?;
    if configured.is_some_and(|c| c != id) {
        return Err(Error::Invalid(
            "APPLICATION_ID does not match the bot token",
        ));
    }
    Ok(id.to_owned())
}

/// Upsert every command, read them back and report differences. Unrelated commands are kept.
/// `guild` None registers globally.
pub async fn register(http: &Http, configured: Option<&str>, guild: Option<&str>) -> Result<()> {
    let app = application_id(http, configured).await?;
    let expected = manifest::manifest()?;
    for command in &expected {
        let request = match guild {
            Some(guild) => http.create_guild_application_command(&app, guild),
            None => http.create_application_command(&app),
        };
        request.json(command.clone()).discard().await?;
    }
    let request = match guild {
        Some(guild) => http.list_guild_application_commands(&app, guild),
        None => http.list_application_commands(&app),
    };
    let registered: Vec<cordforge::Value> = request.decode().await?;
    let wrong = manifest::mismatches(&expected, &registered);
    if wrong.is_empty() {
        println!(
            "Verified {} commands for application {app}.",
            expected.len()
        );
        Ok(())
    } else {
        eprintln!("Missing or mismatched: {}", wrong.join(", "));
        Err(Error::Invalid("registration did not verify"))
    }
}

/// GET requests only.
pub async fn check(http: &Http, configured: Option<&str>, guild: Option<&str>) -> Result<()> {
    let app = application_id(http, configured).await?;
    let me = http.get_my_user().send().await?;
    let gateway = http.get_bot_gateway().send().await?;
    println!(
        "Bot {} (application {app}), {} shard(s) recommended.",
        str_of(&me, "username"),
        gateway["shards"]
    );
    let bits = intents(http).await?;
    println!(
        "Server Members intent: {}, Message Content intent: {}.",
        bits & MEMBERS != 0,
        bits & CONTENT != 0
    );
    if let Some(guild) = guild {
        let commands: Vec<cordforge::Value> = http
            .list_guild_application_commands(&app, guild)
            .decode()
            .await?;
        let info = http.get_guild(guild).send().await?;
        println!(
            "Guild {}: {} commands registered.",
            str_of(&info, "name"),
            commands.len()
        );
    }
    Ok(())
}
