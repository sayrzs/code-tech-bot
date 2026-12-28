//! Read endpoints. Everything a page shows, as JSON; writes go through `actions`.
use crate::{Access, Need, Reject, Web, auth::Session, language};
use axum::{
    Json,
    extract::{Path, Query, State},
    http::{HeaderMap, StatusCode, header},
    response::{IntoResponse, Redirect, Response},
};
use guild_shared::{
    Error, Lang, now,
    perms::display_name,
    queue::QueueFilter,
    settings::{Kind, module},
    str_of,
    tickets::message_text,
    transcripts::readable,
};
use std::collections::HashMap;
use tidewire::{Value, json};

type Data = Result<Json<Value>, Reject>;
type Search = HashMap<String, String>;

/// Everything a guild endpoint needs, after authentication and authorization.
struct Page {
    web: Web,
    session: Session,
    access: Access,
    guild: String,
    lang: Lang,
}

impl Page {
    async fn open(
        web: Web,
        headers: &HeaderMap,
        guild: String,
        need: Need,
    ) -> Result<Self, Reject> {
        let session = web
            .session(headers)
            .await?
            .ok_or_else(|| Reject::status(StatusCode::UNAUTHORIZED))?;
        let access = web.access(&guild, &session.user_id, true).await?;
        if !access.allows(need) {
            return Err(Reject::status(StatusCode::FORBIDDEN));
        }
        let lang = language(headers);
        Ok(Self {
            web,
            session,
            access,
            guild,
            lang,
        })
    }

    /// Channels in the order Discord shows them, with their category, and assignable roles.
    async fn picks(&self) -> Result<Value, Reject> {
        if let Some(picks) = crate::recent(&self.web.picks, &self.guild, 20) {
            return Ok(picks);
        }
        let discord = &self.web.app.discord;
        let (mut channels, guild) =
            tokio::try_join!(discord.channels(&self.guild), discord.guild(&self.guild))?;
        channels.sort_by_key(|c| c["position"].as_i64().unwrap_or(0));
        let parent = |c: &Value| {
            channels
                .iter()
                .find(|p| !c["parent_id"].is_null() && p["id"] == c["parent_id"])
                .map(|p| str_of(p, "name").to_owned())
        };
        let listed: Vec<Value> = channels
            .iter()
            .map(|c| json!({"id": c["id"], "name": c["name"], "type": c["type"], "parent": parent(c)}))
            .collect();
        let mut roles: Vec<&Value> = guild["roles"]
            .as_array()
            .into_iter()
            .flatten()
            .filter(|r| r["id"] != self.guild.as_str() && !r["managed"].as_bool().unwrap_or(false))
            .collect();
        roles.sort_by_key(|r| std::cmp::Reverse(r["position"].as_i64().unwrap_or(0)));
        let roles: Vec<Value> = roles
            .iter()
            .map(|r| json!({"id": r["id"], "name": r["name"], "color": r["color"]}))
            .collect();
        let picks = json!({"channels": listed, "roles": roles});
        crate::remember(&self.web.picks, self.guild.clone(), picks.clone());
        Ok(picks)
    }

    /// One settings module as a form description with its current values.
    async fn form(&self, key: &str) -> Result<Value, Reject> {
        let spec = module(key)?;
        let settings = self.web.app.settings(&self.guild, key).await?;
        let fields: Vec<Value> = spec
            .fields
            .iter()
            .map(|field| {
                let mut out = match field.kind {
                    Kind::Toggle => json!({"kind": "toggle"}),
                    Kind::Line(max) => json!({"kind": "line", "max": max}),
                    Kind::Para(max) => json!({"kind": "para", "max": max}),
                    Kind::Int(min, max) => json!({"kind": "int", "min": min, "max": max}),
                    Kind::Color => json!({"kind": "color"}),
                    Kind::Channel(types) => json!({"kind": "channel", "types": types}),
                    Kind::Channels(types) => json!({"kind": "channels", "types": types}),
                    Kind::Role => json!({"kind": "role"}),
                    Kind::Roles => json!({"kind": "roles"}),
                    Kind::Users => json!({"kind": "users"}),
                    Kind::Choice(choices) => json!({"kind": "choice", "choices": choices
                        .iter().map(|(value, name)| json!({"value": value, "label": name.get(self.lang)})).collect::<Vec<_>>()}),
                };
                out["key"] = json!(field.key);
                out["label"] = json!(field.label.get(self.lang));
                out["value"] = settings.data[field.key].clone();
                out
            })
            .collect();
        Ok(
            json!({"module": key, "title": spec.title.get(self.lang), "revision": settings.revision, "fields": fields}),
        )
    }

