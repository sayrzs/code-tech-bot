//! State changes. Each checks the session, origin, token and current Discord permissions first.
use crate::{Access, Fields, Need, Reject, Web, api::SWITCHES, language};
use axum::{
    Json,
    body::Bytes,
    extract::{Multipart, Path, State},
    http::{HeaderMap, StatusCode},
    response::{IntoResponse, Response},
};
use guild_shared::{
    Error,
    applications::FormInput,
    flow::TypeOptions,
    invalid,
    moderation::{Kind, Sanction},
    protection::Windows,
    rules::RuleInput,
    settings::{self, module},
    snowflake,
    tickets::TypeInput,
};
use tidewire::Value;

async fn authorize(
    web: &Web,
    headers: &HeaderMap,
    fields: &Fields,
    guild: &str,
    need: Need,
) -> Result<(String, Access), Reject> {
    let session = web.verify_write(headers, fields).await?;
    let access = web.access(guild, &session.user_id, false).await?;
    if !access.allows(need) {
        return Err(Reject::status(StatusCode::FORBIDDEN));
    }
    Ok((session.user_id, access))
}

fn success(headers: &HeaderMap) -> Response {
    let message = language(headers).t("Saved.", "تم الحفظ.");
    Json(serde_json::json!({"ok": message})).into_response()
}

pub async fn settings(
    State(web): State<Web>,
    Path((guild, key)): Path<(String, String)>,
    headers: HeaderMap,
    body: Bytes,
) -> Result<Response, Reject> {
    let fields = Fields::parse(&body);
    let spec = module(&key)?;
    let (user, _) = authorize(&web, &headers, &fields, &guild, Need::Manage).await?;
    let mut patch = serde_json::Map::new();
    for field in spec.fields {
        patch.insert(
            field.key.to_owned(),
            settings::parse(field, fields.all(field.key))?,
        );
    }
    let revision = fields.int("revision")? as i32;
    let revision = web
        .app
        .save_settings(&guild, &key, patch, revision, &user)
        .await?;
    // The form carries on from this revision without waiting for a reload.
    let message = language(&headers).t("Saved.", "تم الحفظ.");
    Ok(Json(serde_json::json!({"ok": message, "revision": revision})).into_response())
}

fn optional(value: &str) -> Option<&str> {
    Some(value).filter(|v| !v.is_empty())
}

/// An id and the revision the form was rendered with, or None for a new record.
fn existing(fields: &Fields) -> Result<Option<(i64, i32)>, Error> {
    if fields.get("id").is_empty() {
        Ok(None)
    } else {
        Ok(Some((fields.int("id")?, fields.int("revision")? as i32)))
    }
}

fn color(value: &str) -> Result<i32, Error> {
    i32::from_str_radix(value.trim_start_matches('#'), 16)
        .ok()
        .filter(|c| (0..=0xff_ffff).contains(c))
        .ok_or_else(|| invalid("Choose a color.", "اختر لونا."))
}

fn confirmed(fields: &Fields) -> Result<(), Error> {
    if fields.get("confirm") == "yes" {
        Ok(())
    } else {
        Err(invalid("Confirm this action first.", "أكد الإجراء أولا."))
    }
}

