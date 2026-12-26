//! Gateway dispatches other than interactions.
use guild_shared::{App, Result, protection::Windows, str_of};
use tidewire::{Value, components as ui};

async fn member_log(app: &App, guild: &str, user: &str, joined: bool) -> Result<()> {
    let logging = app.settings(guild, "logging").await?;
    let Some(channel) = logging.id("member_channel") else {
        return Ok(());
    };
    let lang = app.lang(guild).await?;
    let verb = if joined {
        lang.t("joined", "انضم")
    } else {
        lang.t("left", "غادر")
    };
    let line = format!("<@{user}> {verb} · ID {user}");
    app.discord
        .send(channel, ui::message(vec![ui::text(&line)])?, vec![])
        .await?;
    Ok(())
}

pub async fn dispatch(app: &App, windows: &Windows, name: &str, data: &Value) -> Result<()> {
    match name {
        "MESSAGE_CREATE" => {
            let guild = str_of(data, "guild_id");
            if guild.is_empty() || data["author"]["bot"] == true || !data["webhook_id"].is_null() {
                return Ok(());
            }
            if app.screen_message(windows, data).await? {
                return Ok(());
            }
            app.ticket_activity(
                guild,
                str_of(data, "channel_id"),
                str_of(&data["author"], "id"),
            )
            .await?;
            app.screen_keywords(data).await?;
            app.award_xp(data).await?;
        }
        "GUILD_MEMBER_ADD" => {
            let (guild, user) = (str_of(data, "guild_id"), str_of(&data["user"], "id"));
            if app.screen_join(windows, guild, user).await? {
                return Ok(());
            }
            member_log(app, guild, user, true).await?;
            if data["user"]["bot"] != true {
                app.member_joined(guild, user).await?;
            }
        }
        "GUILD_MEMBER_REMOVE" => {
            let (guild, user) = (str_of(data, "guild_id"), str_of(&data["user"], "id"));
            member_log(app, guild, user, false).await?;
            app.send_welcome(guild, user, false).await?;
            app.set_duty(guild, user, false).await?;
            app.release_lost_claims(guild, user).await?;
            app.close_after_leaving(guild, user).await?;
        }
        "GUILD_MEMBER_UPDATE" => {
            app.release_lost_claims(str_of(data, "guild_id"), str_of(&data["user"], "id"))
                .await?
        }
        "GUILD_AUDIT_LOG_ENTRY_CREATE" => app.audit_entry(windows, data).await?,
        "CHANNEL_DELETE" | "THREAD_DELETE" => {
            app.ticket_channel_deleted(str_of(data, "guild_id"), str_of(data, "id"))
                .await?
        }
        "GUILD_CREATE" => {
            if data["unavailable"] != true {
                sqlx::query(
                    "INSERT INTO guilds VALUES ($1,$2,true) ON CONFLICT (guild_id) DO UPDATE SET name=$2, installed=true",
                )
                .bind(str_of(data, "id"))
                .bind(str_of(data, "name"))
                .execute(&app.db)
                .await?;
            }
        }
        "GUILD_DELETE" => {
            // An outage sends `unavailable`; only a real removal clears the flag.
            if data["unavailable"] != true {
                sqlx::query("UPDATE guilds SET installed=false WHERE guild_id=$1")
                    .bind(str_of(data, "id"))
                    .execute(&app.db)
                    .await?;
            }
        }
        _ => {}
    }
    Ok(())
}
