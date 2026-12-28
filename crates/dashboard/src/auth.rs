//! Discord OAuth2 with PKCE, server-side sessions and request forgery protection.
use crate::{Reject, Web, cookie};
use aes_gcm::{Aes256Gcm, KeyInit, aead::Aead};
use async_trait::async_trait;
use axum::{
    extract::{Query, State},
    http::{HeaderMap, StatusCode, header},
    response::{IntoResponse, Redirect, Response},
};
use guild_shared::{Error, Result, now, str_of};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::{
    future::Future,
    pin::Pin,
    time::{Duration, Instant},
};
use tidewire::{
    Value,
    oauth::{OAuth, Token},
};

const SESSION_SECS: i64 = 7 * 86_400;

#[derive(Serialize, Deserialize, Clone)]
pub struct Tokens {
    pub access: String,
    pub refresh: Option<String>,
    pub expires_at: i64,
}

pub struct Identity {
    pub user_id: String,
    pub username: String,
    pub tokens: Tokens,
}

/// Completes one login attempt from the callback's state and code.
pub type Finish = Box<
    dyn FnOnce(String, String) -> Pin<Box<dyn Future<Output = Result<Identity>> + Send>> + Send,
>;

#[async_trait]
pub trait Provider: Send + Sync {
    fn start(&self) -> Result<(String, Finish)>;
    /// The signed-in user's servers, as Discord reports them.
    async fn guilds(&self, access: &str) -> Result<Vec<Value>>;
    async fn refresh(&self, refresh: &str) -> Result<Tokens>;
    async fn revoke(&self, token: &str) -> Result<()>;
}

pub struct Discord(pub std::sync::Arc<OAuth>);

fn tokens(token: Token) -> Tokens {
    Tokens {
        access: token.access_token,
        refresh: token.refresh_token,
        expires_at: now() + token.expires_in as i64,
    }
}

#[async_trait]
impl Provider for Discord {
    fn start(&self) -> Result<(String, Finish)> {
        let (url, pending) = self.0.authorize_pkce(&["identify", "guilds"])?;
        let oauth = self.0.clone();
        let finish: Finish = Box::new(move |state, code| {
            Box::pin(async move {
                let token = oauth.exchange(pending, &state, &code).await?;
                let user = token.http()?.get_my_user().send().await?;
                Ok(Identity {
                    user_id: str_of(&user, "id").to_owned(),
                    username: user["global_name"]
                        .as_str()
                        .unwrap_or(str_of(&user, "username"))
                        .to_owned(),
                    tokens: tokens(token),
                })
            })
        });
        Ok((url.to_string(), finish))
    }
    async fn guilds(&self, access: &str) -> Result<Vec<Value>> {
        Ok(tidewire::Http::bearer(access)?
            .list_my_guilds()
            .decode()
            .await?)
    }
    async fn refresh(&self, refresh: &str) -> Result<Tokens> {
        Ok(tokens(self.0.refresh(refresh).await?))
    }
    async fn revoke(&self, token: &str) -> Result<()> {
        Ok(self.0.revoke(token).await?)
    }
}

/// Stands in when no client secret is configured: the bot runs, nobody can sign in.
pub struct SignInOff;

fn sign_in_off<T>() -> Result<T> {
    Err(Error::Denied(guild_shared::Text::new(
        "Sign-in is not set up.",
        "تسجيل الدخول غير مهيأ.",
    )))
}

#[async_trait]
impl Provider for SignInOff {
    fn start(&self) -> Result<(String, Finish)> {
        sign_in_off()
    }
    async fn guilds(&self, _: &str) -> Result<Vec<Value>> {
        sign_in_off()
    }
    async fn refresh(&self, _: &str) -> Result<Tokens> {
        sign_in_off()
    }
    async fn revoke(&self, _: &str) -> Result<()> {
        Ok(())
    }
}

pub(crate) fn random() -> String {
    format!(
        "{:032x}{:032x}",
        rand::random::<u128>(),
        rand::random::<u128>()
    )
}

fn hash(value: &str) -> Vec<u8> {
    Sha256::digest(value.as_bytes()).to_vec()
}

/// Tokens are encrypted so a database read alone does not expose them.
#[derive(Clone)]
pub struct Sealer(Aes256Gcm);

