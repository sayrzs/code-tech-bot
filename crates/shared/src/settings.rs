//! Per-guild module settings. One schema drives validation, the bot and the dashboard forms.
use crate::{App, Error, Result, Text, invalid, now, snowflake};
use serde_json::{Map, Value, json};
use std::{
    collections::HashMap,
    sync::{Arc, Mutex},
    time::{Duration, Instant},
};

#[derive(Clone, Copy)]
pub enum Kind {
    Toggle,
    Line(usize),
    Para(usize),
    Int(i64, i64),
    Color,
    Channel(&'static [u64]),
    Channels(&'static [u64]),
    Role,
    Roles,
    Users,
    Choice(&'static [(&'static str, Text)]),
}

pub struct Field {
    pub key: &'static str,
    pub label: Text,
    pub kind: Kind,
    /// JSON literal.
    pub default: &'static str,
}

pub struct Module {
    pub key: &'static str,
    pub title: Text,
    pub fields: &'static [Field],
}

macro_rules! t {
    ($en:literal, $ar:literal) => {
        Text::new($en, $ar)
    };
}
macro_rules! f {
    ($key:literal, $kind:expr, $default:literal, $en:literal, $ar:literal) => {
        Field {
            key: $key,
            kind: $kind,
            default: $default,
            label: t!($en, $ar),
        }
    };
}

use Kind::*;
const TEXT: &[u64] = &[0, 5];
const NONE: &str = "\"\"";

