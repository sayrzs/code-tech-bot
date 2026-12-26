//! Read-only pages. Forms post to `actions`.
use crate::{Access, Fields, Need, Reject, Web, auth::Session, cookie, language, views::*};
use axum::{
    extract::{Path, Query, State},
    http::{HeaderMap, StatusCode, header},
    response::{Html as HttpHtml, IntoResponse, Redirect, Response},
};
use cordforge::Value;
use guild_shared::{
    Error, Lang,
    desk::PRIORITIES,
    iso8601, now,
    perms::{Guild, display_name},
    queue::QueueFilter,
    settings::module,
    str_of,
    tickets::message_text,
};
use maud::{Html, html};
use std::collections::HashMap;

/// id, title, body, accent, type ids, channel, revision
type PanelRow = (i64, String, String, i32, Vec<i64>, String, i32);

/// Everything a guild page needs, after authentication and authorization.
struct Page {
    web: Web,
    session: Session,
    access: Access,
    guild: String,
    lang: Lang,
    flash: bool,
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
        let flash = cookie(headers, "flash").is_some();
        Ok(Self {
            web,
            session,
            access,
            guild,
            lang,
            flash,
        })
    }

    fn t(&self, en: &'static str, ar: &'static str) -> &'static str {
        self.lang.t(en, ar)
    }

    fn render(&self, active: &str, title: &str, content: Html) -> Response {
        self.render_morph(active, title, None, content)
    }

    /// `morph` names the heading so it grows out of the matching link on the previous page.
    fn render_morph(
        &self,
        active: &str,
        title: &str,
        morph: Option<String>,
        content: Html,
    ) -> Response {
        let layout = Layout {
            lang: self.lang,
            brand: &self.web.brand,
            title,
            username: Some(&self.session.username),
            csrf: &self.session.csrf,
            flash: self.flash,
            nav: Some(Nav {
                guild: &self.guild,
                name: &self.access.guild_name,
                active,
                manage: self.access.manage,
                moderate: self.access.allows(Need::Moderate),
                support: self.access.allows(Need::Support),
            }),
        };
        let body = HttpHtml(
            render(
                layout,
                html! { h1 data-morph=[morph] { (title) } (content) },
            )
            .into_string(),
        );
        if self.flash {
            (
                [(header::SET_COOKIE, self.web.set_cookie("flash", "", 0))],
                body,
            )
                .into_response()
        } else {
            body.into_response()
        }
    }

    /// A small form that posts one action.
    fn act(&self, action: &str, hidden: &[(&str, String)], body: Html) -> Html {
        html! {
            form method="post" action=(format!("/guilds/{}/actions/{action}", self.guild)) data-guard {
                input type="hidden" name="csrf" value=(self.session.csrf);
                @for (name, value) in hidden { input type="hidden" name=(name) value=(value); }
                (body)
            }
        }
    }

    fn confirm(&self) -> Html {
        html! { label class="check" { input type="checkbox" name="confirm" value="yes" required; span { (self.t("I understand this takes effect on the server.", "أفهم أن الإجراء ينفذ على الخادم.")) } } }
    }

    async fn picks(&self) -> Result<Picks, Reject> {
        let channels = self.web.app.discord.channels(&self.guild).await?;
        let guild = Guild::load(&self.web.app, &self.guild).await?;
        let mut channels: Vec<Pick> = channels
            .iter()
            .map(|c| Pick {
                id: str_of(c, "id").into(),
                name: str_of(c, "name").into(),
                kind: c["type"].as_u64().unwrap_or(0),
            })
            .collect();
        channels.sort_by(|a, b| a.name.cmp(&b.name));
        let roles = guild
            .roles()
            .iter()
            .filter(|r| r["id"] != self.guild.as_str() && !r["managed"].as_bool().unwrap_or(false))
            .map(|r| Pick {
                id: str_of(r, "id").into(),
                name: str_of(r, "name").into(),
                kind: 0,
            })
            .collect();
        Ok(Picks { channels, roles })
    }

    async fn form(
        &self,
        key: &str,
        picks: &Picks,
        preview: Option<(&str, &str, &str)>,
    ) -> Result<Html, Reject> {
        let settings = self.web.app.settings(&self.guild, key).await?;
        Ok(settings_form(
            self.lang,
            &self.guild,
            &self.session.csrf,
            module(key)?,
            &settings,
            picks,
            preview,
        ))
    }

    /// Display names for ids, looked up once per page. Unknown ids stay as ids.
    async fn names(&self, ids: Vec<&str>) -> HashMap<String, String> {
        let mut names = HashMap::new();
        for id in ids {
            if names.len() >= 40 || names.contains_key(id) || id.is_empty() {
                continue;
            }
            let name = match self.web.app.discord.member(&self.guild, id).await {
                Ok(Some(member)) => display_name(&member),
                _ => id.to_owned(),
            };
            names.insert(id.to_owned(), name);
        }
        names
    }

    fn date(&self, unix: i64) -> Html {
        let iso = iso8601(unix);
        html! { time datetime=(iso) { (iso.get(..10).unwrap_or_default()) " " (iso.get(11..16).unwrap_or_default()) } }
    }

    fn kind(&self, kind: &str) -> &str {
        KINDS
            .iter()
            .find(|k| k.0 == kind)
            .map_or("", |k| self.t(k.1, k.2))
    }

    fn priority(&self, value: i32) -> Html {
        let name = PRIORITIES
            .get(value as usize)
            .map_or("", |t| t.get(self.lang));
        html! { span class=(format!("tag priority-{value}")) { (name) } }
    }

    fn status(&self, status: &str) -> Html {
        let text = match status {
            "pending" => self.t("Pending", "قيد الإنشاء"),
            "open" => self.t("Open", "مفتوحة"),
            "closed" => self.t("Closed", "مغلقة"),
            "deleted" => self.t("Deleted", "محذوفة"),
            "failed" => self.t("Failed", "فشلت"),
            "uncertain" => self.t("Unconfirmed", "غير مؤكدة"),
            "succeeded" => self.t("Applied", "نفذت"),
            "revoked" => self.t("Revoked", "ملغاة"),
            "reviewing" => self.t("In review", "قيد المراجعة"),
            "resolved" => self.t("Resolved", "تم الحل"),
            "dismissed" => self.t("Dismissed", "مرفوضة"),
            "approved" => self.t("Approved", "مقبول"),
            "denied" => self.t("Denied", "مرفوض"),
            "implemented" => self.t("Implemented", "منفذ"),
            "rejected" => self.t("Rejected", "مرفوض"),
            "running" => self.t("Running", "جار"),
            "ended" => self.t("Ended", "انتهى"),
            "cancelled" => self.t("Cancelled", "ملغى"),
            other => return html! { span class="tag" { (other) } },
        };
        html! { span class=(format!("tag {status}")) { (text) } }
    }
}

const KINDS: [(&str, &str, &str); 7] = [
    ("warn", "Warn", "تحذير"),
    ("unwarn", "Remove warning", "إلغاء تحذير"),
    ("timeout", "Timeout", "إسكات"),
    ("untimeout", "Remove timeout", "رفع الإسكات"),
    ("kick", "Kick", "طرد"),
    ("ban", "Ban", "حظر"),
    ("unban", "Unban", "رفع الحظر"),
];

fn name<'a>(names: &'a HashMap<String, String>, id: &'a str) -> &'a str {
    names.get(id).map_or(id, String::as_str)
}

pub async fn home(
    State(web): State<Web>,
    headers: HeaderMap,
    raw: axum::extract::RawQuery,
) -> Result<Response, Reject> {
    let session = web.session(&headers).await?;
    let query = Fields::parse(raw.0.unwrap_or_default().as_bytes());
    let next = crate::auth::local_path(query.get("next"));
    let status = bot_status(&web).await;
    let invite = format!(
        "https://discord.com/oauth2/authorize?client_id={}&scope=bot+applications.commands&permissions={}",
        web.client_id,
        crate::INVITE_PERMISSIONS
    );
    let page = landing(
        language(&headers),
        &web.brand,
        next,
        session.is_some(),
        &invite,
        &status,
    );
    Ok(HttpHtml(page.into_string()).into_response())
}

