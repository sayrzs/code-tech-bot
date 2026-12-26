//! Server configuration commands. Each write uses the same revisioned settings as the dashboard.
use super::{In, text_field};
use crate::Reply;
use cordforge::{
    Value,
    components::{self as ui, ComponentExt, Select, Style},
    json,
};
use guild_shared::{
    Error, Result, invalid, perms,
    protection::Windows,
    settings::{Kind, module},
    str_of,
};

fn link(i: &In<'_>, page: &str) -> Value {
    ui::row(vec![ui::link(
        &format!("{}/guilds/{}/{page}", i.app.dashboard_url, i.guild),
        i.t("Open in dashboard", "فتح في لوحة التحكم"),
    )])
}

/// Current values of a module, formatted for reading.
async fn summary(i: &In<'_>, key: &str, only: &[&str]) -> Result<String> {
    let settings = i.app.settings(i.guild, key).await?;
    let mut lines = vec![format!("## {}", module(key)?.title.get(i.lang))];
    for field in module(key)?
        .fields
        .iter()
        .filter(|f| only.is_empty() || only.contains(&f.key))
    {
        let value = &settings.data[field.key];
        let mention = |prefix: &str, v: &Value| {
            v.as_str()
                .filter(|s| !s.is_empty())
                .map(|s| format!("<{prefix}{s}>"))
        };
        let shown = match field.kind {
            Kind::Toggle => if value == &json!(true) {
                i.t("On", "مفعل")
            } else {
                i.t("Off", "معطل")
            }
            .to_owned(),
            Kind::Channel(_) => {
                mention("#", value).unwrap_or_else(|| i.t("Not set", "غير محدد").to_owned())
            }
            Kind::Role => {
                mention("@&", value).unwrap_or_else(|| i.t("Not set", "غير محدد").to_owned())
            }
            Kind::Channels(_) | Kind::Roles | Kind::Users => {
                let prefix = match field.kind {
                    Kind::Channels(_) => "#",
                    Kind::Roles => "@&",
                    _ => "@",
                };
                let list: Vec<String> = value
                    .as_array()
                    .into_iter()
                    .flatten()
                    .filter_map(|v| mention(prefix, v))
                    .collect();
                if list.is_empty() {
                    i.t("None", "لا شيء").to_owned()
                } else {
                    list.join(" ")
                }
            }
            Kind::Color => format!("#{:06X}", value.as_u64().unwrap_or(0)),
            _ => value
                .as_str()
                .map_or_else(|| value.to_string(), |s| s.chars().take(200).collect()),
        };
        lines.push(format!("**{}**: {shown}", field.label.get(i.lang)));
    }
    Ok(lines.join("\n").chars().take(3900).collect())
}

async fn show(i: &In<'_>, key: &str, only: &[&str], page: &str) -> Result<Reply> {
    i.card(vec![ui::text(&summary(i, key, only).await?), link(i, page)])
}

async fn set(i: &In<'_>, module: &str, field: &str, value: Value) -> Result<()> {
    i.app
        .set_setting(i.guild, module, field, value, i.user)
        .await
}

fn saved(i: &In<'_>) -> Result<Reply> {
    i.done(i.t("Saved.", "تم الحفظ."))
}

pub(super) async fn automod(i: &In<'_>) -> Result<Reply> {
    i.require(perms::MANAGE_GUILD)?;
    let name = i.text_option("name").unwrap_or_default();
    match i.ctx.subcommand().unwrap_or_default() {
        "list" => {
            let rules = i.app.automod_rules(i.guild).await?;
            let lines: Vec<String> = rules
                .iter()
                .map(|(rule, ours)| {
                    format!(
                        "**{}** · {} · ID {}{}",
                        str_of(rule, "name"),
                        if rule["enabled"] == true {
                            i.t("on", "مفعلة")
                        } else {
                            i.t("off", "معطلة")
                        },
                        str_of(rule, "id"),
                        if *ours {
                            ""
                        } else {
                            i.t(" · managed elsewhere", " · تدار من مكان آخر")
                        }
                    )
                })
                .collect();
            let body = if lines.is_empty() {
                i.t("No rules yet.", "لا توجد قواعد.").to_owned()
            } else {
                lines.join("\n")
            };
            i.card(vec![
                ui::text(&body.chars().take(3900).collect::<String>()),
                link(i, "automod"),
            ])
        }
        kind @ ("keyword" | "mentions" | "spam") => {
            let trigger = if kind == "mentions" { "mention" } else { kind };
            let channel = i
                .app
                .settings(i.guild, "logging")
                .await?
                .id("protection_channel")
                .map(str::to_owned);
            i.app
                .create_automod_rule(
                    i.guild,
                    i.user,
                    name,
                    trigger,
                    i.text_option("words").unwrap_or_default(),
                    i.int("limit").unwrap_or(0),
                    channel.as_deref(),
                    &[],
                )
                .await?;
            i.done(i.t("Rule created.", "أنشئت القاعدة."))
        }
        "toggle" => {
            let enabled = i
                .ctx
                .option("enabled")
                .and_then(Value::as_bool)
                .unwrap_or(false);
            i.app
                .change_automod_rule(i.guild, i.user, i.required("rule")?, Some(enabled))
                .await?;
            saved(i)
        }
        "delete" => {
            i.app
                .change_automod_rule(i.guild, i.user, i.required("rule")?, None)
                .await?;
            saved(i)
        }
        _ => Err(Error::NotFound),
    }
}

