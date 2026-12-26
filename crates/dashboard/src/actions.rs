//! State changes. Each checks the session, origin, token and current Discord permissions first.
use crate::{Access, Fields, Need, Reject, Web, language};
use axum::{
    Json,
    body::Bytes,
    extract::{Multipart, Path, State},
    http::{HeaderMap, StatusCode, header},
    response::{IntoResponse, Redirect, Response},
};
use cordforge::Value;
use guild_shared::{
    Error, invalid,
    moderation::{Kind, Sanction},
    protection::Windows,
    settings::{self, module},
    snowflake,
    tickets::TypeInput,
};

/// The page that hosts each settings module.
pub(crate) fn page_of(module: &str) -> (&'static str, Need) {
    match module {
        "tickets" => ("tickets/panels", Need::Manage),
        "moderation" | "guide" | "general" => ("general", Need::Manage),
        "logging" => ("logging", Need::Manage),
        "protection" => ("protection", Need::Manage),
        "welcome" => ("welcome", Need::Manage),
        "roles" => ("roles", Need::Manage),
        "verification" => ("verification", Need::Manage),
        "levels" => ("levels", Need::Manage),
        "suggestions" => ("suggestions", Need::Manage),
        "giveaways" => ("giveaways", Need::Manage),
        _ => ("", Need::Manage),
    }
}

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

/// Scripts get JSON and stay on the page; plain form posts are redirected.
fn success(web: &Web, headers: &HeaderMap, to: &str) -> Response {
    let lang = language(headers);
    let message = lang.t("Saved.", "تم الحفظ.");
    if headers.get("x-requested-with").is_some() {
        Json(serde_json::json!({"ok": message, "redirect": to})).into_response()
    } else {
        (
            [(header::SET_COOKIE, web.set_cookie("flash", "saved", 30))],
            Redirect::to(to),
        )
            .into_response()
    }
}

pub async fn settings(
    State(web): State<Web>,
    Path((guild, key)): Path<(String, String)>,
    headers: HeaderMap,
    body: Bytes,
) -> Result<Response, Reject> {
    let fields = Fields::parse(&body);
    let spec = module(&key)?;
    let (page, need) = page_of(&key);
    let (user, _) = authorize(&web, &headers, &fields, &guild, need).await?;
    let mut patch = serde_json::Map::new();
    for field in spec.fields {
        patch.insert(
            field.key.to_owned(),
            settings::parse(field, fields.all(field.key))?,
        );
    }
    let revision = fields.int("revision")? as i32;
    web.app
        .save_settings(&guild, &key, patch, revision, &user)
        .await?;
    Ok(success(&web, &headers, &format!("/guilds/{guild}/{page}")))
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
    let (need, page) = match name.split('.').next().unwrap_or_default() {
        "ticket" => (Need::Support, "tickets"),
        "reply" | "block" => (Need::Manage, "tickets"),
        "type" | "panel" => (Need::Manage, "tickets/panels"),
        "case" => (Need::Moderate, "cases"),
        "report" | "appeal" => (Need::Moderate, "reports"),
        "automod" => (Need::Manage, "automod"),
        "protection" => (Need::Manage, "protection"),
        "welcome" => (Need::Manage, "welcome"),
        "rolepanel" => (Need::Manage, "roles"),
        "verification" => (Need::Manage, "verification"),
        "reward" | "badge" => (Need::Manage, "levels"),
        "giveaway" => (Need::Manage, "giveaways"),
        "suggestion" => (Need::Manage, "suggestions"),
        _ => return Err(Reject::status(StatusCode::NOT_FOUND)),
    };
    let (user, access) = authorize(&web, &headers, &f, &guild, need).await?;
    let app = &web.app;
    let (g, u) = (guild.as_str(), user.as_str());
    let mut back = format!("/guilds/{guild}/{page}");
    match name.as_str() {
        "ticket.claim" | "ticket.release" | "ticket.transfer" | "ticket.close"
        | "ticket.reopen" | "ticket.delete" | "ticket.add" | "ticket.remove" | "ticket.rename"
        | "ticket.priority" | "ticket.note" | "ticket.reply" => {
            let id = f.int("id")?;
            // The service checks the ticket's own team again against live roles.
            let ticket = app.ticket(g, id).await?;
            if !access.manage && !access.ticket_types.contains(&ticket.type_id) {
                return Err(Reject::status(StatusCode::FORBIDDEN));
            }
            back = format!("/guilds/{guild}/tickets/{id}");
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
        "suggestion.decide" => {
            app.decide_suggestion(g, u, f.int("id")?, f.get("status"), f.get("note"))
                .await?
        }
        _ => return Err(Reject::status(StatusCode::NOT_FOUND)),
    }
    Ok(success(&web, &headers, &back))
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
    Ok(success(&web, &headers, &format!("/guilds/{guild}/levels")))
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
    Ok(success(&web, &headers, "/appeals"))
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

pub async fn history(
    State(web): State<Web>,
    Path(guild): Path<String>,
    headers: HeaderMap,
) -> Result<Json<Value>, Reject> {
    reader(&web, &headers, &guild).await?;
    let rows: Vec<(String, i32, String, Value, Value, i64)> = sqlx::query_as(
        "SELECT module, revision, actor_id, before, after, at FROM config_history WHERE guild_id=$1 ORDER BY id DESC LIMIT 100",
    )
    .bind(&guild)
    .fetch_all(&web.app.db)
    .await
    .map_err(Error::from)?;
    Ok(Json(rows.into_iter().map(|(module, revision, actor, before, after, at)| {
        serde_json::json!({"module": module, "revision": revision, "actor": actor, "before": before, "after": after, "at": at})
    }).collect()))
}