pub async fn action(
    State(web): State<Web>,
    Path((guild, name)): Path<(String, String)>,
    headers: HeaderMap,
    body: Bytes,
) -> Result<Response, Reject> {
    let f = Fields::parse(&body);
    let need = match name.split('.').next().unwrap_or_default() {
        "ticket" | "duty" => Need::Support,
        "reply" | "block" => Need::Manage,
        "type" | "panel" | "rule" => Need::Manage,
        "case" => Need::Moderate,
        "report" | "appeal" => Need::Moderate,
        "automod" => Need::Manage,
        "protection" => Need::Manage,
        "welcome" => Need::Manage,
        "rolepanel" => Need::Manage,
        "verification" => Need::Manage,
        "reward" | "badge" => Need::Manage,
        "giveaway" => Need::Manage,
        "suggestion" | "form" | "application" | "module" => Need::Manage,
        _ => return Err(Reject::status(StatusCode::NOT_FOUND)),
    };
    let (user, access) = authorize(&web, &headers, &f, &guild, need).await?;
    let app = &web.app;
    let (g, u) = (guild.as_str(), user.as_str());
    match name.as_str() {
        "ticket.claim" | "ticket.release" | "ticket.transfer" | "ticket.close"
        | "ticket.reopen" | "ticket.delete" | "ticket.add" | "ticket.remove" | "ticket.rename"
        | "ticket.priority" | "ticket.note" | "ticket.reply" | "ticket.ask" | "ticket.move"
        | "ticket.merge" | "ticket.tags" | "ticket.share" | "ticket.unshare" => {
            let id = f.int("id")?;
            // The service checks the ticket's own team again against live roles.
            let ticket = app.ticket(g, id).await?;
            if !access.manage && !access.ticket_types.contains(&ticket.type_id) {
                return Err(Reject::status(StatusCode::FORBIDDEN));
            }
            match name.as_str() {
                "ticket.claim" => app.claim_ticket(g, id, u).await?,
                "ticket.priority" => {
                    app.set_priority(g, id, u, f.int("priority")? as i32)
                        .await?
                }
                "ticket.note" => app.add_note(g, id, u, f.get("note")).await?,
                "ticket.reply" => {
                    // A typed message wins over the chosen saved reply.
                    let mut body = f.get("body").trim().to_owned();
                    if body.is_empty() && !f.get("saved").is_empty() {
                        let id = f.int("saved")?;
                        body = app
                            .saved_replies(g)
                            .await?
                            .into_iter()
                            .find(|r| r.id == id)
                            .ok_or(Error::NotFound)?
                            .body;
                    }
                    app.reply_ticket(g, id, u, &body).await?
                }
                "ticket.release" => app.assign_ticket(g, id, u, None).await?,
                "ticket.transfer" => {
                    app.assign_ticket(g, id, u, Some(snowflake(f.get("user"))?))
                        .await?
                }
                "ticket.close" => app.close_ticket(g, id, Some(u), f.get("reason")).await?,
                "ticket.ask" => {
                    app.request_close(g, id, u, f.get("reason"), f.int("hours").unwrap_or(0))
                        .await?
                }
                "ticket.move" => app.move_ticket(g, id, u, f.int("type")?).await?,
                "ticket.merge" => app.merge_ticket(g, id, u, f.int("into")?).await?,
                "ticket.share" => {
                    let url = app.share_transcript(g, id, u, f.int("days")?).await?;
                    let message = language(&headers).t("Link made.", "أنشئ الرابط.");
                    return Ok(Json(serde_json::json!({"ok": message, "url": url})).into_response());
                }
                "ticket.unshare" => app.unshare_transcript(g, id, u).await?,
                "ticket.tags" => app.set_tags(g, id, u, f.get("tags")).await?,
                "ticket.reopen" => app.reopen_ticket(g, id, u).await?,
                "ticket.add" => {
                    app.set_participant(g, id, u, snowflake(f.get("user"))?, true)
                        .await?
                }
                "ticket.remove" => {
                    app.set_participant(g, id, u, snowflake(f.get("user"))?, false)
                        .await?
                }
                "ticket.rename" => app.rename_ticket(g, id, u, f.get("name")).await?,
                _ => {
                    confirmed(&f)?;
                    app.delete_ticket(g, id, u).await?;
                }
            }
        }
        "duty.set" => app.set_duty(g, u, f.get("on") == "true").await?,
        "rule.save" => {
            let input = RuleInput {
                type_id: f.int("type")?,
                words: f.get("words").into(),
                channels: f.all("channels").to_vec(),
                action: f.get("action").into(),
                priority: optional(f.get("priority")).and_then(|p| p.parse().ok()),
                tag: f.get("tag").into(),
                enabled: f.get("enabled") == "on",
            };
            app.save_rule(g, u, existing(&f)?, input).await?;
        }
        "rule.delete" => app.delete_rule(g, u, f.int("id")?).await?,
        "reply.save" => app.save_reply(g, u, f.get("name"), f.get("body")).await?,
        "reply.delete" => app.delete_reply(g, u, f.int("id")?).await?,
        "block.add" => {
            app.block_member(g, u, f.get("user"), f.get("reason"))
                .await?
        }
        "block.remove" => app.unblock_member(g, u, f.get("user")).await?,
        "type.save" => {
            let input = TypeInput {
                name: f.get("name").into(),
                description: f.get("description").into(),
                category_id: f.get("category").into(),
                staff_roles: f.all("staff_roles").to_vec(),
                log_channel_id: optional(f.get("log_channel")).map(str::to_owned),
                accent: color(f.get("accent"))?,
                questions: f.get("questions").lines().map(str::to_owned).collect(),
                enabled: f.get("enabled") == "on",
                max_open: f.int("max_open")? as i32,
                cooldown_secs: (f.int("cooldown")?.saturating_mul(60))
                    .try_into()
                    .unwrap_or(-1),
                inactivity_hours: f.int("inactivity")? as i32,
                retention_days: f.int("retention")? as i32,
                options: TypeOptions {
                    claim_mode: f.get("claim_mode").into(),
                    welcome: f.get("welcome").into(),
                    channel_name: f.get("channel_name").into(),
                    ping: f.get("ping") == "on",
                    hours_from: f.get("hours_from").into(),
                    hours_to: f.get("hours_to").into(),
                    utc_offset: f.int("utc_offset")? as i32,
                    days: f
                        .all("days")
                        .iter()
                        .filter_map(|d| d.parse().ok())
                        .collect(),
                    hours_strict: f.get("hours_strict") == "on",
                    member_close: f.get("member_close") == "on",
                    close_on_leave: f.get("close_on_leave") == "on",
                    dm: f.get("dm") == "on",
                    save_transcript: f.get("save_transcript") == "on",
                    keep_images: f.get("keep_images") == "on",
                    review_channel: optional(f.get("review_channel")).map(str::to_owned),
                    low_rating: f.int("low_rating")? as i32,
                    delete_hours: f.int("delete_hours")? as i32,
                    anonymous: f.get("anonymous") == "on",
                    thread_channel: optional(f.get("thread_channel")).map(str::to_owned),
                    auto_assign: f.get("auto_assign") == "on",
                },
            };
            app.save_ticket_type(g, u, existing(&f)?, input).await?;
        }
        "panel.publish" => {
            let types: Vec<i64> = f
                .all("types")
                .iter()
                .filter_map(|t| t.parse().ok())
                .collect();
            app.publish_panel(
                g,
                u,
                existing(&f)?,
                f.get("title"),
                f.get("body"),
                color(f.get("accent"))?,
                &types,
                f.get("channel"),
                f.get("buttons") == "on",
            )
            .await?;
        }
        "case.create" => {
            let kind = Kind::parse(f.get("kind"))
                .filter(|k| *k != Kind::Unwarn)
                .ok_or(Error::NotFound)?;
            confirmed(&f)?;
            let seconds = match kind {
                Kind::Timeout => f.int("minutes")?.saturating_mul(60),
                _ => 0,
            };
            let sanction = Sanction {
                kind,
                target: snowflake(f.get("target"))?.into(),
                reason: f.get("reason").into(),
                seconds,
            };
            app.sanction(g, u, sanction, f.get("key")).await?;
        }
        "case.unwarn" => {
            app.unwarn(g, u, f.int("number")?, f.get("reason")).await?;
        }
        "report.review" => {
            app.review_report(
                g,
                u,
                f.int("id")?,
                f.int("revision")? as i32,
                f.get("status"),
                f.get("notes"),
            )
            .await?;
        }
        "appeal.review" => {
            app.review_appeal(
                g,
                u,
                f.int("id")?,
                f.int("revision")? as i32,
                f.get("status"),
                f.get("notes"),
                f.get("decision"),
            )
            .await?;
        }
        "automod.create" => {
            app.create_automod_rule(
                g,
                u,
                f.get("name"),
                f.get("trigger"),
                f.get("words"),
                f.int("limit").unwrap_or(0),
                optional(f.get("alert_channel")),
                f.all("exempt_roles"),
            )
            .await?;
        }
        "automod.toggle" => {
            app.change_automod_rule(
                g,
                u,
                snowflake(f.get("rule"))?,
                Some(f.get("enabled") == "true"),
            )
            .await?
        }
        "automod.delete" => {
            confirmed(&f)?;
            app.change_automod_rule(g, u, snowflake(f.get("rule"))?, None)
                .await?;
        }
        "protection.simulate" => {
            let settings = app.settings(g, "protection").await?;
            let windows = Windows::default();
            let mut count = 0;
            for _ in 0..settings.int("channel_delete_limit") {
                count = windows
                    .hit("test".into(), std::time::Duration::from_secs(60), 0)
                    .0;
            }
            let lang = app.lang(g).await?;
            let detail = format!(
                "{count} {}",
                lang.t("simulated channel deletions", "حذف قنوات تجريبي")
            );
            app.incident(g, "Anti-nuke", u, &detail, settings.str("response"), true)
                .await?;
        }
        "welcome.test" => {
            if !app.settings(g, "welcome").await?.on("join_enabled") {
                return Err(invalid(
                    "Enable welcome messages and save first.",
                    "فعل الترحيب واحفظ أولا.",
                )
                .into());
            }
            app.send_welcome(g, u, true).await?;
        }
        "rolepanel.publish" => {
            app.publish_role_panel(
                g,
                u,
                existing(&f)?,
                f.get("title"),
                f.get("body"),
                f.get("multiple") == "on",
                f.all("roles"),
                f.get("channel"),
            )
            .await?;
        }
        "verification.publish" => app.publish_verification(g, u).await?,
        "reward.set" => {
            app.set_level_reward(
                g,
                u,
                snowflake(f.get("role"))?,
                Some(f.int("level")?.try_into().unwrap_or(-1)),
            )
            .await?;
        }
        "reward.remove" => {
            app.set_level_reward(g, u, snowflake(f.get("role"))?, None)
                .await?
        }
        "badge.add" => {
            app.add_badge(
                g,
                u,
                f.get("name"),
                f.get("description"),
                f.get("metric"),
                f.int("threshold")?,
            )
            .await?;
        }
        "badge.remove" => app.remove_badge(g, u, f.int("id")?).await?,
        "giveaway.create" => {
            let seconds = f.int("minutes")?.saturating_mul(60);
            app.create_giveaway(
                g,
                u,
                f.get("channel"),
                f.get("prize"),
                f.int("winners")? as i32,
                seconds,
                optional(f.get("role")),
            )
            .await?;
        }
        "giveaway.end" | "giveaway.cancel" | "giveaway.reroll" => {
            app.manage_giveaway(g, u, f.int("id")?, name.trim_start_matches("giveaway."))
                .await?;
        }
        "form.save" => {
            let input = FormInput {
                title: f.get("title").into(),
                description: f.get("description").into(),
                accent: color(f.get("accent"))?,
                questions: f.get("questions").lines().map(str::to_owned).collect(),
                channel: f.get("channel").into(),
                review_channel: f.get("review_channel").into(),
                reviewer_roles: f.all("reviewer_roles").to_vec(),
                accept_role: optional(f.get("accept_role")).map(str::to_owned),
                cooldown_days: f.int("cooldown_days")?.try_into().unwrap_or(-1),
                enabled: f.get("enabled") == "on",
            };
            app.save_form(g, u, existing(&f)?, input).await?;
        }
        "form.delete" => {
            confirmed(&f)?;
            app.delete_form(g, u, f.int("id")?).await?;
        }
        "application.accept" | "application.deny" => {
            app.decide_application(g, u, f.int("id")?, name.ends_with("accept"), f.get("note"))
                .await?;
        }
        "module.switch" => {
            let (module, key) = SWITCHES
                .into_iter()
                .find(|(module, _)| *module == f.get("module"))
                .ok_or(Error::NotFound)?;
            app.set_setting(g, module, key, Value::Bool(f.get("on") == "true"), u)
                .await?;
        }
        "suggestion.decide" => {
            app.decide_suggestion(g, u, f.int("id")?, f.get("status"), f.get("note"))
                .await?
        }
        _ => return Err(Reject::status(StatusCode::NOT_FOUND)),
    }
    Ok(success(&headers))
}

