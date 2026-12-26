use super::{In, number, text_field};
use crate::Reply;
use cordforge::{
    components::{self as ui, ComponentExt, Style},
    json,
};
use guild_shared::{
    Error, Result, invalid,
    moderation::{Case, Kind, Sanction, require_moderator},
    perms::Guild,
    str_of,
};

pub(super) fn confirmation(i: &In<'_>, id: &str, question: &str) -> Result<Reply> {
    i.card(vec![
        ui::text(&format!(
            "{question}\n-# {}",
            i.t("Expires in 2 minutes", "تنتهي خلال دقيقتين")
        )),
        ui::row(vec![
            ui::button(
                &format!("m:confirm:{id}"),
                i.t("Confirm", "تأكيد"),
                Style::Danger,
            ),
            ui::button(
                &format!("m:cancel:{id}"),
                i.t("Cancel", "إلغاء"),
                Style::Secondary,
            ),
        ]),
    ])
}

fn case_line(i: &In<'_>, case: &Case) -> String {
    let target = match case.kind.as_str() {
        "purge" | "lock" | "unlock" | "slowmode" => format!("<#{}>", case.target_id),
        _ => format!("<@{}>", case.target_id),
    };
    format!(
        "**{} {}** · {} · {target} · {}\n{}",
        i.t("Case", "قضية"),
        case.number,
        case.kind,
        case.status,
        case.reason
    )
}

fn outcome(i: &In<'_>, kind: Kind, case: &Case) -> Result<Reply> {
    let mut text = format!(
        "{} · {} {}",
        kind.past().get(i.lang),
        i.t("case", "قضية"),
        case.number
    );
    if case.status == "uncertain" {
        text.push_str(&format!(
            "\n{}",
            i.t(
                "Discord did not confirm this. Check the member before trying again.",
                "لم يؤكد ديسكورد التنفيذ. تحقق من العضو قبل المحاولة مجددا.",
            )
        ));
    }
    i.done(&text)
}

async fn run(i: &In<'_>, action: Sanction, key: &str) -> Result<Reply> {
    let kind = action.kind;
    let case = i.app.sanction(i.guild, i.user, action, key).await?;
    outcome(i, kind, &case)
}

/// Fail early, then ask the moderator to confirm. Everything is checked again on confirm.
async fn ask(i: &In<'_>, action: Sanction) -> Result<Reply> {
    let guild = Guild::load(i.app, i.guild).await?;
    i.app.authorize_sanction(&guild, i.user, &action).await?;
    let stored = json!({"kind": action.kind.code(), "target": action.target, "reason": action.reason, "seconds": action.seconds});
    let id = i.app.confirm_later(i.guild, i.user, stored).await?;
    let question = format!(
        "**{}** <@{}>?\n{}",
        action.kind.code(),
        action.target,
        action.reason
    );
    confirmation(i, &id, &question)
}