    /// Display names for ids, looked up once per page. Unknown ids stay as ids.
    async fn names(&self, ids: Vec<&str>) -> HashMap<String, String> {
        let mut names = HashMap::new();
        let mut asking = tokio::task::JoinSet::new();
        for id in ids {
            if names.contains_key(id) || id.is_empty() {
                continue;
            }
            let key = (self.guild.clone(), id.to_owned());
            // Until the answer arrives, or if there is none, an id stands for itself.
            let known = crate::recent(&self.web.names, &key, 600);
            if known.is_none() && asking.len() < 60 {
                let discord = self.web.app.discord.clone();
                asking.spawn(async move {
                    let member = discord.member(&key.0, &key.1).await.ok().flatten();
                    (key, member.as_ref().map(display_name))
                });
            }
            names.insert(id.to_owned(), known.unwrap_or_else(|| id.to_owned()));
        }
        while let Some(answer) = asking.join_next().await {
            if let Ok((key, Some(name))) = answer {
                names.insert(key.1.clone(), name.clone());
                crate::remember(&self.web.names, key, name);
            }
        }
        names
    }
}

fn invite(web: &Web) -> String {
    format!(
        "https://discord.com/oauth2/authorize?client_id={}&scope=bot+applications.commands&permissions={}",
        web.client_id,
        crate::INVITE_PERMISSIONS
    )
}

/// Whether the parts of the service answer. Holds nothing about any server or person.
async fn health(web: &Web) -> Value {
    let row: Result<Option<(i32, i64)>, _> =
        sqlx::query_as("SELECT shards, heartbeat_at FROM bot_status WHERE id=1")
            .fetch_optional(&web.app.db)
            .await;
    let database = row.is_ok();
    let beat = row.ok().flatten();
    let age = beat.map(|(_, at)| (now() - at).max(0));
    json!({"database": database, "online": age.is_some_and(|a| a < 90), "shards": beat.map(|b| b.0), "age": age})
}

/// For the public pages: no session needed.
pub async fn site(State(web): State<Web>, headers: HeaderMap) -> Data {
    let lang = language(&headers);
    let session = web.session(&headers).await?;
    let commands: Vec<Value> = guild_bot::manifest::manifest()
        .map_err(Error::from)?
        .iter()
        // Message actions have no description and are not typed.
        .filter(|c| c["type"] == 1)
        .map(|c| {
            let text = match lang {
                Lang::Ar => &c["description_localizations"]["ar"],
                Lang::En => &c["description"],
            };
            json!({"name": c["name"], "text": text})
        })
        .collect();
    Ok(Json(json!({
        "brand": &*web.brand, "lang": lang.code(), "invite": invite(&web), "health": health(&web).await,
        "commands": commands, "username": session.as_ref().map(|s| &s.username), "csrf": session.as_ref().map(|s| &s.csrf),
    })))
}

pub async fn set_language(
    State(web): State<Web>,
    Path(code): Path<String>,
    headers: HeaderMap,
) -> Response {
    let back = headers
        .get(header::REFERER)
        .and_then(|v| v.to_str().ok())
        .and_then(|v| v.strip_prefix(&*web.origin))
        .map_or("/", crate::auth::local_path);
    let cookie = web.set_cookie("lang", Lang::parse(&code).code(), 31_536_000);
    ([(header::SET_COOKIE, cookie)], Redirect::to(back)).into_response()
}

pub async fn servers(State(web): State<Web>, headers: HeaderMap) -> Data {
    let session = web
        .session(&headers)
        .await?
        .ok_or_else(|| Reject::status(StatusCode::UNAUTHORIZED))?;
    let guilds = web.user_guilds(&session).await?;
    let mut listed = Vec::new();
    let mut addable = Vec::new();
    for guild in &guilds {
        let id = str_of(guild, "id");
        let permissions: u64 = str_of(guild, "permissions").parse().unwrap_or(0);
        let manages = guild["owner"].as_bool().unwrap_or(false) || permissions & (0x8 | 0x20) != 0;
        let mut entry = json!({"id": id, "name": guild["name"], "icon": guild["icon"]});
        // Delegated staff are recognised by the live member check, limited to installed servers.
        match web.access(id, &session.user_id, true).await {
            Ok(access) => {
                let types = if access.manage {
                    None
                } else {
                    Some(access.ticket_types)
                };
                let open: i64 = sqlx::query_scalar(
                    "SELECT count(*) FROM tickets WHERE guild_id=$1 AND status='open' AND ($2::bigint[] IS NULL OR type_id = ANY($2))",
                )
                .bind(id)
                .bind(types)
                .fetch_one(&web.app.db)
                .await
                .map_err(Error::from)?;
                entry["open"] = json!(open);
                entry["manage"] = json!(access.manage);
                listed.push(entry)
            }
            Err(_) if manages => addable.push(entry),
            Err(_) => {}
        }
    }
    Ok(Json(
        json!({"listed": listed, "addable": addable, "invite": invite(&web)}),
    ))
}