pub const MODULES: &[Module] = &[
    Module {
        key: "general",
        title: t!("General", "عام"),
        fields: &[f!(
            "language",
            Choice(&[
                ("en", t!("English", "الإنجليزية")),
                ("ar", t!("Arabic", "العربية"))
            ]),
            "\"en\"",
            "Bot language",
            "لغة البوت"
        )],
    },
    Module {
        key: "tickets",
        title: t!("Tickets", "التذاكر"),
        fields: &[f!(
            "enabled",
            Toggle,
            "true",
            "Accept new tickets",
            "قبول تذاكر جديدة"
        )],
    },
    Module {
        key: "moderation",
        title: t!("Moderation", "الإشراف"),
        fields: &[
            f!(
                "moderator_roles",
                Roles,
                "[]",
                "Moderator roles (warnings, reports, appeals)",
                "رتب المشرفين (التحذيرات والبلاغات والاستئنافات)"
            ),
            f!(
                "protected_roles",
                Roles,
                "[]",
                "Protected roles",
                "الرتب المحمية"
            ),
            f!(
                "notify_targets",
                Toggle,
                "true",
                "Message members about actions",
                "مراسلة الأعضاء بالإجراءات"
            ),
        ],
    },
    Module {
        key: "logging",
        title: t!("Logging", "السجلات"),
        fields: &[
            f!(
                "moderation_channel",
                Channel(TEXT),
                "\"\"",
                "Moderation log",
                "سجل الإشراف"
            ),
            f!(
                "support_channel",
                Channel(TEXT),
                "\"\"",
                "Support log",
                "سجل الدعم"
            ),
            f!(
                "protection_channel",
                Channel(TEXT),
                "\"\"",
                "Protection alerts",
                "تنبيهات الحماية"
            ),
            f!(
                "member_channel",
                Channel(TEXT),
                "\"\"",
                "Member joins and leaves",
                "دخول وخروج الأعضاء"
            ),
            f!(
                "redact_reasons",
                Toggle,
                "false",
                "Hide reasons in log channels",
                "إخفاء الأسباب في قنوات السجلات"
            ),
            f!(
                "retention_days",
                Int(1, 365),
                "90",
                "Keep protection events (days)",
                "مدة حفظ أحداث الحماية (أيام)"
            ),
        ],
    },
    Module {
        key: "protection",
        title: t!("Protection", "الحماية"),
        fields: &[
            f!(
                "antinuke_enabled",
                Toggle,
                "false",
                "Anti-nuke",
                "مكافحة التخريب"
            ),
            f!(
                "antiraid_enabled",
                Toggle,
                "false",
                "Anti-raid",
                "مكافحة الهجمات الجماعية"
            ),
            f!(
                "antispam_enabled",
                Toggle,
                "false",
                "Anti-spam and mention spam",
                "مكافحة الإزعاج والإشارات"
            ),
            f!(
                "simulate",
                Toggle,
                "true",
                "Simulation mode: log, never punish",
                "وضع المحاكاة: تسجيل دون عقوبة"
            ),
            f!(
                "response",
                Choice(&[
                    ("alert", t!("Alert only", "تنبيه فقط")),
                    ("strip", t!("Remove roles", "إزالة الرتب")),
                    ("kick", t!("Kick", "طرد")),
                    ("ban", t!("Ban", "حظر"))
                ]),
                "\"alert\"",
                "Anti-nuke response",
                "استجابة مكافحة التخريب"
            ),
            f!(
                "window_secs",
                Int(5, 600),
                "10",
                "Anti-nuke window (seconds)",
                "نافذة المراقبة (ثوان)"
            ),
            f!(
                "channel_delete_limit",
                Int(1, 50),
                "3",
                "Channel deletions",
                "حذف القنوات"
            ),
            f!(
                "channel_create_limit",
                Int(1, 50),
                "5",
                "Channel creations",
                "إنشاء القنوات"
            ),
            f!(
                "role_delete_limit",
                Int(1, 50),
                "2",
                "Role deletions",
                "حذف الرتب"
            ),
            f!(
                "role_create_limit",
                Int(1, 50),
                "5",
                "Role creations",
                "إنشاء الرتب"
            ),
            f!("ban_limit", Int(1, 50), "3", "Bans", "الحظر"),
            f!("kick_limit", Int(1, 50), "5", "Kicks", "الطرد"),
            f!(
                "webhook_limit",
                Int(1, 50),
                "2",
                "Webhook changes",
                "تغييرات الويب هوك"
            ),
            f!("bot_limit", Int(1, 50), "1", "Bots added", "إضافة البوتات"),
            f!(
                "trusted_users",
                Users,
                "[]",
                "Trusted user IDs",
                "معرفات المستخدمين الموثوقين"
            ),
            f!(
                "trusted_roles",
                Roles,
                "[]",
                "Trusted roles",
                "الرتب الموثوقة"
            ),
            f!(
                "raid_joins",
                Int(3, 200),
                "10",
                "Joins that signal a raid",
                "عدد الانضمامات الذي يعد هجوما"
            ),
            f!(
                "raid_window_secs",
                Int(5, 600),
                "30",
                "Raid window (seconds)",
                "نافذة الهجوم (ثوان)"
            ),
            f!(
                "raid_response",
                Choice(&[
                    ("alert", t!("Alert only", "تنبيه فقط")),
                    ("timeout", t!("Time out new joiners", "إسكات المنضمين")),
                    ("kick", t!("Kick new joiners", "طرد المنضمين"))
                ]),
                "\"alert\"",
                "Raid response",
                "الاستجابة للهجوم"
            ),
            f!(
                "spam_messages",
                Int(3, 50),
                "8",
                "Messages that count as spam",
                "عدد الرسائل الذي يعد إزعاجا"
            ),
            f!(
                "spam_window_secs",
                Int(2, 60),
                "6",
                "Spam window (seconds)",
                "نافذة الإزعاج (ثوان)"
            ),
            f!(
                "duplicate_limit",
                Int(2, 20),
                "4",
                "Repeated identical messages",
                "الرسائل المكررة"
            ),
            f!(
                "mention_limit",
                Int(2, 50),
                "5",
                "Mentions in one message",
                "الإشارات في رسالة واحدة"
            ),
            f!(
                "spam_timeout_minutes",
                Int(0, 1440),
                "10",
                "Spam timeout (minutes, 0 deletes only)",
                "مدة الإسكات (دقائق، 0 للحذف فقط)"
            ),
            f!(
                "exempt_channels",
                Channels(TEXT),
                "[]",
                "Channels exempt from anti-spam",
                "قنوات مستثناة"
            ),
        ],
    },
    Module {
        key: "welcome",
        title: t!("Welcome messages", "رسائل الترحيب"),
        fields: &[
            f!(
                "join_enabled",
                Toggle,
                "false",
                "Send a welcome message",
                "إرسال رسالة ترحيب"
            ),
            f!(
                "join_channel",
                Channel(TEXT),
                "\"\"",
                "Welcome channel",
                "قناة الترحيب"
            ),
            f!(
                "join_title",
                Line(100),
                "\"Welcome\"",
                "Welcome title",
                "عنوان الترحيب"
            ),
            f!(
                "join_message",
                Para(1500),
                "\"Welcome to {server}, {user}. You are member {count}.\"",
                "Welcome text ({user}, {server}, {count})",
                "نص الترحيب ({user}، {server}، {count})"
            ),
            f!(
                "leave_enabled",
                Toggle,
                "false",
                "Send a goodbye message",
                "إرسال رسالة وداع"
            ),
            f!(
                "leave_channel",
                Channel(TEXT),
                "\"\"",
                "Goodbye channel",
                "قناة الوداع"
            ),
            f!(
                "leave_message",
                Para(1500),
                "\"{user} left {server}.\"",
                "Goodbye text",
                "نص الوداع"
            ),
            f!("accent", Color, "3107669", "Accent color", "لون التمييز"),
        ],
    },
    Module {
        key: "roles",
        title: t!("Automatic roles", "الرتب التلقائية"),
        fields: &[f!(
            "auto_roles",
            Roles,
            "[]",
            "Roles given on join",
            "رتب تمنح عند الانضمام"
        )],
    },
    Module {
        key: "verification",
        title: t!("Verification", "التحقق"),
        fields: &[
            f!("enabled", Toggle, "false", "Verification", "التحقق"),
            f!("role", Role, "\"\"", "Verified role", "رتبة المتحقق"),
            f!(
                "remove_role",
                Role,
                "\"\"",
                "Role removed on success",
                "رتبة تزال بعد التحقق"
            ),
            f!(
                "channel",
                Channel(TEXT),
                "\"\"",
                "Verification channel",
                "قناة التحقق"
            ),
            f!(
                "title",
                Line(100),
                "\"Verification\"",
                "Card title",
                "عنوان البطاقة"
            ),
            f!(
                "message",
                Para(1500),
                "\"Press the button to get access.\"",
                "Card text",
                "نص البطاقة"
            ),
            f!("accent", Color, "3107669", "Accent color", "لون التمييز"),
        ],
    },
    Module {
        key: "levels",
        title: t!("Levels", "المستويات"),
        fields: &[
            f!(
                "enabled",
                Toggle,
                "false",
                "Earn XP from messages",
                "كسب النقاط من الرسائل"
            ),
            f!(
                "xp_min",
                Int(1, 500),
                "15",
                "Minimum XP per message",
                "أقل نقاط للرسالة"
            ),
            f!(
                "xp_max",
                Int(1, 500),
                "25",
                "Maximum XP per message",
                "أكثر نقاط للرسالة"
            ),
            f!(
                "cooldown_secs",
                Int(10, 3600),
                "60",
                "Cooldown between awards (seconds)",
                "الفاصل بين المنح (ثوان)"
            ),
            f!(
                "rate_percent",
                Int(10, 500),
                "100",
                "XP rate (percent)",
                "معدل النقاط (بالمئة)"
            ),
            f!(
                "excluded_channels",
                Channels(TEXT),
                "[]",
                "Excluded channels",
                "قنوات مستثناة"
            ),
            f!(
                "excluded_roles",
                Roles,
                "[]",
                "Excluded roles",
                "رتب مستثناة"
            ),
            f!(
                "announce",
                Toggle,
                "true",
                "Announce level ups",
                "إعلان الترقية"
            ),
            f!(
                "announce_channel",
                Channel(TEXT),
                "\"\"",
                "Announcement channel (empty: same channel)",
                "قناة الإعلان (فارغة: نفس القناة)"
            ),
            f!(
                "card_accent",
                Color,
                "3107669",
                "Rank card accent",
                "لون بطاقة الرتبة"
            ),
            f!(
                "card_background",
                Choice(&[
                    ("slate", t!("Slate", "رمادي")),
                    ("paper", t!("Paper", "ورقي")),
                    ("pine", t!("Pine", "أخضر داكن")),
                    ("custom", t!("Uploaded image", "صورة مرفوعة"))
                ]),
                "\"slate\"",
                "Rank card background",
                "خلفية بطاقة الرتبة"
            ),
        ],
    },
    Module {
        key: "suggestions",
        title: t!("Suggestions", "الاقتراحات"),
        fields: &[
            f!(
                "enabled",
                Toggle,
                "false",
                "Accept suggestions",
                "قبول الاقتراحات"
            ),
            f!(
                "channel",
                Channel(TEXT),
                "\"\"",
                "Suggestions channel",
                "قناة الاقتراحات"
            ),
            f!(
                "staff_roles",
                Roles,
                "[]",
                "Roles that decide",
                "رتب اتخاذ القرار"
            ),
        ],
    },
    Module {
        key: "giveaways",
        title: t!("Giveaways", "السحوبات"),
        fields: &[
            f!("enabled", Toggle, "true", "Giveaways", "السحوبات"),
            f!(
                "manager_roles",
                Roles,
                "[]",
                "Roles that run giveaways",
                "رتب إدارة السحوبات"
            ),
        ],
    },
    Module {
        key: "guide",
        title: t!("Server guide", "دليل الخادم"),
        fields: &[
            f!("title", Line(100), "\"Server guide\"", "Title", "العنوان"),
            f!(
                "body",
                Para(3000),
                "\"Read the rules and open a ticket if you need help.\"",
                "Body",
                "المحتوى"
            ),
            f!("accent", Color, "3107669", "Accent color", "لون التمييز"),
            f!(
                "support_channel",
                Channel(TEXT),
                "\"\"",
                "Support channel",
                "قناة الدعم"
            ),
        ],
    },
];