pub async fn background(
    State(web): State<Web>,
    Path(guild): Path<String>,
    headers: HeaderMap,
    mut upload: Multipart,
) -> Result<Response, Reject> {
    let bad = |_| Reject::status(StatusCode::BAD_REQUEST);
    let mut fields = Vec::new();
    let mut file = Vec::new();
    while let Some(part) = upload.next_field().await.map_err(bad)? {
        match part.name() {
            Some("csrf") => {
                fields = format!("csrf={}", part.text().await.map_err(bad)?).into_bytes()
            }
            Some("image") => file = part.bytes().await.map_err(bad)?.to_vec(),
            _ => {}
        }
    }
    let (user, _) = authorize(
        &web,
        &headers,
        &Fields::parse(&fields),
        &guild,
        Need::Manage,
    )
    .await?;
    web.app.set_background(&guild, &user, file).await?;
    Ok(success(&headers))
}

pub async fn appeal(
    State(web): State<Web>,
    headers: HeaderMap,
    body: Bytes,
) -> Result<Response, Reject> {
    let fields = Fields::parse(&body);
    // Applicants need no guild membership: the service matches their identity to the case.
    let session = web.verify_write(&headers, &fields).await?;
    web.app
        .submit_appeal(
            &session.user_id,
            fields.get("reference"),
            fields.get("statement"),
        )
        .await?;
    Ok(success(&headers))
}