/// What the frame around every page of one server needs.
pub async fn shell(State(web): State<Web>, Path(guild): Path<String>, headers: HeaderMap) -> Data {
    let p = Page::open(web, &headers, guild, Need::Any).await?;
    Ok(Json(json!({
        "id": p.guild, "name": p.access.guild_name, "brand": &*p.web.brand,
        "username": p.session.username, "csrf": p.session.csrf,
        "manage": p.access.manage, "moderate": p.access.allows(Need::Moderate), "icon": p.access.icon, "support": p.access.allows(Need::Support),
    })))
}

async fn visible_types(p: &Page) -> Result<Vec<i64>, Reject> {
    Ok(if p.access.manage {
        p.web
            .app
            .ticket_types(&p.guild)
            .await?
            .iter()
            .map(|t| t.id)
            .collect()
    } else {
        p.access.ticket_types.clone()
    })
}

pub async fn section(
    State(web): State<Web>,
    Path((guild, section)): Path<(String, String)>,
    Query(query): Query<Search>,
    headers: HeaderMap,
) -> Data {
    let need = match section.as_str() {
        "overview" => Need::Any,
        "tickets" => Need::Support,
        "cases" | "reports" => Need::Moderate,
        "panels" | "protection" | "automod" | "logging" | "welcome" | "roles" | "verification"
        | "levels" | "applications" | "giveaways" | "suggestions" | "general" | "history" => {
            Need::Manage
        }
        _ => return Err(Reject::status(StatusCode::NOT_FOUND)),
    };
    let p = Page::open(web, &headers, guild, need).await?;
    let app = &p.web.app;
    let g = p.guild.as_str();
    Ok(Json(match section.as_str() {
        "overview" => overview(&p).await?,
        "tickets" => tickets(&p, &query).await?,
        "panels" => panels(&p).await?,
        "cases" => cases(&p, &query).await?,
        "reports" => reports(&p).await?,
        "protection" => protection(&p).await?,
        "automod" => {
            let rules: Vec<Value> = app.automod_rules(g).await?.iter().map(|(rule, ours)| {
                json!({"id": rule["id"], "name": rule["name"], "enabled": rule["enabled"].as_bool().unwrap_or(false), "ours": ours})
            }).collect();
            json!({"rules": rules, "picks": p.picks().await?})
        }
        "roles" => {
            let panels: Vec<Value> = app.role_panels(g).await?.iter().map(|x| {
                json!({"id": x.id, "revision": x.revision, "title": x.title, "body": x.body, "roles": x.role_ids, "multiple": x.multiple, "channel": x.channel_id})
            }).collect();
            json!({"form": p.form("roles").await?, "panels": panels, "picks": p.picks().await?})
        }
        "levels" => levels(&p).await?,
        "applications" => applications(&p).await?,
        "giveaways" => {
            let list: Vec<Value> = app.giveaways(g).await?.iter().map(|x| {
                json!({"id": x.id, "prize": x.prize, "status": x.status, "entries": x.entries, "ends_at": x.ends_at, "drawn": x.drawn})
            }).collect();
            json!({"list": list, "form": p.form("giveaways").await?, "picks": p.picks().await?})
        }
        "suggestions" => {
            let list = app.suggestions(g).await?;
            let names = p
                .names(list.iter().map(|s| s.author_id.as_str()).collect())
                .await;
            let list: Vec<Value> = list.iter().map(|s| {
                json!({"id": s.id, "number": s.number, "body": s.body, "status": s.status, "author": s.author_id, "up": s.up, "down": s.down, "note": s.staff_note})
            }).collect();
            json!({"list": list, "names": names, "form": p.form("suggestions").await?, "picks": p.picks().await?})
        }
        "general" => json!({
            "forms": [p.form("general").await?, p.form("moderation").await?, p.form("guide").await?],
            "picks": p.picks().await?,
        }),
        "history" => history(&p).await?,
        // logging, welcome and verification are a single settings form
        key => json!({"form": p.form(key).await?, "picks": p.picks().await?}),
    }))
}

fn case_json(case: &guild_shared::moderation::Case) -> Value {
    json!({"number": case.number, "kind": case.kind, "target": case.target_id, "actor": case.actor_id,
        "reason": case.reason, "status": case.status, "at": case.created_at})
}

/// The switch that turns each module on, for the overview.
pub const SWITCHES: [(&str, &str); 7] = [
    ("tickets", "enabled"),
    ("welcome", "join_enabled"),
    ("verification", "enabled"),
    ("levels", "enabled"),
    ("suggestions", "enabled"),
    ("giveaways", "enabled"),
    ("protection", "antiraid_enabled"),
];