async fn bot_status(web: &Web) -> Health {
    let row: Result<Option<(i32, i64)>, _> =
        sqlx::query_as("SELECT shards, heartbeat_at FROM bot_status WHERE id=1")
            .fetch_optional(&web.app.db)
            .await;
    let database = row.is_ok();
    let heartbeat = row
        .ok()
        .flatten()
        .map(|(shards, at)| (shards, (now() - at).max(0)));
    Health {
        database,
        heartbeat,
    }
}

pub async fn status(State(web): State<Web>, headers: HeaderMap) -> Response {
    let health = bot_status(&web).await;
    HttpHtml(status_page(language(&headers), &web.brand, &health).into_string()).into_response()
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

pub async fn servers(State(web): State<Web>, headers: HeaderMap) -> Result<Response, Reject> {
    let session = web
        .session(&headers)
        .await?
        .ok_or_else(|| Reject::status(StatusCode::UNAUTHORIZED))?;
    let lang = language(&headers);
    let guilds = web.user_guilds(&session).await?;
    let mut listed = Vec::new();
    let mut addable = Vec::new();
    for guild in &guilds {
        let id = str_of(guild, "id");
        let permissions: u64 = str_of(guild, "permissions").parse().unwrap_or(0);
        let manages = guild["owner"].as_bool().unwrap_or(false) || permissions & (0x8 | 0x20) != 0;
        // Delegated staff are recognised by the live member check, limited to installed servers.
        match web.access(id, &session.user_id, true).await {
            Ok(_) => listed.push(guild),
            Err(_) if manages => addable.push(guild),
            Err(_) => {}
        }
    }
    let invite = |id: &str| {
        format!(
            "https://discord.com/oauth2/authorize?client_id={}&scope=bot+applications.commands&permissions={}&guild_id={id}",
            web.client_id,
            crate::INVITE_PERMISSIONS
        )
    };
    let content = html! {
        h1 { (lang.t("Your servers", "خوادمك")) }
        @if listed.is_empty() && addable.is_empty() {
            (empty(lang.t("No server here grants you access. You need Manage Server, or a staff role configured by an administrator.",
                "لا يمنحك أي خادم هنا حق الوصول. تحتاج صلاحية إدارة الخادم أو رتبة طاقم يحددها مسؤول.")))
        }
        ul class="rows" {
            @for guild in &listed {
                li { a href=(format!("/guilds/{}", str_of(guild, "id"))) { strong { (str_of(guild, "name")) } (icon("chevron-right")) } }
            }
            @for guild in &addable {
                li { span { (str_of(guild, "name")) } a class="button" href=(invite(str_of(guild, "id"))) { (lang.t("Add the bot", "أضف البوت")) } }
            }
        }
        p { a href="/appeals" { (lang.t("Appeal a moderation action", "استأنف إجراء إشرافيا")) } }
    };
    let layout = Layout {
        lang,
        brand: &web.brand,
        title: lang.t("Your servers", "خوادمك"),
        username: Some(&session.username),
        csrf: &session.csrf,
        flash: false,
        nav: None,
    };
    Ok(HttpHtml(render(layout, content).into_string()).into_response())
}

pub async fn overview(
    State(web): State<Web>,
    Path(guild): Path<String>,
    headers: HeaderMap,
) -> Result<Response, Reject> {
    let p = Page::open(web, &headers, guild, Need::Any).await?;
    let app = &p.web.app;
    let heartbeat: Option<(i32, i64)> =
        sqlx::query_as("SELECT shards, heartbeat_at FROM bot_status WHERE id=1")
            .fetch_optional(&app.db)
            .await
            .map_err(Error::from)?;
    let online = heartbeat.filter(|(_, at)| now() - at < 90);
    let tickets: Option<(i64, i64, Option<f64>)> = if p.access.allows(Need::Support) {
        let types = visible_types(&p).await?;
        Some(
            sqlx::query_as(
                "SELECT count(*) FILTER (WHERE status='open'), count(*) FILTER (WHERE status='open' AND claimed_by IS NULL),
                 (avg(first_response_at - created_at) FILTER (WHERE created_at > $3))::float8
                 FROM tickets WHERE guild_id=$1 AND type_id = ANY($2)",
            )
            .bind(&p.guild)
            .bind(&types)
            .bind(now() - 30 * 86_400)
            .fetch_one(&app.db)
            .await
            .map_err(Error::from)?,
        )
    } else {
        None
    };
    let cases = if p.access.allows(Need::Moderate) {
        Some(app.cases(&p.guild, None, None, 5).await?)
    } else {
        None
    };
    let problems = if p.access.manage {
        app.diagnostics(&p.guild, p.lang).await?
    } else {
        Vec::new()
    };
    let base = format!("/guilds/{}", p.guild);
    let content = html! {
        @if let Some((shards, _)) = online {
            p class="state ok" { (icon("circle-check")) (p.t("Bot connected", "البوت متصل")) " · " (p.t("shards", "الأجزاء")) " " (shards) }
        } @else {
            p class="state bad" { (icon("unplug")) (p.t("The bot has not reported in for over a minute. Changes are saved and apply when it reconnects.",
                "لم يرسل البوت إشارة منذ أكثر من دقيقة. التغييرات تحفظ وتطبق عند عودته.")) }
        }
        @if !problems.is_empty() {
            section { h2 { (p.t("Needs attention", "يحتاج انتباهك")) }
                ul class="problems" { @for problem in &problems { li dir="auto" { (icon("triangle-alert")) (problem) } } }
            }
        }
        @if let Some((open, unclaimed, response)) = tickets {
            section { h2 { a href=(format!("{base}/tickets")) { (p.t("Tickets", "التذاكر")) (icon("chevron-right")) } }
                dl class="figures" {
                    div { dt { (p.t("Open now", "مفتوحة الآن")) } dd { a href=(format!("{base}/tickets?status=open")) { (open) } } }
                    div { dt { (p.t("Waiting to be claimed", "بانتظار الاستلام")) } dd { (unclaimed) } }
                    div { dt { (p.t("Average first response, 30 days", "متوسط أول رد خلال 30 يوما")) }
                        dd { @if let Some(secs) = response { (duration(p.lang, secs)) } @else { (p.t("No data yet", "لا بيانات بعد")) } } }
                }
            }
        }
        @if let Some(cases) = cases {
            section { h2 { a href=(format!("{base}/cases")) { (p.t("Recent cases", "أحدث القضايا")) (icon("chevron-right")) } }
                @if cases.is_empty() { (empty(p.t("No moderation cases yet.", "لا توجد قضايا إشراف بعد."))) }
                ul class="rows" { @for case in &cases {
                    li { a href=(format!("{base}/cases")) { strong { "#" (case.number) " " (p.kind(&case.kind)) } span dir="auto" { (case.reason) } (p.date(case.created_at)) } }
                } }
            }
        }
    };
    Ok(p.render("", p.t("Overview", "نظرة عامة"), content))
}

fn duration(lang: Lang, secs: f64) -> String {
    let secs = secs.max(0.0) as i64;
    if secs < 3600 {
        format!("{} {}", secs / 60, lang.t("min", "دقيقة"))
    } else {
        format!("{:.1} {}", secs as f64 / 3600.0, lang.t("h", "ساعة"))
    }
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

pub async fn page(
    State(web): State<Web>,
    Path((guild, section)): Path<(String, String)>,
    Query(query): Query<HashMap<String, String>>,
    headers: HeaderMap,
) -> Result<Response, Reject> {
    let need = match section.as_str() {
        "tickets" => Need::Support,
        "cases" | "reports" => Need::Moderate,
        "protection" | "automod" | "logging" | "welcome" | "roles" | "verification" | "levels"
        | "giveaways" | "suggestions" | "general" | "history" => Need::Manage,
        _ => return Err(Reject::status(StatusCode::NOT_FOUND)),
    };
    let p = Page::open(web, &headers, guild, need).await?;
    let (title, content) = match section.as_str() {
        "tickets" => (p.t("Tickets", "التذاكر"), tickets(&p, &query).await?),
        "cases" => (p.t("Cases", "القضايا"), cases(&p, &query).await?),
        "reports" => (
            p.t("Reports and appeals", "البلاغات والاستئنافات"),
            reports(&p).await?,
        ),
        "protection" => (p.t("Protection", "الحماية"), protection(&p).await?),
        "automod" => ("AutoMod", automod(&p).await?),
        "logging" => (
            p.t("Logging", "السجلات"),
            p.form("logging", &p.picks().await?, None).await?,
        ),
        "welcome" => (p.t("Welcome", "الترحيب"), welcome(&p).await?),
        "roles" => (p.t("Roles", "الرتب"), roles(&p).await?),
        "verification" => (p.t("Verification", "التحقق"), verification(&p).await?),
        "levels" => (
            p.t("Levels and rewards", "المستويات والمكافآت"),
            levels(&p).await?,
        ),
        "giveaways" => (p.t("Giveaways", "السحوبات"), giveaways(&p).await?),
        "suggestions" => (p.t("Suggestions", "الاقتراحات"), suggestions(&p).await?),
        "general" => (p.t("General", "عام"), general(&p).await?),
        _ => (p.t("Change history", "سجل التغييرات"), history(&p).await?),
    };
    Ok(p.render(&section, title, content))
}

async fn tickets(p: &Page, query: &HashMap<String, String>) -> Result<Html, Reject> {
    let get = |key: &str| query.get(key).map_or("", String::as_str);
    let types = visible_types(p).await?;
    let all = p.web.app.ticket_types(&p.guild).await?;
    let filter = QueueFilter {
        status: get("status"),
        type_id: get("type").parse().ok(),
        assignee: get("assignee"),
        search: get("q"),
        priority: get("priority").parse().ok(),
    };
    let list = p.web.app.ticket_queue(&p.guild, &types, &filter).await?;
    let stats = p.web.app.staff_stats(&p.guild, &types).await?;
    let names = p
        .names(
            list.iter()
                .flat_map(|t| [t.opener_id.as_str(), t.claimed_by.as_deref().unwrap_or("")])
                .chain(stats.iter().map(|s| s.user_id.as_str()))
                .collect(),
        )
        .await;
    let type_name = |id: i64| {
        all.iter()
            .find(|t| t.id == id)
            .map_or("", |t| t.name.as_str())
    };
    Ok(html! {
        form method="get" class="filters" role="search" {
            label { span { (p.t("Search", "بحث")) } input type="search" name="q" value=(get("q")) placeholder=(p.t("Number, user ID or text", "رقم أو معرف أو نص")); }
            label { span { (p.t("Status", "الحالة")) }
                select name="status" {
                    option value="" { (p.t("Any", "الكل")) }
                    @for (value, en, ar) in [("open", "Open", "مفتوحة"), ("closed", "Closed", "مغلقة"), ("uncertain", "Unconfirmed", "غير مؤكدة")] {
                        option value=(value) selected[get("status") == value] { (p.t(en, ar)) }
                    }
                }
            }
            label { span { (p.t("Type", "النوع")) }
                select name="type" {
                    option value="" { (p.t("Any", "الكل")) }
                    @for t in all.iter().filter(|t| types.contains(&t.id)) { option value=(t.id) selected[get("type") == t.id.to_string()] { (t.name) } }
                }
            }
            label { span { (p.t("Priority", "الأولوية")) }
                select name="priority" {
                    option value="" { (p.t("Any", "الكل")) }
                    @for (value, text) in PRIORITIES.iter().enumerate() { option value=(value) selected[get("priority") == value.to_string()] { (text.get(p.lang)) } }
                }
            }
            label { span { (p.t("Assignee ID", "معرف المسؤول")) } input name="assignee" value=(get("assignee")) inputmode="numeric" dir="ltr"; }
            button { (icon("search")) (p.t("Apply", "تطبيق")) }
        }
        @if list.is_empty() { (empty(p.t("No tickets match.", "لا توجد تذاكر مطابقة."))) }
        @else {
            div class="scroll" { table {
                thead { tr { th { "#" } th { (p.t("Type", "النوع")) } th { (p.t("Member", "العضو")) } th { (p.t("Status", "الحالة")) } th { (p.t("Priority", "الأولوية")) } th { (p.t("Assignee", "المسؤول")) } th { (p.t("Opened", "فتحت")) } } }
                tbody { @for t in &list {
                    tr {
                        td { a data-morph=(format!("ticket-{}", t.id)) href=(format!("/guilds/{}/tickets/{}", p.guild, t.id)) { "#" (t.number) } }
                        td dir="auto" { (type_name(t.type_id)) }
                        td dir="auto" { (name(&names, &t.opener_id)) }
                        td { (p.status(&t.status)) }
                        td { (p.priority(t.priority)) }
                        td dir="auto" { (t.claimed_by.as_deref().map_or(p.t("Unclaimed", "غير مستلمة"), |id| name(&names, id))) }
                        td { (p.date(t.created_at)) }
                    }
                } }
            } }
        }
        @if p.access.manage { (desk_tools(p).await?) }
        section { h2 { (p.t("Staff, last 30 days", "الطاقم خلال 30 يوما")) }
            @if stats.is_empty() { (empty(p.t("No claimed tickets in this period.", "لا توجد تذاكر مستلمة في هذه الفترة."))) }
            @else {
                div class="scroll" { table {
                    thead { tr { th { (p.t("Member", "العضو")) } th { (p.t("Claimed", "المستلمة")) } th { (p.t("Closed", "المغلقة")) } th { (p.t("Rating", "التقييم")) } th { (p.t("First response", "أول رد")) } } }
                    tbody { @for s in &stats {
                        tr {
                            td dir="auto" { (name(&names, &s.user_id)) }
                            td { (s.claimed) }
                            td { (s.closed) }
                            td { @if let Some(r) = s.rating { (format!("{r:.1} / 5 ({})", s.ratings)) } @else { "-" } }
                            td { @if let Some(secs) = s.first_response_secs { (duration(p.lang, secs)) } @else { "-" } }
                        }
                    } }
                } }
            }
        }
    })
}

async fn desk_tools(p: &Page) -> Result<Html, Reject> {
    let replies = p.web.app.saved_replies(&p.guild).await?;
    let blocks = p.web.app.blocks(&p.guild).await?;
    let names = p
        .names(blocks.iter().map(|b| b.user_id.as_str()).collect())
        .await;
    Ok(html! {
        section { h2 { (p.t("Saved replies", "الردود المحفوظة")) }
            @for r in &replies {
                details { summary { span dir="auto" { (r.name) } }
                    p dir="auto" class="quote" { (r.body) }
                    (p.act("reply.delete", &[("id", r.id.to_string())], html! { button class="danger" { (p.t("Delete", "حذف")) } }))
                }
            }
            details open[replies.is_empty()] { summary { (icon("plus")) (p.t("New saved reply", "رد محفوظ جديد")) }
                (p.act("reply.save", &[], html! {
                    label { span { (p.t("Name (used by /ticket reply)", "الاسم (يستخدم مع /ticket reply)")) } input name="name" maxlength="40" required; }
                    label { span { (p.t("Message", "الرسالة")) } textarea name="body" rows="4" maxlength="1800" required {} }
                    button class="primary" { (p.t("Save reply", "احفظ الرد")) }
                }))
            }
        }
        section { h2 { (p.t("Blocked members", "الأعضاء المحظورون من التذاكر")) }
            @if blocks.is_empty() { (empty(p.t("Nobody is blocked from opening tickets.", "لا أحد محظور من فتح التذاكر."))) }
            ul class="rows" { @for b in &blocks {
                li { span dir="auto" { strong { (name(&names, &b.user_id)) } " " (b.reason) } (p.date(b.at))
                    (p.act("block.remove", &[("user", b.user_id.clone())], html! { button class="quiet" { (p.t("Unblock", "رفع الحظر")) } })) }
            } }
            details { summary { (icon("plus")) (p.t("Block a member", "احظر عضوا")) }
                (p.act("block.add", &[], html! {
                    label { span { (p.t("User ID", "معرف المستخدم")) } input name="user" inputmode="numeric" dir="ltr" required; }
                    label { span { (p.t("Reason", "السبب")) } input name="reason" maxlength="300" required; }
                    button class="danger" { (p.t("Block from tickets", "احظر من التذاكر")) }
                }))
            }
        }
    })
}

/// Discord markup reduced to plain text for the web view.
fn readable(text: &str, people: &HashMap<String, String>) -> String {
    let mut out: Vec<&str> = Vec::new();
    for line in text.lines() {
        out.push(line.trim_start_matches("-# ").trim_start_matches("## "));
    }
    people
        .iter()
        .fold(out.join("\n").replace("**", ""), |text, (id, name)| {
            text.replace(&format!("<@{id}>"), name)
        })
}

/// A ticket the reader's team handles.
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
) -> Result<Response, Reject> {
    let p = Page::open(web, &headers, guild, Need::Support).await?;
    let t = readable_ticket(&p, id).await?;
    let kind = p.web.app.ticket_type(&p.guild, t.type_id).await?;
    let participants: Vec<String> =
        sqlx::query_scalar("SELECT user_id FROM ticket_participants WHERE ticket_id=$1")
            .bind(id)
            .fetch_all(&p.web.app.db)
            .await
            .map_err(Error::from)?;
    let names = p
        .names(
            [t.opener_id.as_str(), t.claimed_by.as_deref().unwrap_or("")]
                .into_iter()
                .chain(participants.iter().map(String::as_str))
                .collect(),
        )
        .await;
    let app = &p.web.app;
    let id_field = [("id", t.id.to_string())];
    let notes = app.notes(&p.guild, id, &p.session.user_id).await?;
    let events = app.ticket_events(id).await?;
    let replies = app.saved_replies(&p.guild).await?;
    let conversation = match t.channel_id.as_deref().filter(|_| t.status == "open") {
        Some(channel) => {
            let mut list = app.discord.messages(channel, None).await?;
            list.truncate(50);
            list.reverse();
            Some(list)
        }
        None => None,
    };
    let people = p
        .names(
            notes
                .iter()
                .map(|n| n.author_id.as_str())
                .chain(events.iter().map(|e| e.actor_id.as_str()))
                .collect(),
        )
        .await;
    let user_field = html! { label { span { (p.t("User ID", "معرف المستخدم")) } input name="user" inputmode="numeric" dir="ltr" required; } };
    let content = html! {
        p class="state" { (p.status(&t.status)) (p.priority(t.priority)) span dir="auto" { (kind.name) " · " (name(&names, &t.opener_id)) } (p.date(t.created_at)) }
        dl class="facts" {
            dt { (p.t("Assignee", "المسؤول")) } dd dir="auto" { (t.claimed_by.as_deref().map_or(p.t("Unclaimed", "غير مستلمة"), |i| name(&names, i))) }
            @for (question, answer) in answers(&t.answers) { dt dir="auto" { (question) } dd dir="auto" { (answer) } }
            @if let Some(reason) = &t.close_reason { dt { (p.t("Close reason", "سبب الإغلاق")) } dd dir="auto" { (reason) } }
            @if let Some(rating) = t.rating { dt { (p.t("Rating", "التقييم")) } dd { (rating) " / 5 " span dir="auto" { (t.rating_comment.as_deref().unwrap_or("")) } } }
        }
        p { a class="button" href=(format!("/guilds/{}/tickets/{id}/transcript", p.guild)) download { (icon("download")) (p.t("Download transcript", "تنزيل المحادثة")) } }
        @if let Some(messages) = &conversation {
            section { h2 { (p.t("Conversation", "المحادثة")) span class="live-dot" title=(p.t("Updates every few seconds", "تتحدث كل بضع ثوان")) {} }
                ol class="chat" data-live="chat" {
                    @for m in messages {
                        @let text = readable(&message_text(m), &people);
                        @let files = m["attachments"].as_array().map_or(0, Vec::len);
                        @if !text.is_empty() || files > 0 {
                            li data-key=(str_of(m, "id")) {
                                strong dir="auto" { (m["author"]["global_name"].as_str().unwrap_or_else(|| str_of(&m["author"], "username"))) }
                                p dir="auto" { (text) }
                                @if files > 0 { small { (files) " " (p.t("attachments", "مرفقات")) } }
                            }
                        }
                    }
                }
                (p.act("ticket.reply", &id_field, html! {
                    @if !replies.is_empty() {
                        label { span { (p.t("Saved reply", "رد محفوظ")) }
                            select name="saved" data-fill="body" {
                                option value="" { (p.t("None", "بدون")) }
                                @for r in &replies { option value=(r.id) data-body=(r.body) { (r.name) } }
                            }
                        }
                    }
                    label { span { (p.t("Message", "الرسالة")) } textarea name="body" rows="3" maxlength="1800" {} }
                    button class="primary" { (icon("send")) (p.t("Send reply", "أرسل الرد")) }
                }))
            }
        }
        section { h2 { (p.t("Staff notes", "ملاحظات الطاقم")) }
            p class="hint" { (p.t("Only the support team sees these. They are never posted to Discord.", "يراها فريق الدعم فقط ولا تنشر في Discord.")) }
            ul class="rows" { @for n in &notes {
                li { span dir="auto" { strong { (name(&people, &n.author_id)) } " " (n.body) } (p.date(n.at)) }
            } }
            (p.act("ticket.note", &id_field, html! {
                label { span { (p.t("New note", "ملاحظة جديدة")) } textarea name="note" rows="2" maxlength="1500" required {} }
                button { (p.t("Add note", "أضف ملاحظة")) }
            }))
        }
        section { h2 { (p.t("Timeline", "السجل الزمني")) }
            ol class="timeline" data-live="timeline" { @for e in &events {
                li data-key=(format!("{}-{}", e.at, e.en)) {
                    span dir="auto" { (if p.lang == Lang::Ar { &e.ar } else { &e.en }) " · " (name(&people, &e.actor_id)) }
                    (p.date(e.at))
                }
            } }
        }
        (p.act("ticket.priority", &id_field, html! {
            label { span { (p.t("Priority", "الأولوية")) }
                select name="priority" { @for (value, text) in PRIORITIES.iter().enumerate() { option value=(value) selected[t.priority == value as i32] { (text.get(p.lang)) } } }
            }
            button { (p.t("Set priority", "حدد الأولوية")) }
        }))
        @if t.status == "open" {
            div class="actions" {
                (p.act("ticket.claim", &id_field, html! { button class="primary" { (p.t("Claim", "استلام")) } }))
                (p.act("ticket.release", &id_field, html! { button { (p.t("Release", "إلغاء الاستلام")) } }))
            }
            section { h2 { (p.t("Close", "إغلاق")) }
                (p.act("ticket.close", &id_field, html! { label { span { (p.t("Reason", "السبب")) } input name="reason" maxlength="500" required; } button { (p.t("Close ticket", "أغلق التذكرة")) } }))
            }
            section { h2 { (p.t("People", "المشاركون")) }
                ul class="rows" { @for user in &participants {
                    li { span dir="auto" { (name(&names, user)) } (p.act("ticket.remove", &[("id", t.id.to_string()), ("user", user.clone())], html! { button class="quiet" { (p.t("Remove", "إزالة")) } })) }
                } }
                (p.act("ticket.add", &id_field, html! { (user_field) button { (p.t("Add participant", "أضف مشاركا")) } }))
                (p.act("ticket.transfer", &id_field, html! { (user_field) button { (p.t("Transfer", "تحويل")) } }))
                (p.act("ticket.rename", &id_field, html! { label { span { (p.t("Channel name", "اسم القناة")) } input name="name" maxlength="90" required; } button { (p.t("Rename", "إعادة تسمية")) } }))
            }
        }
        @if t.status == "closed" {
            div class="actions" { (p.act("ticket.reopen", &id_field, html! { button class="primary" { (p.t("Reopen", "إعادة فتح")) } })) }
            section { h2 { (p.t("Delete channel", "حذف القناة")) }
                (p.act("ticket.delete", &id_field, html! { (p.confirm()) button class="danger" { (p.t("Delete", "حذف")) } }))
            }
        }
    };
    let title = format!("{} #{}", p.t("Ticket", "تذكرة"), t.number);
    Ok(p.render_morph("tickets", &title, Some(format!("ticket-{id}")), content))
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
                    o.get("question").map_or_else(String::new, &text),
                    o.get("answer").map_or_else(String::new, &text),
                ),
                other => (String::new(), text(other)),
            })
            .collect(),
        _ => Vec::new(),
    }
}

