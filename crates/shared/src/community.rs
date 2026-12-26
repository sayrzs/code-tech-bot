//! Welcome messages, self-assignable roles, verification, suggestions and giveaways.
use crate::{
    App, Error, Result, denied, invalid, now, perms::Guild, settings::Settings, str_of, text_in,
};
use serde_json::{Value, json};
use tidewire::components::{self as ui, ComponentExt};

#[derive(sqlx::FromRow, Clone, Debug)]
pub struct RolePanel {
    pub id: i64,
    pub title: String,
    pub body: String,
    pub multiple: bool,
    pub role_ids: Vec<String>,
    pub channel_id: String,
    pub message_id: Option<String>,
    pub revision: i32,
}

#[derive(sqlx::FromRow, Clone, Debug)]
pub struct Giveaway {
    pub id: i64,
    pub guild_id: String,
    pub channel_id: String,
    pub message_id: Option<String>,
    pub host_id: String,
    pub prize: String,
    pub winners: i32,
    pub ends_at: i64,
    pub required_role: Option<String>,
    pub status: String,
    pub drawn: Vec<String>,
    pub entries: i64,
}

#[derive(sqlx::FromRow, Clone, Debug)]
pub struct Suggestion {
    pub id: i64,
    pub number: i64,
    pub author_id: String,
    pub body: String,
    pub status: String,
    pub staff_note: String,
    pub channel_id: String,
    pub message_id: Option<String>,
    pub up: i64,
    pub down: i64,
}

const GIVEAWAY: &str = "SELECT g.*, (SELECT count(*) FROM giveaway_entries e WHERE e.giveaway_id=g.id) AS entries FROM giveaways g";
const SUGGESTION: &str = "SELECT s.*,
    (SELECT count(*) FROM suggestion_votes v WHERE v.suggestion_id=s.id AND value=1) AS up,
    (SELECT count(*) FROM suggestion_votes v WHERE v.suggestion_id=s.id AND value=-1) AS down
    FROM suggestions s";

fn fill(template: &str, user: &str, server: &str, count: u64) -> String {
    template
        .replace("{user}", user)
        .replace("{server}", server)
        .replace("{count}", &count.to_string())
}

/// The welcome or goodbye card, also used for the dashboard's test send.
pub fn welcome_card(
    settings: &Settings,
    join: bool,
    user: &str,
    server: &str,
    count: u64,
    picture: Option<&str>,
) -> Result<Value> {
    let body = if join {
        format!(
            "## {}\n{}",
            fill(
                settings.str("join_title"),
                &format!("<@{user}>"),
                server,
                count
            ),
            fill(
                settings.str("join_message"),
                &format!("<@{user}>"),
                server,
                count
            )
        )
    } else {
        fill(
            settings.str("leave_message"),
            &format!("<@{user}>"),
            server,
            count,
        )
    };
    Ok(ui::message(vec![ui::container(
        vec![crate::heading(&body, picture)],
        Some(settings.int("accent") as u32),
    )])?)
}

impl App {
    pub async fn member_joined(&self, guild: &str, user: &str) -> Result<()> {
        for role in self.settings(guild, "roles").await?.list("auto_roles") {
            let snapshot = Guild::load(self, guild).await?;
            // A role edited since it was configured may have become privileged.
            if let Err(error) = snapshot.check_assignable(&role) {
                tracing::warn!(%guild, %role, %error, "automatic role skipped");
                continue;
            }
            self.discord
                .add_role(guild, user, &role, "Automatic role")
                .await?;
        }
        self.send_welcome(guild, user, true).await
    }