pub(super) async fn antinuke(i: &In<'_>) -> Result<Reply> {
    i.require(perms::MANAGE_GUILD)?;
    match i.ctx.subcommand().unwrap_or_default() {
        "status" => {
            let problems = i.app.diagnostics(i.guild, i.lang).await?;
            let health = if problems.is_empty() {
                i.t("Permissions look complete.", "الصلاحيات مكتملة.")
                    .to_owned()
            } else {
                problems.join("\n")
            };
            i.card(vec![
                ui::text(
                    &summary(
                        i,
                        "protection",
                        &[
                            "antinuke_enabled",
                            "antiraid_enabled",
                            "antispam_enabled",
                            "simulate",
                            "response",
                            "window_secs",
                            "trusted_users",
                            "trusted_roles",
                        ],
                    )
                    .await?,
                ),
                ui::separator(false),
                ui::text(&health.chars().take(1500).collect::<String>()),
                link(i, "protection"),
            ])
        }
        action @ ("enable" | "disable") => {
            set(
                i,
                "protection",
                "antinuke_enabled",
                json!(action == "enable"),
            )
            .await?;
            saved(i)
        }
        "simulate" => {
            set(
                i,
                "protection",
                "simulate",
                json!(
                    i.ctx
                        .option("enabled")
                        .and_then(Value::as_bool)
                        .unwrap_or(true)
                ),
            )
            .await?;
            saved(i)
        }
        action @ ("trust" | "untrust") => {
            let settings = i.app.settings(i.guild, "protection").await?;
            let mut changed = false;
            for (option, field) in [("user", "trusted_users"), ("role", "trusted_roles")] {
                let Some(id) = i.text_option(option) else {
                    continue;
                };
                let mut list = settings.list(field);
                list.retain(|v| v != id);
                if action == "trust" {
                    list.push(id.to_owned());
                }
                set(i, "protection", field, json!(list)).await?;
                changed = true;
            }
            if changed {
                saved(i)
            } else {
                Err(invalid("Choose a member or a role.", "اختر عضوا أو رتبة."))
            }
        }
        "test" => {
            // Drive the real detector with a fabricated burst so settings and alerts are exercised.
            let settings = i.app.settings(i.guild, "protection").await?;
            let windows = Windows::default();
            let mut count = 0;
            for _ in 0..settings.int("channel_delete_limit") {
                count = windows
                    .hit("test".into(), std::time::Duration::from_secs(60), 0)
                    .0;
            }
            let detail = format!(
                "{count} {}",
                i.t("simulated channel deletions", "حذف قنوات تجريبي")
            );
            i.app
                .incident(
                    i.guild,
                    "Anti-nuke",
                    i.user,
                    &detail,
                    settings.str("response"),
                    true,
                )
                .await?;
            i.done(i.t(
                "Simulated incident recorded. Nothing was changed.",
                "سجلت حادثة تجريبية دون أي تغيير.",
            ))
        }
        _ => Err(Error::NotFound),
    }
}

pub(super) async fn logs(i: &In<'_>) -> Result<Reply> {
    i.require(perms::MANAGE_GUILD)?;
    if i.ctx.subcommand() == Some("set") {
        let field = i.required("type")?;
        set(
            i,
            "logging",
            field,
            json!(i.text_option("channel").unwrap_or_default()),
        )
        .await?;
        return saved(i);
    }
    show(i, "logging", &[], "logging").await
}