/// Plain text, so message content can never run in the reader's browser.
pub async fn transcript(
    State(web): State<Web>,
    Path((guild, id)): Path<(String, i64)>,
    headers: HeaderMap,
) -> Result<Response, Reject> {
    let p = Page::open(web, &headers, guild, Need::Support).await?;
    readable_ticket(&p, id).await?;
    let (ticket, messages, complete) = p
        .web
        .app
        .transcript(&p.guild, id, &p.session.user_id)
        .await?;
    let mut out = format!("Ticket #{}\n", ticket.number);
    if !complete {
        out.push_str(p.t(
            "Incomplete: older messages could not be read.\n",
            "غير مكتملة: تعذرت قراءة الرسائل الأقدم.\n",
        ));
    }
    for m in messages.as_array().into_iter().flatten() {
        let author = str_of(m, "author");
        let at = str_of(m, "at");
        out.push_str(&format!("\n[{at}] {author}\n{}\n", str_of(m, "content")));
        for file in m["files"].as_array().into_iter().flatten() {
            let link = file.as_str().unwrap_or_default();
            out.push_str(&format!("  {link}\n"));
        }
    }
    Ok((
        [
            (header::CONTENT_TYPE, "text/plain; charset=utf-8".to_owned()),
            (
                header::CONTENT_DISPOSITION,
                format!("attachment; filename=\"ticket-{}.txt\"", ticket.number),
            ),
        ],
        out,
    )
        .into_response())
}