impl Sealer {
    pub fn new(secret: &str) -> Self {
        let key: [u8; 32] = Sha256::digest(secret.as_bytes()).into();
        Self(Aes256Gcm::new(&key.into()))
    }
    fn seal(&self, tokens: &Tokens) -> Result<Vec<u8>> {
        let nonce: [u8; 12] = rand::random();
        let plain = serde_json::to_vec(tokens).map_err(|e| Error::Internal(e.to_string()))?;
        let sealed = self
            .0
            .encrypt(&nonce.into(), plain.as_slice())
            .map_err(|_| Error::Internal("encryption".into()))?;
        Ok([nonce.as_slice(), &sealed].concat())
    }
    fn open(&self, data: &[u8]) -> Option<Tokens> {
        let (nonce, sealed) = data.split_at_checked(12)?;
        let nonce: [u8; 12] = nonce.try_into().ok()?;
        let plain = self.0.decrypt(&nonce.into(), sealed).ok()?;
        serde_json::from_slice(&plain).ok()
    }
}

#[derive(Clone)]
pub struct Session {
    pub user_id: String,
    pub username: String,
    pub csrf: String,
    id_hash: Vec<u8>,
    token: Vec<u8>,
}

impl Web {
    pub async fn session(&self, headers: &HeaderMap) -> Result<Option<Session>> {
        let Some(id) = cookie(headers, "sid") else {
            return Ok(None);
        };
        let id_hash = hash(&id);
        let row: Option<(String, String, String, Vec<u8>)> = sqlx::query_as(
            "SELECT user_id, username, csrf, token FROM sessions WHERE id_hash=$1 AND expires_at > $2",
        )
        .bind(&id_hash)
        .bind(now())
        .fetch_optional(&self.app.db)
        .await?;
        Ok(row.map(|(user_id, username, csrf, token)| Session {
            user_id,
            username,
            csrf,
            id_hash,
            token,
        }))
    }

    /// The user's server list, refreshing the OAuth token when it has expired.
    pub async fn user_guilds(&self, session: &Session) -> Result<Vec<Value>> {
        if let Some((at, list)) = self.guild_lists().get(&session.id_hash)
            && at.elapsed() < Duration::from_secs(60)
        {
            return Ok(list.clone());
        }
        let expired = || {
            Error::Denied(guild_shared::Text::new(
                "Sign in again.",
                "سجل الدخول مجددا.",
            ))
        };
        let mut tokens = self.sealer.open(&session.token).ok_or_else(expired)?;
        if tokens.expires_at <= now() + 30 {
            let refresh = tokens.refresh.ok_or_else(expired)?;
            tokens = self.provider.refresh(&refresh).await?;
            sqlx::query("UPDATE sessions SET token=$2 WHERE id_hash=$1")
                .bind(&session.id_hash)
                .bind(self.sealer.seal(&tokens)?)
                .execute(&self.app.db)
                .await?;
        }
        let list = self.provider.guilds(&tokens.access).await?;
        let mut cache = self.guild_lists();
        if cache.len() >= 10_000 {
            cache.clear();
        }
        cache.insert(session.id_hash.clone(), (Instant::now(), list.clone()));
        Ok(list)
    }
}

/// Only same-site absolute paths are followed after login.
pub(crate) fn local_path(path: &str) -> &str {
    let safe =
        path.starts_with('/') && !path.starts_with("//") && !path.contains(['\\', '\r', '\n']);
    if safe { path } else { "/guilds" }
}

#[derive(Deserialize)]
pub struct Start {
    next: Option<String>,
}

pub async fn login(
    State(web): State<Web>,
    Query(query): Query<Start>,
) -> std::result::Result<Response, Reject> {
    let (url, finish) = web.provider.start()?;
    let nonce = random();
    let next = local_path(query.next.as_deref().unwrap_or("/guilds")).to_owned();
    {
        let mut pending = web.pending();
        pending.retain(|_, (at, _, _)| at.elapsed() < Duration::from_secs(600));
        if pending.len() >= 10_000 {
            return Err(Reject::status(StatusCode::TOO_MANY_REQUESTS));
        }
        pending.insert(nonce.clone(), (Instant::now(), finish, next));
    }
    let cookie = web.set_cookie("login", &nonce, 600);
    Ok(([(header::SET_COOKIE, cookie)], Redirect::to(&url)).into_response())
}

