use super::{In, number, text_field};
use crate::Reply;
use guild_shared::{
    Error, Result, invalid, perms, snowflake,
    tickets::{Opened, Source, Ticket, TicketType, TypeInput},
};
use tidewire::{
    Value,
    components::{self as ui, ComponentExt, Select, Style},
    json,
};

/// Editable starting points offered by /ticket-setup.
const TEMPLATES: [(&str, &str, &str); 3] = [
    ("Support", "الدعم", "Describe the problem"),
    ("Billing", "الفواتير", "Order or invoice reference"),
    ("Bug Report", "الإبلاغ عن خلل", "Steps to reproduce"),
];

pub(super) async fn setup(i: &In<'_>) -> Result<Reply> {
    i.require(perms::MANAGE_GUILD)?;
    let types = i.app.ticket_types(i.guild).await?;
    let enabled = types.iter().filter(|t| t.enabled).count();
    let intake = i.app.settings(i.guild, "tickets").await?.on("enabled");
    let mut blocks = vec![ui::text(&format!(
        "## {}\n{}: {} · {}: {enabled} · {}: {}",
        i.t("Ticket setup", "إعداد التذاكر"),
        i.t("Types", "الأنواع"),
        types.len(),
        i.t("enabled", "المفعلة"),
        i.t("intake", "الاستقبال"),
        if intake {
            i.t("open", "مفتوح")
        } else {
            i.t("closed", "مغلق")
        },
    ))];
    let missing = guild_shared::perms::Guild::load(i.app, i.guild)
        .await?
        .missing_bot_permissions()
        .into_iter()
        .filter(|p| {
            [
                "Manage Channels",
                "Manage Roles",
                "Send Messages",
                "View Channels",
            ]
            .contains(p)
        })
        .collect::<Vec<_>>();
    if !missing.is_empty() {
        blocks.push(ui::text(&format!(
            "**{}** {}",
            i.t("Missing permissions:", "صلاحيات ناقصة:"),
            missing.join(", ")
        )));
    }
    if !types.is_empty() {
        let options = types
            .iter()
            .map(|t| ui::option(&t.name, &t.id.to_string()))
            .collect();
        blocks.push(ui::row(vec![
            ui::string_select("c:ttype", options).placeholder(i.t("Edit a type", "تعديل نوع")),
        ]));
    }
    let mut templates = vec![ui::option(i.t("Blank type", "نوع فارغ"), "new")];
    templates.extend(
        TEMPLATES
            .iter()
            .map(|(en, ar, _)| ui::option(i.t(en, ar), en)),
    );
    blocks.push(ui::row(vec![
        ui::string_select("c:ttemplate", templates).placeholder(i.t("New type", "نوع جديد")),
    ]));
    blocks.push(ui::row(vec![
        ui::button("c:tpanel", i.t("Publish panel", "نشر لوحة"), Style::Primary)
            .disabled(enabled == 0),
        ui::button(
            "c:tintake",
            if intake {
                i.t("Pause intake", "إيقاف الاستقبال")
            } else {
                i.t("Resume intake", "استئناف الاستقبال")
            },
            Style::Secondary,
        ),
        ui::link(
            &format!("{}/guilds/{}/tickets/panels", i.app.dashboard_url, i.guild),
            i.t("Dashboard", "لوحة التحكم"),
        ),
    ]));
    i.card(blocks)
}