    pub async fn send_welcome(&self, guild: &str, user: &str, join: bool) -> Result<()> {
        let settings = self.settings(guild, "welcome").await?;
        let (enabled, channel) = if join {
            ("join_enabled", "join_channel")
        } else {
            ("leave_enabled", "leave_channel")
        };
        let Some(channel) = settings.id(channel).filter(|_| settings.on(enabled)) else {
            return Ok(());
        };
        let data = self.discord.guild(guild).await?;
        let count = data["approximate_member_count"].as_u64().unwrap_or(0);
        let picture = self.avatar(guild, user).await;
        let mut card = welcome_card(
            &settings,
            join,
            user,
            str_of(&data, "name"),
            count,
            picture.as_deref(),
        )?;
        // Ping only the member being welcomed.
        card["allowed_mentions"] = json!({"parse": [], "users": [user]});
        self.discord.send(channel, card, vec![]).await?;
        Ok(())
    }

    pub(crate) async fn require_text_channel(&self, guild: &str, channel: &str) -> Result<()> {
        let channels = self.discord.channels(guild).await?;
        if channels
            .iter()
            .any(|c| c["id"] == channel && (c["type"] == 0 || c["type"] == 5))
        {
            Ok(())
        } else {
            Err(invalid(
                "Choose a text channel from this server.",
                "اختر قناة نصية من هذا الخادم.",
            ))
        }
    }

    pub async fn role_panels(&self, guild: &str) -> Result<Vec<RolePanel>> {
        Ok(
            sqlx::query_as("SELECT * FROM role_panels WHERE guild_id=$1 ORDER BY id")
                .bind(guild)
                .fetch_all(&self.db)
                .await?,
        )
    }

    pub async fn role_panel(&self, guild: &str, id: i64) -> Result<RolePanel> {
        sqlx::query_as("SELECT * FROM role_panels WHERE guild_id=$1 AND id=$2")
            .bind(guild)
            .bind(id)
            .fetch_optional(&self.db)
            .await?
            .ok_or(Error::NotFound)
    }

    #[allow(clippy::too_many_arguments)]
    pub async fn publish_role_panel(
        &self,
        guild: &str,
        actor: &str,
        existing: Option<(i64, i32)>,
        title: &str,
        body: &str,
        multiple: bool,
        roles: &[String],
        channel: &str,
    ) -> Result<i64> {
        let title = text_in(title, 1, 100)?;
        let body = text_in(body, 1, 1500)?;
        let snapshot = Guild::load(self, guild).await?;
        let member = snapshot.require_member(self, actor).await?;
        if roles.is_empty() || roles.len() > 25 {
            return Err(invalid("Choose 1 to 25 roles.", "اختر من 1 إلى 25 رتبة."));
        }
        let mut options = vec![];
        for role in roles {
            snapshot.check_grantable(&member, role)?;
            let name = snapshot.role(role).map_or("", |r| str_of(r, "name"));
            options.push(ui::option(
                &name.chars().take(100).collect::<String>(),
                role,
            ));
        }
        self.require_text_channel(guild, channel).await?;
        let previous = match existing {
            Some((id, _)) => Some(self.role_panel(guild, id).await?),
            None => None,
        };
        let id: i64 = match existing {
            Some((id, revision)) => sqlx::query_scalar(
                "UPDATE role_panels SET title=$4, body=$5, multiple=$6, role_ids=$7, channel_id=$8, revision=revision+1
                 WHERE guild_id=$1 AND id=$2 AND revision=$3 RETURNING id",
            )
            .bind(guild)
            .bind(id)
            .bind(revision)
            .bind(&title)
            .bind(&body)
            .bind(multiple)
            .bind(roles)
            .bind(channel)
            .fetch_optional(&self.db)
            .await?
            .ok_or(Error::Conflict)?,
            None => sqlx::query_scalar(
                "INSERT INTO role_panels (guild_id, title, body, multiple, role_ids, channel_id)
                 VALUES ($1,$2,$3,$4,$5,$6) RETURNING id",
            )
            .bind(guild)
            .bind(&title)
            .bind(&body)
            .bind(multiple)
            .bind(roles)
            .bind(channel)
            .fetch_one(&self.db)
            .await?,
        };
        let lang = self.lang(guild).await?;
        let count = options.len() as u8;
        let select = ui::string_select(&format!("r:pick:{id}"), options)
            .placeholder(lang.t("Choose your roles", "اختر رتبك"))
            .choices(0, if multiple { count } else { 1 });
        let card = ui::message(vec![ui::container(
            vec![
                crate::heading(&format!("## {title}\n{body}"), snapshot.icon().as_deref()),
                ui::separator(false),
                ui::row(vec![select]),
            ],
            None,
        )])?;
        let message = previous
            .filter(|p| p.channel_id == channel)
            .and_then(|p| p.message_id);
        let message = self.post(channel, message.as_deref(), card).await?;
        sqlx::query("UPDATE role_panels SET message_id=$2 WHERE id=$1")
            .bind(id)
            .bind(message)
            .execute(&self.db)
            .await?;
        self.audit(guild, actor, "role_panel.published", &title)
            .await?;
        Ok(id)
    }

