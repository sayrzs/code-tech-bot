//! Sanctions, cases, confirmations, reports and appeals. Permissions are rechecked at execution.
use crate::{
    App, Error, Result, Text, denied, invalid, iso8601, now,
    perms::{self, Guild, Member},
    str_of, text_in,
};
use cordforge::components as ui;
use serde_json::{Value, json};

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Kind {
    Warn,
    Unwarn,
    Timeout,
    Untimeout,
    Kick,
    Ban,
    Unban,
}

impl Kind {
    pub fn code(self) -> &'static str {
        match self {
            Self::Warn => "warn",
            Self::Unwarn => "unwarn",
            Self::Timeout => "timeout",
            Self::Untimeout => "untimeout",
            Self::Kick => "kick",
            Self::Ban => "ban",
            Self::Unban => "unban",
        }
    }
    pub fn parse(code: &str) -> Option<Self> {
        [
            Self::Warn,
            Self::Unwarn,
            Self::Timeout,
            Self::Untimeout,
            Self::Kick,
            Self::Ban,
            Self::Unban,
        ]
        .into_iter()
        .find(|k| k.code() == code)
    }
    pub fn past(self) -> Text {
        match self {
            Self::Warn => Text::new("Warned", "تم التحذير"),
            Self::Unwarn => Text::new("Warning removed", "أزيل التحذير"),
            Self::Timeout => Text::new("Timed out", "تم الإسكات"),
            Self::Untimeout => Text::new("Timeout removed", "رفع الإسكات"),
            Self::Kick => Text::new("Kicked", "تم الطرد"),
            Self::Ban => Text::new("Banned", "تم الحظر"),
            Self::Unban => Text::new("Unbanned", "رفع الحظر"),
        }
    }
    fn permission(self) -> Option<u64> {
        match self {
            Self::Warn | Self::Unwarn => None,
            Self::Timeout | Self::Untimeout => Some(perms::MODERATE_MEMBERS),
            Self::Kick => Some(perms::KICK_MEMBERS),
            Self::Ban | Self::Unban => Some(perms::BAN_MEMBERS),
        }
    }
}

#[derive(sqlx::FromRow, Clone, Debug)]
pub struct Case {
    pub id: i64,
    pub guild_id: String,
    pub number: i64,
    pub public_ref: String,
    pub kind: String,
    pub actor_id: String,
    pub target_id: String,
    pub reason: String,
    pub status: String,
    pub created_at: i64,
    pub expires_at: Option<i64>,
    pub linked_case: Option<i64>,
    pub notified: bool,
    pub outcome: String,
}

pub struct Sanction {
    pub kind: Kind,
    pub target: String,
    pub reason: String,
    /// Timeout length in seconds, or seconds of message history removed by a ban.
    pub seconds: i64,
}

#[derive(sqlx::FromRow, Debug)]
pub struct Report {
    pub id: i64,
    pub number: i64,
    pub reporter_id: String,
    pub target_id: String,
    pub reason: String,
    pub evidence: String,
    pub status: String,
    pub assignee_id: Option<String>,
    pub notes: String,
    pub created_at: i64,
    pub revision: i32,
}

#[derive(sqlx::FromRow, Debug)]
pub struct Appeal {
    pub id: i64,
    pub guild_id: String,
    pub case_number: i64,
    pub case_kind: String,
    pub user_id: String,
    pub statement: String,
    pub status: String,
    pub assignee_id: Option<String>,
    pub notes: String,
    pub decision: String,
    pub created_at: i64,
    pub revision: i32,
}

/// The explicit moderator policy: a configured role, or server management.
pub async fn is_moderator(app: &App, guild: &str, member: &Member) -> Result<bool> {
    Ok(member.manages_guild()
        || member.in_any(
            &app.settings(guild, "moderation")
                .await?
                .list("moderator_roles"),
        ))
}

pub async fn require_moderator(app: &App, guild: &str, member: &Member) -> Result<()> {
    if is_moderator(app, guild, member).await? {
        Ok(())
    } else {
        Err(denied(
            "You are not a moderator on this server.",
            "لست مشرفا في هذا الخادم.",
        ))
    }
}

