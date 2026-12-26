//! A login provider that stands in for Discord. Compiled only for tests and the demo server.
use crate::auth::{Finish, Identity, Provider, Tokens};
use async_trait::async_trait;
use cordforge::Value;
use guild_shared::{Error, Result, discord::fake::GUILD, now};
use serde_json::json;

/// The code this provider accepts is the Discord user id to sign in as.
pub struct TestProvider;

#[async_trait]
impl Provider for TestProvider {
    fn start(&self) -> Result<(String, Finish)> {
        let state = crate::auth::random();
        let url = format!("/auth/discord/callback?code=1&state={state}");
        let finish: Finish = Box::new(move |returned, code| {
            Box::pin(async move {
                if returned != state {
                    return Err(Error::Internal("state mismatch".into()));
                }
                Ok(Identity {
                    username: format!("user{code}"),
                    tokens: Tokens {
                        access: code.clone(),
                        refresh: Some("refresh".into()),
                        expires_at: now() + 3600,
                    },
                    user_id: code,
                })
            })
        });
        Ok((url, finish))
    }
    async fn guilds(&self, access: &str) -> Result<Vec<Value>> {
        let permissions = if matches!(access, "1" | "2") {
            "8"
        } else {
            "0"
        };
        Ok(vec![
            json!({"id": GUILD, "name": "Northwind Studio", "permissions": permissions}),
        ])
    }
    async fn refresh(&self, _: &str) -> Result<Tokens> {
        Err(Error::Internal("not used".into()))
    }
    async fn revoke(&self, _: &str) -> Result<()> {
        Ok(())
    }
}