    /// Apply a member's selection, rechecking every role against the panel's allowlist.
    pub async fn pick_roles(
        &self,
        guild: &str,
        user: &str,
        panel: i64,
        selected: &[String],
    ) -> Result<(usize, usize)> {
        let panel = self.role_panel(guild, panel).await?;
        if selected.iter().any(|r| !panel.role_ids.contains(r))
            || (!panel.multiple && selected.len() > 1)
        {
            return Err(denied(
                "That choice is not part of this panel.",
                "هذا الاختيار ليس ضمن اللوحة.",
            ));
        }
        let snapshot = Guild::load(self, guild).await?;
        let member = snapshot.require_member(self, user).await?;
        for role in selected {
            snapshot.check_assignable(role)?;
        }
        let (mut added, mut removed) = (0, 0);
        for role in &panel.role_ids {
            let has = member.roles.contains(role);
            let wants = selected.contains(role);
            if wants && !has {
                self.discord
                    .add_role(guild, user, role, "Self-assigned role")
                    .await?;
                added += 1;
            } else if !wants && has && snapshot.check_assignable(role).is_ok() {
                self.discord
                    .remove_role(guild, user, role, "Self-removed role")
                    .await?;
                removed += 1;
            }
        }
        Ok((added, removed))
    }

    pub async fn publish_verification(&self, guild: &str, actor: &str) -> Result<()> {
        let settings = self.settings(guild, "verification").await?;
        let (Some(channel), Some(_), true) = (
            settings.id("channel"),
            settings.id("role"),
            settings.on("enabled"),
        ) else {
            return Err(invalid(
                "Enable verification and choose a role and channel first.",
                "فعل التحقق واختر الرتبة والقناة أولا.",
            ));
        };
        let lang = self.lang(guild).await?;
        let card = ui::message(vec![ui::container(
            vec![ui::section(
                vec![ui::text(&format!(
                    "## {}\n{}",
                    settings.str("title"),
                    settings.str("message")
                ))],
                ui::button("v:verify", lang.t("Verify", "تحقق"), ui::Style::Success),
            )],
            Some(settings.int("accent") as u32),
        )])?;
        self.discord.send(channel, card, vec![]).await?;
        self.audit(guild, actor, "verification.published", channel)
            .await
    }

    pub async fn verify_member(&self, guild: &str, user: &str) -> Result<()> {
        let settings = self.settings(guild, "verification").await?;
        let role = settings
            .id("role")
            .filter(|_| settings.on("enabled"))
            .ok_or_else(|| denied("Verification is not enabled.", "التحقق غير مفعل."))?;
        let snapshot = Guild::load(self, guild).await?;
        snapshot.check_assignable(role)?;
        self.discord.add_role(guild, user, role, "Verified").await?;
        if let Some(remove) = settings.id("remove_role")
            && snapshot.check_assignable(remove).is_ok()
        {
            self.discord
                .remove_role(guild, user, remove, "Verified")
                .await?;
        }
        Ok(())
    }

    // Suggestions.

