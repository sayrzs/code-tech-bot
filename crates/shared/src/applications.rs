//! Application forms: a panel with an Apply button, answers, staff review and an optional role.
use crate::{
    App, Error, Lang, Result, denied, invalid, now,
    perms::{self, Guild},
    questions::{self, Question},
    str_of, text_in,
};
use serde_json::{Value, json};
use tidewire::components::{self as ui, ComponentExt};

/// Discord shows at most five fields in one modal, so longer forms continue in another.
pub const PAGE: usize = 5;

#[derive(sqlx::FromRow, Clone, Debug)]
pub struct Form {
    pub id: i64,
    pub guild_id: String,
    pub title: String,
    pub description: String,
    pub accent: i32,
    pub questions: Vec<String>,
    pub channel_id: String,
    pub message_id: Option<String>,
    pub review_channel_id: String,
    pub reviewer_roles: Vec<String>,
    pub accept_role: Option<String>,
    pub cooldown_days: i32,
    pub enabled: bool,
    pub revision: i32,
}

#[derive(sqlx::FromRow, Clone, Debug)]
pub struct Application {
    pub id: i64,
    pub guild_id: String,
    pub form_id: i64,
    pub user_id: String,
    pub answers: Value,
    pub status: String,
    pub reviewer_id: Option<String>,
    pub decision: String,
    pub message_id: Option<String>,
    pub at: i64,
}

#[derive(Default)]
pub struct FormInput {
    pub title: String,
    pub description: String,
    pub accent: i32,
    pub questions: Vec<String>,
    pub channel: String,
    pub review_channel: String,
    pub reviewer_roles: Vec<String>,
    pub accept_role: Option<String>,
    pub cooldown_days: i32,
    pub enabled: bool,
}

fn form_card(form: &Form, lang: Lang, icon: Option<&str>) -> Result<Value> {
    let count = form.questions.len();
    let details = format!(
        "-# {count} {} · {}",
        lang.t("questions", "أسئلة"),
        lang.t(
            "Your answers are seen by staff only",
            "يرى الطاقم فقط إجاباتك"
        ),
    );
    Ok(ui::message(vec![ui::container(
        vec![
            crate::heading(&format!("## {}\n{}", form.title, form.description), icon),
            ui::separator(false),
            ui::text(&details),
            ui::row(vec![
                ui::button(
                    &format!("a:start:{}", form.id),
                    if form.enabled {
                        lang.t("Apply", "قدم الآن")
                    } else {
                        lang.t("Closed", "مغلق")
                    },
                    ui::Style::Success,
                )
                .disabled(!form.enabled),
            ]),
        ],
        Some(form.accent as u32),
    )])?)
}

impl App {
    pub async fn forms(&self, guild: &str) -> Result<Vec<Form>> {
        Ok(
            sqlx::query_as("SELECT * FROM forms WHERE guild_id=$1 ORDER BY id")
                .bind(guild)
                .fetch_all(&self.db)
                .await?,
        )
    }

    pub async fn form(&self, guild: &str, id: i64) -> Result<Form> {
        sqlx::query_as("SELECT * FROM forms WHERE guild_id=$1 AND id=$2")
            .bind(guild)
            .bind(id)
            .fetch_optional(&self.db)
            .await?
            .ok_or(Error::NotFound)
    }