fn type_modal(i: &In<'_>, kind: Option<&TicketType>, name: &str) -> Result<Reply> {
    let mut category = ui::select("category", Select::Channel).channel_types(&[4]);
    let mut roles = ui::select("roles", Select::Role).choices(1, 10);
    let mut log = ui::select("log", Select::Channel)
        .channel_types(&[0, 5])
        .choices(0, 1)
        .required(false);
    let mut color = ui::color_picker("accent")
        .default_color(0x2f6b5f)
        .required(false);
    if let Some(t) = kind {
        category = category.defaults(&[ui::DefaultValue::Channel(&t.category_id)]);
        let defaults: Vec<_> = t
            .staff_roles
            .iter()
            .map(|r| ui::DefaultValue::Role(r))
            .collect();
        roles = roles.defaults(&defaults);
        if let Some(channel) = &t.log_channel_id {
            log = log.defaults(&[ui::DefaultValue::Channel(channel)]);
        }
        color = color.default_color(t.accent as u32);
    }
    let (id, revision) = kind.map_or((0, 0), |t| (t.id, t.revision));
    i.modal(
        &format!("c:tsave:{id}:{revision}"),
        i.t("Ticket type", "نوع التذكرة"),
        vec![
            text_field("name", i.t("Name", "الاسم"), name, 45, false, true),
            ui::label(
                i.t("Category for new tickets", "تصنيف التذاكر الجديدة"),
                category,
            ),
            ui::label(i.t("Support roles", "رتب الدعم"), roles),
            ui::label(i.t("Log channel", "قناة السجل"), log),
            ui::label(i.t("Accent color", "لون التمييز"), color),
        ],
    )
}

fn input_from(t: &TicketType) -> TypeInput {
    TypeInput {
        name: t.name.clone(),
        description: t.description.clone(),
        category_id: t.category_id.clone(),
        staff_roles: t.staff_roles.clone(),
        log_channel_id: t.log_channel_id.clone(),
        accent: t.accent,
        questions: t.questions.clone(),
        enabled: t.enabled,
        max_open: t.max_open,
        cooldown_secs: t.cooldown_secs,
        inactivity_hours: t.inactivity_hours,
        retention_days: t.retention_days,
        options: t.options.clone(),
    }
}

fn saved_card(i: &In<'_>, kind: &TicketType) -> Result<Reply> {
    i.card(vec![
        ui::text(&format!(
            "## {}\n{} · {}",
            kind.name,
            i.t("Saved", "تم الحفظ"),
            if kind.enabled {
                i.t("enabled", "مفعل")
            } else {
                i.t("disabled", "معطل")
            }
        )),
        ui::row(vec![
            ui::button(
                &format!("c:topts:{}", kind.id),
                i.t("Questions and limits", "الأسئلة والحدود"),
                Style::Secondary,
            ),
            ui::button(
                &format!("c:tflip:{}", kind.id),
                if kind.enabled {
                    i.t("Disable", "تعطيل")
                } else {
                    i.t("Enable", "تفعيل")
                },
                Style::Secondary,
            ),
        ]),
    ])
}