    pub async fn suggestions(&self, guild: &str) -> Result<Vec<Suggestion>> {
        Ok(sqlx::query_as(sqlx::AssertSqlSafe(format!(
            "{SUGGESTION} WHERE guild_id=$1 ORDER BY id DESC LIMIT 100"
        )))
        .bind(guild)
        .fetch_all(&self.db)
        .await?)
    }

    pub async fn suggestion(&self, guild: &str, id: i64) -> Result<Suggestion> {
        sqlx::query_as(sqlx::AssertSqlSafe(format!(
            "{SUGGESTION} WHERE guild_id=$1 AND id=$2"
        )))
        .bind(guild)
        .bind(id)
        .fetch_optional(&self.db)
        .await?
        .ok_or(Error::NotFound)
    }

    pub async fn suggestion_card(&self, guild: &str, s: &Suggestion) -> Result<Value> {
        let lang = self.lang(guild).await?;
        let status = match s.status.as_str() {
            "approved" => lang.t("Approved", "مقبول"),
            "rejected" => lang.t("Rejected", "مرفوض"),
            "implemented" => lang.t("Implemented", "منفذ"),
            _ => lang.t("Open for votes", "مفتوح للتصويت"),
        };
        let picture = self.avatar(guild, &s.author_id).await;
        let votes = s.up + s.down;
        let mut blocks = vec![crate::heading(
            &format!(
                "## {} {}\n{}\n-# <@{}> · {status}",
                lang.t("Suggestion", "اقتراح"),
                s.number,
                s.body,
                s.author_id
            ),
            picture.as_deref(),
        )];
        if votes > 0 {
            blocks.push(ui::separator(false));
            blocks.push(ui::text(&format!(
                "**{}%** {} · {votes} {}",
                100 * s.up / votes,
                lang.t("in favour", "مؤيد"),
                lang.t("votes", "أصوات")
            )));
        }
        if !s.staff_note.is_empty() {
            blocks.push(ui::text(&format!(
                "**{}**\n{}",
                lang.t("Staff note", "ملاحظة الفريق"),
                s.staff_note
            )));
        }
        let closed = s.status != "open";
        blocks.push(ui::row(vec![
            ui::button(
                &format!("s:up:{}", s.id),
                &format!("{} {}", lang.t("For", "مع"), s.up),
                ui::Style::Success,
            )
            .disabled(closed),
            ui::button(
                &format!("s:down:{}", s.id),
                &format!("{} {}", lang.t("Against", "ضد"), s.down),
                ui::Style::Secondary,
            )
            .disabled(closed),
        ]));
        let accent = match s.status.as_str() {
            "approved" | "implemented" => 0x2eb67d,
            "rejected" => 0xd9534f,
            _ => 0x5b7cfa,
        };
        Ok(ui::message(vec![ui::container(blocks, Some(accent))])?)
    }

    pub async fn suggest(&self, guild: &str, author: &str, body: &str) -> Result<i64> {
        let settings = self.settings(guild, "suggestions").await?;
        let channel = settings
            .id("channel")
            .filter(|_| settings.on("enabled"))
            .ok_or_else(|| denied("Suggestions are not enabled.", "الاقتراحات غير مفعلة."))?;
        let body = text_in(body, 5, 1500)?;
        let recent: bool = sqlx::query_scalar("SELECT EXISTS(SELECT 1 FROM suggestions WHERE guild_id=$1 AND author_id=$2 AND created_at > $3)")
            .bind(guild)
            .bind(author)
            .bind(now() - 60)
            .fetch_one(&self.db)
            .await?;
        if recent {
            return Err(denied(
                "Wait a minute between suggestions.",
                "انتظر دقيقة بين الاقتراحات.",
            ));
        }
        let number = self.next_number(guild, "suggestion").await?;
        let id: i64 = sqlx::query_scalar(
            "INSERT INTO suggestions (guild_id, number, author_id, body, channel_id, created_at)
             VALUES ($1,$2,$3,$4,$5,$6) RETURNING id",
        )
        .bind(guild)
        .bind(number)
        .bind(author)
        .bind(body)
        .bind(channel)
        .bind(now())
        .fetch_one(&self.db)
        .await?;
        let card = self
            .suggestion_card(guild, &self.suggestion(guild, id).await?)
            .await?;
        let sent = self.discord.send(channel, card, vec![]).await?;
        sqlx::query("UPDATE suggestions SET message_id=$2 WHERE id=$1")
            .bind(id)
            .bind(str_of(&sent, "id"))
            .execute(&self.db)
            .await?;
        Ok(number)
    }