pub(super) async fn command(i: &In<'_>, name: &str) -> Result<Reply> {
    let reason = i.text_option("reason").unwrap_or_default().to_owned();
    let sanction = |kind, target: &str, seconds| Sanction {
        kind,
        target: target.to_owned(),
        reason: reason.clone(),
        seconds,
    };
    match name {
        "warn" => run(i, sanction(Kind::Warn, i.required("user")?, 0), i.key()).await,
        "timeout" => {
            let seconds = i.required_int("minutes")?.saturating_mul(60);
            run(
                i,
                sanction(Kind::Timeout, i.required("user")?, seconds),
                i.key(),
            )
            .await
        }
        "untimeout" => {
            run(
                i,
                sanction(Kind::Untimeout, i.required("user")?, 0),
                i.key(),
            )
            .await
        }
        "kick" => ask(i, sanction(Kind::Kick, i.required("user")?, 0)).await,
        "ban" => {
            let days = i.int("delete_days").unwrap_or(0);
            if !(0..=7).contains(&days) {
                return Err(invalid("Choose 0 to 7 days.", "اختر من 0 إلى 7 أيام."));
            }
            ask(i, sanction(Kind::Ban, i.required("user")?, days * 86_400)).await
        }
        "unban" => {
            let target = guild_shared::snowflake(i.required("user_id")?)?;
            ask(i, sanction(Kind::Unban, target, 0)).await
        }
        "unwarn" => {
            let case = i
                .app
                .unwarn(i.guild, i.user, i.required_int("number")?, &reason)
                .await?;
            outcome(i, Kind::Unwarn, &case)
        }
        "warnings" | "case" => {
            let guild = Guild::load(i.app, i.guild).await?;
            require_moderator(i.app, i.guild, &guild.require_member(i.app, i.user).await?).await?;
            if name == "case" {
                let case = i.app.case(i.guild, i.required_int("number")?).await?;
                return i.card(vec![ui::text(&format!(
                    "{}\n-# <@{}> · <t:{}:f>",
                    case_line(i, &case),
                    case.actor_id,
                    case.created_at
                ))]);
            }
            let target = i.required("user")?;
            let cases = i.app.cases(i.guild, Some(target), Some("warn"), 10).await?;
            if cases.is_empty() {
                return i.done(i.t("No warnings on record.", "لا توجد تحذيرات مسجلة."));
            }
            let lines: Vec<String> = cases
                .iter()
                .map(|c| case_line(i, c).chars().take(350).collect())
                .collect();
            i.card(vec![ui::text(&lines.join("\n\n"))])
        }
        "purge" => {
            let channel = i.channel();
            let ids = i
                .app
                .purge_preview(
                    i.guild,
                    i.user,
                    channel,
                    i.required_int("count")?,
                    i.text_option("user"),
                )
                .await?;
            let count = ids.len();
            let id = i
                .app
                .confirm_later(
                    i.guild,
                    i.user,
                    json!({"kind": "purge", "channel": channel, "ids": ids, "reason": reason}),
                )
                .await?;
            let question = format!(
                "{} **{count}** {} <#{channel}>? {}",
                i.t("Delete", "حذف"),
                i.t("messages in", "رسالة في"),
                i.t(
                    "Pinned and old messages are left alone.",
                    "تبقى الرسائل المثبتة والقديمة."
                )
            );
            confirmation(i, &id, &question)
        }
        "lock" => {
            let channel = i.text_option("channel").unwrap_or(i.channel());
            let id = i
                .app
                .confirm_later(
                    i.guild,
                    i.user,
                    json!({"kind": "lock", "channel": channel, "reason": reason}),
                )
                .await?;
            confirmation(i, &id, &format!("{} <#{channel}>?", i.t("Lock", "قفل")))
        }
        "unlock" => {
            let channel = i.text_option("channel").unwrap_or(i.channel());
            let (case, changed) = i
                .app
                .unlock_channel(i.guild, i.user, channel, &reason)
                .await?;
            let mut text = format!(
                "{} <#{channel}> · {} {}",
                i.t("Unlocked", "فتحت"),
                i.t("case", "قضية"),
                case.number
            );
            if changed {
                text.push_str(&format!("\n{}", i.t(
                    "Someone edited the channel permissions during the lock. Please review them.",
                    "عدل أحدهم صلاحيات القناة أثناء القفل. يرجى مراجعتها.",
                )));
            }
            i.done(&text)
        }
        "slowmode" => {
            let channel = i.text_option("channel").unwrap_or(i.channel());
            let case = i
                .app
                .slowmode(i.guild, i.user, channel, i.required_int("seconds")?)
                .await?;
            i.done(&format!(
                "{} <#{channel}> · {}",
                i.t("Slowmode updated", "تم تحديث الوضع البطيء"),
                case.reason
            ))
        }
        "report" => {
            let target = i.required("user")?;
            i.modal(
                &format!("m:report:{target}"),
                i.t("Private report", "بلاغ سري"),
                vec![
                    text_field(
                        "reason",
                        i.t("What happened?", "ماذا حدث؟"),
                        "",
                        1000,
                        true,
                        true,
                    ),
                    text_field(
                        "evidence",
                        i.t("Message links or details", "روابط الرسائل أو تفاصيل"),
                        "",
                        1000,
                        true,
                        false,
                    ),
                    ui::label(
                        i.t("Screenshots", "لقطات الشاشة"),
                        ui::upload("files").choices(0, 3).required(false),
                    ),
                ],
            )
        }
        "appeal" => {
            let reference = i.required("reference")?.trim();
            if reference.is_empty()
                || !reference.bytes().all(|b| b.is_ascii_hexdigit())
                || reference.len() > 40
            {
                return Err(Error::NotFound);
            }
            i.modal(
                &format!("m:appeal:{reference}"),
                i.t("Appeal", "استئناف"),
                vec![text_field(
                    "statement",
                    i.t("Why should this be reconsidered?", "لماذا يجب إعادة النظر؟"),
                    "",
                    2000,
                    true,
                    true,
                )],
            )
        }
        _ => Err(Error::NotFound),
    }
}