    /// Create or edit a form and keep its message in step.
    pub async fn save_form(
        &self,
        guild: &str,
        actor: &str,
        existing: Option<(i64, i32)>,
        input: FormInput,
    ) -> Result<i64> {
        self.require_manager(guild, actor).await?;
        let title = text_in(&input.title, 1, 100)?;
        let description = text_in(&input.description, 0, 1500)?;
        let lines = questions::tidy(&input.questions, 15)?;
        if lines.is_empty() {
            return Err(invalid(
                "Add at least one question.",
                "أضف سؤالا واحدا على الأقل.",
            ));
        }
        if !(0..=365).contains(&input.cooldown_days) || !(0..=0xff_ffff).contains(&input.accent) {
            return Err(invalid(
                "One of the limits is out of range.",
                "أحد الحدود خارج النطاق المسموح.",
            ));
        }
        let snapshot = Guild::load(self, guild).await?;
        for role in &input.reviewer_roles {
            snapshot.role(role).ok_or(Error::NotFound)?;
        }
        if let Some(role) = &input.accept_role {
            let member = snapshot.require_member(self, actor).await?;
            snapshot.check_grantable(&member, role)?;
        }
        self.require_text_channel(guild, &input.channel).await?;
        self.require_text_channel(guild, &input.review_channel)
            .await?;
        let old = match existing {
            Some((id, _)) => Some(self.form(guild, id).await?),
            None if self.forms(guild).await?.len() >= 25 => {
                return Err(invalid(
                    "A server can have 25 forms.",
                    "الحد الأقصى 25 نموذجا.",
                ));
            }
            None => None,
        };
        let sql = if existing.is_some() {
            "UPDATE forms SET title=$2, description=$3, accent=$4, questions=$5, channel_id=$6, review_channel_id=$7,
             reviewer_roles=$8, accept_role=$9, cooldown_days=$10, enabled=$11, revision=revision+1
             WHERE guild_id=$1 AND id=$12 AND revision=$13 RETURNING *"
        } else {
            "INSERT INTO forms (guild_id, title, description, accent, questions, channel_id, review_channel_id,
             reviewer_roles, accept_role, cooldown_days, enabled) VALUES ($1,$2,$3,$4,$5,$6,$7,$8,$9,$10,$11) RETURNING *"
        };
        let mut query = sqlx::query_as(sql)
            .bind(guild)
            .bind(&title)
            .bind(description)
            .bind(input.accent)
            .bind(lines)
            .bind(input.channel)
            .bind(input.review_channel)
            .bind(input.reviewer_roles)
            .bind(input.accept_role)
            .bind(input.cooldown_days)
            .bind(input.enabled);
        if let Some((id, revision)) = existing {
            query = query.bind(id).bind(revision);
        }
        let form: Form = query
            .fetch_optional(&self.db)
            .await?
            .ok_or(Error::Conflict)?;
        let card = form_card(&form, self.lang(guild).await?, snapshot.icon().as_deref())?;
        let message = old
            .filter(|o| o.channel_id == form.channel_id)
            .and_then(|o| o.message_id);
        let message = self
            .post(&form.channel_id, message.as_deref(), card)
            .await?;
        sqlx::query("UPDATE forms SET message_id=$2 WHERE id=$1")
            .bind(form.id)
            .bind(message)
            .execute(&self.db)
            .await?;
        self.audit(guild, actor, "form.saved", &title).await?;
        Ok(form.id)
    }

    pub async fn delete_form(&self, guild: &str, actor: &str, id: i64) -> Result<()> {
        self.require_manager(guild, actor).await?;
        let form = self.form(guild, id).await?;
        sqlx::query("DELETE FROM forms WHERE id=$1")
            .bind(id)
            .execute(&self.db)
            .await?;
        if let Some(message) = form.message_id
            && let Err(error) = self
                .discord
                .delete_messages(&form.channel_id, &[message], "Form deleted")
                .await
        {
            tracing::warn!(%guild, %error, "form message not deleted");
        }
        self.audit(guild, actor, "form.deleted", &form.title).await
    }

    /// The unanswered questions of the page this member is on. Starts a draft when there is none.
    pub async fn application_page(
        &self,
        guild: &str,
        form: i64,
        user: &str,
        restart: bool,
    ) -> Result<(Form, usize)> {
        let form = self.form(guild, form).await?;
        if !form.enabled {
            return Err(denied(
                "This form is closed right now.",
                "هذا النموذج مغلق حاليا.",
            ));
        }
        let last: Option<Application> = sqlx::query_as(
            "SELECT * FROM applications WHERE form_id=$1 AND user_id=$2 ORDER BY id DESC LIMIT 1",
        )
        .bind(form.id)
        .bind(user)
        .fetch_optional(&self.db)
        .await?;
        let answered = match last {
            Some(a) if a.status == "draft" => {
                let done = a.answers.as_array().map_or(0, Vec::len);
                // A form edited meanwhile, or a fresh click on Apply, starts over.
                if restart || done >= form.questions.len() {
                    sqlx::query("UPDATE applications SET answers='[]' WHERE id=$1")
                        .bind(a.id)
                        .execute(&self.db)
                        .await?;
                    0
                } else {
                    done
                }
            }
            Some(a) if a.status == "open" => {
                return Err(denied(
                    "Your application is already being reviewed.",
                    "طلبك قيد المراجعة بالفعل.",
                ));
            }
            Some(a) if now() - a.at < i64::from(form.cooldown_days) * 86_400 => {
                return Err(denied(
                    "You applied recently. Try again later.",
                    "قدمت مؤخرا. حاول لاحقا.",
                ));
            }
            _ => {
                sqlx::query(
                    "INSERT INTO applications (guild_id, form_id, user_id, at) VALUES ($1,$2,$3,$4) ON CONFLICT DO NOTHING",
                )
                .bind(guild)
                .bind(form.id)
                .bind(user)
                .bind(now())
                .execute(&self.db)
                .await?;
                0
            }
        };
        Ok((form, answered))
    }

    /// Store one page of answers. True when that was the last one and staff have the application.
    pub async fn answer_application(
        &self,
        guild: &str,
        form: i64,
        user: &str,
        from: usize,
        answers: Vec<String>,
    ) -> Result<bool> {
        let form = self.form(guild, form).await?;
        let page: Vec<Value> = form
            .questions
            .iter()
            .skip(from)
            .take(PAGE)
            .zip(answers)
            .map(|(line, answer)| {
                let question = Question::parse(line)?;
                let answer = question.check(&answer)?;
                Ok(json!([question.label, answer]))
            })
            .collect::<Result<_>>()?;
        let done = from + page.len() == form.questions.len();
        // The length check refuses a page sent twice or out of order.
        let saved: Option<Application> = sqlx::query_as(
            "UPDATE applications SET answers = answers || $4, status = CASE WHEN $5 THEN 'open' ELSE 'draft' END, at=$6
             WHERE form_id=$1 AND user_id=$2 AND status='draft' AND jsonb_array_length(answers)=$3 RETURNING *",
        )
        .bind(form.id)
        .bind(user)
        .bind(from as i32)
        .bind(Value::Array(page))
        .bind(done)
        .bind(now())
        .fetch_optional(&self.db)
        .await?;
        let application =
            saved.ok_or_else(|| denied("Start the form again.", "ابدأ النموذج من جديد."))?;
        if !done {
            return Ok(false);
        }
        let sent = async {
            let card = self.review_card(&form, &application).await?;
            self.post(&form.review_channel_id, None, card).await
        }
        .await;
        match sent {
            Ok(message) => {
                sqlx::query("UPDATE applications SET message_id=$2 WHERE id=$1")
                    .bind(application.id)
                    .bind(message)
                    .execute(&self.db)
                    .await?;
            }
            // It is stored and visible in the dashboard, so the applicant has not lost it.
            Err(error) => tracing::warn!(%guild, %error, "application not posted for review"),
        }
        Ok(true)
    }

    async fn review_card(&self, form: &Form, a: &Application) -> Result<Value> {
        let lang = self.lang(&form.guild_id).await?;
        let status = match a.status.as_str() {
            "accepted" => lang.t("Accepted", "مقبول"),
            "denied" => lang.t("Denied", "مرفوض"),
            _ => lang.t("Waiting for review", "بانتظار المراجعة"),
        };
        let icon = self.avatar(&form.guild_id, &a.user_id).await;
        let mut cards = vec![crate::heading(
            &format!(
                "## {}\n<@{}> · <t:{}:R>\n-# {status}",
                form.title, a.user_id, a.at
            ),
            icon.as_deref(),
        )];
        cards.extend(questions::blocks(&a.answers));
        if let Some(reviewer) = &a.reviewer_id {
            cards.push(ui::separator(true));
            cards.push(ui::text(&format!(
                "**{status}** <@{reviewer}>\n{}",
                a.decision
            )));
        } else {
            cards.push(ui::row(vec![
                ui::button(
                    &format!("a:accept:{}", a.id),
                    lang.t("Accept", "قبول"),
                    ui::Style::Success,
                ),
                ui::button(
                    &format!("a:deny:{}", a.id),
                    lang.t("Deny", "رفض"),
                    ui::Style::Danger,
                ),
            ]));
        }
        let accent = match a.status.as_str() {
            "accepted" => 0x2eb67d,
            "denied" => 0xd9534f,
            _ => form.accent as u32,
        };
        Ok(ui::message(vec![ui::container(cards, Some(accent))])?)
    }

    pub async fn applications(&self, guild: &str) -> Result<Vec<Application>> {
        Ok(sqlx::query_as(
            "SELECT * FROM applications WHERE guild_id=$1 AND status <> 'draft' ORDER BY (status='open') DESC, id DESC LIMIT 100",
        )
        .bind(guild)
        .fetch_all(&self.db)
        .await?)
    }

    /// Accept or deny once. The role is given before the decision is final, so a failure can be retried.
    pub async fn decide_application(
        &self,
        guild: &str,
        actor: &str,
        id: i64,
        accept: bool,
        note: &str,
    ) -> Result<()> {
        let note = text_in(note, 0, 1000)?;
        let a: Application =
            sqlx::query_as("SELECT * FROM applications WHERE guild_id=$1 AND id=$2")
                .bind(guild)
                .bind(id)
                .fetch_optional(&self.db)
                .await?
                .ok_or(Error::NotFound)?;
        let form = self.form(guild, a.form_id).await?;
        let snapshot = Guild::load(self, guild).await?;
        let member = snapshot.require_member(self, actor).await?;
        if !member.manages_guild() && !member.in_any(&form.reviewer_roles) {
            return Err(denied(
                "Only this form's reviewers can decide.",
                "القرار لمراجعي هذا النموذج فقط.",
            ));
        }
        if actor == a.user_id {
            return Err(denied(
                "You cannot review your own application.",
                "لا يمكنك مراجعة طلبك.",
            ));
        }
        if a.status != "open" {
            return Err(denied(
                "This application was already decided.",
                "تم البت في هذا الطلب من قبل.",
            ));
        }
        if let Some(role) = form.accept_role.as_deref().filter(|_| accept) {
            snapshot.check_assignable(role)?;
            self.discord
                .add_role(guild, &a.user_id, role, "Application accepted")
                .await?;
        }
        let decided: Option<Application> = sqlx::query_as(
            "UPDATE applications SET status=$2, reviewer_id=$3, decision=$4 WHERE id=$1 AND status='open' RETURNING *",
        )
        .bind(id)
        .bind(if accept { "accepted" } else { "denied" })
        .bind(actor)
        .bind(&note)
        .fetch_optional(&self.db)
        .await?;
        let decided = decided.ok_or(Error::Conflict)?;
        self.audit(
            guild,
            actor,
            if accept {
                "application.accepted"
            } else {
                "application.denied"
            },
            &a.user_id,
        )
        .await?;
        let told: Result<()> = async {
            if let Some(message) = &decided.message_id {
                let card = self.review_card(&form, &decided).await?;
                self.discord
                    .edit_message(&form.review_channel_id, message, card)
                    .await?;
            }
            let lang = self.lang(guild).await?;
            let result = if accept {
                lang.t("Your application was accepted.", "تم قبول طلبك.")
            } else {
                lang.t("Your application was not accepted.", "لم يقبل طلبك.")
            };
            let card = ui::message(vec![ui::container(
                vec![crate::heading(
                    &format!(
                        "## {}\n{result}\n{note}\n-# {}",
                        form.title,
                        snapshot.name()
                    ),
                    snapshot.icon().as_deref(),
                )],
                Some(form.accent as u32),
            )])?;
            self.discord.dm(&a.user_id, card).await
        }
        .await;
        // Closed direct messages must not undo a decision.
        if let Err(error) = told {
            tracing::info!(%guild, %error, "applicant or review message not updated");
        }
        Ok(())
    }

    /// Edit the message if it still exists, otherwise send a new one. Returns its id.
    pub(crate) async fn post(
        &self,
        channel: &str,
        message: Option<&str>,
        card: Value,
    ) -> Result<String> {
        if let Some(message) = message {
            match self
                .discord
                .edit_message(channel, message, card.clone())
                .await
            {
                Ok(()) => return Ok(message.to_owned()),
                Err(Error::Discord(tidewire::Error::Api { status: 404, .. })) => {}
                Err(e) => return Err(e),
            }
        }
        let sent = self.discord.send(channel, card, vec![]).await?;
        Ok(str_of(&sent, "id").to_owned())
    }

    /// A member's picture for a card. Missing members simply have none.
    pub(crate) async fn avatar(&self, guild: &str, user: &str) -> Option<String> {
        let member = self.discord.member(guild, user).await.ok()??;
        Some(perms::avatar_url(&member["user"]))
    }
}