async fn reader(web: &Web, headers: &HeaderMap, guild: &str) -> Result<(), Reject> {
    let session = web
        .session(headers)
        .await?
        .ok_or_else(|| Reject::status(StatusCode::UNAUTHORIZED))?;
    if web.access(guild, &session.user_id, true).await?.manage {
        Ok(())
    } else {
        Err(Reject::status(StatusCode::FORBIDDEN))
    }
}

pub async fn get_guide(
    State(web): State<Web>,
    Path(guild): Path<String>,
    headers: HeaderMap,
) -> Result<Json<Value>, Reject> {
    reader(&web, &headers, &guild).await?;
    let guide = web.app.settings(&guild, "guide").await?;
    Ok(Json(
        serde_json::json!({"revision": guide.revision, "data": guide.data}),
    ))
}

/// `{"revision": n, "data": {...}}` with the CSRF token in `x-csrf-token`. A stale revision is 409.
pub async fn put_guide(
    State(web): State<Web>,
    Path(guild): Path<String>,
    headers: HeaderMap,
    Json(body): Json<Value>,
) -> Result<Json<Value>, Reject> {
    let (user, _) = authorize(&web, &headers, &Fields::default(), &guild, Need::Manage).await?;
    let spec = module("guide")?;
    let mut patch = serde_json::Map::new();
    for (key, value) in body["data"].as_object().into_iter().flatten() {
        let field = spec
            .fields
            .iter()
            .find(|f| f.key == key)
            .ok_or_else(|| Reject::status(StatusCode::UNPROCESSABLE_ENTITY))?;
        let text = match value {
            Value::String(s) => s.clone(),
            Value::Number(n) if key == "accent" => {
                format!("{:06x}", n.as_u64().unwrap_or(u64::MAX))
            }
            _ => return Err(Reject::status(StatusCode::UNPROCESSABLE_ENTITY)),
        };
        patch.insert(key.clone(), settings::parse(field, &[text])?);
    }
    let revision = body["revision"]
        .as_i64()
        .and_then(|r| i32::try_from(r).ok())
        .unwrap_or(-1);
    let revision = web
        .app
        .save_settings(&guild, "guide", patch, revision, &user)
        .await?;
    Ok(Json(serde_json::json!({"revision": revision})))
}