pub async fn panels(
    State(web): State<Web>,
    Path(guild): Path<String>,
    headers: HeaderMap,
) -> Result<Response, Reject> {
    let p = Page::open(web, &headers, guild, Need::Manage).await?;
    let picks = p.picks().await?;
    let types = p.web.app.ticket_types(&p.guild).await?;
    let panels: Vec<PanelRow> =
        sqlx::query_as("SELECT id, title, body, accent, type_ids, channel_id, revision FROM panels WHERE guild_id=$1 ORDER BY id")
            .bind(&p.guild)
            .fetch_all(&p.web.app.db)
            .await
            .map_err(Error::from)?;
    let lang = p.lang;
    let type_form = |t: Option<&guild_shared::tickets::TicketType>| {
        let hidden: Vec<(&str, String)> = t.map_or_else(Vec::new, |t| {
            vec![
                ("id", t.id.to_string()),
                ("revision", t.revision.to_string()),
            ]
        });
        let number = |label: &str, key: &str, value: i64, min: i64, max: i64| {
            html! {
                label { span { (label) } input type="number" name=(key) value=(value) min=(min) max=(max) required; }
            }
        };
        p.act("type.save", &hidden, html! {
            label { span { (p.t("Name", "الاسم")) } input name="name" value=(t.map_or("", |t| &t.name)) maxlength="50" required; }
            label { span { (p.t("Description", "الوصف")) } input name="description" value=(t.map_or("", |t| &t.description)) maxlength="100"; }
            (select("category", p.t("Channel category", "فئة القنوات"), &picks.channels, Some(&[4]), t.map_or("", |t| &t.category_id), None))
            (multi("staff_roles", p.t("Support roles", "رتب الدعم"), &picks.roles, None, t.map_or(&[][..], |t| &t.staff_roles)))
            (select("log_channel", p.t("Log channel", "قناة السجل"), &picks.channels, Some(&[0, 5]), t.and_then(|t| t.log_channel_id.as_deref()).unwrap_or(""), Some(p.t("None", "بدون"))))
            label class="color" { span { (p.t("Accent", "اللون")) } input type="color" name="accent" value=(format!("#{:06x}", t.map_or(0x2f6f6a, |t| t.accent))); }
            label { span { (p.t("Intake questions, one per line (up to 5)", "أسئلة الاستقبال، سؤال في كل سطر (حتى 5)")) }
                textarea name="questions" rows="4" { (t.map_or_else(String::new, |t| t.questions.join("\n"))) } }
            (number(p.t("Open tickets per member", "التذاكر المفتوحة لكل عضو"), "max_open", t.map_or(1, |t| t.max_open.into()), 1, 10))
            (number(p.t("Cooldown, minutes", "المهلة بالدقائق"), "cooldown", t.map_or(1, |t| (t.cooldown_secs / 60).into()), 0, 10080))
            (number(p.t("Close after inactivity, hours (0 is never)", "الإغلاق بعد الخمول بالساعات (0 بلا إغلاق)"), "inactivity", t.map_or(0, |t| t.inactivity_hours.into()), 0, 720))
            (number(p.t("Keep transcripts, days", "مدة حفظ المحادثات بالأيام"), "retention", t.map_or(30, |t| t.retention_days.into()), 1, 365))
            label class="check" { input type="checkbox" name="enabled" checked[t.is_none_or(|t| t.enabled)]; span { (p.t("Enabled", "مفعل")) } }
            div class="bar" { button class="primary" { (p.t("Save ticket type", "حفظ نوع التذكرة")) } }
        })
    };
    let panel_form = |panel: Option<&PanelRow>| {
        let hidden: Vec<(&str, String)> = panel.map_or_else(Vec::new, |x| {
            vec![("id", x.0.to_string()), ("revision", x.6.to_string())]
        });
        let title = panel.map_or_else(|| p.t("Support", "الدعم").to_owned(), |x| x.1.clone());
        let body = panel.map_or_else(
            || {
                p.t(
                    "Choose a topic to open a private ticket.",
                    "اختر موضوعا لفتح تذكرة خاصة.",
                )
                .to_owned()
            },
            |x| x.2.clone(),
        );
        let accent = panel.map_or(0x2f6f6a, |x| x.3);
        let form = p.act("panel.publish", &hidden, html! {
            label { span { (p.t("Title", "العنوان")) } input name="title" value=(title) maxlength="100" required data-preview="title"; }
            label { span { (p.t("Message", "الرسالة")) } textarea name="body" rows="4" maxlength="1500" required data-preview="body" { (body) } }
            label class="color" { span { (p.t("Accent", "اللون")) } input type="color" name="accent" value=(format!("#{accent:06x}")) data-preview="accent"; }
            fieldset { legend { (p.t("Ticket types", "أنواع التذاكر")) }
                @for t in &types {
                    label class="check" { input type="checkbox" name="types" value=(t.id) checked[panel.is_none_or(|x| x.4.contains(&t.id))]; span dir="auto" { (t.name) } }
                }
            }
            (select("channel", p.t("Channel", "القناة"), &picks.channels, Some(&[0, 5]), panel.map_or("", |x| &x.5), None))
            div class="bar" { button class="primary" { (icon("send")) (p.t("Publish to Discord", "انشر في Discord")) } }
        });
        split(lang, form, preview(lang, &title, &body, accent as u32))
    };
    let content = html! {
        (p.form("tickets", &picks, None).await?)
        section { h2 { (p.t("Ticket types", "أنواع التذاكر")) }
            @if types.is_empty() { (empty(p.t("Create a ticket type first. Panels list the types members can choose.", "أنشئ نوع تذكرة أولا. تعرض اللوحات الأنواع المتاحة للأعضاء."))) }
            @for t in &types {
                details { summary { span dir="auto" { (t.name) } @if !t.enabled { span class="tag" { (p.t("Disabled", "معطل")) } } } (type_form(Some(t))) }
            }
            details open[types.is_empty()] { summary { (icon("plus")) (p.t("New ticket type", "نوع تذكرة جديد")) } (type_form(None)) }
        }
        @if !types.is_empty() {
            section { h2 { (p.t("Panels", "اللوحات")) }
                @for panel in &panels { details { summary { span dir="auto" { (panel.1) } } (panel_form(Some(panel))) } }
                details open[panels.is_empty()] { summary { (icon("plus")) (p.t("New panel", "لوحة جديدة")) } (panel_form(None)) }
            }
        }
    };
    Ok(p.render(
        "tickets/panels",
        p.t("Ticket panels", "لوحات التذاكر"),
        content,
    ))
}