pub fn module(key: &str) -> Result<&'static Module> {
    MODULES.iter().find(|m| m.key == key).ok_or(Error::NotFound)
}

#[derive(Debug)]
pub struct Settings {
    pub data: Value,
    pub revision: i32,
}

impl Settings {
    pub fn on(&self, key: &str) -> bool {
        self.data[key].as_bool().unwrap_or(false)
    }
    pub fn int(&self, key: &str) -> i64 {
        self.data[key].as_i64().unwrap_or(0)
    }
    pub fn str(&self, key: &str) -> &str {
        self.data[key].as_str().unwrap_or_default()
    }
    pub fn id(&self, key: &str) -> Option<&str> {
        Some(self.str(key)).filter(|s| !s.is_empty())
    }
    pub fn list(&self, key: &str) -> Vec<String> {
        self.data[key]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(|v| v.as_str().map(str::to_owned))
            .collect()
    }
}

fn defaults(module: &Module) -> Map<String, Value> {
    module
        .fields
        .iter()
        .map(|f| {
            (
                f.key.to_owned(),
                serde_json::from_str(f.default).unwrap_or_else(|_| json!(NONE)),
            )
        })
        .collect()
}

/// Turn untrusted text values, as a form or modal delivers them, into the field's JSON type.
pub fn parse(field: &Field, values: &[String]) -> Result<Value> {
    let first = values.first().map_or("", |s| s.trim());
    let bad = || Error::Invalid(field.label);
    let ids = |max: usize| -> Result<Value> {
        let ids: Vec<&str> = values
            .iter()
            .flat_map(|v| v.split([',', ' ', '\n', '\r']))
            .filter(|v| !v.is_empty())
            .collect();
        if ids.len() > max {
            return Err(bad());
        }
        for id in &ids {
            snowflake(id).map_err(|_| bad())?;
        }
        Ok(json!(ids))
    };
    Ok(match field.kind {
        Toggle => json!(matches!(first, "on" | "true" | "1")),
        Line(max) | Para(max) => {
            if first.chars().count() > max || (first.is_empty() && !field.key.ends_with("message"))
            {
                return Err(bad());
            }
            json!(first.replace("\r\n", "\n"))
        }
        Int(min, max) => {
            let n: i64 = first.parse().map_err(|_| bad())?;
            if !(min..=max).contains(&n) {
                return Err(bad());
            }
            json!(n)
        }
        Color => {
            let n = u32::from_str_radix(first.trim_start_matches('#'), 16).map_err(|_| bad())?;
            if n > 0xff_ffff {
                return Err(bad());
            }
            json!(n)
        }
        Channel(_) | Role => {
            if first.is_empty() {
                json!("")
            } else {
                json!(snowflake(first).map_err(|_| bad())?)
            }
        }
        Channels(_) | Roles => ids(50)?,
        Users => ids(100)?,
        Choice(options) => {
            if !options.iter().any(|(v, _)| *v == first) {
                return Err(bad());
            }
            json!(first)
        }
    })
}

