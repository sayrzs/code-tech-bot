//! `guild-desk`: one launcher for the bot, the dashboard and their setup commands.
use cordforge::{Http, cache::Cache, oauth::OAuth};
use guild_bot::run::{Sharding, check, register};
use guild_dashboard::{Web, auth::Discord, router};
use guild_shared::{App, connect, migrate};
use std::{net::SocketAddr, sync::Arc};

const USAGE: &str =
    "usage: guild-desk <serve|bot|web|migrate|register-guild|register-global|check>";

type Failure = Box<dyn std::error::Error + Send + Sync>;

fn env(name: &str) -> Result<String, Failure> {
    std::env::var(name)
        .ok()
        .filter(|v| !v.is_empty())
        .ok_or_else(|| format!("{name} is not set").into())
}

async fn shutdown() {
    let interrupt = tokio::signal::ctrl_c();
    #[cfg(unix)]
    let terminate = async {
        match tokio::signal::unix::signal(tokio::signal::unix::SignalKind::terminate()) {
            Ok(mut signal) => drop(signal.recv().await),
            Err(error) => {
                tracing::error!(%error, "SIGTERM handler unavailable");
                std::future::pending().await
            }
        }
    };
    #[cfg(not(unix))]
    let terminate = std::future::pending::<()>();
    tokio::select! { _ = interrupt => {}, _ = terminate => {} }
}

/// `SHARD_IDS=0,1` with `SHARD_COUNT=4` runs part of a larger deployment; both unset is automatic.
fn sharding() -> Result<Option<Sharding>, Failure> {
    let (Ok(count), Ok(ids)) = (env("SHARD_COUNT"), env("SHARD_IDS")) else {
        if env("SHARD_COUNT").is_ok() || env("SHARD_IDS").is_ok() {
            return Err("set SHARD_COUNT and SHARD_IDS together".into());
        }
        return Ok(None);
    };
    let total: u32 = count.parse()?;
    let ids = ids
        .split(',')
        .map(|v| v.trim().parse())
        .collect::<Result<Vec<u32>, _>>()?;
    if ids.iter().any(|id| *id >= total) {
        return Err("every SHARD_IDS entry must be below SHARD_COUNT".into());
    }
    Ok(Some(Sharding { ids, total }))
}

async fn services() -> Result<(App, Http), Failure> {
    let db = connect(&env("DATABASE_URL")?).await?;
    migrate(&db).await?;
    let http = Http::bot(&env("DISCORD_TOKEN")?)?;
    let cache = match env("REDIS_URL") {
        Ok(url) => {
            let cache = Cache::connect(&url, "guild-desk").await?;
            http.share_limits(cache.clone())?;
            Some(cache)
        }
        Err(_) => None,
    };
    let app = App::new(db, Arc::new(http.clone()), cache, &env("DASHBOARD_URL")?);
    Ok((app, http))
}

async fn web(app: App, stop: impl Future<Output = ()> + Send + 'static) -> Result<(), Failure> {
    let client_id = env("APPLICATION_ID")?;
    let redirect = env("DISCORD_REDIRECT_URI")?;
    let secret = env("SESSION_SECRET")?;
    if secret.len() < 32 {
        return Err("SESSION_SECRET must be at least 32 characters".into());
    }
    let oauth = OAuth::new(&client_id, &env("DISCORD_CLIENT_SECRET")?, &redirect)?;
    let host = env("HOST").unwrap_or_else(|_| "127.0.0.1".into());
    let port: u16 = env("PORT").unwrap_or_else(|_| "8080".into()).parse()?;
    let listener = tokio::net::TcpListener::bind((host.as_str(), port)).await?;
    tracing::info!(address = %listener.local_addr()?, "dashboard listening");
    let name = app
        .discord
        .me()
        .await
        .map(|me| me["username"].as_str().map(str::to_owned));
    let mut web = Web::new(app, Arc::new(Discord(Arc::new(oauth))), &secret, &client_id);
    match name {
        Ok(Some(name)) => web = web.with_brand(&name),
        other => tracing::warn!(?other, "bot name unavailable, using the default"),
    }
    axum::serve(
        listener,
        router(web).into_make_service_with_connect_info::<SocketAddr>(),
    )
    .with_graceful_shutdown(stop)
    .await?;
    Ok(())
}

async fn run() -> Result<(), Failure> {
    let command = std::env::args().nth(1).ok_or(USAGE)?;
    match command.as_str() {
        "migrate" => {
            migrate(&connect(&env("DATABASE_URL")?).await?).await?;
            tracing::info!("migrations applied");
        }
        "register-guild" | "check" | "register-global" => {
            let http = Http::bot(&env("DISCORD_TOKEN")?)?;
            let configured = env("APPLICATION_ID").ok();
            let guild = if command == "register-global" {
                None
            } else {
                Some(env("GUILD_ID")?)
            };
            if command == "check" {
                check(&http, configured.as_deref(), guild.as_deref()).await?;
            } else {
                register(&http, configured.as_deref(), guild.as_deref()).await?;
            }
        }
        "bot" => {
            let (app, http) = services().await?;
            guild_bot::run::run(app, http, sharding()?, shutdown()).await?;
        }
        "web" => {
            let (app, _) = services().await?;
            let watcher = app.clone();
            // Without the bot in this process, listen for saves made elsewhere.
            tokio::spawn(async move {
                loop {
                    if let Err(error) = watcher.watch_settings().await {
                        tracing::warn!(%error, "settings listener restarting");
                    }
                    tokio::time::sleep(std::time::Duration::from_secs(5)).await;
                }
            });
            web(app, shutdown()).await?
        }
        "serve" => {
            let (app, http) = services().await?;
            let (stop, stopped) = tokio::sync::watch::channel(false);
            tokio::spawn(async move {
                shutdown().await;
                let _ = stop.send(true);
            });
            let wait = |mut stopped: tokio::sync::watch::Receiver<bool>| async move {
                // A dropped sender also means stop.
                let _ = stopped.wait_for(|v| *v).await;
            };
            let bot = guild_bot::run::run(app.clone(), http, sharding()?, wait(stopped.clone()));
            let server = web(app, wait(stopped));
            tokio::try_join!(async { bot.await.map_err(Failure::from) }, server)?;
        }
        _ => return Err(USAGE.into()),
    }
    Ok(())
}

#[tokio::main]
async fn main() -> std::process::ExitCode {
    let filter =
        tracing_subscriber::EnvFilter::try_from_default_env().unwrap_or_else(|_| "info".into());
    tracing_subscriber::fmt().with_env_filter(filter).init();
    match run().await {
        Ok(()) => std::process::ExitCode::SUCCESS,
        Err(error) => {
            tracing::error!(%error, "stopped");
            std::process::ExitCode::FAILURE
        }
    }
}