async fn cases(p: &Page, query: &HashMap<String, String>) -> Result<Html, Reject> {
    let target = query
        .get("target")
        .map(String::as_str)
        .filter(|v| !v.is_empty());
    let kind = query
        .get("kind")
        .map(String::as_str)
        .filter(|v| !v.is_empty());
    let cases = p.web.app.cases(&p.guild, target, kind, 100).await?;
    let names = p
        .names(
            cases
                .iter()
                .flat_map(|c| [c.target_id.as_str(), c.actor_id.as_str()])
                .collect(),
        )
        .await;
    let kinds = KINDS
        .iter()
        .copied()
        .filter(|k| k.0 != "unwarn")
        .collect::<Vec<_>>();
    Ok(html! {
        details { summary { (icon("plus")) (p.t("Take action on a member", "اتخذ إجراء ضد عضو")) }
            (p.act("case.create", &[("key", crate::auth::random())], html! {
                label { span { (p.t("Action", "الإجراء")) } select name="kind" { @for &(v, en, ar) in &kinds { option value=(v) { (p.t(en, ar)) } } } }
                label { span { (p.t("User ID", "معرف المستخدم")) } input name="target" inputmode="numeric" dir="ltr" required; }
                label { span { (p.t("Reason", "السبب")) } input name="reason" maxlength="400" required; }
                label { span { (p.t("Timeout length, minutes", "مدة الإسكات بالدقائق")) } input type="number" name="minutes" value="60" min="1" max="40320"; }
                (p.confirm())
                button class="danger" { (p.t("Apply action", "نفذ الإجراء")) }
            }))
        }
        form method="get" class="filters" role="search" {
            label { span { (p.t("Member ID", "معرف العضو")) } input name="target" value=(target.unwrap_or("")) inputmode="numeric" dir="ltr"; }
            label { span { (p.t("Action", "الإجراء")) }
                select name="kind" { option value="" { (p.t("Any", "الكل")) } @for &(v, en, ar) in &kinds { option value=(v) selected[kind == Some(v)] { (p.t(en, ar)) } } } }
            button { (icon("search")) (p.t("Apply", "تطبيق")) }
        }
        @if cases.is_empty() { (empty(p.t("No cases match.", "لا توجد قضايا مطابقة."))) }
        @else {
            div class="scroll" { table {
                thead { tr { th { "#" } th { (p.t("Action", "الإجراء")) } th { (p.t("Member", "العضو")) } th { (p.t("Moderator", "المشرف")) } th { (p.t("Reason", "السبب")) } th { (p.t("Status", "الحالة")) } th { (p.t("Date", "التاريخ")) } th { span class="sr" { (p.t("Actions", "إجراءات")) } } } }
                tbody { @for c in &cases {
                    tr {
                        td { (c.number) }
                        td { (p.kind(&c.kind)) }
                        td dir="auto" { (name(&names, &c.target_id)) }
                        td dir="auto" { (name(&names, &c.actor_id)) }
                        td dir="auto" { (c.reason) }
                        td { (p.status(&c.status)) }
                        td { (p.date(c.created_at)) }
                        td { @if c.kind == "warn" && c.status == "succeeded" {
                            (p.act("case.unwarn", &[("number", c.number.to_string())], html! {
                                input name="reason" aria-label=(p.t("Reason for removal", "سبب الإلغاء")) placeholder=(p.t("Reason", "السبب")) maxlength="400" required;
                                button class="quiet" { (p.t("Revoke", "إلغاء")) }
                            }))
                        } }
                    }
                } }
            } }
        }
    })
}