#[derive(Clone, Default)]
pub struct Store(Arc<Mutex<HashMap<(String, String), (Instant, Arc<Settings>)>>>);

const TTL: Duration = Duration::from_secs(30);

impl Store {
    fn map(
        &self,
    ) -> std::sync::MutexGuard<'_, HashMap<(String, String), (Instant, Arc<Settings>)>> {
        self.0.lock().unwrap_or_else(|e| e.into_inner())
    }
    pub fn invalidate(&self, guild: &str, module: &str) {
        self.map().remove(&(guild.to_owned(), module.to_owned()));
    }
}

impl App {
    pub async fn settings(&self, guild: &str, key: &str) -> Result<Arc<Settings>> {
        let cache_key = (guild.to_owned(), key.to_owned());
        if let Some((at, value)) = self.settings.map().get(&cache_key)
            && at.elapsed() < TTL
        {
            return Ok(value.clone());
        }
        let row: Option<(Value, i32)> =
            sqlx::query_as("SELECT data, revision FROM settings WHERE guild_id=$1 AND module=$2")
                .bind(guild)
                .bind(key)
                .fetch_optional(&self.db)
                .await?;
        let mut data = defaults(module(key)?);
        let revision = match row {
            Some((Value::Object(stored), revision)) => {
                data.extend(stored);
                revision
            }
            _ => 0,
        };
        let value = Arc::new(Settings {
            data: data.into(),
            revision,
        });
        let mut map = self.settings.map();
        if map.len() >= 20_000 {
            map.retain(|_, (at, _)| at.elapsed() < TTL);
        }
        map.insert(cache_key, (Instant::now(), value.clone()));
        Ok(value)
    }

