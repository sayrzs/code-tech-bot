pub mod applications;
pub mod community;
pub mod desk;
pub mod discord;
pub mod flow;
pub mod i18n;
pub mod jobs;
pub mod levels;
pub mod moderation;
pub mod perms;
pub mod protection;
pub mod questions;
pub mod render;
pub mod rules;
pub mod settings;
pub mod tickets;
pub mod transcripts;

pub use i18n::{Lang, Text};
use serde_json::Value;
use sqlx::PgPool;
use std::sync::Arc;
use tidewire::cache::Cache;

pub type Result<T> = std::result::Result<T, Error>;

#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("{}", .0.en)]
    Denied(Text),
    #[error("{}", .0.en)]
    Invalid(Text),
    #[error("not found")]
    NotFound,
    #[error("changed by someone else")]
    Conflict,
    #[error(transparent)]
    Db(#[from] sqlx::Error),
    #[error(transparent)]
    Discord(#[from] tidewire::Error),
    #[error("{0}")]
    Internal(String),
}

impl Error {
    pub fn message(&self, lang: Lang) -> String {
        let text = match self {
            Self::Denied(text) | Self::Invalid(text) => *text,
            Self::NotFound => Text::new("That record was not found.", "لم يتم العثور على السجل."),
            Self::Conflict => Text::new(
                "Someone else changed this first. Reload and try again.",
                "قام شخص آخر بتعديل هذا أولا. أعد التحميل وحاول مجددا.",
            ),
            Self::Discord(tidewire::Error::Api {
                code: 50013 | 50001,
                ..
            }) => Text::new(
                "The bot is missing a Discord permission for this action.",
                "تنقص البوت صلاحية في ديسكورد لتنفيذ هذا الإجراء.",
            ),
            Self::Discord(_) => Text::new(
                "Discord did not complete the request. Try again shortly.",
                "لم يكمل ديسكورد الطلب. حاول بعد قليل.",
            ),
            Self::Db(_) | Self::Internal(_) => Text::new(
                "Something went wrong. Try again shortly.",
                "حدث خطأ. حاول بعد قليل.",
            ),
        };
        text.get(lang).to_owned()
    }

    /// Failures the user caused are not worth an error log.
    pub fn is_expected(&self) -> bool {
        matches!(
            self,
            Self::Denied(_) | Self::Invalid(_) | Self::NotFound | Self::Conflict
        )
    }
}

pub fn invalid(en: &'static str, ar: &'static str) -> Error {
    Error::Invalid(Text::new(en, ar))
}

pub fn denied(en: &'static str, ar: &'static str) -> Error {
    Error::Denied(Text::new(en, ar))
}

/// Everything handlers, web routes and jobs share. Cheap to clone.
#[derive(Clone)]
pub struct App {
    pub db: PgPool,
    pub discord: Arc<dyn discord::Discord>,
    pub cache: Option<Cache>,
    pub settings: settings::Store,
    pub dashboard_url: Arc<str>,
    /// The bot account never changes while a process runs.
    me: Arc<tokio::sync::OnceCell<Value>>,
}

impl App {
    pub fn new(
        db: PgPool,
        discord: Arc<dyn discord::Discord>,
        cache: Option<Cache>,
        dashboard_url: &str,
    ) -> Self {
        Self {
            db,
            discord,
            cache,
            settings: Default::default(),
            dashboard_url: dashboard_url.trim_end_matches('/').into(),
            me: Default::default(),
        }
    }

    pub async fn me(&self) -> Result<&Value> {
        self.me.get_or_try_init(|| self.discord.me()).await
    }

    pub async fn audit(&self, guild: &str, actor: &str, action: &str, target: &str) -> Result<()> {
        sqlx::query(
            "INSERT INTO audit (guild_id, actor_id, action, target, at) VALUES ($1,$2,$3,$4,$5)",
        )
        .bind(guild)
        .bind(actor)
        .bind(action)
        .bind(target)
        .bind(now())
        .execute(&self.db)
        .await?;
        Ok(())
    }

    /// True the first time a key is seen.
    pub async fn once(&self, key: &str) -> Result<bool> {
        let done =
            sqlx::query("INSERT INTO processed (key, at) VALUES ($1,$2) ON CONFLICT DO NOTHING")
                .bind(key)
                .bind(now())
                .execute(&self.db)
                .await?;
        Ok(done.rows_affected() == 1)
    }

    pub async fn next_number(&self, guild: &str, kind: &str) -> Result<i64> {
        Ok(sqlx::query_scalar(
            "INSERT INTO counters VALUES ($1,$2,1)
             ON CONFLICT (guild_id, kind) DO UPDATE SET value = counters.value + 1 RETURNING value",
        )
        .bind(guild)
        .bind(kind)
        .fetch_one(&self.db)
        .await?)
    }
}

pub async fn connect(url: &str) -> Result<PgPool> {
    Ok(sqlx::postgres::PgPoolOptions::new()
        .max_connections(10)
        .acquire_timeout(std::time::Duration::from_secs(5))
        .connect(url)
        .await?)
}

/// Create the database if the server is there but the database is not.
pub async fn ensure_database(url: &str) -> Result<()> {
    use sqlx::migrate::MigrateDatabase;
    if !sqlx::Postgres::database_exists(url).await? {
        sqlx::Postgres::create_database(url).await?;
    }
    Ok(())
}

pub async fn migrate(db: &PgPool) -> Result<()> {
    sqlx::migrate!("./migrations")
        .run(db)
        .await
        .map_err(|e| Error::Internal(format!("migration failed: {e}")))
}

pub fn now() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_secs() as i64)
}