    /// One vote per account; voting again replaces it. Returns the refreshed card.
    pub async fn vote(&self, guild: &str, id: i64, user: &str, value: i32) -> Result<Value> {
        let suggestion = self.suggestion(guild, id).await?;
        if suggestion.status != "open" || !matches!(value, 1 | -1) {
            return Err(denied("Voting is closed.", "التصويت مغلق."));
        }
        sqlx::query(
            "INSERT INTO suggestion_votes VALUES ($1,$2,$3) ON CONFLICT (suggestion_id, user_id) DO UPDATE SET value=$3",
        )
        .bind(id)
        .bind(user)
        .bind(value)
        .execute(&self.db)
        .await?;
        self.suggestion_card(guild, &self.suggestion(guild, id).await?)
            .await
    }

    pub async fn decide_suggestion(
        &self,
        guild: &str,
        actor: &str,
        id: i64,
        status: &str,
        note: &str,
    ) -> Result<()> {
        if !["open", "approved", "rejected", "implemented"].contains(&status) {
            return Err(invalid("Unknown status.", "حالة غير معروفة."));
        }
        let snapshot = Guild::load(self, guild).await?;
        let member = snapshot.require_member(self, actor).await?;
        if !member.manages_guild()
            && !member.in_any(
                &self
                    .settings(guild, "suggestions")
                    .await?
                    .list("staff_roles"),
            )
        {
            return Err(denied(
                "Only suggestion staff can decide.",
                "القرار لفريق الاقتراحات فقط.",
            ));
        }
        let done = sqlx::query(
            "UPDATE suggestions SET status=$3, staff_note=$4 WHERE guild_id=$1 AND id=$2",
        )
        .bind(guild)
        .bind(id)
        .bind(status)
        .bind(text_in(note, 0, 500)?)
        .execute(&self.db)
        .await?;
        if done.rows_affected() == 0 {
            return Err(Error::NotFound);
        }
        let suggestion = self.suggestion(guild, id).await?;
        if let Some(message) = &suggestion.message_id {
            let card = self.suggestion_card(guild, &suggestion).await?;
            if let Err(error) = self
                .discord
                .edit_message(&suggestion.channel_id, message, card)
                .await
            {
                tracing::warn!(%guild, %error, "suggestion message not updated");
            }
        }
        self.audit(
            guild,
            actor,
            "suggestion.decided",
            &suggestion.number.to_string(),
        )
        .await
    }

    // Giveaways.

    async fn require_host(&self, guild: &Guild, actor: &str) -> Result<()> {
        let member = guild.require_member(self, actor).await?;
        if member.manages_guild()
            || member.in_any(
                &self
                    .settings(&guild.id, "giveaways")
                    .await?
                    .list("manager_roles"),
            )
        {
            Ok(())
        } else {
            Err(denied(
                "You cannot manage giveaways here.",
                "لا يمكنك إدارة السحوبات هنا.",
            ))
        }
    }

    pub async fn giveaways(&self, guild: &str) -> Result<Vec<Giveaway>> {
        Ok(sqlx::query_as(sqlx::AssertSqlSafe(format!(
            "{GIVEAWAY} WHERE guild_id=$1 ORDER BY id DESC LIMIT 50"
        )))
        .bind(guild)
        .fetch_all(&self.db)
        .await?)
    }