    pub async fn lang(&self, guild: &str) -> Result<crate::Lang> {
        Ok(crate::Lang::parse(
            self.settings(guild, "general").await?.str("language"),
        ))
    }

    /// Reject references to channels and roles that are not part of this guild.
    async fn check_references(
        &self,
        guild: &str,
        module: &Module,
        patch: &Map<String, Value>,
    ) -> Result<()> {
        let mut channels = None;
        let mut snapshot = None;
        for field in module.fields {
            let Some(value) = patch.get(field.key) else {
                continue;
            };
            let ids: Vec<&str> = match value {
                Value::String(s) if !s.is_empty() => vec![s],
                Value::Array(a) => a.iter().filter_map(Value::as_str).collect(),
                _ => continue,
            };
            match field.kind {
                Channel(types) | Channels(types) => {
                    if channels.is_none() {
                        channels = Some(self.discord.channels(guild).await?);
                    }
                    let known = channels.as_deref().unwrap_or_default();
                    if !ids.iter().all(|id| {
                        known.iter().any(|c| {
                            c["id"] == *id && c["type"].as_u64().is_some_and(|t| types.contains(&t))
                        })
                    }) {
                        return Err(Error::Invalid(field.label));
                    }
                }
                Role | Roles => {
                    if snapshot.is_none() {
                        snapshot = Some(crate::perms::Guild::load(self, guild).await?);
                    }
                    let Some(g) = snapshot.as_ref() else { continue };
                    for id in ids {
                        if g.role(id).is_none() || id == guild {
                            return Err(Error::Invalid(field.label));
                        }
                        // Roles the bot hands out must be harmless and below it.
                        if module.key == "roles"
                            || (module.key == "verification" && field.key == "role")
                        {
                            g.check_assignable(id)?;
                        }
                    }
                }
                _ => {}
            }
        }
        Ok(())
    }