fn missing_permission() -> Error {
    denied(
        "You lack the Discord permission for that action.",
        "لا تملك صلاحية ديسكورد لهذا الإجراء.",
    )
}

fn random_ref() -> String {
    format!("{:020x}", rand::random::<u128>() >> 48)
}

impl App {
    /// Every check for a sanction. Run when asked and again immediately before acting.
    pub async fn authorize_sanction(
        &self,
        guild: &Guild,
        actor: &str,
        action: &Sanction,
    ) -> Result<()> {
        let actor = guild.require_member(self, actor).await?;
        if let Some(permission) = action.kind.permission() {
            if !actor.has(permission) {
                return Err(missing_permission());
            }
            guild.require_bot(permission)?;
        } else {
            require_moderator(self, &guild.id, &actor).await?;
        }
        if action.kind == Kind::Unban {
            if !self.discord.is_banned(&guild.id, &action.target).await? {
                return Err(denied(
                    "That user is not banned.",
                    "هذا المستخدم غير محظور.",
                ));
            }
            return Ok(());
        }
        if matches!(action.kind, Kind::Timeout) && !(60..=28 * 86_400).contains(&action.seconds) {
            return Err(invalid(
                "A timeout lasts from 1 minute to 28 days.",
                "مدة الإسكات من دقيقة إلى 28 يوما.",
            ));
        }
        let protected = self
            .settings(&guild.id, "moderation")
            .await?
            .list("protected_roles");
        match guild.member(self, &action.target).await? {
            Some(target) => {
                if action.kind == Kind::Timeout && target.has(perms::ADMINISTRATOR) {
                    return Err(denied(
                        "Administrators cannot be timed out.",
                        "لا يمكن إسكات المسؤولين.",
                    ));
                }
                guild.check_hierarchy(&actor, &target, &protected)
            }
            // Only bans and warnings make sense for someone who already left.
            None if matches!(action.kind, Kind::Ban | Kind::Warn | Kind::Unwarn) => {
                if guild.data["owner_id"] == action.target.as_str() || action.target == actor.id {
                    return Err(denied("That user is protected.", "هذا المستخدم محمي."));
                }
                Ok(())
            }
            None => Err(denied(
                "That user is not a member of this server.",
                "هذا المستخدم ليس عضوا في الخادم.",
            )),
        }
    }

    #[allow(clippy::too_many_arguments)]
    async fn insert_case(
        &self,
        guild: &str,
        kind: &str,
        actor: &str,
        target: &str,
        reason: &str,
        expires: Option<i64>,
        linked: Option<i64>,
    ) -> Result<Case> {
        let number = self.next_number(guild, "case").await?;
        Ok(sqlx::query_as(
            "INSERT INTO cases (guild_id, number, public_ref, kind, actor_id, target_id, reason, status, created_at, expires_at, linked_case)
             VALUES ($1,$2,$3,$4,$5,$6,$7,'pending',$8,$9,$10) RETURNING *",
        )
        .bind(guild)
        .bind(number)
        .bind(random_ref())
        .bind(kind)
        .bind(actor)
        .bind(target)
        .bind(reason)
        .bind(now())
        .bind(expires)
        .bind(linked)
        .fetch_one(&self.db)
        .await?)
    }

    pub async fn case(&self, guild: &str, number: i64) -> Result<Case> {
        sqlx::query_as("SELECT * FROM cases WHERE guild_id=$1 AND number=$2")
            .bind(guild)
            .bind(number)
            .fetch_optional(&self.db)
            .await?
            .ok_or(Error::NotFound)
    }

    pub async fn cases(
        &self,
        guild: &str,
        target: Option<&str>,
        kind: Option<&str>,
        limit: i64,
    ) -> Result<Vec<Case>> {
        Ok(sqlx::query_as(
            "SELECT * FROM cases WHERE guild_id=$1 AND ($2::text IS NULL OR target_id=$2)
             AND ($3::text IS NULL OR kind=$3) ORDER BY id DESC LIMIT $4",
        )
        .bind(guild)
        .bind(target)
        .bind(kind)
        .bind(limit)
        .fetch_all(&self.db)
        .await?)
    }