    pub async fn giveaway(&self, guild: &str, id: i64) -> Result<Giveaway> {
        sqlx::query_as(sqlx::AssertSqlSafe(format!(
            "{GIVEAWAY} WHERE guild_id=$1 AND id=$2"
        )))
        .bind(guild)
        .bind(id)
        .fetch_optional(&self.db)
        .await?
        .ok_or(Error::NotFound)
    }

    pub async fn giveaway_card(&self, g: &Giveaway) -> Result<Value> {
        let lang = self.lang(&g.guild_id).await?;
        let picture = Guild::load(self, &g.guild_id).await?.icon();
        let open = g.status == "open";
        let status = match g.status.as_str() {
            "open" => format!(
                "{} <t:{}:R> · <t:{}:f>",
                lang.t("Ends", "ينتهي"),
                g.ends_at,
                g.ends_at
            ),
            "cancelled" => lang.t("Cancelled", "ألغي").to_owned(),
            _ if g.drawn.is_empty() => lang
                .t("Ended with no eligible entries", "انتهى دون مشاركات مؤهلة")
                .to_owned(),
            _ => {
                let winners: Vec<String> = g.drawn.iter().map(|w| format!("<@{w}>")).collect();
                format!("**{}** {}", lang.t("Won by", "فاز"), winners.join(", "))
            }
        };
        let mut details = format!(
            "**{}** {}\n**{}** {}\n**{}** <@{}>",
            lang.t("Winners", "الفائزون"),
            g.winners,
            lang.t("Entries", "المشاركات"),
            g.entries,
            lang.t("Hosted by", "المستضيف"),
            g.host_id
        );
        if let Some(role) = &g.required_role {
            details.push_str(&format!("\n**{}** <@&{role}>", lang.t("Requires", "يتطلب")));
        }
        let buttons = vec![
            ui::button(
                &format!("g:enter:{}", g.id),
                lang.t("Enter", "شارك"),
                ui::Style::Success,
            )
            .disabled(!open),
            ui::button(
                &format!("g:list:{}", g.id),
                &format!("{} {}", lang.t("Entries", "المشاركات"), g.entries),
                ui::Style::Secondary,
            ),
        ];
        let accent = match g.status.as_str() {
            "open" => 0xf2a93b,
            "cancelled" => 0x6b7280,
            _ => 0x2eb67d,
        };
        Ok(ui::message(vec![ui::container(
            vec![
                crate::heading(
                    &format!("-# {}\n## {}\n{status}", lang.t("GIVEAWAY", "سحب"), g.prize),
                    picture.as_deref(),
                ),
                ui::separator(false),
                ui::text(&details),
                ui::row(buttons),
                ui::text(&format!("-# ID {}", g.id)),
            ],
            Some(accent),
        )])?)
    }

    pub async fn leave_giveaway(&self, guild: &str, id: i64, user: &str) -> Result<()> {
        if self.giveaway(guild, id).await?.status != "open" {
            return Err(denied("This giveaway has ended.", "انتهى هذا السحب."));
        }
        sqlx::query("DELETE FROM giveaway_entries WHERE giveaway_id=$1 AND user_id=$2")
            .bind(id)
            .bind(user)
            .execute(&self.db)
            .await?;
        Ok(())
    }

    pub async fn giveaway_entrants(&self, guild: &str, id: i64) -> Result<Vec<String>> {
        self.giveaway(guild, id).await?;
        Ok(sqlx::query_scalar(
            "SELECT user_id FROM giveaway_entries WHERE giveaway_id=$1 ORDER BY user_id LIMIT 60",
        )
        .bind(id)
        .fetch_all(&self.db)
        .await?)
    }

    pub async fn refresh_giveaway(&self, g: &Giveaway) -> Result<()> {
        if let Some(message) = &g.message_id
            && let Err(error) = self
                .discord
                .edit_message(&g.channel_id, message, self.giveaway_card(g).await?)
                .await
        {
            tracing::warn!(guild = g.guild_id, %error, "giveaway message not updated");
        }
        Ok(())
    }

