//! Levels, giveaways, suggestions and everyday utilities.
use super::text_field;
use super::{In, number};
use crate::Reply;
use guild_shared::{
    Error, Result, invalid,
    perms::{self, avatar_url},
    str_of,
};
use tidewire::{
    Value,
    components::{self as ui, ComponentExt},
    json,
};

const DISCORD_EPOCH: u64 = 1_420_070_400_000;

fn created_at(id: &str) -> u64 {
    ((id.parse::<u64>().unwrap_or(0) >> 22) + DISCORD_EPOCH) / 1000
}

/// The user object Discord resolved for an option, or the invoking member.
fn subject_user<'a>(i: &In<'a>) -> &'a Value {
    let event = &i.ctx.event.data;
    match i.text_option("user") {
        Some(id) => &event["data"]["resolved"]["users"][id],
        None => &event["member"]["user"],
    }
}

fn accent_card(blocks: Vec<Value>, accent: Option<u32>) -> Result<Value> {
    Ok(ui::message(vec![ui::container(blocks, accent)])?)
}

async fn levels(i: &In<'_>) -> Result<Reply> {
    i.require(perms::MANAGE_GUILD)?;
    match i.ctx.subcommand().unwrap_or_default() {
        action @ ("enable" | "disable") => {
            i.app
                .set_setting(
                    i.guild,
                    "levels",
                    "enabled",
                    json!(action == "enable"),
                    i.user,
                )
                .await?;
        }
        "reward" => {
            let level = i.required_int("level")?;
            let level = if level == 0 {
                None
            } else {
                Some(i32::try_from(level).unwrap_or(-1))
            };
            i.app
                .set_level_reward(i.guild, i.user, i.required("role")?, level)
                .await?;
        }
        _ => {
            let settings = i.app.settings(i.guild, "levels").await?;
            let rewards = i.app.level_rewards(i.guild).await?;
            let list: Vec<String> = rewards
                .iter()
                .map(|(level, role)| format!("{level}: <@&{role}>"))
                .collect();
            return i.card(vec![ui::text(&format!(
                "## {}\n{}\nXP {}-{} · {}s · {}%\n{}",
                i.t("Levels", "المستويات"),
                if settings.on("enabled") {
                    i.t("On", "مفعل")
                } else {
                    i.t("Off", "معطل")
                },
                settings.int("xp_min"),
                settings.int("xp_max"),
                settings.int("cooldown_secs"),
                settings.int("rate_percent"),
                list.join("\n").chars().take(3000).collect::<String>()
            ))]);
        }
    }
    i.done(i.t("Saved.", "تم الحفظ."))
}

const LENGTHS: [(&str, &str, i64); 6] = [
    ("1 hour", "ساعة", 60),
    ("6 hours", "6 ساعات", 360),
    ("1 day", "يوم", 1440),
    ("3 days", "3 أيام", 4320),
    ("1 week", "أسبوع", 10_080),
    ("2 weeks", "أسبوعان", 20_160),
];

/// `/giveaway create` with nothing filled in opens this instead.
fn giveaway_form(i: &In<'_>) -> Result<Reply> {
    let lengths = LENGTHS
        .iter()
        .map(|(en, ar, minutes)| {
            ui::option(i.t(en, ar), &minutes.to_string()).selected(*minutes == 1440)
        })
        .collect();
    i.modal(
        "g:new:0",
        i.t("New giveaway", "سحب جديد"),
        vec![
            text_field("prize", i.t("Prize", "الجائزة"), "", 200, false, true),
            text_field(
                "winners",
                i.t("Winners (1-20)", "عدد الفائزين (1-20)"),
                "1",
                2,
                false,
                true,
            ),
            ui::label(i.t("How long", "المدة"), ui::radio("minutes", lengths)),
            ui::label(
                i.t("Channel (this one if empty)", "القناة (هذه إن تركت فارغة)"),
                ui::select("channel", ui::Select::Channel)
                    .channel_types(&[0, 5])
                    .choices(0, 1)
                    .required(false),
            ),
            ui::label(
                i.t("Required role", "الرتبة المطلوبة"),
                ui::select("role", ui::Select::Role)
                    .choices(0, 1)
                    .required(false),
            ),
        ],
    )
}

