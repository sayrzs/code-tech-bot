//! The Discord calls the application makes. Production uses Tidewire; tests use a fake.
use crate::Result;
use async_trait::async_trait;
use serde_json::{Value, json};
use tidewire::{Http, Request};

pub type Upload = (String, Vec<u8>);

#[async_trait]
pub trait Discord: Send + Sync {
    async fn me(&self) -> Result<Value>;
    /// Includes roles, owner_id and approximate member counts.
    async fn guild(&self, guild: &str) -> Result<Value>;
    async fn channels(&self, guild: &str) -> Result<Vec<Value>>;
    async fn channel(&self, channel: &str) -> Result<Value>;
    async fn member(&self, guild: &str, user: &str) -> Result<Option<Value>>;
    async fn user(&self, user: &str) -> Result<Value>;
    async fn create_channel(&self, guild: &str, body: Value, reason: &str) -> Result<Value>;
    async fn update_channel(&self, channel: &str, body: Value, reason: &str) -> Result<()>;
    async fn create_thread(&self, channel: &str, body: Value, reason: &str) -> Result<Value>;
    async fn active_threads(&self, guild: &str) -> Result<Vec<Value>>;
    /// Everyone in a thread, each with their `member` data.
    async fn thread_members(&self, thread: &str) -> Result<Vec<Value>>;
    async fn set_thread_member(&self, thread: &str, user: &str, inside: bool) -> Result<()>;
    async fn delete_channel(&self, channel: &str, reason: &str) -> Result<()>;
    async fn set_overwrite(&self, channel: &str, id: &str, body: Value, reason: &str)
    -> Result<()>;
    async fn delete_overwrite(&self, channel: &str, id: &str, reason: &str) -> Result<()>;
    async fn send(&self, channel: &str, body: Value, files: Vec<Upload>) -> Result<Value>;
    async fn edit_message(&self, channel: &str, message: &str, body: Value) -> Result<()>;
    /// Newest first, at most 100.
    async fn messages(&self, channel: &str, before: Option<&str>) -> Result<Vec<Value>>;
    async fn delete_messages(&self, channel: &str, ids: &[String], reason: &str) -> Result<()>;
    async fn dm(&self, user: &str, body: Value) -> Result<()>;
    async fn update_member(&self, guild: &str, user: &str, body: Value, reason: &str)
    -> Result<()>;
    async fn kick(&self, guild: &str, user: &str, reason: &str) -> Result<()>;
    async fn ban(&self, guild: &str, user: &str, delete_secs: u32, reason: &str) -> Result<()>;
    async fn unban(&self, guild: &str, user: &str, reason: &str) -> Result<()>;
    async fn is_banned(&self, guild: &str, user: &str) -> Result<bool>;
    async fn add_role(&self, guild: &str, user: &str, role: &str, reason: &str) -> Result<()>;
    async fn remove_role(&self, guild: &str, user: &str, role: &str, reason: &str) -> Result<()>;
    async fn automod_rules(&self, guild: &str) -> Result<Vec<Value>>;
    async fn create_automod_rule(&self, guild: &str, body: Value, reason: &str) -> Result<Value>;
    async fn update_automod_rule(
        &self,
        guild: &str,
        rule: &str,
        body: Value,
        reason: &str,
    ) -> Result<()>;
    async fn delete_automod_rule(&self, guild: &str, rule: &str, reason: &str) -> Result<()>;
}

fn missing_is_none(result: tidewire::Result<Value>) -> Result<Option<Value>> {
    match result {
        Ok(value) => Ok(Some(value)),
        Err(tidewire::Error::Api { status: 404, .. }) => Ok(None),
        Err(e) => Err(e.into()),
    }
}

async fn done(request: Request, reason: &str) -> Result<()> {
    Ok(request.reason(reason).discard().await?)
}

async fn list(request: Request) -> Result<Vec<Value>> {
    Ok(request.decode().await?)
}