    #[allow(clippy::too_many_arguments)]
    pub async fn create_giveaway(
        &self,
        guild: &str,
        actor: &str,
        channel: &str,
        prize: &str,
        winners: i32,
        duration_secs: i64,
        required_role: Option<&str>,
    ) -> Result<i64> {
        if !self.settings(guild, "giveaways").await?.on("enabled") {
            return Err(denied("Giveaways are disabled.", "السحوبات معطلة."));
        }
        let snapshot = Guild::load(self, guild).await?;
        self.require_host(&snapshot, actor).await?;
        self.require_text_channel(guild, channel).await?;
        let prize = text_in(prize, 1, 200)?;
        if !(1..=20).contains(&winners) || !(60..=60 * 86_400).contains(&duration_secs) {
            return Err(invalid(
                "Use 1 to 20 winners and 1 minute to 60 days.",
                "من 1 إلى 20 فائزا ومن دقيقة إلى 60 يوما.",
            ));
        }
        let required_role = required_role.filter(|r| !r.is_empty() && *r != guild);
        if required_role.is_some_and(|r| snapshot.role(r).is_none()) {
            return Err(Error::NotFound);
        }
        let id: i64 = sqlx::query_scalar(
            "INSERT INTO giveaways (guild_id, channel_id, host_id, prize, winners, ends_at, required_role)
             VALUES ($1,$2,$3,$4,$5,$6,$7) RETURNING id",
        )
        .bind(guild)
        .bind(channel)
        .bind(actor)
        .bind(&prize)
        .bind(winners)
        .bind(now() + duration_secs)
        .bind(required_role)
        .fetch_one(&self.db)
        .await?;
        let card = self.giveaway_card(&self.giveaway(guild, id).await?).await?;
        match self.discord.send(channel, card, vec![]).await {
            Ok(sent) => {
                sqlx::query("UPDATE giveaways SET message_id=$2 WHERE id=$1")
                    .bind(id)
                    .bind(str_of(&sent, "id"))
                    .execute(&self.db)
                    .await?;
            }
            Err(error) => {
                sqlx::query("DELETE FROM giveaways WHERE id=$1")
                    .bind(id)
                    .execute(&self.db)
                    .await?;
                return Err(error);
            }
        }
        self.schedule(
            "giveaway_draw",
            guild,
            &format!("draw:{id}"),
            id,
            now() + duration_secs,
        )
        .await?;
        self.audit(guild, actor, "giveaway.created", &prize).await?;
        Ok(id)
    }

    pub async fn enter_giveaway(
        &self,
        guild: &str,
        id: i64,
        user: &str,
        roles: &[String],
    ) -> Result<()> {
        let g = self.giveaway(guild, id).await?;
        if g.status != "open" || g.ends_at <= now() {
            return Err(denied("This giveaway has ended.", "انتهى هذا السحب."));
        }
        if g.required_role.as_ref().is_some_and(|r| !roles.contains(r)) {
            return Err(denied(
                "You need the required role to enter.",
                "تحتاج الرتبة المطلوبة للمشاركة.",
            ));
        }
        let done =
            sqlx::query("INSERT INTO giveaway_entries VALUES ($1,$2) ON CONFLICT DO NOTHING")
                .bind(id)
                .bind(user)
                .execute(&self.db)
                .await?;
        if done.rows_affected() == 0 {
            return Err(denied("You are already entered.", "أنت مشارك بالفعل."));
        }
        Ok(())
    }

