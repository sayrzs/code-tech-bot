//! The dashboard API: sign-in, JSON reads and checked writes over the services the bot uses.
//! The pages themselves are the Next.js app in `web/`, which forwards here.
pub mod actions;
mod api;
pub mod auth;
#[cfg(any(test, feature = "test-support"))]
pub mod testing;

use auth::{Finish, Provider, Sealer, Session};
use axum::{
    Json, Router,
    extract::{DefaultBodyLimit, Request, State},
    http::{HeaderMap, HeaderValue, Method, StatusCode, header},
    middleware::{self, Next},
    response::{IntoResponse, Redirect, Response},
    routing::{get, post},
};
use guild_shared::{App, Error, Lang, moderation::is_moderator, perms, tickets::is_staff};
use std::{
    collections::HashMap,
    sync::{Arc, Mutex, MutexGuard},
    time::{Duration, Instant},
};

type PendingLogins = HashMap<String, (Instant, Finish, String)>;
type AccessCache = HashMap<(String, String), (Instant, Access)>;
/// A value read from Discord for display, reused for a short time.
type Recent<K, V> = Arc<Mutex<HashMap<K, (Instant, V)>>>;
type GuildLists = HashMap<Vec<u8>, (Instant, Vec<tidewire::Value>)>;

#[derive(Clone)]
pub struct Web {
    pub app: App,
    provider: Arc<dyn Provider>,
    sealer: Sealer,
    origin: Arc<str>,
    client_id: Arc<str>,
    brand: Arc<str>,
    pending: Arc<Mutex<PendingLogins>>,
    guild_lists: Arc<Mutex<GuildLists>>,
    rates: Arc<Mutex<HashMap<String, (Instant, u32)>>>,
    access: Arc<Mutex<AccessCache>>,
    names: Recent<(String, String), String>,
    picks: Recent<String, tidewire::Value>,
}

/// Read through a display cache. Never used for permission checks.
fn recent<K: std::hash::Hash + Eq, V: Clone>(
    cache: &Recent<K, V>,
    key: &K,
    secs: u64,
) -> Option<V> {
    lock(cache)
        .get(key)
        .filter(|(at, _)| at.elapsed() < Duration::from_secs(secs))
        .map(|(_, value)| value.clone())
}

fn remember<K: std::hash::Hash + Eq, V>(cache: &Recent<K, V>, key: K, value: V) {
    let mut map = lock(cache);
    if map.len() >= 10_000 {
        map.clear();
    }
    map.insert(key, (Instant::now(), value));
}

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(|e| e.into_inner())
}

/// What a signed-in user may do in one guild, decided from live Discord data.
#[derive(Clone)]
pub struct Access {
    pub guild_name: String,
    pub icon: Option<String>,
    pub manage: bool,
    pub moderator: bool,
    pub ticket_types: Vec<i64>,
}

impl Access {
    pub fn any(&self) -> bool {
        self.manage || self.moderator || !self.ticket_types.is_empty()
    }
    pub fn allows(&self, need: Need) -> bool {
        match need {
            Need::Any => self.any(),
            Need::Manage => self.manage,
            Need::Moderate => self.manage || self.moderator,
            Need::Support => self.manage || !self.ticket_types.is_empty(),
        }
    }
}

#[derive(Clone, Copy)]
pub enum Need {
    Any,
    Manage,
    Moderate,
    Support,
}

/// A failed request, answered as JSON in the reader's language.
#[derive(Debug)]
pub struct Reject {
    pub status: StatusCode,
    pub error: Option<Error>,
}

impl Reject {
    pub fn status(status: StatusCode) -> Self {
        Self {
            status,
            error: None,
        }
    }
    pub fn message(&self, lang: Lang) -> String {
        match (&self.error, self.status) {
            (Some(error), _) => error.message(lang),
            (None, StatusCode::FORBIDDEN) => lang
                .t("You do not have access to this.", "ليس لديك حق الوصول.")
                .into(),
            (None, StatusCode::TOO_MANY_REQUESTS) => lang
                .t(
                    "Too many requests. Wait a moment.",
                    "طلبات كثيرة. انتظر قليلا.",
                )
                .into(),
            (None, StatusCode::NOT_FOUND) => lang
                .t("That page was not found.", "الصفحة غير موجودة.")
                .into(),
            _ => lang
                .t(
                    "That request could not be processed.",
                    "تعذرت معالجة الطلب.",
                )
                .into(),
        }
    }
}