    fn case_card(
        &self,
        guild_name: &str,
        case: &Case,
        kind: Kind,
        lang: crate::Lang,
    ) -> Result<Value> {
        let mut body = format!(
            "## {} · {guild_name}\n{}: {}\n{}: {}",
            kind.past().get(lang),
            lang.t("Case", "القضية"),
            case.number,
            lang.t("Reason", "السبب"),
            case.reason
        );
        if matches!(kind, Kind::Warn | Kind::Timeout | Kind::Kick | Kind::Ban) {
            body.push_str(&format!(
                "\n{} {}/appeals?ref={}",
                lang.t("Appeal at", "قدم استئنافا على"),
                self.dashboard_url,
                case.public_ref
            ));
        }
        Ok(ui::message(vec![ui::container(
            vec![ui::text(&body)],
            None,
        )])?)
    }

    /// DM the target. A closed DM is recorded and never causes the action to be repeated.
    async fn notify(&self, guild: &Guild, case: &Case, kind: Kind) -> Result<()> {
        if !self
            .settings(&guild.id, "moderation")
            .await?
            .on("notify_targets")
        {
            return Ok(());
        }
        let lang = self.lang(&guild.id).await?;
        match self
            .discord
            .dm(
                &case.target_id,
                self.case_card(guild.name(), case, kind, lang)?,
            )
            .await
        {
            Ok(()) => {
                sqlx::query("UPDATE cases SET notified=true WHERE id=$1")
                    .bind(case.id)
                    .execute(&self.db)
                    .await?;
            }
            Err(error) => tracing::info!(guild = guild.id, %error, "direct message not delivered"),
        }
        Ok(())
    }

    pub async fn sanction(
        &self,
        guild_id: &str,
        actor: &str,
        action: Sanction,
        key: &str,
    ) -> Result<Case> {
        let reason = text_in(&action.reason, 1, 500)?;
        crate::snowflake(&action.target)?;
        let guild = Guild::load(self, guild_id).await?;
        self.authorize_sanction(&guild, actor, &action).await?;
        if !self.once(&format!("sanction:{key}")).await? {
            return Err(denied(
                "That request was already handled.",
                "تمت معالجة هذا الطلب من قبل.",
            ));
        }
        let expires = (action.kind == Kind::Timeout).then(|| now() + action.seconds);
        let mut case = self
            .insert_case(
                guild_id,
                action.kind.code(),
                actor,
                &action.target,
                &reason,
                expires,
                None,
            )
            .await?;
        let audit_reason = format!("Case {} by {actor}", case.number);
        let target = action.target.as_str();
        // A removed member can no longer be messaged, so tell them first.
        let removes = matches!(action.kind, Kind::Kick | Kind::Ban);
        if removes {
            self.notify(&guild, &case, action.kind).await?;
        }
        let outcome = match action.kind {
            Kind::Warn | Kind::Unwarn => Ok(()),
            Kind::Timeout => {
                let body =
                    json!({"communication_disabled_until": iso8601(expires.unwrap_or_default())});
                self.discord
                    .update_member(guild_id, target, body, &audit_reason)
                    .await
            }
            Kind::Untimeout => {
                self.discord
                    .update_member(
                        guild_id,
                        target,
                        json!({"communication_disabled_until": null}),
                        &audit_reason,
                    )
                    .await
            }
            Kind::Kick => self.discord.kick(guild_id, target, &audit_reason).await,
            Kind::Ban => {
                self.discord
                    .ban(
                        guild_id,
                        target,
                        action.seconds.clamp(0, 604_800) as u32,
                        &audit_reason,
                    )
                    .await
            }
            Kind::Unban => self.discord.unban(guild_id, target, &audit_reason).await,
        };
        let (status, detail) = match &outcome {
            Ok(()) => ("succeeded", String::new()),
            Err(Error::Discord(
                e @ (cordforge::Error::Disconnected | cordforge::Error::Http(_)),
            )) => {
                if self
                    .sanction_applied(guild_id, target, action.kind)
                    .await
                    .unwrap_or(false)
                {
                    ("succeeded", "confirmed after a lost response".to_owned())
                } else {
                    ("uncertain", e.to_string())
                }
            }
            Err(e) => ("failed", e.to_string()),
        };
        self.set_case(&mut case, status, &detail).await?;
        match status {
            "failed" => return Err(outcome.err().unwrap_or(Error::Conflict)),
            "succeeded" if !removes => self.notify(&guild, &case, action.kind).await?,
            _ => {}
        }
        self.moderation_log(guild_id, &case).await;
        Ok(case)
    }