async fn giveaway(i: &In<'_>) -> Result<Reply> {
    let action = i.ctx.subcommand().unwrap_or_default();
    if action == "create" && i.text_option("prize").is_none() {
        return giveaway_form(i);
    }
    if action == "create" {
        let channel = i.text_option("channel").unwrap_or(i.channel());
        let winners = i32::try_from(i.required_int("winners")?).unwrap_or(0);
        let id = i
            .app
            .create_giveaway(
                i.guild,
                i.user,
                channel,
                i.required("prize")?,
                winners,
                i.required_int("minutes")?.saturating_mul(60),
                i.text_option("role"),
            )
            .await?;
        return i.done(&format!(
            "{} {id} · <#{channel}>",
            i.t("Giveaway started, ID", "بدأ السحب رقم")
        ));
    }
    i.app
        .manage_giveaway(i.guild, i.user, i.required_int("id")?, action)
        .await?;
    i.done(i.t("Giveaway updated.", "تم تحديث السحب."))
}

async fn suggest(i: &In<'_>) -> Result<Reply> {
    if i.ctx.subcommand() == Some("submit") {
        let number = i.app.suggest(i.guild, i.user, i.required("idea")?).await?;
        return i.done(&format!(
            "{} {number}.",
            i.t("Posted as suggestion", "نشر كاقتراح رقم")
        ));
    }
    let wanted = i.required_int("number")?;
    let id: Option<i64> =
        sqlx::query_scalar("SELECT id FROM suggestions WHERE guild_id=$1 AND number=$2")
            .bind(i.guild)
            .bind(wanted)
            .fetch_optional(&i.app.db)
            .await?;
    i.app
        .decide_suggestion(
            i.guild,
            i.user,
            id.ok_or(Error::NotFound)?,
            i.required("status")?,
            i.text_option("note").unwrap_or_default(),
        )
        .await?;
    i.done(i.t("Decision recorded.", "سجل القرار."))
}

async fn badges(i: &In<'_>) -> Result<Reply> {
    if i.ctx.subcommand() == Some("create") {
        i.require(perms::MANAGE_GUILD)?;
        i.app
            .add_badge(
                i.guild,
                i.user,
                i.required("name")?,
                "",
                i.required("measure")?,
                i.required_int("threshold")?,
            )
            .await?;
        return i.done(i.t("Badge created.", "أنشئت الشارة."));
    }
    let user = i.subject();
    let rank = i.app.rank(i.guild, user).await?;
    let all = i.app.badges(i.guild).await?;
    if all.is_empty() {
        return i.done(i.t("No badges are set up.", "لا توجد شارات."));
    }
    let lines: Vec<String> = all
        .iter()
        .map(|b| {
            let held = if rank.badges.contains(&b.name) {
                i.t("earned", "مكتسبة")
            } else {
                i.t("locked", "مقفلة")
            };
            format!("**{}** · {held} · {} {}", b.name, b.threshold, b.metric)
        })
        .collect();
    i.card(vec![ui::text(&format!(
        "## <@{user}>\n{}",
        lines.join("\n").chars().take(3800).collect::<String>()
    ))])
}

async fn help(i: &In<'_>) -> Result<Reply> {
    const GROUPS: [(&str, &str, &[&str]); 6] = [
        (
            "Tickets and forms",
            "التذاكر والنماذج",
            &["ticket-setup", "ticket", "apply"],
        ),
        (
            "Moderation",
            "الإشراف",
            &[
                "warn",
                "warnings",
                "unwarn",
                "timeout",
                "untimeout",
                "kick",
                "ban",
                "unban",
                "purge",
                "lock",
                "unlock",
                "slowmode",
                "case",
                "report",
                "appeal",
            ],
        ),
        ("Protection", "الحماية", &["automod", "antinuke", "logs"]),
        ("Onboarding", "الانضمام", &["welcome", "verify", "roles"]),
        (
            "Levels and community",
            "المستويات والمجتمع",
            &[
                "rank",
                "levels",
                "leaderboard",
                "badges",
                "giveaway",
                "suggest",
            ],
        ),
        (
            "Utilities",
            "أدوات",
            &[
                "help",
                "serverinfo",
                "userinfo",
                "avatar",
                "guide",
                "ping",
                "dashboard",
                "setup",
            ],
        ),
    ];
    let commands = crate::manifest::manifest()?;
    let mut folds = vec![];
    for (en, ar, names) in GROUPS {
        let lines: Vec<String> = commands
            .iter()
            .filter(|c| names.contains(&str_of(c, "name")))
            .filter(|c| {
                c["default_member_permissions"]
                    .as_str()
                    .and_then(|p| p.parse().ok())
                    .is_none_or(|p: u64| i.has(p))
            })
            .map(|c| {
                let description = match i.lang {
                    guild_shared::Lang::Ar => str_of(&c["description_localizations"], "ar"),
                    guild_shared::Lang::En => str_of(c, "description"),
                };
                format!("`/{}` {description}", str_of(c, "name"))
            })
            .collect();
        if !lines.is_empty() {
            folds.push(ui::fold(i.t(en, ar), vec![ui::text(&lines.join("\n"))]));
        }
    }
    Ok(Reply::Private(ui::message(vec![
        ui::text(&format!(
            "## {}",
            i.t("Commands you can use", "الأوامر المتاحة لك")
        )),
        ui::collapsible(folds),
    ])?))
}