async fn applications(p: &Page) -> Result<Value, Reject> {
    let app = &p.web.app;
    let forms = app.forms(&p.guild).await?;
    let list = app.applications(&p.guild).await?;
    let names = p
        .names(list.iter().map(|a| a.user_id.as_str()).collect())
        .await;
    Ok(json!({
        "names": names, "picks": p.picks().await?,
        "forms": forms.iter().map(|f| json!({
            "id": f.id, "revision": f.revision, "title": f.title, "description": f.description, "accent": f.accent,
            "questions": f.questions, "channel": f.channel_id, "review_channel": f.review_channel_id,
            "reviewer_roles": f.reviewer_roles, "accept_role": f.accept_role, "cooldown_days": f.cooldown_days, "enabled": f.enabled,
        })).collect::<Vec<_>>(),
        "list": list.iter().map(|a| json!({
            "id": a.id, "form": a.form_id, "user": a.user_id, "answers": answers(&a.answers), "status": a.status,
            "decision": a.decision, "at": a.at,
        })).collect::<Vec<_>>(),
    }))
}

async fn overview(p: &Page) -> Result<Value, Reject> {
    let app = &p.web.app;
    let (health, guild) = tokio::join!(health(&p.web), app.discord.guild(&p.guild));
    let guild = guild?;
    let mut out = json!({"health": health, "guild": {
        "name": guild["name"], "icon": guild["icon"], "banner": guild["banner"], "members": guild["approximate_member_count"],
        "online": guild["approximate_presence_count"], "roles": guild["roles"].as_array().map_or(0, Vec::len),
    }});
    if p.access.allows(Need::Support) {
        let types = visible_types(p).await?;
        let (open, unclaimed, response): (i64, i64, Option<f64>) = sqlx::query_as(
            "SELECT count(*) FILTER (WHERE status='open'), count(*) FILTER (WHERE status='open' AND claimed_by IS NULL),
             (avg(first_response_at - created_at) FILTER (WHERE created_at > $3))::float8
             FROM tickets WHERE guild_id=$1 AND type_id = ANY($2)",
        )
        .bind(&p.guild)
        .bind(&types)
        .bind(now() - 30 * 86_400)
        .fetch_one(&app.db)
        .await
        .map_err(Error::from)?;
        let day = now() / 86_400;
        let daily: Vec<(i64, i64)> = sqlx::query_as(
            "SELECT created_at / 86400, count(*) FROM tickets
             WHERE guild_id=$1 AND type_id = ANY($2) AND created_at >= $3 GROUP BY 1",
        )
        .bind(&p.guild)
        .bind(&types)
        .bind((day - 13) * 86_400)
        .fetch_all(&app.db)
        .await
        .map_err(Error::from)?;
        let daily: Vec<Value> = (day - 13..=day)
            .map(|d| json!({"at": d * 86_400, "count": daily.iter().find(|x| x.0 == d).map_or(0, |x| x.1)}))
            .collect();
        out["tickets"] =
            json!({"open": open, "unclaimed": unclaimed, "response": response, "daily": daily});
    }
    if p.access.allows(Need::Moderate) {
        let cases = app.cases(&p.guild, None, None, 5).await?;
        out["names"] = json!(
            p.names(cases.iter().map(|c| c.target_id.as_str()).collect())
                .await
        );
        out["cases"] = cases.iter().map(case_json).collect();
    }
    if p.access.manage {
        let mut modules = Vec::new();
        for (module, switch) in SWITCHES {
            modules.push(
                json!({"module": module, "on": app.settings(&p.guild, module).await?.on(switch)}),
            );
        }
        let (types, panels): (i64, i64) = sqlx::query_as(
            "SELECT (SELECT count(*) FROM ticket_types WHERE guild_id=$1), (SELECT count(*) FROM panels WHERE guild_id=$1)",
        )
        .bind(&p.guild)
        .fetch_one(&app.db)
        .await
        .map_err(Error::from)?;
        let logs = app.settings(&p.guild, "logging").await?;
        out["modules"] = json!(modules);
        out["steps"] = json!({
            "types": types > 0, "panels": panels > 0, "logs": logs.id("moderation_channel").is_some(),
            "moderators": !app.settings(&p.guild, "moderation").await?.list("moderator_roles").is_empty(),
        });
        out["problems"] = json!(app.diagnostics(&p.guild, p.lang).await?);
    }
    Ok(out)
}