    /// Apply a partial update if nobody else has written since `expected`.
    pub async fn save_settings(
        &self,
        guild: &str,
        key: &str,
        patch: Map<String, Value>,
        expected: i32,
        actor: &str,
    ) -> Result<i32> {
        let spec = module(key)?;
        if patch
            .keys()
            .any(|k| !spec.fields.iter().any(|f| f.key == k))
        {
            return Err(invalid("Unknown setting.", "إعداد غير معروف."));
        }
        self.check_references(guild, spec, &patch).await?;
        let mut tx = self.db.begin().await?;
        sqlx::query("SELECT pg_advisory_xact_lock(hashtextextended($1, 0))")
            .bind(format!("settings:{guild}:{key}"))
            .execute(&mut *tx)
            .await?;
        let row: Option<(Value, i32)> =
            sqlx::query_as("SELECT data, revision FROM settings WHERE guild_id=$1 AND module=$2")
                .bind(guild)
                .bind(key)
                .fetch_optional(&mut *tx)
                .await?;
        let (mut data, revision) = match row {
            Some((Value::Object(data), revision)) => (data, revision),
            _ => (Map::new(), 0),
        };
        if revision != expected {
            return Err(Error::Conflict);
        }
        let mut before = Map::new();
        let mut after = Map::new();
        let base = defaults(spec);
        for (name, value) in patch {
            let old = data
                .get(&name)
                .or_else(|| base.get(&name))
                .cloned()
                .unwrap_or_default();
            if old != value {
                before.insert(name.clone(), old);
                after.insert(name.clone(), value.clone());
                data.insert(name, value);
            }
        }
        if after.is_empty() {
            return Ok(revision);
        }
        if key == "levels" {
            let get = |k: &str| data.get(k).or_else(|| base.get(k)).and_then(Value::as_i64);
            if get("xp_min") > get("xp_max") {
                return Err(invalid(
                    "Minimum XP cannot exceed maximum XP.",
                    "أقل نقاط لا يمكن أن تتجاوز أكثرها.",
                ));
            }
        }
        let next = revision + 1;
        sqlx::query(
            "INSERT INTO settings VALUES ($1,$2,$3,$4)
             ON CONFLICT (guild_id, module) DO UPDATE SET data=$3, revision=$4",
        )
        .bind(guild)
        .bind(key)
        .bind(Value::Object(data))
        .bind(next)
        .execute(&mut *tx)
        .await?;
        sqlx::query(
            "INSERT INTO config_history (guild_id, module, revision, actor_id, before, after, at)
             VALUES ($1,$2,$3,$4,$5,$6,$7)",
        )
        .bind(guild)
        .bind(key)
        .bind(next)
        .bind(actor)
        .bind(Value::Object(before))
        .bind(Value::Object(after))
        .bind(now())
        .execute(&mut *tx)
        .await?;
        sqlx::query("SELECT pg_notify('settings', $1)")
            .bind(format!("{guild}:{key}"))
            .execute(&mut *tx)
            .await?;
        tx.commit().await?;
        self.settings.invalidate(guild, key);
        Ok(next)
    }

    /// Save one change at whatever revision is current, for single-toggle bot controls.
    pub async fn set_setting(
        &self,
        guild: &str,
        module: &str,
        field: &str,
        value: Value,
        actor: &str,
    ) -> Result<()> {
        self.settings.invalidate(guild, module);
        let revision = self.settings(guild, module).await?.revision;
        let patch = Map::from_iter([(field.to_owned(), value)]);
        self.save_settings(guild, module, patch, revision, actor)
            .await
            .map(|_| ())
    }

    /// Drop cached settings as soon as any process writes them.
    pub async fn watch_settings(&self) -> Result<()> {
        let mut listener = sqlx::postgres::PgListener::connect_with(&self.db).await?;
        listener.listen("settings").await?;
        loop {
            let note = listener.recv().await?;
            if let Some((guild, module)) = note.payload().split_once(':') {
                self.settings.invalidate(guild, module);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_default_is_valid_json_of_the_right_type() {
        for module in MODULES {
            for field in module.fields {
                let value: Value = serde_json::from_str(field.default).unwrap();
                let fits = match field.kind {
                    Toggle => value.is_boolean(),
                    Int(min, max) => value.as_i64().is_some_and(|n| (min..=max).contains(&n)),
                    Color => value.is_u64(),
                    Channels(_) | Roles | Users => value.is_array(),
                    _ => value.is_string(),
                };
                assert!(fits, "{}.{}", module.key, field.key);
            }
        }
    }

    #[test]
    fn untrusted_values_are_checked() {
        let find = |m: &str, k: &str| {
            module(m)
                .unwrap()
                .fields
                .iter()
                .find(|f| f.key == k)
                .unwrap()
        };
        let one = |v: &str| vec![v.to_owned()];
        assert!(parse(find("protection", "window_secs"), &one("4")).is_err());
        assert!(parse(find("protection", "response"), &one("delete")).is_err());
        assert!(parse(find("protection", "trusted_users"), &one("12, nope")).is_err());
        assert_eq!(
            parse(find("guide", "accent"), &one("#000000")).unwrap(),
            json!(0)
        );
        assert!(parse(find("guide", "title"), &one("")).is_err());
        assert_eq!(
            parse(find("welcome", "join_enabled"), &[]).unwrap(),
            json!(false)
        );
    }
}