pub(super) async fn welcome(i: &In<'_>) -> Result<Reply> {
    i.require(perms::MANAGE_GUILD)?;
    match i.ctx.subcommand().unwrap_or_default() {
        "view" => show(i, "welcome", &[], "welcome").await,
        "edit" => {
            if let Some(channel) = i.text_option("channel") {
                set(i, "welcome", "join_channel", json!(channel)).await?;
            }
            let settings = i.app.settings(i.guild, "welcome").await?;
            let id = i
                .app
                .confirm_later(i.guild, i.user, json!({"revision": settings.revision}))
                .await?;
            i.modal(
                &format!("c:welcome:{id}"),
                i.t("Welcome message", "رسالة الترحيب"),
                vec![
                    text_field(
                        "title",
                        i.t("Title", "العنوان"),
                        settings.str("join_title"),
                        100,
                        false,
                        true,
                    ),
                    text_field(
                        "message",
                        i.t(
                            "Text ({user}, {server}, {count})",
                            "النص ({user}، {server}، {count})",
                        ),
                        settings.str("join_message"),
                        1500,
                        true,
                        true,
                    ),
                    ui::label(
                        i.t("Accent color", "لون التمييز"),
                        ui::color_picker("accent")
                            .default_color(settings.int("accent") as u32)
                            .required(false),
                    ),
                    ui::label(i.t("Enabled", "مفعل"), ui::checkbox("enabled", true)),
                ],
            )
        }
        "test" => {
            if !i.app.settings(i.guild, "welcome").await?.on("join_enabled") {
                return Err(invalid(
                    "Enable welcome messages and choose a channel first.",
                    "فعل الترحيب واختر القناة أولا.",
                ));
            }
            i.app.send_welcome(i.guild, i.user, true).await?;
            i.done(i.t("Test sent.", "أرسلت التجربة."))
        }
        "disable" => {
            set(i, "welcome", "join_enabled", json!(false)).await?;
            saved(i)
        }
        _ => Err(Error::NotFound),
    }
}

pub(super) async fn verify(i: &In<'_>) -> Result<Reply> {
    i.require(perms::MANAGE_GUILD)?;
    match i.ctx.subcommand().unwrap_or_default() {
        "setup" => {
            let role = i.required("role")?;
            let channel = i.required("channel")?;
            let settings = i.app.settings(i.guild, "verification").await?;
            let patch = [
                ("role", json!(role)),
                ("channel", json!(channel)),
                ("enabled", json!(true)),
            ]
            .into_iter()
            .map(|(k, v)| (k.to_owned(), v))
            .collect();
            i.app
                .save_settings(i.guild, "verification", patch, settings.revision, i.user)
                .await?;
            show(i, "verification", &[], "verification").await
        }
        "publish" => {
            i.app.publish_verification(i.guild, i.user).await?;
            i.done(i.t("Verification card posted.", "نشرت بطاقة التحقق."))
        }
        "disable" => {
            set(i, "verification", "enabled", json!(false)).await?;
            saved(i)
        }
        _ => Err(Error::NotFound),
    }
}

pub(super) async fn roles(i: &In<'_>) -> Result<Reply> {
    i.require(perms::MANAGE_ROLES)?;
    match i.ctx.subcommand().unwrap_or_default() {
        "create" => {
            let draft = json!({
                "title": i.required("title")?, "body": i.required("description")?, "channel": i.required("channel")?,
                "multiple": i.ctx.option("multiple").and_then(Value::as_bool).unwrap_or(false),
            });
            let id = i.app.confirm_later(i.guild, i.user, draft).await?;
            i.card(vec![
                ui::text(i.t(
                    "Choose the roles members may pick.",
                    "اختر الرتب المتاحة للأعضاء.",
                )),
                ui::row(vec![
                    ui::select(&format!("r:setup:{id}"), Select::Role).choices(1, 25),
                ]),
            ])
        }
        "list" => {
            let panels = i.app.role_panels(i.guild).await?;
            let body = if panels.is_empty() {
                i.t("No role panels yet.", "لا توجد لوحات رتب.").to_owned()
            } else {
                panels
                    .iter()
                    .map(|p| {
                        format!(
                            "**{}** · <#{}> · {}",
                            p.title,
                            p.channel_id,
                            p.role_ids.len()
                        )
                    })
                    .collect::<Vec<_>>()
                    .join("\n")
            };
            i.card(vec![
                ui::text(&body.chars().take(3900).collect::<String>()),
                link(i, "roles"),
            ])
        }
        _ => Err(Error::NotFound),
    }
}

/// Role panel selections and the verification button.
pub(super) async fn roles_component(i: &In<'_>, action: &str, args: &[&str]) -> Result<Reply> {
    match action {
        "setup" => {
            i.require(perms::MANAGE_ROLES)?;
            let draft = i
                .app
                .take_confirmation(args.first().copied().unwrap_or_default(), i.guild, i.user)
                .await?;
            i.app
                .publish_role_panel(
                    i.guild,
                    i.user,
                    None,
                    str_of(&draft, "title"),
                    str_of(&draft, "body"),
                    draft["multiple"] == true,
                    &i.values(""),
                    str_of(&draft, "channel"),
                )
                .await?;
            Ok(Reply::Update(crate::note(
                i.t("Role panel published.", "نشرت لوحة الرتب."),
            )?))
        }
        "pick" => {
            let panel = super::number(args.first().copied())?;
            let (added, removed) = i
                .app
                .pick_roles(i.guild, i.user, panel, &i.values(""))
                .await?;
            i.done(&format!(
                "{}: {added} · {}: {removed}",
                i.t("Roles added", "رتب مضافة"),
                i.t("removed", "مزالة")
            ))
        }
        "verify" => {
            i.app.verify_member(i.guild, i.user).await?;
            i.done(i.t("You are verified.", "تم التحقق منك."))
        }
        _ => Err(Error::NotFound),
    }
}