async fn tickets(p: &Page, query: &Search) -> Result<Value, Reject> {
    let get = |key: &str| query.get(key).map_or("", String::as_str);
    let app = &p.web.app;
    let types = visible_types(p).await?;
    let filter = QueueFilter {
        status: get("status"),
        type_id: get("type").parse().ok(),
        assignee: get("assignee"),
        search: get("q"),
        priority: get("priority").parse().ok(),
        waiting: get("waiting"),
        reader: &p.session.user_id,
        manages: p.access.manage,
    };
    let days = period(query);
    let duty = app.on_duty(&p.guild).await?;
    let list = app.ticket_queue(&p.guild, &types, &filter).await?;
    let stats = app.staff_stats(&p.guild, &types, days).await?;
    let team = app.team_stats(&p.guild, &types, days).await?;
    let (replies, blocks) = if p.access.manage {
        (
            app.saved_replies(&p.guild).await?,
            app.blocks(&p.guild).await?,
        )
    } else {
        Default::default()
    };
    let names = p
        .names(
            list.iter()
                .flat_map(|t| [t.opener_id.as_str(), t.claimed_by.as_deref().unwrap_or("")])
                .chain(stats.iter().map(|s| s.user_id.as_str()))
                .chain(blocks.iter().map(|b| b.user_id.as_str()))
                .chain(duty.iter().map(String::as_str))
                .collect(),
        )
        .await;
    let types: Vec<Value> = app
        .ticket_types(&p.guild)
        .await?
        .iter()
        .filter(|t| types.contains(&t.id))
        .map(|t| json!({"id": t.id, "name": t.name}))
        .collect();
    let list: Vec<Value> = list.iter().map(|t| json!({
        "id": t.id, "number": t.number, "type": t.type_id, "opener": t.opener_id, "status": t.status,
        "priority": t.priority, "claimed_by": t.claimed_by, "at": t.created_at, "waiting": t.waiting, "tags": t.tags,
    })).collect();
    let stats: Vec<Value> = stats.iter().map(|s| json!({
        "user": s.user_id, "claimed": s.claimed, "closed": s.closed, "rating": s.rating, "ratings": s.ratings, "response": s.first_response_secs,
    })).collect();
    Ok(json!({
        "list": list, "types": types, "stats": stats, "team": team, "days": days, "duty": duty, "me": p.session.user_id, "names": names, "manage": p.access.manage,
        "replies": replies.iter().map(|r| json!({"id": r.id, "name": r.name, "body": r.body})).collect::<Vec<_>>(),
        "blocks": blocks.iter().map(|b| json!({"user": b.user_id, "reason": b.reason, "at": b.at})).collect::<Vec<_>>(),
    }))
}

async fn readable_ticket(p: &Page, id: i64) -> Result<guild_shared::tickets::Ticket, Reject> {
    let ticket = p.web.app.ticket(&p.guild, id).await?;
    if !p.access.manage && !p.access.ticket_types.contains(&ticket.type_id) {
        return Err(Reject::status(StatusCode::FORBIDDEN));
    }
    Ok(ticket)
}

