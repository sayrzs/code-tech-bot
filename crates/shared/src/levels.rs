//! XP, level rewards, badges and leaderboards.
use crate::{App, Error, Result, invalid, now, perms::Guild, str_of, text_in};
use cordforge::components as ui;
use serde_json::{Value, json};

/// XP needed to finish `level` and reach the next one.
fn step(level: i64) -> i64 {
    5 * level * level + 50 * level + 100
}

/// (level, XP into that level, XP the level needs).
pub fn progress(mut xp: i64) -> (i64, i64, i64) {
    let mut level = 0;
    while xp >= step(level) {
        xp -= step(level);
        level += 1;
    }
    (level, xp, step(level))
}

/// Weeks start on Monday, UTC.
pub fn week(unix: i64) -> i64 {
    (unix / 86_400 + 3) / 7
}

#[derive(sqlx::FromRow, Debug)]
pub struct Standing {
    pub user_id: String,
    pub xp: i64,
    pub messages: i64,
}

#[derive(sqlx::FromRow, Debug)]
pub struct Badge {
    pub id: i64,
    pub name: String,
    pub description: String,
    pub metric: String,
    pub threshold: i64,
}

pub struct Rank {
    pub standing: Standing,
    pub place: i64,
    pub badges: Vec<String>,
}