async fn reports(p: &Page) -> Result<Html, Reject> {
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
    let status = |current: &str, choices: &[(&str, &'static str, &'static str)]| {
        html! {
            label { span { (p.t("Status", "الحالة")) } select name="status" { @for (v, en, ar) in choices { option value=(v) selected[current == *v] { (p.t(en, ar)) } } } }
        }
    };
    Ok(html! {
        section { h2 { (p.t("Reports", "البلاغات")) }
            @if reports.is_empty() { (empty(p.t("No reports yet. Members file them with /report.", "لا توجد بلاغات. يرسلها الأعضاء عبر /report."))) }
            @for r in &reports {
                details { summary { "#" (r.number) " " span dir="auto" { (name(&names, &r.target_id)) } (p.status(&r.status)) }
                    dl class="facts" {
                        dt { (p.t("Reported by", "المبلغ")) } dd dir="auto" { (name(&names, &r.reporter_id)) " · " (p.date(r.created_at)) }
                        dt { (p.t("Reason", "السبب")) } dd dir="auto" { (r.reason) }
                        @if !r.evidence.is_empty() { dt { (p.t("Evidence", "الدليل")) } dd dir="auto" { (r.evidence) } }
                    }
                    (p.act("report.review", &[("id", r.id.to_string()), ("revision", r.revision.to_string())], html! {
                        (status(&r.status, &[("reviewing", "In review", "قيد المراجعة"), ("resolved", "Resolved", "تم الحل"), ("dismissed", "Dismissed", "مرفوض")]))
                        label { span { (p.t("Staff notes", "ملاحظات الطاقم")) } textarea name="notes" rows="3" maxlength="1500" { (r.notes) } }
                        button class="primary" { (p.t("Save review", "حفظ المراجعة")) }
                    }))
                }
            }
        }
        section { h2 { (p.t("Appeals", "الاستئنافات")) }
            @if appeals.is_empty() { (empty(p.t("No appeals yet.", "لا توجد استئنافات."))) }
            @for a in &appeals {
                details { summary { (p.t("Case", "القضية")) " #" (a.case_number) " " (p.kind(&a.case_kind)) " " span dir="auto" { (name(&names, &a.user_id)) } (p.status(&a.status)) }
                    dl class="facts" { dt { (p.t("Statement", "الإفادة")) } dd dir="auto" { (a.statement) } }
                    (p.act("appeal.review", &[("id", a.id.to_string()), ("revision", a.revision.to_string())], html! {
                        (status(&a.status, &[("reviewing", "In review", "قيد المراجعة"), ("approved", "Approved", "مقبول"), ("denied", "Denied", "مرفوض")]))
                        label { span { (p.t("Decision shown to the applicant", "القرار الظاهر لمقدم الطلب")) } textarea name="decision" rows="3" maxlength="1000" { (a.decision) } }
                        label { span { (p.t("Staff notes, never shown to the applicant", "ملاحظات لا تظهر لمقدم الطلب")) } textarea name="notes" rows="3" maxlength="1500" { (a.notes) } }
                        button class="primary" { (p.t("Save decision", "حفظ القرار")) }
                    }))
                }
            }
        }
    })
}

async fn protection(p: &Page) -> Result<Html, Reject> {
    let picks = p.picks().await?;
    let incidents = p.web.app.incidents(&p.guild, 30).await?;
    let problems = p.web.app.diagnostics(&p.guild, p.lang).await?;
    let names = p
        .names(incidents.iter().map(|i| i.actor_id.as_str()).collect())
        .await;
    Ok(html! {
        section { h2 { (p.t("Permission check", "فحص الصلاحيات")) }
            @if problems.is_empty() { p class="state ok" { (icon("circle-check")) (p.t("The bot has what protection needs.", "يملك البوت ما تحتاجه الحماية.")) } }
            ul class="problems" { @for x in &problems { li dir="auto" { (icon("triangle-alert")) (x) } } }
            (p.act("protection.simulate", &[], html! { button { (p.t("Run a safe simulation", "تشغيل محاكاة آمنة")) }
                small { (p.t("Writes a marked test incident. No member is affected.", "يسجل حادثة تجريبية دون التأثير على أي عضو.")) } }))
        }
        (p.form("protection", &picks, None).await?)
        section { h2 { (p.t("Protection log", "سجل الحماية")) }
            @if incidents.is_empty() { (empty(p.t("No incidents recorded.", "لا توجد حوادث."))) }
            @else {
                div class="scroll" { table {
                    thead { tr { th { (p.t("Date", "التاريخ")) } th { (p.t("Type", "النوع")) } th { (p.t("Actor", "المنفذ")) } th { (p.t("Detail", "التفاصيل")) } th { (p.t("Response", "الاستجابة")) } } }
                    tbody { @for i in &incidents {
                        tr { td { (p.date(i.at)) } td { (i.kind) } td dir="auto" { (name(&names, &i.actor_id)) } td dir="auto" { (i.detail) }
                            td { (i.response) @if i.simulated { " " span class="tag" { (p.t("Simulated", "محاكاة")) } } } }
                    } }
                } }
            }
        }
    })
}