    async fn sanction_applied(&self, guild: &str, target: &str, kind: Kind) -> Result<bool> {
        Ok(match kind {
            Kind::Ban => self.discord.is_banned(guild, target).await?,
            Kind::Unban => !self.discord.is_banned(guild, target).await?,
            Kind::Kick => self.discord.member(guild, target).await?.is_none(),
            Kind::Timeout | Kind::Untimeout => {
                let until = self
                    .discord
                    .member(guild, target)
                    .await?
                    .map(|m| m["communication_disabled_until"].clone());
                until.is_some_and(|u| u.is_string() == (kind == Kind::Timeout))
            }
            Kind::Warn | Kind::Unwarn => true,
        })
    }

    async fn set_case(&self, case: &mut Case, status: &str, outcome: &str) -> Result<()> {
        sqlx::query("UPDATE cases SET status=$2, outcome=$3 WHERE id=$1")
            .bind(case.id)
            .bind(status)
            .bind(outcome)
            .execute(&self.db)
            .await?;
        case.status = status.to_owned();
        case.outcome = outcome.to_owned();
        Ok(())
    }

    /// Reverse a warning as a linked case; history is kept.
    pub async fn unwarn(
        &self,
        guild: &str,
        actor: &str,
        number: i64,
        reason: &str,
    ) -> Result<Case> {
        let original = self.case(guild, number).await?;
        let snapshot = Guild::load(self, guild).await?;
        let action = Sanction {
            kind: Kind::Unwarn,
            target: original.target_id.clone(),
            reason: reason.into(),
            seconds: 0,
        };
        let reason = text_in(reason, 1, 500)?;
        self.authorize_sanction(&snapshot, actor, &action).await?;
        let revoked = sqlx::query(
            "UPDATE cases SET status='revoked' WHERE id=$1 AND kind='warn' AND status='succeeded'",
        )
        .bind(original.id)
        .execute(&self.db)
        .await?;
        if revoked.rows_affected() == 0 {
            return Err(denied(
                "That case is not an active warning.",
                "هذه القضية ليست تحذيرا فعالا.",
            ));
        }
        let mut case = self
            .insert_case(
                guild,
                "unwarn",
                actor,
                &original.target_id,
                &reason,
                None,
                Some(original.number),
            )
            .await?;
        self.set_case(&mut case, "succeeded", "").await?;
        self.moderation_log(guild, &case).await;
        Ok(case)
    }

    /// Record a channel action or an automated response as a completed case.
    pub async fn record_case(
        &self,
        guild: &str,
        kind: &str,
        actor: &str,
        target: &str,
        reason: &str,
    ) -> Result<Case> {
        let mut case = self
            .insert_case(guild, kind, actor, target, reason, None, None)
            .await?;
        self.set_case(&mut case, "succeeded", "").await?;
        self.moderation_log(guild, &case).await;
        Ok(case)
    }

    async fn moderation_log(&self, guild: &str, case: &Case) {
        let result: Result<()> = async {
            let logging = self.settings(guild, "logging").await?;
            let Some(channel) = logging.id("moderation_channel") else {
                return Ok(());
            };
            let lang = self.lang(guild).await?;
            let target = match case.kind.as_str() {
                "purge" | "lock" | "unlock" | "slowmode" => format!("<#{}>", case.target_id),
                _ => format!("<@{}>", case.target_id),
            };
            let reason = if logging.on("redact_reasons") {
                lang.t("hidden", "مخفي")
            } else {
                &case.reason
            };
            let line = format!(
                "**{} {}** · {} · {target}\n{}: <@{}> · {}: {reason}",
                lang.t("Case", "قضية"),
                case.number,
                case.kind,
                lang.t("By", "بواسطة"),
                case.actor_id,
                lang.t("Reason", "السبب"),
            );
            self.discord
                .send(channel, ui::message(vec![ui::text(&line)])?, vec![])
                .await?;
            Ok(())
        }
        .await;
        if let Err(error) = result {
            tracing::warn!(%guild, %error, "moderation log not delivered");
        }
    }