impl From<Error> for Reject {
    fn from(error: Error) -> Self {
        let status = match &error {
            Error::Denied(_) => StatusCode::FORBIDDEN,
            Error::Invalid(_) => StatusCode::UNPROCESSABLE_ENTITY,
            Error::NotFound => StatusCode::NOT_FOUND,
            Error::Conflict => StatusCode::CONFLICT,
            Error::Discord(_) => StatusCode::BAD_GATEWAY,
            Error::Db(_) | Error::Internal(_) => StatusCode::INTERNAL_SERVER_ERROR,
        };
        Self {
            status,
            error: Some(error),
        }
    }
}

impl IntoResponse for Reject {
    fn into_response(self) -> Response {
        if let Some(error) = &self.error
            && !error.is_expected()
        {
            tracing::error!(%error, "request failed");
        }
        // The middleware renders this in the reader's language.
        let status = self.status;
        let mut response = status.into_response();
        response.extensions_mut().insert(Arc::new(self));
        response
    }
}

/// An urlencoded form, keeping repeated keys.
#[derive(Default, Debug)]
pub struct Fields(HashMap<String, Vec<String>>);

impl Fields {
    pub fn parse(body: &[u8]) -> Self {
        let mut map: HashMap<String, Vec<String>> = HashMap::new();
        for (key, value) in form_urlencoded::parse(body) {
            map.entry(key.into_owned())
                .or_default()
                .push(value.into_owned());
        }
        Self(map)
    }
    pub fn all(&self, key: &str) -> &[String] {
        self.0.get(key).map_or(&[], Vec::as_slice)
    }
    pub fn get(&self, key: &str) -> &str {
        self.all(key).first().map_or("", String::as_str)
    }
    pub fn int(&self, key: &str) -> guild_shared::Result<i64> {
        self.get(key)
            .trim()
            .parse()
            .map_err(|_| guild_shared::invalid("Enter a whole number.", "أدخل رقما صحيحا."))
    }
}

pub(crate) fn cookie(headers: &HeaderMap, name: &str) -> Option<String> {
    headers
        .get_all(header::COOKIE)
        .iter()
        .filter_map(|v| v.to_str().ok())
        .flat_map(|v| v.split(';'))
        .find_map(|pair| {
            pair.trim()
                .split_once('=')
                .filter(|(k, _)| *k == name)
                .map(|(_, v)| v.to_owned())
        })
        .filter(|v| !v.is_empty())
}

pub(crate) fn language(headers: &HeaderMap) -> Lang {
    match cookie(headers, "lang") {
        Some(code) => Lang::parse(&code),
        None => {
            let accept = headers
                .get(header::ACCEPT_LANGUAGE)
                .and_then(|v| v.to_str().ok())
                .unwrap_or_default();
            Lang::parse(if accept.starts_with("ar") { "ar" } else { "en" })
        }
    }
}

impl Web {
    pub fn new(
        app: App,
        provider: Arc<dyn Provider>,
        session_secret: &str,
        client_id: &str,
    ) -> Self {
        let origin = app.dashboard_url.clone();
        Self {
            app,
            provider,
            sealer: Sealer::new(session_secret),
            origin,
            client_id: client_id.into(),
            brand: "Guild Desk".into(),
            pending: Default::default(),
            guild_lists: Default::default(),
            rates: Default::default(),
            access: Default::default(),
            names: Default::default(),
            picks: Default::default(),
        }
    }

    /// The name shown on every page, normally the bot's own Discord name.
    pub fn with_brand(mut self, name: &str) -> Self {
        self.brand = name.into();
        self
    }