pub(super) async fn setup(i: &In<'_>) -> Result<Reply> {
    i.require(perms::MANAGE_GUILD)?;
    let guide = i.app.settings(i.guild, "guide").await?;
    let mut channel = ui::select("c:support", Select::Channel)
        .channel_types(&[0, 5])
        .placeholder(i.t("Support channel", "قناة الدعم"));
    if let Some(id) = guide.id("support_channel") {
        channel = channel.defaults(&[ui::DefaultValue::Channel(id)]);
    }
    let languages = vec![
        ui::option("English", "en").selected(i.lang == guild_shared::Lang::En),
        ui::option("العربية", "ar").selected(i.lang == guild_shared::Lang::Ar),
    ];
    i.card(vec![
        ui::section(
            vec![ui::text(&format!(
                "## {}\n{}",
                i.t("Server guide", "دليل الخادم"),
                guide.str("title")
            ))],
            ui::button("c:edit", i.t("Edit", "تعديل"), Style::Primary),
        ),
        ui::row(vec![channel]),
        ui::row(vec![ui::string_select("c:language", languages)]),
        link(i, "general"),
    ])
}

pub(super) async fn component(i: &In<'_>, action: &str, args: &[&str]) -> Result<Reply> {
    if action.starts_with('t') {
        return super::tickets::setup_component(i, action, args).await;
    }
    i.require(perms::MANAGE_GUILD)?;
    match action {
        "edit" => {
            let guide = i.app.settings(i.guild, "guide").await?;
            // The edit is bound to this member and the revision they saw, and can be used once.
            let id = i
                .app
                .confirm_later(i.guild, i.user, json!({"revision": guide.revision}))
                .await?;
            i.modal(
                &format!("c:guide:{id}"),
                i.t("Server guide", "دليل الخادم"),
                vec![
                    text_field(
                        "title",
                        i.t("Title", "العنوان"),
                        guide.str("title"),
                        100,
                        false,
                        true,
                    ),
                    text_field(
                        "body",
                        i.t("Body", "المحتوى"),
                        guide.str("body"),
                        3000,
                        true,
                        true,
                    ),
                    ui::label(
                        i.t("Accent color", "لون التمييز"),
                        ui::color_picker("accent")
                            .default_color(guide.int("accent") as u32)
                            .required(false),
                    ),
                ],
            )
        }
        "guide" | "welcome" => {
            let stored = i
                .app
                .take_confirmation(args.first().copied().unwrap_or_default(), i.guild, i.user)
                .await?;
            let revision = stored["revision"].as_i64().unwrap_or(-1) as i32;
            let mut patch = cordforge::Value::Object(Default::default());
            let accent = i
                .ctx
                .answer("accent")
                .and_then(Value::as_u64)
                .filter(|c| *c <= 0xff_ffff);
            if let Some(accent) = accent {
                patch["accent"] = json!(accent);
            }
            let required = |name: &str| {
                let value = i.field(name);
                if value.is_empty() {
                    Err(invalid(
                        "The text cannot be empty.",
                        "لا يمكن ترك النص فارغا.",
                    ))
                } else {
                    Ok(json!(value))
                }
            };
            if action == "guide" {
                patch["title"] = required("title")?;
                patch["body"] = required("body")?;
            } else {
                patch["join_title"] = required("title")?;
                patch["join_message"] = required("message")?;
                patch["join_enabled"] = json!(
                    i.ctx
                        .answer("enabled")
                        .and_then(Value::as_bool)
                        .unwrap_or(false)
                );
            }
            let patch = patch.as_object().cloned().unwrap_or_default();
            i.app
                .save_settings(i.guild, action, patch, revision, i.user)
                .await?;
            saved(i)
        }
        "support" => {
            set(
                i,
                "guide",
                "support_channel",
                json!(i.values("").pop().unwrap_or_default()),
            )
            .await?;
            saved(i)
        }
        "language" => {
            set(
                i,
                "general",
                "language",
                json!(i.values("").pop().unwrap_or_default()),
            )
            .await?;
            saved(i)
        }
        _ => Err(Error::NotFound),
    }
}