    // Confirmations: single use, bound to one actor, expiring.

    pub async fn confirm_later(&self, guild: &str, actor: &str, action: Value) -> Result<String> {
        let id = format!("{:032x}", rand::random::<u128>());
        sqlx::query("INSERT INTO confirmations VALUES ($1,$2,$3,$4,$5)")
            .bind(&id)
            .bind(guild)
            .bind(actor)
            .bind(action)
            .bind(now() + 120)
            .execute(&self.db)
            .await?;
        Ok(id)
    }

    pub async fn take_confirmation(&self, id: &str, guild: &str, actor: &str) -> Result<Value> {
        sqlx::query_scalar(
            "DELETE FROM confirmations WHERE id=$1 AND guild_id=$2 AND actor_id=$3 AND expires_at > $4 RETURNING action",
        )
        .bind(id)
        .bind(guild)
        .bind(actor)
        .bind(now())
        .fetch_optional(&self.db)
        .await?
        .ok_or_else(|| denied("That confirmation expired or was already used.", "انتهت صلاحية التأكيد أو استخدم من قبل."))
    }

    // Channel actions.

    async fn channel_actor(
        &self,
        guild_id: &str,
        actor: &str,
        channel: &str,
        permission: u64,
    ) -> Result<(Guild, Value)> {
        let guild = Guild::load(self, guild_id).await?;
        let member = guild.require_member(self, actor).await?;
        let data = self.discord.channel(channel).await?;
        if data["guild_id"] != guild_id {
            return Err(Error::NotFound);
        }
        if guild.channel_permissions(&member, &data) & permission != permission {
            return Err(missing_permission());
        }
        if guild.channel_permissions(&guild.bot, &data) & permission != permission {
            return Err(denied(
                "The bot lacks permission in that channel.",
                "البوت لا يملك الصلاحية في تلك القناة.",
            ));
        }
        Ok((guild, data))
    }

    /// Choose the messages to delete now, so later messages are never swept up.
    pub async fn purge_preview(
        &self,
        guild: &str,
        actor: &str,
        channel: &str,
        count: i64,
        from: Option<&str>,
    ) -> Result<Vec<String>> {
        if !(1..=100).contains(&count) {
            return Err(invalid(
                "Choose 1 to 100 messages.",
                "اختر من 1 إلى 100 رسالة.",
            ));
        }
        let needed = perms::VIEW_CHANNEL | perms::READ_MESSAGE_HISTORY | perms::MANAGE_MESSAGES;
        self.channel_actor(guild, actor, channel, needed).await?;
        // Bulk deletion refuses messages older than two weeks.
        let oldest = ((now() - 14 * 86_400 + 60) * 1000 - 1_420_070_400_000) as u64;
        let ids: Vec<String> = self
            .discord
            .messages(channel, None)
            .await?
            .iter()
            .filter(|m| m["pinned"] != true)
            .filter(|m| from.is_none_or(|user| m["author"]["id"] == user))
            .filter_map(|m| m["id"].as_str())
            .filter(|id| {
                id.parse::<u64>()
                    .is_ok_and(|n| n >> 22 >= oldest || n < 1 << 22)
            })
            .take(count as usize)
            .map(str::to_owned)
            .collect();
        if ids.is_empty() {
            return Err(invalid(
                "No messages are eligible for deletion.",
                "لا توجد رسائل قابلة للحذف.",
            ));
        }
        Ok(ids)
    }

    pub async fn purge(
        &self,
        guild: &str,
        actor: &str,
        channel: &str,
        ids: &[String],
        reason: &str,
    ) -> Result<Case> {
        let needed = perms::VIEW_CHANNEL | perms::READ_MESSAGE_HISTORY | perms::MANAGE_MESSAGES;
        self.channel_actor(guild, actor, channel, needed).await?;
        self.discord
            .delete_messages(channel, ids, &format!("Purge by {actor}"))
            .await?;
        let summary = format!("{} ({} messages)", text_in(reason, 1, 400)?, ids.len());
        self.record_case(guild, "purge", actor, channel, &summary)
            .await
    }