/// The /ticket-setup controls, routed here from the config component handler.
pub(super) async fn setup_component(i: &In<'_>, action: &str, args: &[&str]) -> Result<Reply> {
    i.require(perms::MANAGE_GUILD)?;
    let pick = || i.ctx.selected_values().first().and_then(Value::as_str);
    match action {
        "ttype" => {
            let id = number(pick())?;
            let kind = i.app.ticket_type(i.guild, id).await?;
            type_modal(i, Some(&kind), &kind.name)
        }
        "ttemplate" => {
            let chosen = TEMPLATES.iter().find(|(en, _, _)| Some(*en) == pick());
            type_modal(i, None, chosen.map_or("", |(en, ar, _)| i.t(en, ar)))
        }
        "tsave" => {
            let id = number(args.first().copied())?;
            let revision = number(args.get(1).copied())? as i32;
            let name = i.field("name");
            let mut input = if id == 0 {
                let question = TEMPLATES
                    .iter()
                    .find(|(en, ar, _)| *en == name || *ar == name)
                    .map(|(_, _, q)| q.to_string());
                TypeInput {
                    name: String::new(),
                    description: String::new(),
                    category_id: String::new(),
                    staff_roles: vec![],
                    log_channel_id: None,
                    accent: 0,
                    questions: question.into_iter().collect(),
                    enabled: true,
                    max_open: 1,
                    cooldown_secs: 60,
                    inactivity_hours: 0,
                    retention_days: 30,
                    options: Default::default(),
                }
            } else {
                input_from(&i.app.ticket_type(i.guild, id).await?)
            };
            input.name = name.to_owned();
            input.category_id = i.values("category").pop().unwrap_or_default();
            input.staff_roles = i.values("roles");
            input.log_channel_id = i.values("log").pop();
            input.accent = i
                .ctx
                .answer("accent")
                .and_then(Value::as_u64)
                .unwrap_or(0x2f6b5f) as i32;
            let id = i
                .app
                .save_ticket_type(i.guild, i.user, (id != 0).then_some((id, revision)), input)
                .await?;
            saved_card(i, &i.app.ticket_type(i.guild, id).await?)
        }
        "topts" => {
            let t = i
                .app
                .ticket_type(i.guild, number(args.first().copied())?)
                .await?;
            i.modal(
                &format!("c:toptsave:{}:{}", t.id, t.revision),
                i.t("Questions and limits", "الأسئلة والحدود"),
                vec![
                    text_field(
                        "questions",
                        i.t(
                            "Questions, one per line (up to 5)",
                            "الأسئلة، سؤال بكل سطر (حتى 5)",
                        ),
                        &t.questions.join("\n"),
                        1500,
                        true,
                        false,
                    ),
                    text_field(
                        "max_open",
                        i.t("Open tickets per member (1-5)", "التذاكر المفتوحة لكل عضو"),
                        &t.max_open.to_string(),
                        1,
                        false,
                        true,
                    ),
                    text_field(
                        "cooldown",
                        i.t("Cooldown in minutes", "فترة الانتظار بالدقائق"),
                        &(t.cooldown_secs / 60).to_string(),
                        4,
                        false,
                        true,
                    ),
                    text_field(
                        "inactivity",
                        i.t(
                            "Close after idle hours (0 = never)",
                            "الإغلاق بعد ساعات خمول (0 = أبدا)",
                        ),
                        &t.inactivity_hours.to_string(),
                        3,
                        false,
                        true,
                    ),
                    text_field(
                        "retention",
                        i.t("Keep transcripts for days", "مدة حفظ النسخ بالأيام"),
                        &t.retention_days.to_string(),
                        3,
                        false,
                        true,
                    ),
                ],
            )
        }
        "toptsave" => {
            let id = number(args.first().copied())?;
            let revision = number(args.get(1).copied())? as i32;
            let parse = |name: &str| {
                i.field(name)
                    .parse::<i32>()
                    .map_err(|_| invalid("Use whole numbers.", "استخدم أرقاما صحيحة."))
            };
            let mut input = input_from(&i.app.ticket_type(i.guild, id).await?);
            input.questions = i.field("questions").lines().map(str::to_owned).collect();
            input.max_open = parse("max_open")?;
            input.cooldown_secs = parse("cooldown")?.saturating_mul(60);
            input.inactivity_hours = parse("inactivity")?;
            input.retention_days = parse("retention")?;
            i.app
                .save_ticket_type(i.guild, i.user, Some((id, revision)), input)
                .await?;
            saved_card(i, &i.app.ticket_type(i.guild, id).await?)
        }
        "tflip" => {
            let t = i
                .app
                .ticket_type(i.guild, number(args.first().copied())?)
                .await?;
            let mut input = input_from(&t);
            input.enabled = !t.enabled;
            i.app
                .save_ticket_type(i.guild, i.user, Some((t.id, t.revision)), input)
                .await?;
            saved_card(i, &i.app.ticket_type(i.guild, t.id).await?)
        }
        "tintake" => {
            let open = i.app.settings(i.guild, "tickets").await?.on("enabled");
            i.app
                .set_setting(i.guild, "tickets", "enabled", json!(!open), i.user)
                .await?;
            setup(i).await
        }
        "tpanel" => {
            let options: Vec<Value> = i
                .app
                .ticket_types(i.guild)
                .await?
                .iter()
                .filter(|t| t.enabled)
                .map(|t| ui::option(&t.name, &t.id.to_string()))
                .collect();
            let count = options.len() as u8;
            i.modal(
                "c:tpanelsave",
                i.t("Publish panel", "نشر لوحة"),
                vec![
                    ui::label(
                        i.t("Channel", "القناة"),
                        ui::select("channel", Select::Channel).channel_types(&[0, 5]),
                    ),
                    ui::label(
                        i.t("Ticket types", "أنواع التذاكر"),
                        ui::string_select("types", options).choices(1, count),
                    ),
                    text_field(
                        "title",
                        i.t("Title", "العنوان"),
                        i.t("Contact support", "تواصل مع الدعم"),
                        100,
                        false,
                        true,
                    ),
                    text_field(
                        "body",
                        i.t("Text", "النص"),
                        i.t(
                            "Choose a topic to open a private ticket.",
                            "اختر موضوعا لفتح تذكرة خاصة.",
                        ),
                        1500,
                        true,
                        true,
                    ),
                    ui::label(
                        i.t("Accent color", "لون التمييز"),
                        ui::color_picker("accent")
                            .default_color(0x2f6b5f)
                            .required(false),
                    ),
                ],
            )
        }
        "tpanelsave" => {
            let types: Vec<i64> = i
                .values("types")
                .iter()
                .filter_map(|v| v.parse().ok())
                .collect();
            let accent = i
                .ctx
                .answer("accent")
                .and_then(Value::as_u64)
                .unwrap_or(0x2f6b5f) as i32;
            let channel = i.values("channel").pop().unwrap_or_default();
            i.app
                .publish_panel(
                    i.guild,
                    i.user,
                    None,
                    i.field("title"),
                    i.field("body"),
                    accent,
                    &types,
                    &channel,
                    false,
                )
                .await?;
            i.done(&format!(
                "{} <#{channel}>",
                i.t("Panel published in", "نشرت اللوحة في")
            ))
        }
        _ => Err(Error::NotFound),
    }
}