async fn automod(p: &Page) -> Result<Html, Reject> {
    let picks = p.picks().await?;
    let rules = p.web.app.automod_rules(&p.guild).await?;
    Ok(html! {
        section { h2 { (p.t("Rules on this server", "قواعد الخادم")) }
            @if rules.is_empty() { (empty(p.t("No AutoMod rules yet.", "لا توجد قواعد بعد."))) }
            ul class="rows" { @for (rule, ours) in &rules {
                @let enabled = rule["enabled"].as_bool().unwrap_or(false);
                li {
                    strong dir="auto" { (str_of(rule, "name")) }
                    span class="tag" { (if enabled { p.t("On", "مفعلة") } else { p.t("Off", "معطلة") }) }
                    @if *ours {
                        (p.act("automod.toggle", &[("rule", str_of(rule, "id").into()), ("enabled", (!enabled).to_string())],
                            html! { button { (if enabled { p.t("Turn off", "تعطيل") } else { p.t("Turn on", "تفعيل") }) } }))
                        (p.act("automod.delete", &[("rule", str_of(rule, "id").into())], html! { (p.confirm()) button class="danger" { (p.t("Delete", "حذف")) } }))
                    } @else { small { (p.t("Managed outside this bot", "تدار خارج هذا البوت")) } }
                }
            } }
        }
        section { h2 { (p.t("New rule", "قاعدة جديدة")) }
            (p.act("automod.create", &[], html! {
                label { span { (p.t("Name", "الاسم")) } input name="name" maxlength="100" required; }
                label { span { (p.t("Trigger", "المشغل")) } select name="trigger" {
                    option value="keyword" { (p.t("Blocked words", "كلمات محظورة")) }
                    option value="mention" { (p.t("Mention spam", "إغراق الإشارات")) }
                    option value="spam" { (p.t("Spam content", "محتوى مزعج")) }
                } }
                label { span { (p.t("Blocked words, one per line", "الكلمات المحظورة، كلمة في كل سطر")) } textarea name="words" rows="4" {} }
                label { span { (p.t("Mention limit", "حد الإشارات")) } input type="number" name="limit" value="5" min="1" max="50"; }
                (select("alert_channel", p.t("Alert channel", "قناة التنبيه"), &picks.channels, Some(&[0, 5]), "", Some(p.t("None", "بدون"))))
                (multi("exempt_roles", p.t("Exempt roles", "رتب مستثناة"), &picks.roles, None, &[]))
                button class="primary" { (p.t("Create rule", "أنشئ القاعدة")) }
            }))
        }
    })
}

async fn welcome(p: &Page) -> Result<Html, Reject> {
    let picks = p.picks().await?;
    Ok(html! {
        (p.form("welcome", &picks, Some(("join_title", "join_message", "accent"))).await?)
        section { h2 { (p.t("Test", "تجربة")) }
            (p.act("welcome.test", &[], html! { button { (icon("send")) (p.t("Send the saved welcome card", "أرسل بطاقة الترحيب المحفوظة")) }
                small { (p.t("Posts to the welcome channel, naming you. {user}, {server} and {count} are replaced.", "تنشر في قناة الترحيب باسمك. تستبدل {user} و {server} و {count}.")) } }))
        }
    })
}

async fn roles(p: &Page) -> Result<Html, Reject> {
    let picks = p.picks().await?;
    let panels = p.web.app.role_panels(&p.guild).await?;
    let form = |panel: Option<&guild_shared::community::RolePanel>| {
        let hidden: Vec<(&str, String)> = panel.map_or_else(Vec::new, |x| {
            vec![
                ("id", x.id.to_string()),
                ("revision", x.revision.to_string()),
            ]
        });
        let title = panel.map_or_else(
            || p.t("Pick your roles", "اختر رتبك").to_owned(),
            |x| x.title.clone(),
        );
        let body = panel.map_or_else(String::new, |x| x.body.clone());
        let fields = p.act("rolepanel.publish", &hidden, html! {
            label { span { (p.t("Title", "العنوان")) } input name="title" value=(title) maxlength="100" required data-preview="title"; }
            label { span { (p.t("Message", "الرسالة")) } textarea name="body" rows="3" maxlength="1500" data-preview="body" { (body) } }
            (multi("roles", p.t("Roles members can pick", "الرتب المتاحة"), &picks.roles, None, panel.map_or(&[][..], |x| &x.role_ids)))
            label class="check" { input type="checkbox" name="multiple" checked[panel.is_none_or(|x| x.multiple)]; span { (p.t("Allow more than one", "السماح بأكثر من رتبة")) } }
            (select("channel", p.t("Channel", "القناة"), &picks.channels, Some(&[0, 5]), panel.map_or("", |x| &x.channel_id), None))
            div class="bar" { button class="primary" { (icon("send")) (p.t("Publish to Discord", "انشر في Discord")) } }
        });
        split(p.lang, fields, preview(p.lang, &title, &body, 0x2f6f6a))
    };
    Ok(html! {
        (p.form("roles", &picks, None).await?)
        section { h2 { (p.t("Self-assignable role panels", "لوحات الرتب الاختيارية")) }
            @for panel in &panels { details { summary { span dir="auto" { (panel.title) } } (form(Some(panel))) } }
            details open[panels.is_empty()] { summary { (icon("plus")) (p.t("New panel", "لوحة جديدة")) } (form(None)) }
        }
    })
}

async fn verification(p: &Page) -> Result<Html, Reject> {
    let picks = p.picks().await?;
    Ok(html! {
        (p.form("verification", &picks, Some(("title", "message", "accent"))).await?)
        section { h2 { (p.t("Publish", "النشر")) }
            (p.act("verification.publish", &[], html! { button class="primary" { (icon("send")) (p.t("Publish the verification message", "انشر رسالة التحقق")) }
                small { (p.t("Save first. Publishing uses the saved settings.", "احفظ أولا. يستخدم النشر الإعدادات المحفوظة.")) } }))
        }
    })
}