    pub async fn lock_channel(
        &self,
        guild: &str,
        actor: &str,
        channel: &str,
        reason: &str,
    ) -> Result<Case> {
        let reason = text_in(reason, 1, 500)?;
        let needed = perms::VIEW_CHANNEL | perms::MANAGE_ROLES;
        let (_, data) = self.channel_actor(guild, actor, channel, needed).await?;
        let previous = data["permission_overwrites"]
            .as_array()
            .and_then(|l| l.iter().find(|o| o["id"] == guild));
        let bit = |key: &str| {
            previous
                .and_then(|o| o[key].as_str())
                .and_then(|v| v.parse::<u64>().ok())
                .unwrap_or(0)
        };
        let (allow, deny) = (bit("allow"), bit("deny"));
        let locked = perms::SEND_MESSAGES | perms::SEND_MESSAGES_IN_THREADS;
        let stored =
            sqlx::query("INSERT INTO lock_state VALUES ($1,$2,$3,$4,$5) ON CONFLICT DO NOTHING")
                .bind(guild)
                .bind(channel)
                .bind(previous.is_some())
                .bind(allow as i64)
                .bind(deny as i64)
                .execute(&self.db)
                .await?;
        if stored.rows_affected() == 0 {
            return Err(denied(
                "That channel is already locked.",
                "القناة مقفلة بالفعل.",
            ));
        }
        let body = json!({"type":0, "allow": (allow & !locked).to_string(), "deny": (deny | locked).to_string()});
        if let Err(error) = self
            .discord
            .set_overwrite(channel, guild, body, &format!("Lock by {actor}"))
            .await
        {
            sqlx::query("DELETE FROM lock_state WHERE guild_id=$1 AND channel_id=$2")
                .bind(guild)
                .bind(channel)
                .execute(&self.db)
                .await?;
            return Err(error);
        }
        self.record_case(guild, "lock", actor, channel, &reason)
            .await
    }

    /// Restore only the bits the lock changed. Returns true if an admin edited them in between.
    pub async fn unlock_channel(
        &self,
        guild: &str,
        actor: &str,
        channel: &str,
        reason: &str,
    ) -> Result<(Case, bool)> {
        let reason = text_in(reason, 1, 500)?;
        let needed = perms::VIEW_CHANNEL | perms::MANAGE_ROLES;
        let (_, data) = self.channel_actor(guild, actor, channel, needed).await?;
        let (had, old_allow, old_deny): (bool, i64, i64) = sqlx::query_as(
            "SELECT had_overwrite, prev_allow, prev_deny FROM lock_state WHERE guild_id=$1 AND channel_id=$2",
        )
        .bind(guild)
        .bind(channel)
        .fetch_optional(&self.db)
        .await?
        .ok_or_else(|| denied("That channel was not locked by this bot.", "لم يقفل البوت هذه القناة."))?;
        let current = data["permission_overwrites"]
            .as_array()
            .and_then(|l| l.iter().find(|o| o["id"] == guild));
        let bit = |key: &str| {
            current
                .and_then(|o| o[key].as_str())
                .and_then(|v| v.parse::<u64>().ok())
                .unwrap_or(0)
        };
        let locked = perms::SEND_MESSAGES | perms::SEND_MESSAGES_IN_THREADS;
        let (allow, deny) = (bit("allow"), bit("deny"));
        let changed = deny & locked != locked || allow & locked != 0;
        let allow = allow & !locked | old_allow as u64 & locked;
        let deny = deny & !locked | old_deny as u64 & locked;
        let audit = format!("Unlock by {actor}");
        if !had && allow == 0 && deny == 0 {
            self.discord
                .delete_overwrite(channel, guild, &audit)
                .await?;
        } else {
            let body = json!({"type":0, "allow": allow.to_string(), "deny": deny.to_string()});
            self.discord
                .set_overwrite(channel, guild, body, &audit)
                .await?;
        }
        sqlx::query("DELETE FROM lock_state WHERE guild_id=$1 AND channel_id=$2")
            .bind(guild)
            .bind(channel)
            .execute(&self.db)
            .await?;
        Ok((
            self.record_case(guild, "unlock", actor, channel, &reason)
                .await?,
            changed,
        ))
    }