/// `rest` continues the custom ID: the member it is for, then the channel and message it is about.
fn intake(i: &In<'_>, kind: &TicketType, rest: &str) -> Result<Reply> {
    let fields = if kind.questions.is_empty() {
        vec![text_field(
            "q0",
            i.t("What do you need?", "ما الذي تحتاجه؟"),
            "",
            1000,
            true,
            true,
        )]
    } else {
        super::applications::fields(&kind.questions)?
    };
    i.modal(&format!("t:intake:{}{rest}", kind.id), &kind.name, fields)
}

/// "Open a ticket" in a message's menu.
pub(super) async fn about_message(i: &In<'_>) -> Result<Reply> {
    let message = i.ctx.event.data["data"]["target_id"]
        .as_str()
        .ok_or(Error::NotFound)?;
    let rest = format!(
        ":{}:{}:{}",
        i.user,
        snowflake(i.channel())?,
        snowflake(message)?
    );
    choose(i, &rest).await
}

async fn choose(i: &In<'_>, rest: &str) -> Result<Reply> {
    let types = i.app.ticket_types(i.guild).await?;
    let options: Vec<Value> = types
        .iter()
        .filter(|t| t.enabled)
        .map(|t| ui::option(&t.name, &t.id.to_string()))
        .collect();
    if options.is_empty() {
        return i.done(i.t(
            "No ticket types are set up yet.",
            "لم يتم إعداد أنواع تذاكر بعد.",
        ));
    }
    i.card(vec![
        ui::text(&format!("## {}", i.t("Open a ticket", "فتح تذكرة"))),
        ui::row(vec![
            ui::string_select(&format!("t:choose{rest}"), options)
                .placeholder(i.t("Choose a topic", "اختر موضوعا")),
        ]),
    ])
}

async fn confirm_delete(i: &In<'_>, ticket: i64) -> Result<Reply> {
    let id = i
        .app
        .confirm_later(
            i.guild,
            i.user,
            json!({"kind": "ticket_delete", "ticket": ticket}),
        )
        .await?;
    super::moderation::confirmation(
        i,
        &id,
        i.t(
            "Delete this ticket channel? This cannot be undone.",
            "حذف قناة التذكرة؟ لا يمكن التراجع.",
        ),
    )
}