async fn levels(p: &Page) -> Result<Html, Reject> {
    let picks = p.picks().await?;
    let app = &p.web.app;
    let rewards = app.level_rewards(&p.guild).await?;
    let badges = app.badges(&p.guild).await?;
    let top = app.leaderboard(&p.guild, false, 10).await?;
    let weekly = app.leaderboard(&p.guild, true, 10).await?;
    let names = p
        .names(
            top.iter()
                .chain(&weekly)
                .map(|s| s.user_id.as_str())
                .collect(),
        )
        .await;
    let role = |id: &str| {
        picks
            .roles
            .iter()
            .find(|r| r.id == id)
            .map_or_else(|| id.to_owned(), |r| r.name.clone())
    };
    let board = |title: &str, list: &[guild_shared::levels::Standing]| {
        html! {
            section { h2 { (title) }
                @if list.is_empty() { (empty(p.t("No activity yet.", "لا نشاط بعد."))) }
                ol class="rows" { @for s in list { li { span dir="auto" { (name(&names, &s.user_id)) } span { (s.xp) " XP" } } } }
            }
        }
    };
    Ok(html! {
        (p.form("levels", &picks, None).await?)
        section { h2 { (p.t("Rank card", "بطاقة الرتبة")) }
            img class="card-preview" src=(format!("/guilds/{}/levels/preview.png", p.guild)) alt=(p.t("Your rank card with the saved settings", "بطاقة رتبتك بالإعدادات المحفوظة")) width="900" height="280";
            form method="post" enctype="multipart/form-data" action=(format!("/guilds/{}/background", p.guild)) data-guard {
                input type="hidden" name="csrf" value=(p.session.csrf);
                label { span { (p.t("Custom background, PNG or JPEG up to 1 MB. Set the background setting to Custom to use it.", "خلفية مخصصة PNG أو JPEG حتى 1 ميغابايت. اختر مخصص في إعداد الخلفية لاستخدامها.")) }
                    input type="file" name="image" accept="image/png,image/jpeg" required; }
                button { (icon("upload")) (p.t("Upload background", "رفع الخلفية")) }
            }
        }
        section { h2 { (p.t("Level rewards", "مكافآت المستويات")) }
            ul class="rows" { @for (level, id) in &rewards {
                li { span { (p.t("Level", "المستوى")) " " (level) " · @" (role(id)) } (p.act("reward.remove", &[("role", id.clone())], html! { button class="quiet" { (p.t("Remove", "إزالة")) } })) }
            } }
            (p.act("reward.set", &[], html! {
                (select("role", p.t("Role", "الرتبة"), &picks.roles, None, "", None))
                label { span { (p.t("Level", "المستوى")) } input type="number" name="level" min="1" max="500" required; }
                button { (p.t("Add reward", "أضف مكافأة")) }
            }))
        }
        section { h2 { (p.t("Badges", "الأوسمة")) }
            ul class="rows" { @for b in &badges {
                li { strong dir="auto" { (b.name) } span dir="auto" { (b.description) } small { (b.metric) " " (b.threshold) } (p.act("badge.remove", &[("id", b.id.to_string())], html! { button class="quiet" { (p.t("Remove", "إزالة")) } })) }
            } }
            (p.act("badge.add", &[], html! {
                label { span { (p.t("Name", "الاسم")) } input name="name" maxlength="24" required; }
                label { span { (p.t("Description", "الوصف")) } input name="description" maxlength="100"; }
                label { span { (p.t("Earned by", "المقياس")) } select name="metric" { option value="level" { (p.t("Level", "المستوى")) } option value="messages" { (p.t("Messages", "الرسائل")) } } }
                label { span { (p.t("Threshold", "الحد")) } input type="number" name="threshold" min="1" required; }
                button { (p.t("Add badge", "أضف وساما")) }
            }))
        }
        div class="columns" { (board(p.t("All time", "الكل"), &top)) (board(p.t("This week", "هذا الأسبوع"), &weekly)) }
    })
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

async fn giveaways(p: &Page) -> Result<Html, Reject> {
    let picks = p.picks().await?;
    let list = p.web.app.giveaways(&p.guild).await?;
    Ok(html! {
        details open[list.is_empty()] { summary { (icon("plus")) (p.t("New giveaway", "سحب جديد")) }
            (p.act("giveaway.create", &[], html! {
                label { span { (p.t("Prize", "الجائزة")) } input name="prize" maxlength="200" required; }
                (select("channel", p.t("Channel", "القناة"), &picks.channels, Some(&[0, 5]), "", None))
                label { span { (p.t("Winners", "عدد الفائزين")) } input type="number" name="winners" value="1" min="1" max="20" required; }
                label { span { (p.t("Length, minutes", "المدة بالدقائق")) } input type="number" name="minutes" value="1440" min="1" required; }
                (select("role", p.t("Required role", "الرتبة المطلوبة"), &picks.roles, None, "", Some(p.t("None", "بدون"))))
                button class="primary" { (p.t("Start giveaway", "ابدأ السحب")) }
            }))
        }
        ul class="rows" { @for g in &list {
            li {
                strong dir="auto" { (g.prize) }
                (p.status(&g.status))
                span { (g.entries) " " (p.t("entries", "مشاركة")) " · " (p.date(g.ends_at)) }
                @if !g.drawn.is_empty() { span dir="auto" { (p.t("Winners", "الفائزون")) ": " (g.drawn.join(", ")) } }
                @if g.status == "running" {
                    (p.act("giveaway.end", &[("id", g.id.to_string())], html! { button { (p.t("End now", "إنهاء الآن")) } }))
                    (p.act("giveaway.cancel", &[("id", g.id.to_string())], html! { button class="danger" { (p.t("Cancel", "إلغاء")) } }))
                } @else if g.status == "ended" {
                    (p.act("giveaway.reroll", &[("id", g.id.to_string())], html! { button { (p.t("Reroll", "إعادة السحب")) } }))
                }
            }
        } }
        (p.form("giveaways", &picks, None).await?)
    })
}

async fn suggestions(p: &Page) -> Result<Html, Reject> {
    let picks = p.picks().await?;
    let list = p.web.app.suggestions(&p.guild).await?;
    let names = p
        .names(list.iter().map(|s| s.author_id.as_str()).collect())
        .await;
    Ok(html! {
        @if list.is_empty() { (empty(p.t("No suggestions yet. Members send them with /suggest.", "لا اقتراحات بعد. يرسلها الأعضاء عبر /suggest."))) }
        @for s in &list {
            details { summary { "#" (s.number) " " span dir="auto" { (s.body.chars().take(60).collect::<String>()) } (p.status(&s.status)) }
                p dir="auto" { (s.body) }
                p class="hint" dir="auto" { (name(&names, &s.author_id)) " · +" (s.up) " / -" (s.down) }
                (p.act("suggestion.decide", &[("id", s.id.to_string())], html! {
                    label { span { (p.t("Decision", "القرار")) } select name="status" {
                        @for (v, en, ar) in [("approved", "Approved", "مقبول"), ("implemented", "Implemented", "منفذ"), ("rejected", "Rejected", "مرفوض")] { option value=(v) selected[s.status == v] { (p.t(en, ar)) } }
                    } }
                    label { span { (p.t("Note", "ملاحظة")) } input name="note" value=(s.staff_note) maxlength="500"; }
                    button class="primary" { (p.t("Save decision", "حفظ القرار")) }
                }))
            }
        }
        (p.form("suggestions", &picks, None).await?)
    })
}

async fn general(p: &Page) -> Result<Html, Reject> {
    let picks = p.picks().await?;
    Ok(html! {
        (p.form("general", &picks, None).await?)
        (p.form("moderation", &picks, None).await?)
        (p.form("guide", &picks, Some(("title", "body", "accent"))).await?)
    })
}

async fn history(p: &Page) -> Result<Html, Reject> {
    let rows: Vec<(String, i32, String, Value, Value, i64)> = sqlx::query_as(
        "SELECT module, revision, actor_id, before, after, at FROM config_history WHERE guild_id=$1 ORDER BY id DESC LIMIT 100",
    )
    .bind(&p.guild)
    .fetch_all(&p.web.app.db)
    .await
    .map_err(Error::from)?;
    let names = p.names(rows.iter().map(|r| r.2.as_str()).collect()).await;
    Ok(html! {
        @if rows.is_empty() { (empty(p.t("No changes recorded yet.", "لا تغييرات بعد."))) }
        @for (key, revision, actor, before, after, at) in &rows {
            details { summary { (module(key).map_or(key.as_str(), |m| p.t(m.title.en, m.title.ar))) " · " (p.t("revision", "مراجعة")) " " (revision) " · " span dir="auto" { (name(&names, actor)) } (p.date(*at)) }
                dl class="facts" dir="ltr" {
                    @if let Some(map) = after.as_object() {
                        @for (field, value) in map.iter().filter(|(k, v)| before[k.as_str()] != **v) {
                            dt { (field) } dd { (before[field.as_str()].to_string()) " → " (value.to_string()) }
                        }
                    }
                }
            }
        }
    })
}

pub async fn appeals(
    State(web): State<Web>,
    Query(query): Query<HashMap<String, String>>,
    headers: HeaderMap,
) -> Result<Response, Reject> {
    let lang = language(&headers);
    let reference = query.get("ref").map_or("", String::as_str);
    let Some(session) = web.session(&headers).await? else {
        let next = format!(
            "/appeals?ref={}",
            form_urlencoded::byte_serialize(reference.as_bytes()).collect::<String>()
        );
        return Ok(HttpHtml(sign_in(lang, &web.brand, &next).into_string()).into_response());
    };
    let flash = cookie(&headers, "flash").is_some();
    // Only the applicant's own rows, and never the staff notes.
    let mine = web.app.appeals(None, Some(&session.user_id)).await?;
    let content = html! {
        h1 { (lang.t("Appeals", "الاستئنافات")) }
        form method="post" action="/appeals" data-guard {
            input type="hidden" name="csrf" value=(session.csrf);
            label { span { (lang.t("Case reference from the message you received", "رمز القضية من الرسالة التي وصلتك")) } input name="reference" value=(reference) maxlength="64" dir="ltr" required; }
            label { span { (lang.t("Why should this be reconsidered?", "لماذا ينبغي إعادة النظر؟")) } textarea name="statement" rows="6" maxlength="2000" required {} }
            button class="primary" { (lang.t("Submit appeal", "أرسل الاستئناف")) }
        }
        h2 { (lang.t("Your appeals", "استئنافاتك")) }
        @if mine.is_empty() { (empty(lang.t("You have not submitted any.", "لم ترسل أي استئناف."))) }
        ul class="rows" { @for a in &mine {
            li { strong { (lang.t("Case", "القضية")) " #" (a.case_number) " " (a.case_kind) } span class=(format!("tag {}", a.status)) { (a.status) } @if !a.decision.is_empty() { span dir="auto" { (a.decision) } } }
        } }
    };
    let layout = Layout {
        lang,
        brand: &web.brand,
        title: lang.t("Appeals", "الاستئنافات"),
        username: Some(&session.username),
        csrf: &session.csrf,
        flash,
        nav: None,
    };
    let body = HttpHtml(render(layout, content).into_string());
    Ok(if flash {
        ([(header::SET_COOKIE, web.set_cookie("flash", "", 0))], body).into_response()
    } else {
        body.into_response()
    })
}