impl App {
    /// Count one eligible message. Returns the new level when the member levels up.
    pub async fn award_xp(&self, message: &Value) -> Result<Option<i64>> {
        let (guild, channel, user) = (
            str_of(message, "guild_id"),
            str_of(message, "channel_id"),
            str_of(&message["author"], "id"),
        );
        let settings = self.settings(guild, "levels").await?;
        if !settings.on("enabled")
            || settings
                .list("excluded_channels")
                .iter()
                .any(|c| c == channel)
        {
            return Ok(None);
        }
        let roles: Vec<&str> = message["member"]["roles"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(Value::as_str)
            .collect();
        if settings
            .list("excluded_roles")
            .iter()
            .any(|r| roles.contains(&r.as_str()))
        {
            return Ok(None);
        }
        let cooldown = settings.int("cooldown_secs");
        // Redis spares the database a write for most messages; the row condition below is authoritative.
        if let Some(cache) = &self.cache
            && !cache
                .acquire(
                    &format!("xp:{guild}:{user}"),
                    std::time::Duration::from_secs(cooldown as u64),
                )
                .await?
        {
            return Ok(None);
        }
        let private: bool = sqlx::query_scalar(
            "SELECT EXISTS(SELECT 1 FROM tickets WHERE guild_id=$1 AND channel_id=$2)",
        )
        .bind(guild)
        .bind(channel)
        .fetch_one(&self.db)
        .await?;
        if private || !self.once(&format!("xp:{}", str_of(message, "id"))).await? {
            return Ok(None);
        }
        let gain = rand::random_range(settings.int("xp_min")..=settings.int("xp_max"))
            * settings.int("rate_percent")
            / 100;
        let row: Option<(i64, i64)> = sqlx::query_as(
            "INSERT INTO xp VALUES ($1,$2,$3,1,$4)
             ON CONFLICT (guild_id, user_id) DO UPDATE SET xp=xp.xp+$3, messages=xp.messages+1, last_xp_at=$4
             WHERE xp.last_xp_at <= $4 - $5
             RETURNING xp, messages",
        )
        .bind(guild)
        .bind(user)
        .bind(gain)
        .bind(now())
        .bind(cooldown)
        .fetch_optional(&self.db)
        .await?;
        let Some((total, messages)) = row else {
            return Ok(None);
        };
        sqlx::query(
            "INSERT INTO xp_weekly VALUES ($1,$2,$3,$4)
             ON CONFLICT (guild_id, week, user_id) DO UPDATE SET xp=xp_weekly.xp+$4",
        )
        .bind(guild)
        .bind(week(now()))
        .bind(user)
        .bind(gain)
        .execute(&self.db)
        .await?;
        let level = progress(total).0;
        self.grant_badges(guild, user, total, messages, level)
            .await?;
        if level == progress(total - gain).0 {
            return Ok(None);
        }
        self.reward_level(guild, user, level).await?;
        if settings.on("announce") {
            let lang = self.lang(guild).await?;
            let line = format!(
                "<@{user}> {} {level}.",
                lang.t("reached level", "وصل إلى المستوى")
            );
            let target = settings.id("announce_channel").unwrap_or(channel);
            if let Err(error) = self
                .discord
                .send(target, ui::message(vec![ui::text(&line)])?, vec![])
                .await
            {
                tracing::warn!(%guild, %error, "level announcement not delivered");
            }
        }
        Ok(Some(level))
    }

    async fn reward_level(&self, guild: &str, user: &str, level: i64) -> Result<()> {
        let roles: Vec<String> = sqlx::query_scalar(
            "SELECT role_id FROM level_rewards WHERE guild_id=$1 AND level <= $2",
        )
        .bind(guild)
        .bind(level as i32)
        .fetch_all(&self.db)
        .await?;
        if roles.is_empty() {
            return Ok(());
        }
        let snapshot = Guild::load(self, guild).await?;
        for role in roles {
            if let Err(error) = snapshot.check_assignable(&role) {
                tracing::warn!(%guild, %role, %error, "level reward skipped");
                continue;
            }
            self.discord
                .add_role(guild, user, &role, "Level reward")
                .await?;
        }
        Ok(())
    }

    async fn grant_badges(
        &self,
        guild: &str,
        user: &str,
        xp: i64,
        messages: i64,
        level: i64,
    ) -> Result<()> {
        sqlx::query(
            "INSERT INTO user_badges SELECT id, guild_id, $2 FROM badges WHERE guild_id=$1 AND threshold <=
             CASE metric WHEN 'xp' THEN $3 WHEN 'messages' THEN $4 ELSE $5 END ON CONFLICT DO NOTHING",
        )
        .bind(guild)
        .bind(user)
        .bind(xp)
        .bind(messages)
        .bind(level)
        .execute(&self.db)
        .await?;
        Ok(())
    }

    pub async fn leaderboard(
        &self,
        guild: &str,
        weekly: bool,
        limit: i64,
    ) -> Result<Vec<Standing>> {
        let sql = if weekly {
            "SELECT user_id, xp, 0::bigint AS messages FROM xp_weekly WHERE guild_id=$1 AND week=$3 ORDER BY xp DESC, user_id LIMIT $2"
        } else {
            "SELECT user_id, xp, messages FROM xp WHERE guild_id=$1 AND $3::bigint >= 0 ORDER BY xp DESC, user_id LIMIT $2"
        };
        Ok(sqlx::query_as(sql)
            .bind(guild)
            .bind(limit)
            .bind(week(now()))
            .fetch_all(&self.db)
            .await?)
    }

    pub async fn rank(&self, guild: &str, user: &str) -> Result<Rank> {
        let standing: Standing =
            sqlx::query_as("SELECT user_id, xp, messages FROM xp WHERE guild_id=$1 AND user_id=$2")
                .bind(guild)
                .bind(user)
                .fetch_optional(&self.db)
                .await?
                .unwrap_or(Standing {
                    user_id: user.into(),
                    xp: 0,
                    messages: 0,
                });
        let ahead: i64 =
            sqlx::query_scalar("SELECT count(*) FROM xp WHERE guild_id=$1 AND xp > $2")
                .bind(guild)
                .bind(standing.xp)
                .fetch_one(&self.db)
                .await?;
        let badges = sqlx::query_scalar(
            "SELECT b.name FROM user_badges u JOIN badges b ON b.id=u.badge_id WHERE u.guild_id=$1 AND u.user_id=$2 ORDER BY b.id",
        )
        .bind(guild)
        .bind(user)
        .fetch_all(&self.db)
        .await?;
        Ok(Rank {
            place: ahead + 1,
            standing,
            badges,
        })
    }

    pub async fn badges(&self, guild: &str) -> Result<Vec<Badge>> {
        Ok(sqlx::query_as("SELECT id, name, description, metric, threshold FROM badges WHERE guild_id=$1 ORDER BY metric, threshold")
            .bind(guild)
            .fetch_all(&self.db)
            .await?)
    }

    pub async fn add_badge(
        &self,
        guild: &str,
        actor: &str,
        name: &str,
        description: &str,
        metric: &str,
        threshold: i64,
    ) -> Result<()> {
        let name = text_in(name, 1, 40)?;
        if !["xp", "messages", "level"].contains(&metric) || threshold < 1 {
            return Err(invalid(
                "Choose a measure and a positive threshold.",
                "اختر المقياس وحدا موجبا.",
            ));
        }
        if self.badges(guild).await?.len() >= 50 {
            return Err(invalid(
                "A server can have 50 badges.",
                "الحد الأقصى 50 شارة.",
            ));
        }
        let done = sqlx::query(
            "INSERT INTO badges (guild_id, name, description, metric, threshold) VALUES ($1,$2,$3,$4,$5) ON CONFLICT DO NOTHING",
        )
        .bind(guild)
        .bind(&name)
        .bind(text_in(description, 0, 100)?)
        .bind(metric)
        .bind(threshold)
        .execute(&self.db)
        .await?;
        if done.rows_affected() == 0 {
            return Err(invalid(
                "A badge with that name exists.",
                "توجد شارة بهذا الاسم.",
            ));
        }
        self.audit(guild, actor, "badge.added", &name).await
    }

    pub async fn remove_badge(&self, guild: &str, actor: &str, id: i64) -> Result<()> {
        let done = sqlx::query("DELETE FROM badges WHERE guild_id=$1 AND id=$2")
            .bind(guild)
            .bind(id)
            .execute(&self.db)
            .await?;
        if done.rows_affected() == 0 {
            return Err(Error::NotFound);
        }
        self.audit(guild, actor, "badge.removed", &id.to_string())
            .await
    }

    pub async fn level_rewards(&self, guild: &str) -> Result<Vec<(i32, String)>> {
        Ok(sqlx::query_as(
            "SELECT level, role_id FROM level_rewards WHERE guild_id=$1 ORDER BY level",
        )
        .bind(guild)
        .fetch_all(&self.db)
        .await?)
    }

    /// Set a reward, or remove it with `level` None.
    pub async fn set_level_reward(
        &self,
        guild: &str,
        actor: &str,
        role: &str,
        level: Option<i32>,
    ) -> Result<()> {
        if let Some(level) = level {
            if !(1..=500).contains(&level) {
                return Err(invalid(
                    "Levels range from 1 to 500.",
                    "المستويات من 1 إلى 500.",
                ));
            }
            Guild::load(self, guild).await?.check_assignable(role)?;
            sqlx::query("INSERT INTO level_rewards VALUES ($1,$2,$3) ON CONFLICT (guild_id, role_id) DO UPDATE SET level=$2")
                .bind(guild)
                .bind(level)
                .bind(role)
                .execute(&self.db)
                .await?;
        } else {
            sqlx::query("DELETE FROM level_rewards WHERE guild_id=$1 AND role_id=$2")
                .bind(guild)
                .bind(role)
                .execute(&self.db)
                .await?;
        }
        self.audit(guild, actor, "level_reward.changed", role).await
    }

    /// Store an uploaded rank card background after checking that it is a decodable image.
    pub async fn set_background(&self, guild: &str, actor: &str, data: Vec<u8>) -> Result<()> {
        let mime = crate::render::image_mime(&data)
            .filter(|_| data.len() <= 1_048_576)
            .ok_or_else(|| {
                invalid(
                    "Upload a PNG or JPEG up to 1 MB.",
                    "ارفع صورة PNG أو JPEG بحجم أقصاه 1 ميغابايت.",
                )
            })?;
        let probe = data.clone();
        if !tokio::task::spawn_blocking(move || crate::render::decodes(&probe, mime))
            .await
            .unwrap_or(false)
        {
            return Err(invalid(
                "That image could not be read, or it is too large.",
                "تعذر قراءة الصورة أو أنها كبيرة جدا.",
            ));
        }
        sqlx::query("INSERT INTO backgrounds VALUES ($1,$2,$3) ON CONFLICT (guild_id) DO UPDATE SET mime=$2, data=$3")
            .bind(guild)
            .bind(mime)
            .bind(data)
            .execute(&self.db)
            .await?;
        self.set_setting(guild, "levels", "card_background", json!("custom"), actor)
            .await
    }

    pub async fn background(&self, guild: &str) -> Result<Option<(String, Vec<u8>)>> {
        Ok(
            sqlx::query_as("SELECT mime, data FROM backgrounds WHERE guild_id=$1")
                .bind(guild)
                .fetch_optional(&self.db)
                .await?,
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn levels_and_weeks() {
        assert_eq!(progress(0), (0, 0, 100));
        assert_eq!(progress(99), (0, 99, 100));
        assert_eq!(progress(100), (1, 0, 155));
        assert_eq!(progress(255), (2, 0, 220));
        // 1970-01-05 was a Monday.
        assert_eq!(week(4 * 86_400), week(3 * 86_400) + 1);
    }
}

#[cfg(test)]
mod redis_tests {
    use crate::{App, discord::fake::Fake};
    use serde_json::json;
    use sqlx::PgPool;
    use std::sync::Arc;

    /// Two processes sharing Redis award one cooldown window once. Needs REDIS_URL.
    #[sqlx::test(migrations = "./migrations")]
    async fn cooldown_is_shared_through_redis(db: PgPool) {
        let Ok(url) = std::env::var("REDIS_URL") else {
            return;
        };
        let namespace = format!("test-{:x}", rand::random::<u64>());
        let mut processes = Vec::new();
        for _ in 0..2 {
            let cache = cordforge::cache::Cache::connect(&url, &namespace)
                .await
                .unwrap();
            processes.push(App::new(
                db.clone(),
                Arc::new(Fake::default()),
                Some(cache),
                "http://localhost",
            ));
        }
        processes[0]
            .set_setting("100", "levels", "enabled", json!(true), "2")
            .await
            .unwrap();
        for (id, app) in processes.iter().enumerate() {
            let message = json!({"id": id.to_string(), "guild_id": "100", "channel_id": "301",
                "content": "a message long enough to count", "author": {"id": "4"}, "member": {"roles": []}});
            app.award_xp(&message).await.unwrap();
        }
        // The window is held in Redis, not only in the database row.
        let cache = processes[1].cache.as_ref().unwrap();
        assert!(
            !cache
                .acquire("xp:100:4", std::time::Duration::from_secs(1))
                .await
                .unwrap()
        );
        let board = processes[0].leaderboard("100", false, 10).await.unwrap();
        assert_eq!(board[0].messages, 1);
    }
}
