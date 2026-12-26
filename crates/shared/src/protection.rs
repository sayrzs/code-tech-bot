//! Anti-nuke, anti-raid, anti-spam and Discord AutoMod management.
//! A guild belongs to exactly one shard, so rate windows live in that process's memory.
use crate::{
    App, Error, Result, Text, invalid, now,
    perms::{self, Guild},
    settings::Settings,
    str_of, text_in,
};
use cordforge::components as ui;
use serde_json::{Value, json};
use std::{
    collections::{HashMap, VecDeque},
    sync::Mutex,
    time::{Duration, Instant},
};

#[derive(Default)]
pub struct Windows(Mutex<HashMap<String, VecDeque<(Instant, u64)>>>);

impl Windows {
    /// Record a tagged event and return (events in the window, events with the same tag).
    pub fn hit(&self, key: String, window: Duration, tag: u64) -> (usize, usize) {
        let now = Instant::now();
        let mut map = self.0.lock().unwrap_or_else(|e| e.into_inner());
        if map.len() >= 50_000 {
            map.retain(|_, q| {
                q.back()
                    .is_some_and(|(at, _)| now - *at < Duration::from_secs(600))
            });
        }
        let queue = map.entry(key).or_default();
        queue.push_back((now, tag));
        while queue.len() > 200 || queue.front().is_some_and(|(at, _)| now - *at > window) {
            queue.pop_front();
        }
        (queue.len(), queue.iter().filter(|(_, t)| *t == tag).count())
    }
    pub fn clear(&self, key: &str) {
        self.0.lock().unwrap_or_else(|e| e.into_inner()).remove(key);
    }
}

/// Audit log action types that can dismantle a server, with their limit setting.
fn destructive(action: u64) -> Option<(&'static str, &'static str, Text)> {
    Some(match action {
        10 => (
            "channel_create",
            "channel_create_limit",
            Text::new("channel creations", "إنشاء قنوات"),
        ),
        12 => (
            "channel_delete",
            "channel_delete_limit",
            Text::new("channel deletions", "حذف قنوات"),
        ),
        20 => ("kick", "kick_limit", Text::new("kicks", "طرد")),
        22 => ("ban", "ban_limit", Text::new("bans", "حظر")),
        28 => (
            "bot_add",
            "bot_limit",
            Text::new("bots added", "إضافة بوتات"),
        ),
        30 => (
            "role_create",
            "role_create_limit",
            Text::new("role creations", "إنشاء رتب"),
        ),
        32 => (
            "role_delete",
            "role_delete_limit",
            Text::new("role deletions", "حذف رتب"),
        ),
        50 | 52 => (
            "webhook",
            "webhook_limit",
            Text::new("webhook changes", "تغييرات ويب هوك"),
        ),
        _ => return None,
    })
}

fn trusted(settings: &Settings, user: &str, roles: &[String]) -> bool {
    let trusted_roles = settings.list("trusted_roles");
    settings.list("trusted_users").iter().any(|u| u == user)
        || roles.iter().any(|r| trusted_roles.contains(r))
}

#[derive(sqlx::FromRow, Debug)]
pub struct Incident {
    pub kind: String,
    pub actor_id: String,
    pub detail: String,
    pub response: String,
    pub simulated: bool,
    pub at: i64,
}

impl App {
    pub async fn incidents(&self, guild: &str, limit: i64) -> Result<Vec<Incident>> {
        Ok(sqlx::query_as(
            "SELECT kind, actor_id, detail, response, simulated, at FROM protection_log
             WHERE guild_id=$1 ORDER BY id DESC LIMIT $2",
        )
        .bind(guild)
        .bind(limit)
        .fetch_all(&self.db)
        .await?)
    }

    pub async fn incident(
        &self,
        guild: &str,
        kind: &str,
        actor: &str,
        detail: &str,
        response: &str,
        simulated: bool,
    ) -> Result<()> {
        sqlx::query("INSERT INTO protection_log (guild_id, kind, actor_id, detail, response, simulated, at) VALUES ($1,$2,$3,$4,$5,$6,$7)")
            .bind(guild)
            .bind(kind)
            .bind(actor)
            .bind(detail)
            .bind(response)
            .bind(simulated)
            .bind(now())
            .execute(&self.db)
            .await?;
        let logging = self.settings(guild, "logging").await?;
        if let Some(channel) = logging.id("protection_channel") {
            let lang = self.lang(guild).await?;
            let mode = if simulated {
                lang.t(" (simulation)", " (محاكاة)")
            } else {
                ""
            };
            let line = format!(
                "## {kind}{mode}\n<@{actor}>\n{detail}\n{}: {response}",
                lang.t("Response", "الإجراء")
            );
            if let Err(error) = self
                .discord
                .send(channel, ui::message(vec![ui::text(&line)])?, vec![])
                .await
            {
                tracing::warn!(%guild, %error, "protection alert not delivered");
            }
        }
        Ok(())
    }