#[derive(Deserialize)]
pub struct Callback {
    state: Option<String>,
    code: Option<String>,
    error: Option<String>,
}

pub async fn callback(
    State(web): State<Web>,
    headers: HeaderMap,
    Query(query): Query<Callback>,
) -> std::result::Result<Response, Reject> {
    let nonce = cookie(&headers, "login").ok_or_else(|| Reject::status(StatusCode::BAD_REQUEST))?;
    // Removing first makes each attempt single use.
    let (at, finish, next) = web
        .pending()
        .remove(&nonce)
        .ok_or_else(|| Reject::status(StatusCode::BAD_REQUEST))?;
    if query.error.is_some() {
        return Ok(Redirect::to("/").into_response());
    }
    let (Some(state), Some(code)) = (query.state, query.code) else {
        return Err(Reject::status(StatusCode::BAD_REQUEST));
    };
    if at.elapsed() > Duration::from_secs(600) {
        return Err(Reject::status(StatusCode::BAD_REQUEST));
    }
    let identity = finish(state, code).await.map_err(|error| {
        if error.to_string().contains("401 Unauthorized") {
            tracing::error!(
                "Discord refused DISCORD_CLIENT_SECRET, so nobody can sign in. Copy the current secret from the OAuth2 page of the Discord developer portal"
            );
        }
        tracing::info!(%error, "login failed");
        Reject::status(StatusCode::BAD_REQUEST)
    })?;
    // A fresh identifier after login prevents session fixation.
    if let Some(old) = cookie(&headers, "sid") {
        sqlx::query("DELETE FROM sessions WHERE id_hash=$1")
            .bind(hash(&old))
            .execute(&web.app.db)
            .await
            .map_err(Error::from)?;
    }
    let id = random();
    sqlx::query("INSERT INTO sessions VALUES ($1,$2,$3,$4,$5,$6)")
        .bind(hash(&id))
        .bind(&identity.user_id)
        .bind(&identity.username)
        .bind(web.sealer.seal(&identity.tokens)?)
        .bind(random())
        .bind(now() + SESSION_SECS)
        .execute(&web.app.db)
        .await
        .map_err(Error::from)?;
    let session = web.set_cookie("sid", &id, SESSION_SECS);
    let clear = web.set_cookie("login", "", 0);
    Ok((
        axum::response::AppendHeaders([(header::SET_COOKIE, session), (header::SET_COOKIE, clear)]),
        Redirect::to(&next),
    )
        .into_response())
}

pub async fn logout(
    State(web): State<Web>,
    headers: HeaderMap,
    body: axum::body::Bytes,
) -> std::result::Result<Response, Reject> {
    let session = web
        .verify_write(&headers, &crate::Fields::parse(&body))
        .await?;
    sqlx::query("DELETE FROM sessions WHERE id_hash=$1")
        .bind(&session.id_hash)
        .execute(&web.app.db)
        .await
        .map_err(Error::from)?;
    web.guild_lists().remove(&session.id_hash);
    if let Some(tokens) = web.sealer.open(&session.token) {
        // The local session is already gone; a failed revocation must not keep the user signed in.
        if let Err(error) = web
            .provider
            .revoke(tokens.refresh.as_deref().unwrap_or(&tokens.access))
            .await
        {
            tracing::warn!(%error, "token not revoked");
        }
    }
    Ok((
        [(header::SET_COOKIE, web.set_cookie("sid", "", 0))],
        Redirect::to("/"),
    )
        .into_response())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sealed_tokens_and_return_paths() {
        let sealer = Sealer::new("one");
        let sealed = sealer
            .seal(&Tokens {
                access: "a".into(),
                refresh: None,
                expires_at: 1,
            })
            .unwrap();
        assert_eq!(sealer.open(&sealed).unwrap().access, "a");
        assert!(Sealer::new("two").open(&sealed).is_none());
        assert_eq!(local_path("/appeals?ref=1"), "/appeals?ref=1");
        for bad in [
            "https://evil.example",
            "//evil.example",
            "/\\evil.example",
            "guilds",
        ] {
            assert_eq!(local_path(bad), "/guilds");
        }
    }
}