    pub async fn slowmode(
        &self,
        guild: &str,
        actor: &str,
        channel: &str,
        seconds: i64,
    ) -> Result<Case> {
        if !(0..=21_600).contains(&seconds) {
            return Err(invalid(
                "Slowmode ranges from 0 to 6 hours.",
                "الوضع البطيء من 0 إلى 6 ساعات.",
            ));
        }
        self.channel_actor(
            guild,
            actor,
            channel,
            perms::VIEW_CHANNEL | perms::MANAGE_CHANNELS,
        )
        .await?;
        self.discord
            .update_channel(
                channel,
                json!({"rate_limit_per_user": seconds}),
                &format!("Slowmode by {actor}"),
            )
            .await?;
        self.record_case(guild, "slowmode", actor, channel, &format!("{seconds}s"))
            .await
    }

    // Reports and appeals.

    pub async fn submit_report(
        &self,
        guild: &str,
        reporter: &str,
        target: &str,
        reason: &str,
        evidence: &str,
    ) -> Result<i64> {
        if reporter == target {
            return Err(invalid(
                "You cannot report yourself.",
                "لا يمكنك الإبلاغ عن نفسك.",
            ));
        }
        let reason = text_in(reason, 5, 1000)?;
        let evidence = text_in(evidence, 0, 2000)?;
        let recent: i64 = sqlx::query_scalar(
            "SELECT count(*) FROM reports WHERE guild_id=$1 AND reporter_id=$2 AND created_at > $3",
        )
        .bind(guild)
        .bind(reporter)
        .bind(now() - 3600)
        .fetch_one(&self.db)
        .await?;
        if recent >= 5 {
            return Err(denied(
                "You have sent several reports recently. Try later.",
                "أرسلت عدة بلاغات مؤخرا. حاول لاحقا.",
            ));
        }
        let number = self.next_number(guild, "report").await?;
        sqlx::query(
            "INSERT INTO reports (guild_id, number, reporter_id, target_id, reason, evidence, created_at)
             VALUES ($1,$2,$3,$4,$5,$6,$7)",
        )
        .bind(guild)
        .bind(number)
        .bind(reporter)
        .bind(target)
        .bind(reason)
        .bind(evidence)
        .bind(now())
        .execute(&self.db)
        .await?;
        Ok(number)
    }

    pub async fn reports(&self, guild: &str) -> Result<Vec<Report>> {
        Ok(sqlx::query_as("SELECT * FROM reports WHERE guild_id=$1 ORDER BY (status IN ('open','reviewing')) DESC, id DESC LIMIT 100")
            .bind(guild)
            .fetch_all(&self.db)
            .await?)
    }

    pub async fn review_report(
        &self,
        guild: &str,
        actor: &str,
        id: i64,
        revision: i32,
        status: &str,
        notes: &str,
    ) -> Result<()> {
        if !["open", "reviewing", "resolved", "dismissed"].contains(&status) {
            return Err(invalid("Unknown status.", "حالة غير معروفة."));
        }
        let snapshot = Guild::load(self, guild).await?;
        require_moderator(self, guild, &snapshot.require_member(self, actor).await?).await?;
        // A reported moderator must not handle the report about themselves.
        let done = sqlx::query(
            "UPDATE reports SET status=$4, notes=$5, assignee_id=$6, revision=revision+1
             WHERE guild_id=$1 AND id=$2 AND revision=$3 AND target_id <> $6",
        )
        .bind(guild)
        .bind(id)
        .bind(revision)
        .bind(status)
        .bind(text_in(notes, 0, 2000)?)
        .bind(actor)
        .execute(&self.db)
        .await?;
        if done.rows_affected() == 0 {
            return Err(Error::Conflict);
        }
        self.audit(guild, actor, "report.reviewed", &id.to_string())
            .await
    }