pub(super) async fn command(i: &In<'_>, name: &str) -> Result<Reply> {
    match name {
        "levels" => levels(i).await,
        "giveaway" => giveaway(i).await,
        "suggest" => suggest(i).await,
        "badges" => badges(i).await,
        "help" => help(i).await,
        "rank" => {
            let user = subject_user(i);
            if user["bot"] == true {
                return Err(invalid("Bots do not earn XP.", "البوتات لا تكسب نقاطا."));
            }
            let display = user["global_name"]
                .as_str()
                .unwrap_or(str_of(user, "username"));
            let (image, alt) = i
                .app
                .rank_card(
                    i.guild,
                    str_of(user, "id"),
                    display,
                    user["avatar"].as_str(),
                )
                .await?;
            let card = ui::message(vec![ui::gallery(vec![
                ui::media("attachment://rank.png").description(&alt),
            ])])?;
            Ok(Reply::PublicFile(card, ("rank.png".into(), image)))
        }
        "leaderboard" => {
            let weekly = i.text_option("period") == Some("week");
            let board = i.app.leaderboard(i.guild, weekly, 10).await?;
            let title = if weekly {
                i.t("This week", "هذا الأسبوع")
            } else {
                i.t("All time", "كل الأوقات")
            };
            let lines: Vec<String> = board
                .iter()
                .enumerate()
                .map(|(n, s)| format!("{}. <@{}> · {} XP", n + 1, s.user_id, s.xp))
                .collect();
            let body = if lines.is_empty() {
                i.t("No activity yet.", "لا يوجد نشاط بعد.").to_owned()
            } else {
                lines.join("\n")
            };
            Ok(Reply::Public(accent_card(
                vec![ui::text(&format!("## {title}\n{body}"))],
                None,
            )?))
        }
        "serverinfo" => {
            let guild = i.app.discord.guild(i.guild).await?;
            let body = format!(
                "## {}\n{}: {}\n{}: {}\n{}: {}\n{}: <t:{}:D>",
                str_of(&guild, "name"),
                i.t("Members", "الأعضاء"),
                guild["approximate_member_count"].as_u64().unwrap_or(0),
                i.t("Roles", "الرتب"),
                guild["roles"].as_array().map_or(0, Vec::len),
                i.t("Owner", "المالك"),
                format_args!("<@{}>", str_of(&guild, "owner_id")),
                i.t("Created", "أنشئ"),
                created_at(i.guild),
            );
            let top = match guild["icon"].as_str() {
                Some(hash) => ui::section(
                    vec![ui::text(&body)],
                    ui::thumbnail(&format!(
                        "https://cdn.discordapp.com/icons/{}/{hash}.png?size=256",
                        i.guild
                    )),
                ),
                None => ui::text(&body),
            };
            Ok(Reply::Public(accent_card(vec![top], None)?))
        }
        "userinfo" => {
            let user = subject_user(i);
            let id = str_of(user, "id");
            let member = i.app.discord.member(i.guild, id).await?;
            let mut body = format!(
                "## {}\nID {id}\n{}: <t:{}:D>",
                user["global_name"]
                    .as_str()
                    .unwrap_or(str_of(user, "username")),
                i.t("Account created", "تاريخ الحساب"),
                created_at(id)
            );
            if let Some(member) = member {
                let roles: Vec<String> = member["roles"]
                    .as_array()
                    .into_iter()
                    .flatten()
                    .filter_map(Value::as_str)
                    .take(30)
                    .map(|r| format!("<@&{r}>"))
                    .collect();
                body.push_str(&format!(
                    "\n{}: {}\n{}: {}",
                    i.t("Joined", "انضم"),
                    str_of(&member, "joined_at")
                        .split('T')
                        .next()
                        .unwrap_or_default(),
                    i.t("Roles", "الرتب"),
                    if roles.is_empty() {
                        "-".to_owned()
                    } else {
                        roles.join(" ")
                    }
                ));
            }
            let section = ui::section(vec![ui::text(&body)], ui::thumbnail(&avatar_url(user)));
            Ok(Reply::Public(accent_card(vec![section], None)?))
        }
        "avatar" => {
            let user = subject_user(i);
            let url = avatar_url(user);
            Ok(Reply::Public(accent_card(
                vec![
                    ui::gallery(vec![ui::media(&url).description(str_of(user, "username"))]),
                    ui::row(vec![ui::link(&url, i.t("Open original", "فتح الأصل"))]),
                ],
                None,
            )?))
        }
        "guide" => {
            let guide = i.app.settings(i.guild, "guide").await?;
            let mut blocks = vec![ui::text(&format!(
                "## {}\n{}",
                guide.str("title"),
                guide.str("body")
            ))];
            if let Some(channel) = guide.id("support_channel") {
                blocks.push(ui::separator(false));
                blocks.push(ui::text(&format!(
                    "{}: <#{channel}>",
                    i.t("Support", "الدعم")
                )));
            }
            Ok(Reply::Public(accent_card(
                blocks,
                Some(guide.int("accent") as u32),
            )?))
        }
        "ping" => {
            let sent = (i.key().parse::<u64>().unwrap_or(0) >> 22) + DISCORD_EPOCH;
            let now = std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map_or(0, |d| d.as_millis() as u64);
            i.done(&format!(
                "Pong. {} {} · {} {} ms",
                i.t("Shard", "الشريحة"),
                i.ctx.event.shard,
                i.t(
                    "Time from Discord to handler:",
                    "الزمن من ديسكورد إلى المعالج:"
                ),
                now.saturating_sub(sent)
            ))
        }
        "dashboard" => {
            let url = format!("{}/guilds/{}", i.app.dashboard_url, i.guild);
            i.card(vec![
                ui::text(i.t(
                    "Sign in with Discord to manage this server.",
                    "سجل الدخول بديسكورد لإدارة هذا الخادم.",
                )),
                ui::row(vec![ui::link(
                    &url,
                    i.t("Open dashboard", "فتح لوحة التحكم"),
                )]),
            ])
        }
        _ => Err(Error::NotFound),
    }
}

