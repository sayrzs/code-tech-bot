//! Applying through a form and reviewing the result.
use super::{In, number, text_field};
use crate::Reply;
use guild_shared::{
    Error, Result,
    applications::PAGE,
    invalid,
    questions::{Kind, Question},
};
use tidewire::{
    Value,
    components::{self as ui, ComponentExt, Style},
};

/// Read one submitted answer as the text the services check.
pub(super) fn answer(i: &In<'_>, line: &str, id: &str) -> Result<String> {
    Ok(match Question::parse(line)?.kind {
        Kind::Many(_) => i.values(id).join(", "),
        Kind::File => i
            .ctx
            .uploaded(id)
            .iter()
            .filter_map(|f| f["url"].as_str())
            .collect::<Vec<_>>()
            .join("\n"),
        _ => i.field(id).to_owned(),
    })
}

pub(super) fn fields(lines: &[String]) -> Result<Vec<Value>> {
    lines
        .iter()
        .enumerate()
        .map(|(n, line)| Ok(Question::parse(line)?.field(&format!("q{n}"))))
        .collect()
}

async fn page(i: &In<'_>, form: i64, restart: bool) -> Result<Reply> {
    let (form, from) = i
        .app
        .application_page(i.guild, form, i.user, restart)
        .await?;
    let end = (from + PAGE).min(form.questions.len());
    i.modal(
        &format!("a:page:{}:{from}", form.id),
        &form.title,
        fields(&form.questions[from..end])?,
    )
}

/// `/apply`: pick one of the open forms.
pub(super) async fn command(i: &In<'_>) -> Result<Reply> {
    let options: Vec<Value> = i
        .app
        .forms(i.guild)
        .await?
        .iter()
        .filter(|f| f.enabled)
        .map(|f| ui::option(&f.title, &f.id.to_string()))
        .collect();
    if options.is_empty() {
        return i.done(i.t(
            "No applications are open right now.",
            "لا توجد طلبات مفتوحة حاليا.",
        ));
    }
    i.card(vec![
        ui::text(&format!("## {}", i.t("Apply", "التقديم"))),
        ui::row(vec![
            ui::string_select("a:choose", options).placeholder(i.t("Choose a form", "اختر نموذجا")),
        ]),
    ])
}

pub(super) async fn component(i: &In<'_>, action: &str, args: &[&str]) -> Result<Reply> {
    if action == "choose" {
        let chosen = i.ctx.selected_values().first().and_then(Value::as_str);
        return page(i, number(chosen)?, true).await;
    }
    let id = number(args.first().copied())?;
    match action {
        "start" => page(i, id, true).await,
        "more" => page(i, id, false).await,
        "page" => {
            let from =
                usize::try_from(number(args.get(1).copied())?).map_err(|_| Error::NotFound)?;
            let form = i.app.form(i.guild, id).await?;
            let answers = form
                .questions
                .iter()
                .skip(from)
                .take(PAGE)
                .enumerate()
                .map(|(n, line)| answer(i, line, &format!("q{n}")))
                .collect::<Result<_>>()?;
            if i.app
                .answer_application(i.guild, id, i.user, from, answers)
                .await?
            {
                return i.done(i.t(
                    "Your application was sent. You will get a message when it is decided.",
                    "أرسل طلبك. ستصلك رسالة عند البت فيه.",
                ));
            }
            i.card(vec![
                ui::text(&format!(
                    "**{}**\n-# {} / {}",
                    i.t("Saved so far", "تم حفظ إجاباتك"),
                    from + PAGE,
                    form.questions.len()
                )),
                ui::row(vec![ui::button(
                    &format!("a:more:{id}"),
                    i.t("Continue", "متابعة"),
                    Style::Primary,
                )]),
            ])
        }
        "accept" | "deny" => i.modal(
            &format!("a:decide:{id}:{action}"),
            if action == "accept" {
                i.t("Accept application", "قبول الطلب")
            } else {
                i.t("Deny application", "رفض الطلب")
            },
            vec![text_field(
                "note",
                i.t(
                    "Message to the applicant (optional)",
                    "رسالة لمقدم الطلب (اختياري)",
                ),
                "",
                1000,
                true,
                false,
            )],
        ),
        "decide" => {
            let accept = match args.get(1) {
                Some(&"accept") => true,
                Some(&"deny") => false,
                _ => return Err(invalid("Unknown decision.", "قرار غير معروف.")),
            };
            i.app
                .decide_application(i.guild, i.user, id, accept, i.field("note"))
                .await?;
            i.done(i.t(
                "Decision saved and sent to the applicant.",
                "حفظ القرار وأرسل لمقدم الطلب.",
            ))
        }
        _ => Err(Error::NotFound),
    }
}