pub async fn ticket(
    State(web): State<Web>,
    Path((guild, id)): Path<(String, i64)>,
    headers: HeaderMap,
) -> Data {
    let p = Page::open(web, &headers, guild, Need::Support).await?;
    let t = readable_ticket(&p, id).await?;
    let app = &p.web.app;
    let kind = app.ticket_type(&p.guild, t.type_id).await?;
    let participants: Vec<String> =
        sqlx::query_scalar("SELECT user_id FROM ticket_participants WHERE ticket_id=$1")
            .bind(id)
            .fetch_all(&app.db)
            .await
            .map_err(Error::from)?;
    let notes = app.notes(&p.guild, id, &p.session.user_id).await?;
    let events = app.ticket_events(id).await?;
    let links = app.shared_links(id).await?;
    let replies = app.saved_replies(&p.guild).await?;
    let visible = visible_types(&p).await?;
    let past: Vec<(i64, i64, String, i64, Option<i32>)> = sqlx::query_as(
        "SELECT id, number, status, created_at, rating FROM tickets WHERE guild_id=$1 AND opener_id=$2
         AND type_id = ANY($3) AND id <> $4 AND status <> 'failed' ORDER BY id DESC LIMIT 8",
    )
    .bind(&p.guild)
    .bind(&t.opener_id)
    .bind(&visible)
    .bind(id)
    .fetch_all(&app.db)
    .await
    .map_err(Error::from)?;
    let types: Vec<Value> = app
        .ticket_types(&p.guild)
        .await?
        .iter()
        .filter(|k| {
            k.enabled && k.id != t.type_id && !t.thread && k.options.thread_channel.is_none()
        })
        .map(|k| json!({"id": k.id, "name": k.name}))
        .collect();
    let names = p
        .names(
            [
                t.opener_id.as_str(),
                t.claimed_by.as_deref().unwrap_or(""),
                t.closed_by.as_deref().unwrap_or(""),
            ]
            .into_iter()
            .chain(participants.iter().map(String::as_str))
            .chain(notes.iter().map(|n| n.author_id.as_str()))
            .chain(events.iter().map(|e| e.actor_id.as_str()))
            .collect(),
        )
        .await;
    let messages: Option<Vec<Value>> = match t.channel_id.as_deref().filter(|_| t.status == "open")
    {
        Some(channel) => {
            let list = app.discord.messages(channel, None).await?;
            Some(list.iter().take(50).rev().map(|m| json!({
                "id": m["id"], "bot": m["author"]["bot"] == true, "at": m["timestamp"],
                "author": m["author"]["global_name"].as_str().unwrap_or_else(|| str_of(&m["author"], "username")),
                "text": readable(&message_text(m), &names),
                "files": m["attachments"].as_array().map_or(0, Vec::len),
            })).collect())
        }
        None => None,
    };
    Ok(Json(json!({
        "id": t.id, "number": t.number, "status": t.status, "priority": t.priority, "type": kind.name, "at": t.created_at,
        "opener": t.opener_id, "claimed_by": t.claimed_by, "answers": answers(&t.answers), "close_reason": t.close_reason,
        "rating": t.rating, "rating_comment": t.rating_comment, "waiting": t.waiting, "tags": t.tags, "closed_by": t.closed_by,
        "asked": t.request_reason.is_some(), "close_due": t.close_due, "reopened": t.reopened, "types": types,
        "thread": t.thread, "links": links, "past": past.iter().map(|(id, number, status, at, rating)| json!({"id": id, "number": number, "status": status, "at": at, "rating": rating})).collect::<Vec<_>>(),
        "participants": participants, "messages": messages, "names": names,
        "notes": notes.iter().map(|n| json!({"author": n.author_id, "body": n.body, "at": n.at})).collect::<Vec<_>>(),
        "events": events.iter().map(|e| json!({"actor": e.actor_id, "text": if p.lang == Lang::Ar { &e.ar } else { &e.en }, "at": e.at})).collect::<Vec<_>>(),
        "replies": replies.iter().map(|r| json!({"id": r.id, "name": r.name, "body": r.body})).collect::<Vec<_>>(),
    })))
}

fn answers(value: &Value) -> Vec<(String, String)> {
    let text = |v: &Value| v.as_str().map_or_else(|| v.to_string(), str::to_owned);
    match value {
        Value::Object(map) => map.iter().map(|(k, v)| (k.clone(), text(v))).collect(),
        Value::Array(list) => list
            .iter()
            .map(|v| match v {
                Value::Array(pair) if pair.len() == 2 => (text(&pair[0]), text(&pair[1])),
                Value::Object(o) => (
                    o.get("question").map_or_else(String::new, text),
                    o.get("answer").map_or_else(String::new, text),
                ),
                other => (String::new(), text(other)),
            })
            .collect(),
        _ => Vec::new(),
    }
}

pub async fn transcript(
    State(web): State<Web>,
    Path((guild, id)): Path<(String, i64)>,
    Query(query): Query<Search>,
    headers: HeaderMap,
) -> Result<Response, Reject> {
    let p = Page::open(web, &headers, guild, Need::Support).await?;
    readable_ticket(&p, id).await?;
    let format = query.get("format").map_or("html", String::as_str);
    let (name, data) = p
        .web
        .app
        .transcript(&p.guild, id, &p.session.user_id)
        .await?
        .file(format, p.lang);
    Ok(download(name, data))
}

/// Always an attachment and never sniffed: member text must not run as a page on this site.
fn download(name: String, data: impl Into<axum::body::Body>) -> Response {
    let mut response = Response::new(data.into());
    let headers = response.headers_mut();
    headers.insert(
        header::CONTENT_TYPE,
        header::HeaderValue::from_static("application/octet-stream"),
    );
    headers.insert(
        header::X_CONTENT_TYPE_OPTIONS,
        header::HeaderValue::from_static("nosniff"),
    );
    if let Ok(value) = header::HeaderValue::from_str(&format!("attachment; filename=\"{name}\"")) {
        headers.insert(header::CONTENT_DISPOSITION, value);
    }
    response
}

fn period(query: &Search) -> i64 {
    match query.get("days").map(String::as_str) {
        Some("7") => 7,
        Some("90") => 90,
        _ => 30,
    }
}