    /// Open to the sanctioned user only, whether or not they are still a member.
    pub async fn submit_appeal(&self, user: &str, public_ref: &str, statement: &str) -> Result<()> {
        let statement = text_in(statement, 20, 2000)?;
        let case: Option<(i64, String)> = sqlx::query_as(
            "SELECT id, guild_id FROM cases WHERE public_ref=$1 AND target_id=$2
             AND kind IN ('warn','timeout','kick','ban') AND status IN ('succeeded','uncertain')",
        )
        .bind(public_ref.trim())
        .bind(user)
        .fetch_optional(&self.db)
        .await?;
        let (case, guild) = case.ok_or(Error::NotFound)?;
        let done = sqlx::query(
            "INSERT INTO appeals (guild_id, case_id, user_id, statement, created_at) VALUES ($1,$2,$3,$4,$5)
             ON CONFLICT (case_id) DO NOTHING",
        )
        .bind(guild)
        .bind(case)
        .bind(user)
        .bind(statement)
        .bind(now())
        .execute(&self.db)
        .await?;
        if done.rows_affected() == 0 {
            return Err(denied(
                "This case already has an appeal.",
                "يوجد استئناف لهذه القضية.",
            ));
        }
        Ok(())
    }

    /// Appeals for one guild's staff queue, or (guild None) one applicant's own.
    pub async fn appeals(&self, guild: Option<&str>, user: Option<&str>) -> Result<Vec<Appeal>> {
        Ok(sqlx::query_as(
            "SELECT a.id, a.guild_id, c.number AS case_number, c.kind AS case_kind, a.user_id, a.statement, a.status,
                    a.assignee_id, a.notes, a.decision, a.created_at, a.revision
             FROM appeals a JOIN cases c ON c.id=a.case_id
             WHERE ($1::text IS NULL OR a.guild_id=$1) AND ($2::text IS NULL OR a.user_id=$2)
             ORDER BY (a.status IN ('open','reviewing')) DESC, a.id DESC LIMIT 100",
        )
        .bind(guild)
        .bind(user)
        .fetch_all(&self.db)
        .await?)
    }

    /// Record a decision. Approval never lifts a sanction by itself.
    #[allow(clippy::too_many_arguments)]
    pub async fn review_appeal(
        &self,
        guild: &str,
        actor: &str,
        id: i64,
        revision: i32,
        status: &str,
        notes: &str,
        decision: &str,
    ) -> Result<()> {
        if !["reviewing", "approved", "denied"].contains(&status) {
            return Err(invalid("Unknown status.", "حالة غير معروفة."));
        }
        let snapshot = Guild::load(self, guild).await?;
        require_moderator(self, guild, &snapshot.require_member(self, actor).await?).await?;
        let user: Option<String> = sqlx::query_scalar(
            "UPDATE appeals SET status=$4, notes=$5, decision=$6, assignee_id=$7, revision=revision+1
             WHERE guild_id=$1 AND id=$2 AND revision=$3 AND status IN ('open','reviewing') AND user_id <> $7
             RETURNING user_id",
        )
        .bind(guild)
        .bind(id)
        .bind(revision)
        .bind(status)
        .bind(text_in(notes, 0, 2000)?)
        .bind(text_in(decision, 0, 1000)?)
        .bind(actor)
        .fetch_optional(&self.db)
        .await?;
        let user = user.ok_or(Error::Conflict)?;
        self.audit(guild, actor, "appeal.reviewed", &id.to_string())
            .await?;
        if status != "reviewing" {
            let lang = self.lang(guild).await?;
            let outcome = if status == "approved" {
                lang.t("approved", "مقبول")
            } else {
                lang.t("denied", "مرفوض")
            };
            let body = format!(
                "## {} · {}\n{outcome}\n{}",
                lang.t("Appeal", "الاستئناف"),
                str_of(&snapshot.data, "name"),
                decision.trim()
            );
            if let Err(error) = self
                .discord
                .dm(&user, ui::message(vec![ui::text(&body)])?)
                .await
            {
                tracing::info!(%guild, %error, "appeal decision not delivered");
            }
        }
        Ok(())
    }
}