#[async_trait]
impl Discord for Http {
    async fn me(&self) -> Result<Value> {
        Ok(self.get_my_user().send().await?)
    }
    async fn guild(&self, guild: &str) -> Result<Value> {
        Ok(self
            .get_guild(guild)
            .query("with_counts", true)
            .send()
            .await?)
    }
    async fn channels(&self, guild: &str) -> Result<Vec<Value>> {
        list(self.list_guild_channels(guild)).await
    }
    async fn channel(&self, channel: &str) -> Result<Value> {
        Ok(self.get_channel(channel).send().await?)
    }
    async fn member(&self, guild: &str, user: &str) -> Result<Option<Value>> {
        missing_is_none(self.get_guild_member(guild, user).send().await)
    }
    async fn user(&self, user: &str) -> Result<Value> {
        Ok(self.get_user(user).send().await?)
    }
    async fn create_channel(&self, guild: &str, body: Value, reason: &str) -> Result<Value> {
        Ok(self
            .create_guild_channel(guild)
            .json(body)
            .reason(reason)
            .send()
            .await?)
    }
    async fn update_channel(&self, channel: &str, body: Value, reason: &str) -> Result<()> {
        done(Http::update_channel(self, channel).json(body), reason).await
    }
    async fn create_thread(&self, channel: &str, body: Value, reason: &str) -> Result<Value> {
        Ok(Http::create_thread(self, channel)
            .json(body)
            .reason(reason)
            .send()
            .await?)
    }
    async fn active_threads(&self, guild: &str) -> Result<Vec<Value>> {
        let found = self.get_active_guild_threads(guild).send().await?;
        Ok(found["threads"].as_array().cloned().unwrap_or_default())
    }
    async fn thread_members(&self, thread: &str) -> Result<Vec<Value>> {
        list(
            self.list_thread_members(thread)
                .query("with_member", true)
                .query("limit", 100),
        )
        .await
    }
    async fn set_thread_member(&self, thread: &str, user: &str, inside: bool) -> Result<()> {
        let request = if inside {
            self.add_thread_member(thread, user)
        } else {
            self.delete_thread_member(thread, user)
        };
        Ok(request.discard().await?)
    }
    async fn delete_channel(&self, channel: &str, reason: &str) -> Result<()> {
        done(Http::delete_channel(self, channel), reason).await
    }
    async fn set_overwrite(
        &self,
        channel: &str,
        id: &str,
        body: Value,
        reason: &str,
    ) -> Result<()> {
        done(
            self.set_channel_permission_overwrite(channel, id)
                .json(body),
            reason,
        )
        .await
    }
    async fn delete_overwrite(&self, channel: &str, id: &str, reason: &str) -> Result<()> {
        done(
            self.delete_channel_permission_overwrite(channel, id),
            reason,
        )
        .await
    }
    async fn send(&self, channel: &str, body: Value, files: Vec<Upload>) -> Result<Value> {
        let mut request = self.create_message(channel).json(body);
        for (name, data) in files {
            request = request.file(&name, data);
        }
        Ok(request.send().await?)
    }
    async fn edit_message(&self, channel: &str, message: &str, body: Value) -> Result<()> {
        Ok(self
            .update_message(channel, message)
            .json(body)
            .discard()
            .await?)
    }
    async fn messages(&self, channel: &str, before: Option<&str>) -> Result<Vec<Value>> {
        let mut request = self.list_messages(channel).query("limit", 100);
        if let Some(before) = before {
            request = request.query("before", before);
        }
        list(request).await
    }
    async fn delete_messages(&self, channel: &str, ids: &[String], reason: &str) -> Result<()> {
        match ids {
            [] => Ok(()),
            [one] => done(self.delete_message(channel, one), reason).await,
            _ => {
                for chunk in ids.chunks(100) {
                    // Bulk delete needs at least two IDs.
                    if let [one] = chunk {
                        done(self.delete_message(channel, one), reason).await?;
                    } else {
                        done(
                            self.bulk_delete_messages(channel)
                                .json(json!({"messages": chunk})),
                            reason,
                        )
                        .await?;
                    }
                }
                Ok(())
            }
        }
    }
    async fn dm(&self, user: &str, body: Value) -> Result<()> {
        let channel = self
            .create_dm()
            .json(json!({"recipient_id": user}))
            .send()
            .await?;
        self.create_message(crate::str_of(&channel, "id"))
            .json(body)
            .discard()
            .await?;
        Ok(())
    }
    async fn update_member(
        &self,
        guild: &str,
        user: &str,
        body: Value,
        reason: &str,
    ) -> Result<()> {
        done(self.update_guild_member(guild, user).json(body), reason).await
    }
    async fn kick(&self, guild: &str, user: &str, reason: &str) -> Result<()> {
        done(self.delete_guild_member(guild, user), reason).await
    }
    async fn ban(&self, guild: &str, user: &str, delete_secs: u32, reason: &str) -> Result<()> {
        let body = json!({"delete_message_seconds": delete_secs});
        done(self.ban_user_from_guild(guild, user).json(body), reason).await
    }
    async fn unban(&self, guild: &str, user: &str, reason: &str) -> Result<()> {
        done(self.unban_user_from_guild(guild, user), reason).await
    }
    async fn is_banned(&self, guild: &str, user: &str) -> Result<bool> {
        Ok(missing_is_none(self.get_guild_ban(guild, user).send().await)?.is_some())
    }
    async fn add_role(&self, guild: &str, user: &str, role: &str, reason: &str) -> Result<()> {
        done(self.add_guild_member_role(guild, user, role), reason).await
    }
    async fn remove_role(&self, guild: &str, user: &str, role: &str, reason: &str) -> Result<()> {
        done(self.delete_guild_member_role(guild, user, role), reason).await
    }
    async fn automod_rules(&self, guild: &str) -> Result<Vec<Value>> {
        list(self.list_auto_moderation_rules(guild)).await
    }
    async fn create_automod_rule(&self, guild: &str, body: Value, reason: &str) -> Result<Value> {
        Ok(self
            .create_auto_moderation_rule(guild)
            .json(body)
            .reason(reason)
            .send()
            .await?)
    }
    async fn update_automod_rule(
        &self,
        guild: &str,
        rule: &str,
        body: Value,
        reason: &str,
    ) -> Result<()> {
        done(
            self.update_auto_moderation_rule(guild, rule).json(body),
            reason,
        )
        .await
    }
    async fn delete_automod_rule(&self, guild: &str, rule: &str, reason: &str) -> Result<()> {
        done(self.delete_auto_moderation_rule(guild, rule), reason).await
    }
}

#[cfg(any(test, feature = "test-support"))]
pub mod fake;