/// Ticket facts as a spreadsheet, for server managers. Answers and messages stay out of it.
pub async fn export(
    State(web): State<Web>,
    Path(guild): Path<String>,
    Query(query): Query<Search>,
    headers: HeaderMap,
) -> Result<Response, Reject> {
    let p = Page::open(web, &headers, guild, Need::Manage).await?;
    let types = visible_types(&p).await?;
    let app = &p.web.app;
    let rows = app.export_tickets(&p.guild, &types, period(&query)).await?;
    app.audit(&p.guild, &p.session.user_id, "ticket.export", "")
        .await?;
    let time = |at: Option<i64>| at.map_or(String::new(), guild_shared::iso8601);
    let mut out = String::from(
        "number,type,status,priority,opener,assignee,closed by,opened,first reply,closed,rating,reopened,tags\n",
    );
    for r in rows {
        let line = [
            r.number.to_string(),
            r.kind,
            r.status,
            r.priority.to_string(),
            r.opener_id,
            r.claimed_by.unwrap_or_default(),
            r.closed_by.unwrap_or_default(),
            time(Some(r.created_at)),
            time(r.first_response_at),
            time(r.closed_at),
            r.rating.map_or(String::new(), |n| n.to_string()),
            r.reopened.to_string(),
            r.tags.join(" "),
        ]
        .map(|cell| csv(&cell));
        out.push_str(&line.join(","));
        out.push('\n');
    }
    Ok(download("tickets.csv".into(), out))
}

/// Quoted, and with a leading apostrophe where a spreadsheet would read a formula.
fn csv(cell: &str) -> String {
    let guard = if cell.starts_with(['=', '+', '-', '@', '\t', '\r']) {
        "'"
    } else {
        ""
    };
    format!("\"{guard}{}\"", cell.replace('"', "\"\""))
}

#[test]
fn spreadsheet_cells_are_inert() {
    assert_eq!(csv("=1+1"), "\"'=1+1\"");
    assert_eq!(csv("a\"b"), "\"a\"\"b\"");
}

async fn panels(p: &Page) -> Result<Value, Reject> {
    let app = &p.web.app;
    let types: Vec<Value> = app.ticket_types(&p.guild).await?.iter().map(|t| json!({
        "id": t.id, "revision": t.revision, "name": t.name, "description": t.description, "category": t.category_id,
        "staff_roles": t.staff_roles, "log_channel": t.log_channel_id, "accent": t.accent, "questions": t.questions,
        "options": t.options, "enabled": t.enabled, "max_open": t.max_open, "cooldown": t.cooldown_secs / 60, "inactivity": t.inactivity_hours, "retention": t.retention_days,
    })).collect();
    let panels: Vec<PanelRow> =
        sqlx::query_as("SELECT id, title, body, accent, type_ids, channel_id, revision, buttons FROM panels WHERE guild_id=$1 ORDER BY id")
            .bind(&p.guild)
            .fetch_all(&app.db)
            .await
            .map_err(Error::from)?;
    let panels: Vec<Value> = panels.into_iter().map(|(id, title, body, accent, types, channel, revision, buttons)| {
        json!({"id": id, "title": title, "body": body, "accent": accent, "types": types, "channel": channel, "revision": revision, "buttons": buttons})
    }).collect();
    Ok(
        json!({"form": p.form("tickets").await?, "types": types, "panels": panels, "rules": app.keyword_rules(&p.guild).await?, "picks": p.picks().await?}),
    )
}

/// id, title, body, accent, type ids, channel, revision, buttons
type PanelRow = (i64, String, String, i32, Vec<i64>, String, i32, bool);

async fn cases(p: &Page, query: &Search) -> Result<Value, Reject> {
    let get = |key: &str| query.get(key).map(String::as_str).filter(|v| !v.is_empty());
    let cases = p
        .web
        .app
        .cases(&p.guild, get("target"), get("kind"), 100)
        .await?;
    let names = p
        .names(
            cases
                .iter()
                .flat_map(|c| [c.target_id.as_str(), c.actor_id.as_str()])
                .collect(),
        )
        .await;
    // The key makes a repeated submit of the same form apply once.
    Ok(
        json!({"list": cases.iter().map(case_json).collect::<Vec<_>>(), "names": names, "key": crate::auth::random()}),
    )
}

async fn reports(p: &Page) -> Result<Value, Reject> {
    let reports = p.web.app.reports(&p.guild).await?;
    let appeals = p.web.app.appeals(Some(&p.guild), None).await?;
    let names = p
        .names(
            reports
                .iter()
                .flat_map(|r| [r.reporter_id.as_str(), r.target_id.as_str()])
                .chain(appeals.iter().map(|a| a.user_id.as_str()))
                .collect(),
        )
        .await;
    Ok(json!({
        "names": names,
        "reports": reports.iter().map(|r| json!({
            "id": r.id, "revision": r.revision, "number": r.number, "reporter": r.reporter_id, "target": r.target_id,
            "reason": r.reason, "evidence": r.evidence, "status": r.status, "notes": r.notes, "at": r.created_at,
        })).collect::<Vec<_>>(),
        "appeals": appeals.iter().map(|a| json!({
            "id": a.id, "revision": a.revision, "case": a.case_number, "kind": a.case_kind, "user": a.user_id,
            "statement": a.statement, "status": a.status, "notes": a.notes, "decision": a.decision,
        })).collect::<Vec<_>>(),
    }))
}