    /// GUILD_AUDIT_LOG_ENTRY_CREATE. Acts only on a clearly attributed entry.
    pub async fn audit_entry(&self, windows: &Windows, entry: &Value) -> Result<()> {
        let (guild_id, actor, entry_id) = (
            str_of(entry, "guild_id"),
            str_of(entry, "user_id"),
            str_of(entry, "id"),
        );
        let Some((kind, limit_key, label)) = entry["action_type"].as_u64().and_then(destructive)
        else {
            return Ok(());
        };
        if guild_id.is_empty() || actor.is_empty() || entry_id.is_empty() {
            return Ok(());
        }
        let settings = self.settings(guild_id, "protection").await?;
        if !settings.on("antinuke_enabled") || !self.once(&format!("audit:{entry_id}")).await? {
            return Ok(());
        }
        if actor == str_of(&self.discord.me().await?, "id") {
            return Ok(());
        }
        let window = Duration::from_secs(settings.int("window_secs") as u64);
        let key = format!("nuke:{guild_id}:{actor}:{kind}");
        let (count, _) = windows.hit(key.clone(), window, 0);
        if (count as i64) < settings.int(limit_key) {
            return Ok(());
        }
        let guild = Guild::load(self, guild_id).await?;
        if guild.data["owner_id"] == actor {
            return Ok(());
        }
        let member = guild.member(self, actor).await?;
        if trusted(&settings, actor, member.as_ref().map_or(&[], |m| &m.roles)) {
            return Ok(());
        }
        windows.clear(&key);
        let lang = self.lang(guild_id).await?;
        let detail = format!("{count} {} / {}s", label.get(lang), window.as_secs());
        let simulated = settings.on("simulate");
        let response = settings.str("response");
        let outcome = if simulated || response == "alert" {
            response.to_owned()
        } else {
            self.punish(&guild, member.as_ref(), actor, response)
                .await?
        };
        self.incident(guild_id, "Anti-nuke", actor, &detail, &outcome, simulated)
            .await
    }

    async fn punish(
        &self,
        guild: &Guild,
        member: Option<&perms::Member>,
        actor: &str,
        response: &str,
    ) -> Result<String> {
        if member.is_some_and(|m| m.position >= guild.bot.position) {
            return Ok("skipped: at or above the bot's role".into());
        }
        let reason = "Anti-nuke limit exceeded";
        let result = match (response, member) {
            ("ban", _) => self.discord.ban(&guild.id, actor, 0, reason).await,
            ("kick", Some(_)) => self.discord.kick(&guild.id, actor, reason).await,
            ("strip", Some(member)) => {
                // Managed roles cannot be removed; keep them and drop the rest.
                let keep: Vec<&String> = member
                    .roles
                    .iter()
                    .filter(|r| guild.role(r).is_some_and(|d| d["managed"] == true))
                    .collect();
                self.discord
                    .update_member(&guild.id, actor, json!({"roles": keep}), reason)
                    .await
            }
            _ => return Ok("skipped: actor already left".into()),
        };
        Ok(match result {
            Ok(()) => response.to_owned(),
            Err(e) => format!("{response} failed: {e}"),
        })
    }