pub(super) async fn component(
    i: &In<'_>,
    area: &str,
    action: &str,
    args: &[&str],
) -> Result<Reply> {
    let id = number(args.first().copied())?;
    match (area, action) {
        ("g", "new") => {
            let whole = |name: &str| {
                i.field(name)
                    .parse::<i64>()
                    .map_err(|_| invalid("Use whole numbers.", "استخدم أرقاما صحيحة."))
            };
            let channel = i.values("channel").pop();
            let channel = channel.as_deref().unwrap_or(i.channel());
            let id = i
                .app
                .create_giveaway(
                    i.guild,
                    i.user,
                    channel,
                    i.field("prize"),
                    i32::try_from(whole("winners")?).unwrap_or(0),
                    whole("minutes")?.saturating_mul(60),
                    i.values("role").pop().as_deref(),
                )
                .await?;
            i.done(&format!(
                "{} {id} · <#{channel}>",
                i.t("Giveaway started, ID", "بدأ السحب رقم")
            ))
        }
        ("g", "enter") => {
            i.app
                .enter_giveaway(i.guild, id, i.user, &i.roles())
                .await?;
            i.app
                .refresh_giveaway(&i.app.giveaway(i.guild, id).await?)
                .await?;
            i.card(vec![
                ui::text(i.t(
                    "You are entered. Good luck!",
                    "تم تسجيل مشاركتك. حظا موفقا!",
                )),
                ui::row(vec![ui::button(
                    &format!("g:leave:{id}"),
                    i.t("Leave", "انسحاب"),
                    ui::Style::Secondary,
                )]),
            ])
        }
        ("g", "leave") => {
            i.app.leave_giveaway(i.guild, id, i.user).await?;
            i.app
                .refresh_giveaway(&i.app.giveaway(i.guild, id).await?)
                .await?;
            i.done(i.t("You left the giveaway.", "انسحبت من السحب."))
        }
        ("g", "list") => {
            let people = i.app.giveaway_entrants(i.guild, id).await?;
            if people.is_empty() {
                return i.done(i.t("No entries yet.", "لا مشاركات بعد."));
            }
            let list: Vec<String> = people.iter().map(|u| format!("<@{u}>")).collect();
            i.done(&list.join(" "))
        }
        ("s", "up" | "down") => Ok(Reply::Update(
            i.app
                .vote(i.guild, id, i.user, if action == "up" { 1 } else { -1 })
                .await?,
        )),
        _ => Err(Error::NotFound),
    }
}