    fn pending(&self) -> MutexGuard<'_, PendingLogins> {
        lock(&self.pending)
    }
    fn guild_lists(&self) -> MutexGuard<'_, GuildLists> {
        lock(&self.guild_lists)
    }

    pub(crate) fn set_cookie(&self, name: &str, value: &str, max_age: i64) -> String {
        let secure = if self.origin.starts_with("https://") {
            "; Secure"
        } else {
            ""
        };
        format!("{name}={value}; Path=/; Max-Age={max_age}; HttpOnly; SameSite=Lax{secure}")
    }

    /// Fixed window per key.
    fn throttle(&self, key: String, limit: u32) -> Result<(), Reject> {
        let mut rates = lock(&self.rates);
        if rates.len() >= 20_000 {
            rates.retain(|_, (at, _)| at.elapsed() < Duration::from_secs(60));
        }
        let entry = rates.entry(key).or_insert((Instant::now(), 0));
        if entry.0.elapsed() >= Duration::from_secs(60) {
            *entry = (Instant::now(), 0);
        }
        entry.1 += 1;
        if entry.1 > limit {
            Err(Reject::status(StatusCode::TOO_MANY_REQUESTS))
        } else {
            Ok(())
        }
    }

    /// Every state change needs a session, the matching token and a same-origin request.
    pub async fn verify_write(
        &self,
        headers: &HeaderMap,
        fields: &Fields,
    ) -> Result<Session, Reject> {
        let session = self
            .session(headers)
            .await?
            .ok_or_else(|| Reject::status(StatusCode::UNAUTHORIZED))?;
        let origin = headers.get(header::ORIGIN).and_then(|v| v.to_str().ok());
        let token = headers
            .get("x-csrf-token")
            .and_then(|v| v.to_str().ok())
            .unwrap_or_else(|| fields.get("csrf"));
        let matches = token.len() == session.csrf.len()
            && token
                .bytes()
                .zip(session.csrf.bytes())
                .fold(0, |diff, (a, b)| diff | (a ^ b))
                == 0;
        if origin != Some(&*self.origin) || !matches {
            return Err(Reject::status(StatusCode::FORBIDDEN));
        }
        self.throttle(format!("write:{}", session.user_id), 60)?;
        Ok(session)
    }

    /// Decide access from fresh data. `cached` allows a short reuse for reads only.
    pub async fn access(&self, guild: &str, user: &str, cached: bool) -> Result<Access, Reject> {
        guild_shared::snowflake(guild)?;
        let key = (guild.to_owned(), user.to_owned());
        if cached
            && let Some((at, access)) = lock(&self.access).get(&key)
            && at.elapsed() < Duration::from_secs(20)
        {
            return Ok(access.clone());
        }
        let denied = || Reject::status(StatusCode::FORBIDDEN);
        let installed: Option<bool> =
            sqlx::query_scalar("SELECT installed FROM guilds WHERE guild_id=$1")
                .bind(guild)
                .fetch_optional(&self.app.db)
                .await
                .map_err(Error::from)?;
        if installed != Some(true) {
            return Err(denied());
        }
        // Any failure to establish permissions denies access.
        let snapshot = perms::Guild::load(&self.app, guild)
            .await
            .map_err(|_| denied())?;
        let member = snapshot
            .member(&self.app, user)
            .await
            .map_err(|_| denied())?
            .ok_or_else(denied)?;
        let manage = member.manages_guild();
        let access = Access {
            guild_name: snapshot.name().to_owned(),
            icon: snapshot.data["icon"].as_str().map(str::to_owned),
            manage,
            moderator: is_moderator(&self.app, guild, &member).await?,
            ticket_types: self
                .app
                .ticket_types(guild)
                .await?
                .iter()
                .filter(|t| is_staff(t, &member))
                .map(|t| t.id)
                .collect(),
        };
        if !access.any() {
            return Err(denied());
        }
        let mut map = lock(&self.access);
        if map.len() >= 10_000 {
            map.clear();
        }
        map.insert(key, (Instant::now(), access.clone()));
        Ok(access)
    }
}