    /// Spam and mention checks for one guild message. Returns true if the message was removed.
    pub async fn screen_message(&self, windows: &Windows, message: &Value) -> Result<bool> {
        let (guild_id, channel, author) = (
            str_of(message, "guild_id"),
            str_of(message, "channel_id"),
            str_of(&message["author"], "id"),
        );
        let settings = self.settings(guild_id, "protection").await?;
        if !settings.on("antispam_enabled")
            || settings
                .list("exempt_channels")
                .iter()
                .any(|c| c == channel)
        {
            return Ok(false);
        }
        let roles: Vec<String> = message["member"]["roles"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(|r| r.as_str().map(str::to_owned))
            .collect();
        if trusted(&settings, author, &roles) {
            return Ok(false);
        }
        let content = str_of(message, "content");
        let mentions = message["mentions"].as_array().map_or(0, Vec::len)
            + message["mention_roles"].as_array().map_or(0, Vec::len);
        let tag = if content.is_empty() {
            rand::random()
        } else {
            use std::hash::{Hash, Hasher};
            let mut hasher = std::collections::hash_map::DefaultHasher::new();
            content.hash(&mut hasher);
            hasher.finish()
        };
        let window = Duration::from_secs(settings.int("spam_window_secs") as u64);
        let key = format!("spam:{guild_id}:{author}");
        let (total, same) = windows.hit(key.clone(), window, tag);
        let lang = self.lang(guild_id).await?;
        let reason = if mentions as i64 >= settings.int("mention_limit") {
            format!(
                "{mentions} {}",
                lang.t("mentions in one message", "إشارة في رسالة واحدة")
            )
        } else if total as i64 >= settings.int("spam_messages") {
            format!(
                "{total} {}",
                lang.t("messages in quick succession", "رسالة متتالية")
            )
        } else if same as i64 >= settings.int("duplicate_limit") {
            format!("{same} {}", lang.t("identical messages", "رسالة متطابقة"))
        } else {
            return Ok(false);
        };
        let guild = Guild::load(self, guild_id).await?;
        let member = guild.resolve(&json!({"user": {"id": author}, "roles": roles}));
        if member.has(perms::MANAGE_MESSAGES) {
            return Ok(false);
        }
        windows.clear(&key);
        let simulated = settings.on("simulate");
        let minutes = settings.int("spam_timeout_minutes");
        let mut response = vec!["delete".to_owned()];
        if minutes > 0 {
            response.push(format!("timeout {minutes}m"));
        }
        if !simulated {
            if let Err(error) = self
                .discord
                .delete_messages(channel, &[str_of(message, "id").to_owned()], "Anti-spam")
                .await
            {
                response.push(format!("delete failed: {error}"));
            }
            if minutes > 0 && member.position < guild.bot.position {
                let body =
                    json!({"communication_disabled_until": crate::iso8601(now() + minutes * 60)});
                if let Err(error) = self
                    .discord
                    .update_member(guild_id, author, body, "Anti-spam")
                    .await
                {
                    response.push(format!("timeout failed: {error}"));
                }
            }
        }
        self.incident(
            guild_id,
            "Anti-spam",
            author,
            &reason,
            &response.join(", "),
            simulated,
        )
        .await?;
        Ok(!simulated)
    }

    /// Returns true when the join is part of a raid and the member was removed.
    pub async fn screen_join(&self, windows: &Windows, guild: &str, user: &str) -> Result<bool> {
        let settings = self.settings(guild, "protection").await?;
        if !settings.on("antiraid_enabled") {
            return Ok(false);
        }
        let window = Duration::from_secs(settings.int("raid_window_secs") as u64);
        let (count, _) = windows.hit(format!("raid:{guild}"), window, 0);
        let threshold = settings.int("raid_joins") as usize;
        if count < threshold {
            return Ok(false);
        }
        let simulated = settings.on("simulate");
        let response = settings.str("raid_response");
        let mut outcome = response.to_owned();
        let mut removed = false;
        if !simulated {
            let result = match response {
                "kick" => {
                    let result = self.discord.kick(guild, user, "Anti-raid").await;
                    removed = result.is_ok();
                    result
                }
                "timeout" => {
                    let body = json!({"communication_disabled_until": crate::iso8601(now() + 600)});
                    self.discord
                        .update_member(guild, user, body, "Anti-raid")
                        .await
                }
                _ => Ok(()),
            };
            if let Err(error) = result {
                outcome = format!("{response} failed: {error}");
            }
        }
        // One alert when the raid starts, not one per joiner.
        if count == threshold || (response != "alert" && !simulated) {
            let detail = format!("{count} / {}s", window.as_secs());
            self.incident(guild, "Anti-raid", user, &detail, &outcome, simulated)
                .await?;
        }
        Ok(removed)
    }

    /// Every AutoMod rule with a flag saying whether this bot created it.
    pub async fn automod_rules(&self, guild: &str) -> Result<Vec<(Value, bool)>> {
        let me = self.discord.me().await?;
        Ok(self
            .discord
            .automod_rules(guild)
            .await?
            .into_iter()
            .map(|rule| {
                let ours = rule["creator_id"] == me["id"];
                (rule, ours)
            })
            .collect())
    }

    async fn require_manager(&self, guild: &str, actor: &str) -> Result<()> {
        let snapshot = Guild::load(self, guild).await?;
        snapshot.require_bot(perms::MANAGE_GUILD)?;
        if snapshot.require_member(self, actor).await?.manages_guild() {
            Ok(())
        } else {
            Err(crate::denied(
                "Manage Server is required.",
                "تحتاج صلاحية إدارة الخادم.",
            ))
        }
    }

    /// `trigger` is keyword, mention or spam.
    #[allow(clippy::too_many_arguments)]
    pub async fn create_automod_rule(
        &self,
        guild: &str,
        actor: &str,
        name: &str,
        trigger: &str,
        keywords: &str,
        mention_limit: i64,
        alert_channel: Option<&str>,
        exempt_roles: &[String],
    ) -> Result<()> {
        self.require_manager(guild, actor).await?;
        let name = text_in(name, 1, 100)?;
        let (trigger_type, metadata) = match trigger {
            "keyword" => {
                let words: Vec<&str> = keywords
                    .split([',', '\n'])
                    .map(str::trim)
                    .filter(|w| !w.is_empty())
                    .collect();
                if words.is_empty()
                    || words.len() > 1000
                    || words.iter().any(|w| w.chars().count() > 60)
                {
                    return Err(invalid(
                        "Enter 1 to 1000 keywords of at most 60 characters.",
                        "أدخل من 1 إلى 1000 كلمة بحد 60 حرفا.",
                    ));
                }
                (1, json!({"keyword_filter": words}))
            }
            "mention" if (1..=50).contains(&mention_limit) => {
                (5, json!({"mention_total_limit": mention_limit}))
            }
            "spam" => (3, json!({})),
            _ => {
                return Err(invalid(
                    "Choose a rule type and valid limit.",
                    "اختر نوع القاعدة وحدا صالحا.",
                ));
            }
        };
        let mut actions = vec![json!({"type": 1})];
        if let Some(channel) = alert_channel.filter(|c| !c.is_empty()) {
            let data = self.discord.channel(crate::snowflake(channel)?).await?;
            if data["guild_id"] != guild {
                return Err(Error::NotFound);
            }
            actions.push(json!({"type": 2, "metadata": {"channel_id": channel}}));
        }
        let body = json!({
            "name": name, "event_type": 1, "trigger_type": trigger_type, "trigger_metadata": metadata,
            "actions": actions, "enabled": true, "exempt_roles": exempt_roles,
        });
        self.discord
            .create_automod_rule(guild, body, &format!("Rule by {actor}"))
            .await?;
        self.audit(guild, actor, "automod.created", &name).await
    }

    /// Enable, disable or (`enabled` None) delete a rule this bot created.
    pub async fn change_automod_rule(
        &self,
        guild: &str,
        actor: &str,
        rule: &str,
        enabled: Option<bool>,
    ) -> Result<()> {
        self.require_manager(guild, actor).await?;
        let owned = self
            .automod_rules(guild)
            .await?
            .into_iter()
            .any(|(r, ours)| ours && r["id"] == rule);
        if !owned {
            return Err(crate::denied(
                "Only rules created by this bot can be changed here.",
                "يمكن تعديل قواعد هذا البوت فقط.",
            ));
        }
        let reason = format!("Changed by {actor}");
        match enabled {
            Some(enabled) => {
                self.discord
                    .update_automod_rule(guild, rule, json!({"enabled": enabled}), &reason)
                    .await?
            }
            None => {
                self.discord
                    .delete_automod_rule(guild, rule, &reason)
                    .await?
            }
        }
        self.audit(guild, actor, "automod.changed", rule).await
    }

    /// Plain-language problems that would stop protection from working.
    pub async fn diagnostics(&self, guild: &str) -> Result<Vec<String>> {
        let snapshot = Guild::load(self, guild).await?;
        let lang = self.lang(guild).await?;
        let mut problems: Vec<String> = snapshot
            .missing_bot_permissions()
            .into_iter()
            .map(|name| format!("{}: {name}", lang.t("Missing permission", "صلاحية ناقصة")))
            .collect();
        let above = snapshot
            .roles()
            .iter()
            .filter(|r| {
                r["position"]
                    .as_u64()
                    .is_some_and(|p| p >= snapshot.bot.position)
                    && r["permissions"]
                        .as_str()
                        .and_then(|p| p.parse::<u64>().ok())
                        .is_some_and(|p| p & perms::PRIVILEGED != 0)
                    && !snapshot.bot.roles.iter().any(|b| r["id"] == b.as_str())
            })
            .map(|r| str_of(r, "name"))
            .collect::<Vec<_>>();
        if !above.is_empty() {
            problems.push(format!(
                "{}: {}",
                lang.t(
                    "Privileged roles above the bot cannot be restrained",
                    "رتب ذات صلاحيات أعلى من البوت لا يمكن تقييدها"
                ),
                above.join(", ")
            ));
        }
        Ok(problems)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn windows_count_and_expire() {
        let w = Windows::default();
        let long = Duration::from_secs(60);
        assert_eq!(w.hit("k".into(), long, 1), (1, 1));
        assert_eq!(w.hit("k".into(), long, 2), (2, 1));
        assert_eq!(w.hit("k".into(), long, 1), (3, 2));
        std::thread::sleep(Duration::from_millis(5));
        assert_eq!(w.hit("k".into(), Duration::from_millis(1), 1), (1, 1));
    }
}