async fn transcript(i: &In<'_>, id: i64) -> Result<Reply> {
    let (name, data) = i
        .app
        .transcript(i.guild, id, i.user)
        .await?
        .file("html", i.lang);
    let card = ui::message(vec![ui::file(&name)])?;
    Ok(Reply::PrivateFile(card, (name, data)))
}

/// Pick the type an open ticket moves to.
async fn choose_move(i: &In<'_>, ticket: &Ticket) -> Result<Reply> {
    let options: Vec<Value> = i
        .app
        .ticket_types(i.guild)
        .await?
        .iter()
        .filter(|t| {
            t.enabled
                && t.id != ticket.type_id
                && !ticket.thread
                && t.options.thread_channel.is_none()
        })
        .map(|t| ui::option(&t.name, &t.id.to_string()))
        .collect();
    if options.is_empty() {
        return i.done(i.t(
            "There is no other ticket type to move to.",
            "لا يوجد نوع آخر للنقل إليه.",
        ));
    }
    i.card(vec![
        ui::text(&format!("## {}", i.t("Move this ticket", "نقل التذكرة"))),
        ui::row(vec![
            ui::string_select(&format!("t:moveto:{}", ticket.id), options)
                .placeholder(i.t("Choose a type", "اختر نوعا")),
        ]),
    ])
}

pub(super) async fn command(i: &In<'_>) -> Result<Reply> {
    let action = i.ctx.subcommand().unwrap_or_default();
    match action {
        "open" => {
            let rest = match i.text_option("for") {
                Some(user) => format!(":{}", snowflake(user)?),
                None => String::new(),
            };
            return choose(i, &rest).await;
        }
        "duty" => {
            let on = i.ctx.option("on").and_then(Value::as_bool).unwrap_or(true);
            i.app.set_duty(i.guild, i.user, on).await?;
            return i.done(if on {
                i.t(
                    "You are on duty and can be given new tickets.",
                    "أنت في المناوبة وقد تكلف بتذاكر جديدة.",
                )
            } else {
                i.t("You are off duty.", "انتهت مناوبتك.")
            });
        }
        "block" => {
            i.app
                .block_member(i.guild, i.user, i.required("user")?, i.required("reason")?)
                .await?;
            return i.done(i.t(
                "That member can no longer open tickets.",
                "لن يتمكن العضو من فتح تذاكر.",
            ));
        }
        "unblock" => {
            i.app
                .unblock_member(i.guild, i.user, i.required("user")?)
                .await?;
            return i.done(i.t(
                "That member can open tickets again.",
                "يمكن للعضو فتح تذاكر مجددا.",
            ));
        }
        _ => {}
    }
    let ticket = i.app.ticket_in_channel(i.guild, i.channel()).await?;
    let id = ticket.id;
    match action {
        "claim" => {
            i.app.claim_ticket(i.guild, id, i.user).await?;
            i.done(i.t("This ticket is yours.", "التذكرة الآن باسمك."))
        }
        "priority" => {
            let level = i.required("level")?.parse().unwrap_or(-1);
            i.app.set_priority(i.guild, id, i.user, level).await?;
            i.done(i.t("Priority updated.", "تم تحديث الأولوية."))
        }
        "note" => {
            i.app
                .add_note(i.guild, id, i.user, i.required("text")?)
                .await?;
            i.done(i.t("Note saved for the team.", "حفظت الملاحظة للفريق."))
        }
        "reply" => {
            let name = i.required("name")?;
            let replies = i.app.saved_replies(i.guild).await?;
            let reply = replies
                .iter()
                .find(|r| r.name == name)
                .ok_or(Error::NotFound)?;
            i.app.reply_ticket(i.guild, id, i.user, &reply.body).await?;
            i.done(i.t("Reply sent.", "أرسل الرد."))
        }
        "unclaim" | "transfer" => {
            let to = if action == "transfer" {
                Some(i.required("user")?)
            } else {
                None
            };
            i.app.assign_ticket(i.guild, id, i.user, to).await?;
            i.done(i.t("Assignment updated.", "تم تحديث التكليف."))
        }
        "add" | "remove" => {
            i.app
                .set_participant(i.guild, id, i.user, i.required("user")?, action == "add")
                .await?;
            i.done(i.t("Participants updated.", "تم تحديث المشاركين."))
        }
        "rename" => {
            i.app
                .rename_ticket(i.guild, id, i.user, i.required("name")?)
                .await?;
            i.done(i.t("Renamed.", "تم تغيير الاسم."))
        }
        "close" => {
            i.app
                .close_ticket(i.guild, id, Some(i.user), i.required("reason")?)
                .await?;
            i.done(i.t("Ticket closed.", "أغلقت التذكرة."))
        }
        "ask-close" => {
            let hours = i.int("hours").unwrap_or(0);
            i.app
                .request_close(i.guild, id, i.user, i.required("reason")?, hours)
                .await?;
            i.done(i.t("The member was asked.", "سئل العضو."))
        }
        "share" => {
            let url = i
                .app
                .share_transcript(i.guild, id, i.user, i.int("days").unwrap_or(7))
                .await?;
            i.done(&format!(
                "{}\n{url}",
                i.t(
                    "Anyone with this link can read the conversation:",
                    "يستطيع كل من لديه الرابط قراءة المحادثة:"
                )
            ))
        }
        "unshare" => {
            i.app.unshare_transcript(i.guild, id, i.user).await?;
            i.done(i.t("Public links are off.", "أوقفت الروابط العامة."))
        }
        "move" => choose_move(i, &ticket).await,
        "merge" => {
            i.app
                .merge_ticket(i.guild, id, i.user, i.required_int("into")?)
                .await?;
            i.done(i.t("Tickets merged.", "دمجت التذكرتان."))
        }
        "tags" => {
            i.app
                .set_tags(i.guild, id, i.user, i.required("tags")?)
                .await?;
            i.done(i.t("Tags updated.", "تم تحديث الوسوم."))
        }
        "reopen" => {
            i.app.reopen_ticket(i.guild, id, i.user).await?;
            i.done(i.t("Ticket reopened.", "أعيد فتح التذكرة."))
        }
        "transcript" => transcript(i, id).await,
        "delete" => confirm_delete(i, id).await,
        _ => Err(Error::NotFound),
    }
}