async fn protection(p: &Page) -> Result<Value, Reject> {
    let app = &p.web.app;
    let incidents = app.incidents(&p.guild, 30).await?;
    let names = p
        .names(incidents.iter().map(|i| i.actor_id.as_str()).collect())
        .await;
    Ok(json!({
        "problems": app.diagnostics(&p.guild, p.lang).await?, "names": names,
        "form": p.form("protection").await?, "picks": p.picks().await?,
        "incidents": incidents.iter().map(|i| json!({
            "at": i.at, "kind": i.kind, "actor": i.actor_id, "detail": i.detail, "response": i.response, "simulated": i.simulated,
        })).collect::<Vec<_>>(),
    }))
}

async fn levels(p: &Page) -> Result<Value, Reject> {
    let app = &p.web.app;
    let g = p.guild.as_str();
    let top = app.leaderboard(g, false, 10).await?;
    let weekly = app.leaderboard(g, true, 10).await?;
    let names = p
        .names(
            top.iter()
                .chain(&weekly)
                .map(|s| s.user_id.as_str())
                .collect(),
        )
        .await;
    let board = |list: &[guild_shared::levels::Standing]| -> Vec<Value> {
        list.iter()
            .map(|s| json!({"user": s.user_id, "xp": s.xp}))
            .collect()
    };
    Ok(json!({
        "form": p.form("levels").await?, "picks": p.picks().await?, "names": names, "top": board(&top), "weekly": board(&weekly),
        "rewards": app.level_rewards(g).await?.iter().map(|(level, role)| json!({"level": level, "role": role})).collect::<Vec<_>>(),
        "badges": app.badges(g).await?.iter().map(|b| json!({
            "id": b.id, "name": b.name, "description": b.description, "metric": b.metric, "threshold": b.threshold,
        })).collect::<Vec<_>>(),
    }))
}

pub async fn card_preview(
    State(web): State<Web>,
    Path(guild): Path<String>,
    headers: HeaderMap,
) -> Result<Response, Reject> {
    let p = Page::open(web, &headers, guild, Need::Manage).await?;
    let (png, _) = p
        .web
        .app
        .rank_card(&p.guild, &p.session.user_id, &p.session.username, None)
        .await?;
    Ok(([(header::CONTENT_TYPE, "image/png")], png).into_response())
}

async fn history(p: &Page) -> Result<Value, Reject> {
    let rows: Vec<(String, i32, String, Value, Value, i64)> = sqlx::query_as(
        "SELECT module, revision, actor_id, before, after, at FROM config_history WHERE guild_id=$1 ORDER BY id DESC LIMIT 100",
    )
    .bind(&p.guild)
    .fetch_all(&p.web.app.db)
    .await
    .map_err(Error::from)?;
    let names = p.names(rows.iter().map(|r| r.2.as_str()).collect()).await;
    let list: Vec<Value> = rows.iter().map(|(key, revision, actor, before, after, at)| {
        let changes: Vec<Value> = after.as_object().into_iter().flatten()
            .filter(|(k, v)| before[k.as_str()] != **v)
            .map(|(k, v)| json!({"field": k, "before": before[k.as_str()], "after": v}))
            .collect();
        json!({"module": module(key).map_or(key.as_str(), |m| m.title.get(p.lang)), "revision": revision, "actor": actor, "at": at, "changes": changes})
    }).collect();
    Ok(json!({"list": list, "names": names}))
}

/// Only the applicant's own appeals, and never the staff notes.
pub async fn appeals(State(web): State<Web>, headers: HeaderMap) -> Data {
    let session = web
        .session(&headers)
        .await?
        .ok_or_else(|| Reject::status(StatusCode::UNAUTHORIZED))?;
    let mine = web.app.appeals(None, Some(&session.user_id)).await?;
    Ok(Json(json!({"list": mine.iter().map(|a| json!({
        "case": a.case_number, "kind": a.case_kind, "status": a.status, "decision": a.decision,
    })).collect::<Vec<_>>()})))
}

/// The page behind a public transcript link. The unguessable link is the only key.
pub async fn shared(State(web): State<Web>, Path(token): Path<String>) -> Response {
    match web.app.shared_transcript(&token).await {
        Ok(page) => axum::response::Html(page).into_response(),
        Err(Error::NotFound) => (
            StatusCode::NOT_FOUND,
            "This link has expired or was turned off.\nانتهت صلاحية هذا الرابط أو أوقف.",
        )
            .into_response(),
        Err(error) => {
            tracing::error!(%error, "shared transcript not served");
            StatusCode::INTERNAL_SERVER_ERROR.into_response()
        }
    }
}