/// UTC timestamp in the form Discord accepts for timeouts.
pub fn iso8601(unix: i64) -> String {
    let (days, rest) = (unix.div_euclid(86_400), unix.rem_euclid(86_400));
    // Howard Hinnant's civil_from_days.
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = doy - (153 * mp + 2) / 5 + 1;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = yoe + era * 400 + i64::from(month <= 2);
    format!(
        "{year:04}-{month:02}-{day:02}T{:02}:{:02}:{:02}Z",
        rest / 3600,
        rest / 60 % 60,
        rest % 60
    )
}

/// Discord IDs arrive as decimal strings. Reject anything else before it reaches a URL.
pub fn snowflake(value: &str) -> Result<&str> {
    if (1..=20).contains(&value.len()) && value.bytes().all(|b| b.is_ascii_digit()) {
        Ok(value)
    } else {
        Err(invalid(
            "That is not a valid Discord ID.",
            "معرف ديسكورد غير صالح.",
        ))
    }
}

pub fn text_in(value: &str, min: usize, max: usize) -> Result<String> {
    let value = value.trim();
    if (min..=max).contains(&value.chars().count()) {
        Ok(value.to_owned())
    } else {
        Err(invalid(
            "The text is too short or too long.",
            "النص قصير جدا أو طويل جدا.",
        ))
    }
}

/// The top of a card: text beside a picture, or plain text when there is no picture.
pub(crate) fn heading(text: &str, picture: Option<&str>) -> Value {
    use tidewire::components as ui;
    let text = ui::text(text);
    match picture {
        Some(url) => ui::section(vec![text], ui::thumbnail(url)),
        None => text,
    }
}

pub fn str_of<'a>(value: &'a Value, key: &str) -> &'a str {
    value[key].as_str().unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn timestamps_and_ids() {
        assert_eq!(iso8601(0), "1970-01-01T00:00:00Z");
        assert_eq!(iso8601(951_827_696), "2000-02-29T12:34:56Z");
        assert_eq!(iso8601(1_798_761_599), "2026-12-31T23:59:59Z");
        assert!(snowflake("1234567890123456789").is_ok());
        assert!(snowflake("../users").is_err());
        assert!(snowflake("").is_err());
    }
}
pub mod queue;