pub(super) async fn component(i: &In<'_>, action: &str, args: &[&str]) -> Result<Reply> {
    let selected = i.ctx.selected_values().first().and_then(Value::as_str);
    match action {
        "choose" => {
            let rest: String = args.iter().map(|part| format!(":{part}")).collect();
            intake(
                i,
                &i.app.ticket_type(i.guild, number(selected)?).await?,
                &rest,
            )
        }
        "panel" => {
            let panel = number(args.first().copied())?;
            // A menu sends its value; a button carries the type in its ID.
            let kind = number(selected.or(args.get(1).copied()))?;
            let types: Option<Vec<i64>> =
                sqlx::query_scalar("SELECT type_ids FROM panels WHERE guild_id=$1 AND id=$2")
                    .bind(i.guild)
                    .bind(panel)
                    .fetch_optional(&i.app.db)
                    .await?;
            if !types.is_some_and(|t| t.contains(&kind)) {
                return Err(invalid(
                    "That choice is no longer on this panel.",
                    "هذا الخيار لم يعد متاحا.",
                ));
            }
            intake(i, &i.app.ticket_type(i.guild, kind).await?, "")
        }
        // The button a keyword rule posted.
        "key" => {
            let kind = number(args.first().copied())?;
            intake(i, &i.app.ticket_type(i.guild, kind).await?, "")
        }
        "intake" => {
            let kind = number(args.first().copied())?;
            let lines = i.app.ticket_type(i.guild, kind).await?.questions;
            let answers = if lines.is_empty() {
                vec![i.field("q0").to_owned()]
            } else {
                lines
                    .iter()
                    .enumerate()
                    .map(|(n, line)| super::applications::answer(i, line, &format!("q{n}")))
                    .collect::<Result<_>>()?
            };
            let about = match (args.get(2), args.get(3)) {
                (Some(channel), Some(message)) => Some(format!(
                    "https://discord.com/channels/{}/{channel}/{message}",
                    i.guild
                )),
                _ => None,
            };
            match i
                .app
                .open_ticket_as(
                    i.guild,
                    i.user,
                    args.get(1).copied().unwrap_or(i.user),
                    kind,
                    answers,
                    about.as_deref().map(|link| Source { link, quote: None }),
                    i.key(),
                )
                .await?
            {
                Opened::New(channel) => i.done(&format!(
                    "{} <#{channel}>",
                    i.t("The ticket is ready:", "التذكرة جاهزة:")
                )),
                Opened::Existing(Some(channel)) => i.done(&format!(
                    "{} <#{channel}>",
                    i.t("One is already open:", "توجد تذكرة مفتوحة:")
                )),
                Opened::Existing(None) => {
                    i.done(i.t("Your ticket is still being created.", "جار إنشاء تذكرتك."))
                }
            }
        }
        _ => {
            let id = number(args.first().copied())?;
            match action {
                "priority" => {
                    let level = number(selected)? as i32;
                    i.app.set_priority(i.guild, id, i.user, level).await?;
                    i.done(i.t("Priority updated.", "تم تحديث الأولوية."))
                }
                "claim" => {
                    i.app.claim_ticket(i.guild, id, i.user).await?;
                    i.done(i.t("This ticket is yours.", "التذكرة الآن باسمك."))
                }
                "moveto" => {
                    i.app
                        .move_ticket(i.guild, id, i.user, number(selected)?)
                        .await?;
                    i.done(i.t("Ticket moved.", "نقلت التذكرة."))
                }
                "accept" | "keep" => {
                    i.app
                        .answer_close(i.guild, id, i.user, action == "accept")
                        .await?;
                    i.done(if action == "accept" {
                        i.t("Ticket closed.", "أغلقت التذكرة.")
                    } else {
                        i.t(
                            "It stays open. Tell us what is missing.",
                            "ستبقى مفتوحة. أخبرنا بما ينقص.",
                        )
                    })
                }
                "unclaim" => {
                    i.app.assign_ticket(i.guild, id, i.user, None).await?;
                    i.done(i.t("Claim released.", "ألغي الاستلام."))
                }
                "close" => i.modal(
                    &format!("t:closesave:{id}"),
                    i.t("Close ticket", "إغلاق التذكرة"),
                    vec![text_field(
                        "reason",
                        i.t("Reason", "السبب"),
                        "",
                        500,
                        true,
                        true,
                    )],
                ),
                "closesave" => {
                    i.app
                        .close_ticket(i.guild, id, Some(i.user), i.field("reason"))
                        .await?;
                    i.done(i.t("Ticket closed.", "أغلقت التذكرة."))
                }
                "reopen" => {
                    i.app.reopen_ticket(i.guild, id, i.user).await?;
                    i.done(i.t("Ticket reopened.", "أعيد فتح التذكرة."))
                }
                "rate" => {
                    let stars = (1..=5)
                        .rev()
                        .map(|n| ui::option(&format!("{n} / 5"), &n.to_string()))
                        .collect();
                    i.modal(
                        &format!("t:ratesave:{id}"),
                        i.t("Rate support", "تقييم الدعم"),
                        vec![
                            ui::label(i.t("Score", "التقييم"), ui::radio("score", stars)),
                            text_field("comment", i.t("Comment", "تعليق"), "", 500, true, false),
                        ],
                    )
                }
                "ratesave" => {
                    let score = i.field("score").parse().unwrap_or(0);
                    i.app
                        .rate_ticket(i.guild, id, i.user, score, i.field("comment"))
                        .await?;
                    i.done(i.t("Thank you for the rating.", "شكرا على تقييمك."))
                }
                "transcript" => transcript(i, id).await,
                "delete" => confirm_delete(i, id).await,
                _ => Err(Error::NotFound),
            }
        }
    }
}