    /// Random entrants who are still members and still hold the required role.
    async fn pick_winners(&self, g: &Giveaway, excluded: &[String]) -> Result<Vec<String>> {
        let candidates: Vec<String> = sqlx::query_scalar(
            "SELECT user_id FROM giveaway_entries WHERE giveaway_id=$1 AND user_id <> ALL($2) ORDER BY random() LIMIT 200",
        )
        .bind(g.id)
        .bind(excluded)
        .fetch_all(&self.db)
        .await?;
        let mut winners = vec![];
        for user in candidates {
            if winners.len() == g.winners as usize {
                break;
            }
            let Some(member) = self.discord.member(&g.guild_id, &user).await? else {
                continue;
            };
            let holds = |role: &String| {
                member["roles"]
                    .as_array()
                    .is_some_and(|r| r.iter().any(|r| r == role.as_str()))
            };
            if g.required_role.as_ref().is_none_or(holds) {
                winners.push(user);
            }
        }
        Ok(winners)
    }

    async fn announce(&self, g: &Giveaway) -> Result<()> {
        self.refresh_giveaway(g).await?;
        if g.drawn.is_empty() {
            return Ok(());
        }
        let lang = self.lang(&g.guild_id).await?;
        let winners: Vec<String> = g.drawn.iter().map(|w| format!("<@{w}>")).collect();
        let mut card = ui::message(vec![ui::container(
            vec![ui::text(&format!(
                "## {}\n{} **{}**",
                lang.t("Congratulations", "مبروك"),
                winners.join(", "),
                g.prize
            ))],
            Some(0x2eb67d),
        )])?;
        card["allowed_mentions"] = json!({"parse": [], "users": g.drawn});
        self.discord.send(&g.channel_id, card, vec![]).await?;
        Ok(())
    }

    /// Draw once. Repeated or concurrent calls for a finished giveaway do nothing.
    pub async fn draw_giveaway(&self, guild: &str, id: i64) -> Result<bool> {
        let g = self.giveaway(guild, id).await?;
        if g.status != "open" {
            return Ok(false);
        }
        let winners = self.pick_winners(&g, &[]).await?;
        let done = sqlx::query(
            "UPDATE giveaways SET status='drawn', drawn=$2 WHERE id=$1 AND status='open'",
        )
        .bind(id)
        .bind(&winners)
        .execute(&self.db)
        .await?;
        if done.rows_affected() == 0 {
            return Ok(false);
        }
        self.announce(&self.giveaway(guild, id).await?).await?;
        Ok(true)
    }

    /// `action` is end, cancel or reroll.
    pub async fn manage_giveaway(
        &self,
        guild: &str,
        actor: &str,
        id: i64,
        action: &str,
    ) -> Result<()> {
        let snapshot = Guild::load(self, guild).await?;
        self.require_host(&snapshot, actor).await?;
        let g = self.giveaway(guild, id).await?;
        let wrong = || {
            denied(
                "The giveaway is not in a state that allows that.",
                "حالة السحب لا تسمح بذلك.",
            )
        };
        match action {
            "end" => {
                if !self.draw_giveaway(guild, id).await? {
                    return Err(wrong());
                }
            }
            "cancel" => {
                let done = sqlx::query(
                    "UPDATE giveaways SET status='cancelled' WHERE id=$1 AND status='open'",
                )
                .bind(id)
                .execute(&self.db)
                .await?;
                if done.rows_affected() == 0 {
                    return Err(wrong());
                }
                self.refresh_giveaway(&self.giveaway(guild, id).await?)
                    .await?;
            }
            "reroll" => {
                if g.status != "drawn" {
                    return Err(wrong());
                }
                let winners = self.pick_winners(&g, &g.drawn).await?;
                if winners.is_empty() {
                    return Err(denied(
                        "No other eligible entrants remain.",
                        "لا يوجد مشاركون مؤهلون آخرون.",
                    ));
                }
                sqlx::query("UPDATE giveaways SET drawn=$2 WHERE id=$1")
                    .bind(id)
                    .bind(&winners)
                    .execute(&self.db)
                    .await?;
                self.announce(&self.giveaway(guild, id).await?).await?;
            }
            _ => return Err(invalid("Unknown action.", "إجراء غير معروف.")),
        }
        self.audit(guild, actor, "giveaway.changed", action).await
    }
}