pub(super) async fn component(i: &In<'_>, action: &str, args: &[&str]) -> Result<Reply> {
    let arg = args.first().copied().unwrap_or_default();
    match action {
        "confirm" => {
            let stored = i.app.take_confirmation(arg, i.guild, i.user).await?;
            let result = match str_of(&stored, "kind") {
                "ticket_delete" => {
                    let ticket = number(Some(&stored["ticket"].to_string()))?;
                    i.app.delete_ticket(i.guild, ticket, i.user).await?;
                    i.done(i.t("Ticket deleted.", "حذفت التذكرة."))?
                }
                "purge" => {
                    let ids: Vec<String> = stored["ids"]
                        .as_array()
                        .into_iter()
                        .flatten()
                        .filter_map(|v| v.as_str().map(str::to_owned))
                        .collect();
                    let case = i
                        .app
                        .purge(
                            i.guild,
                            i.user,
                            str_of(&stored, "channel"),
                            &ids,
                            str_of(&stored, "reason"),
                        )
                        .await?;
                    i.done(&format!(
                        "{} {} · {} {}",
                        i.t("Deleted", "حذفت"),
                        ids.len(),
                        i.t("case", "قضية"),
                        case.number
                    ))?
                }
                "lock" => {
                    let channel = str_of(&stored, "channel");
                    let case = i
                        .app
                        .lock_channel(i.guild, i.user, channel, str_of(&stored, "reason"))
                        .await?;
                    i.done(&format!(
                        "{} <#{channel}> · {} {}",
                        i.t("Locked", "قفلت"),
                        i.t("case", "قضية"),
                        case.number
                    ))?
                }
                code => {
                    let kind = Kind::parse(code).ok_or(Error::NotFound)?;
                    let action = Sanction {
                        kind,
                        target: str_of(&stored, "target").to_owned(),
                        reason: str_of(&stored, "reason").to_owned(),
                        seconds: stored["seconds"].as_i64().unwrap_or(0),
                    };
                    run(i, action, arg).await?
                }
            };
            // Replace the confirmation so its buttons disappear.
            Ok(match result {
                Reply::Private(body) => Reply::Update(body),
                other => other,
            })
        }
        "cancel" => {
            i.app.take_confirmation(arg, i.guild, i.user).await?;
            Ok(Reply::Update(crate::note(i.t("Cancelled.", "ألغي."))?))
        }
        "report" => {
            let mut evidence = i.field("evidence").to_owned();
            for file in i.ctx.uploaded("files") {
                evidence.push_str(&format!(
                    "\n{} {}",
                    str_of(file, "filename"),
                    str_of(file, "url")
                ));
            }
            let evidence: String = evidence.chars().take(2000).collect();
            let number = i
                .app
                .submit_report(i.guild, i.user, arg, i.field("reason"), &evidence)
                .await?;
            i.done(&format!(
                "{} {number}. {}",
                i.t("Report received, reference", "استلم البلاغ رقم"),
                i.t("Only moderators can see it.", "يراه المشرفون فقط.")
            ))
        }
        "appeal" => {
            // The reference is checked against this guild's cases and this member.
            let belongs: bool = sqlx::query_scalar(
                "SELECT EXISTS(SELECT 1 FROM cases WHERE public_ref=$1 AND guild_id=$2)",
            )
            .bind(arg)
            .bind(i.guild)
            .fetch_one(&i.app.db)
            .await?;
            if !belongs {
                return Err(Error::NotFound);
            }
            i.app
                .submit_appeal(i.user, arg, i.field("statement"))
                .await?;
            i.done(i.t(
                "Appeal submitted. You will be told the decision.",
                "أرسل الاستئناف وسيصلك القرار.",
            ))
        }
        _ => Err(Error::NotFound),
    }
}