async fn headers_and_errors(State(web): State<Web>, request: Request, next: Next) -> Response {
    let lang = language(request.headers());
    let navigation = request.method() == Method::GET
        && request
            .headers()
            .get(header::ACCEPT)
            .and_then(|v| v.to_str().ok())
            .is_some_and(|v| v.contains("text/html"));
    let path = request.uri().path().to_owned();
    if path.starts_with("/auth/") {
        let ip = request
            .extensions()
            .get::<axum::extract::ConnectInfo<std::net::SocketAddr>>()
            .map_or_else(String::new, |c| c.0.ip().to_string());
        if web.throttle(format!("login:{ip}"), 30).is_err() {
            return StatusCode::TOO_MANY_REQUESTS.into_response();
        }
    }
    let mut response = next.run(request).await;
    if let Some(reject) = response.extensions().get::<Arc<Reject>>().cloned() {
        let status = reject.status;
        response = if path.starts_with("/auth/") {
            Redirect::to("/?problem=signin").into_response()
        } else if status == StatusCode::UNAUTHORIZED && navigation {
            Redirect::to("/?problem=session").into_response()
        } else {
            let body = serde_json::json!({"error": reject.message(lang)});
            (status, Json(body)).into_response()
        };
    }
    let fixed = [
        (
            header::CONTENT_SECURITY_POLICY,
            if path.starts_with("/t/") {
                // A finished page with its own styles and embedded pictures, and no scripts.
                "default-src 'none'; style-src 'unsafe-inline'; img-src data:; base-uri 'none'; form-action 'none'; frame-ancestors 'none'"
            } else {
                "default-src 'none'; frame-ancestors 'none'"
            },
        ),
        (header::X_CONTENT_TYPE_OPTIONS, "nosniff"),
        (
            header::REFERRER_POLICY,
            if path.starts_with("/t/") {
                "no-referrer"
            } else {
                "same-origin"
            },
        ),
    ];
    let headers = response.headers_mut();
    for (name, value) in fixed {
        headers.insert(name, HeaderValue::from_static(value));
    }
    headers.insert(header::CACHE_CONTROL, HeaderValue::from_static("no-store"));
    response
}

async fn ready(State(web): State<Web>) -> StatusCode {
    match sqlx::query("SELECT 1").execute(&web.app.db).await {
        Ok(_) => StatusCode::OK,
        Err(_) => StatusCode::SERVICE_UNAVAILABLE,
    }
}

pub fn router(web: Web) -> Router {
    Router::new()
        .route("/lang/{code}", get(api::set_language))
        .route("/auth/discord", get(auth::login))
        .route("/auth/discord/callback", get(auth::callback))
        .route("/logout", post(auth::logout))
        .route("/t/{token}", get(api::shared))
        .route("/api/site", get(api::site))
        .route("/api/appeals", get(api::appeals).post(actions::appeal))
        .route("/api/guilds", get(api::servers))
        .route("/api/guilds/{guild}", get(api::shell))
        .route("/api/guilds/{guild}/{section}", get(api::section))
        .route("/api/guilds/{guild}/tickets/export", get(api::export))
        .route("/api/guilds/{guild}/tickets/{id}", get(api::ticket))
        .route(
            "/api/guilds/{guild}/tickets/{id}/transcript",
            get(api::transcript),
        )
        .route(
            "/api/guilds/{guild}/levels/preview.png",
            get(api::card_preview),
        )
        .route(
            "/api/guilds/{guild}/settings/{module}",
            post(actions::settings),
        )
        .route(
            "/api/guilds/{guild}/actions/{action}",
            post(actions::action),
        )
        .route(
            "/api/guilds/{guild}/background",
            post(actions::background).layer(DefaultBodyLimit::max(1_200_000)),
        )
        .route(
            "/api/guilds/{guild}/guide",
            get(actions::get_guide).put(actions::put_guide),
        )
        .route("/healthz", get(|| async { StatusCode::OK }))
        .route("/readyz", get(ready))
        .fallback(|| async { Reject::status(StatusCode::NOT_FOUND) })
        .layer(DefaultBodyLimit::max(64 * 1024))
        .layer(middleware::from_fn_with_state(
            web.clone(),
            headers_and_errors,
        ))
        .with_state(web)
}

/// What the invite link asks for: exactly the permissions the bot checks for.
pub const INVITE_PERMISSIONS: u64 = {
    let mut bits = 0;
    let mut i = 0;
    while i < perms::BOT_NEEDS.len() {
        bits |= perms::BOT_NEEDS[i].0;
        i += 1;
    }
    bits | perms::THREAD_NEEDS
};
