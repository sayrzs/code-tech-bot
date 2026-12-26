//! In-memory Discord used by tests and the screenshot server. Never linked into the release binary.
use super::{Discord, Upload};
use crate::{Error, Result, str_of};
use async_trait::async_trait;
use serde_json::{Value, json};
use std::{
    collections::{HashMap, HashSet},
    sync::{Mutex, MutexGuard},
};

pub const GUILD: &str = "100";
pub const OWNER: &str = "1";
pub const ADMIN: &str = "2";
pub const MODERATOR: &str = "3";
pub const MEMBER: &str = "4";
pub const OUTSIDER: &str = "5";
pub const AGENT: &str = "6";
pub const BOT: &str = "9";
pub const ADMIN_ROLE: &str = "200";
pub const MOD_ROLE: &str = "201";
pub const SUPPORT_ROLE: &str = "202";
pub const BOT_ROLE: &str = "203";
pub const PLAIN_ROLE: &str = "204";
pub const CATEGORY: &str = "300";
pub const GENERAL: &str = "301";
pub const LOGS: &str = "302";

#[derive(Default)]
pub struct State {
    pub guilds: HashMap<String, Value>,
    pub members: HashMap<(String, String), Value>,
    pub channels: HashMap<String, Value>,
    pub messages: HashMap<String, Vec<Value>>,
    pub banned: HashSet<(String, String)>,
    pub rules: Vec<Value>,
    pub dms: Vec<(String, Value)>,
    pub log: Vec<String>,
    /// Names of calls that should fail once.
    pub fail: HashSet<&'static str>,
    /// Channel creation succeeds at Discord but the response is lost.
    pub lose_create_response: bool,
    pub next_id: u64,
}

pub struct Fake(pub Mutex<State>);

fn role(id: &str, name: &str, position: u64, permissions: u64) -> Value {
    json!({"id":id,"name":name,"position":position,"permissions":permissions.to_string(),"managed":false,"color":0})
}

fn gone() -> Error {
    Error::Discord(tidewire::Error::Api {
        status: 404,
        code: 10003,
        body: Value::Null,
    })
}

impl Default for Fake {
    fn default() -> Self {
        let mut state = State {
            next_id: 1000,
            ..Default::default()
        };
        let roles = json!([
            role(GUILD, "@everyone", 0, 1 << 10 | 1 << 11 | 1 << 16),
            role(PLAIN_ROLE, "Announcements", 1, 0),
            role(SUPPORT_ROLE, "Support", 2, 0),
            role(
                MOD_ROLE,
                "Moderator",
                3,
                1 << 1 | 1 << 2 | 1 << 13 | 1 << 40 | 1 << 4 | 1 << 28
            ),
            role(
                BOT_ROLE,
                "Guild Desk",
                4,
                1 << 1
                    | 1 << 2
                    | 1 << 4
                    | 1 << 5
                    | 1 << 7
                    | 1 << 13
                    | 1 << 14
                    | 1 << 15
                    | 1 << 28
                    | 1 << 40
            ),
            role(ADMIN_ROLE, "Admin", 5, 1 << 3),
        ]);
        state.guilds.insert(
            GUILD.into(),
            json!({"id":GUILD,"name":"Northwind Studio","owner_id":OWNER,"roles":roles,"icon":null,
                   "approximate_member_count":1284,"premium_tier":2}),
        );
        for (id, name, roles) in [
            (OWNER, "Owner", vec![]),
            (ADMIN, "Rana", vec![ADMIN_ROLE]),
            (MODERATOR, "Omar", vec![MOD_ROLE]),
            (MEMBER, "Layla", vec![]),
            (AGENT, "Sami", vec![SUPPORT_ROLE]),
            (BOT, "Guild Desk", vec![BOT_ROLE]),
        ] {
            state.members.insert(
                (GUILD.into(), id.into()),
                json!({"user":{"id":id,"username":name,"global_name":name,"avatar":null,"bot":id==BOT},"roles":roles,"joined_at":"2026-01-05T10:00:00Z"}),
            );
        }
        for (id, name, kind) in [
            (CATEGORY, "Support", 4),
            (GENERAL, "general", 0),
            (LOGS, "staff-logs", 0),
        ] {
            state.channels.insert(
                id.into(),
                json!({"id":id,"guild_id":GUILD,"name":name,"type":kind,"permission_overwrites":[]}),
            );
        }
        Self(Mutex::new(state))
    }
}

impl Fake {
    pub fn state(&self) -> MutexGuard<'_, State> {
        self.0.lock().unwrap_or_else(|e| e.into_inner())
    }

    fn call(&self, name: &'static str, detail: String) -> Result<MutexGuard<'_, State>> {
        let mut state = self.state();
        if state.fail.remove(name) {
            return Err(Error::Discord(tidewire::Error::Disconnected));
        }
        state.log.push(format!("{name} {detail}"));
        Ok(state)
    }

    pub fn calls(&self, prefix: &str) -> usize {
        self.state()
            .log
            .iter()
            .filter(|line| line.starts_with(prefix))
            .count()
    }
}

impl State {
    fn id(&mut self) -> String {
        self.next_id += 1;
        self.next_id.to_string()
    }

    fn member_mut(&mut self, guild: &str, user: &str) -> Result<&mut Value> {
        self.members
            .get_mut(&(guild.into(), user.into()))
            .ok_or_else(gone)
    }
}

#[async_trait]
impl Discord for Fake {
    async fn me(&self) -> Result<Value> {
        Ok(json!({"id":BOT,"username":"Guild Desk"}))
    }
    async fn guild(&self, guild: &str) -> Result<Value> {
        self.call("guild", guild.into())?
            .guilds
            .get(guild)
            .cloned()
            .ok_or_else(gone)
    }
    async fn channels(&self, guild: &str) -> Result<Vec<Value>> {
        let state = self.call("channels", guild.into())?;
        let mut list: Vec<Value> = state
            .channels
            .values()
            .filter(|c| c["guild_id"] == guild)
            .cloned()
            .collect();
        list.sort_by(|a, b| str_of(a, "id").cmp(str_of(b, "id")));
        Ok(list)
    }
    async fn channel(&self, channel: &str) -> Result<Value> {
        self.call("channel", channel.into())?
            .channels
            .get(channel)
            .cloned()
            .ok_or_else(gone)
    }
    async fn member(&self, guild: &str, user: &str) -> Result<Option<Value>> {
        Ok(self
            .call("member", user.into())?
            .members
            .get(&(guild.into(), user.into()))
            .cloned())
    }
    async fn user(&self, user: &str) -> Result<Value> {
        let state = self.call("user", user.into())?;
        let found = state.members.iter().find(|((_, id), _)| id == user);
        Ok(found.map_or_else(
            || json!({"id":user,"username":format!("user-{user}")}),
            |(_, m)| m["user"].clone(),
        ))
    }
    async fn create_channel(&self, guild: &str, mut body: Value, _reason: &str) -> Result<Value> {
        let mut state = self.call("create_channel", str_of(&body, "name").into())?;
        let id = state.id();
        body["id"] = json!(id);
        body["guild_id"] = json!(guild);
        state.channels.insert(id, body.clone());
        if std::mem::take(&mut state.lose_create_response) {
            return Err(Error::Discord(tidewire::Error::Disconnected));
        }
        Ok(body)
    }
    async fn create_thread(&self, channel: &str, mut body: Value, _reason: &str) -> Result<Value> {
        let mut state = self.call("create_thread", channel.into())?;
        let id = state.id();
        body["id"] = json!(id);
        body["guild_id"] = state.channels.get(channel).ok_or_else(gone)?["guild_id"].clone();
        body["parent_id"] = json!(channel);
        body["people"] = json!([BOT]);
        state.channels.insert(id, body.clone());
        if std::mem::take(&mut state.lose_create_response) {
            return Err(Error::Discord(tidewire::Error::Disconnected));
        }
        Ok(body)
    }
    async fn active_threads(&self, guild: &str) -> Result<Vec<Value>> {
        let state = self.call("active_threads", guild.into())?;
        Ok(state
            .channels
            .values()
            .filter(|c| c["type"] == 12 && c["guild_id"] == guild)
            .cloned()
            .collect())
    }
    async fn thread_members(&self, thread: &str) -> Result<Vec<Value>> {
        let state = self.call("thread_members", thread.into())?;
        let target = state.channels.get(thread).ok_or_else(gone)?;
        let guild = str_of(target, "guild_id").to_owned();
        Ok(target["people"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(Value::as_str)
            .map(|id| json!({"user_id": id, "member": state.members.get(&(guild.clone(), id.to_owned()))}))
            .collect())
    }
    async fn set_thread_member(&self, thread: &str, user: &str, inside: bool) -> Result<()> {
        let mut state = self.call("set_thread_member", format!("{thread} {user} {inside}"))?;
        let people = state.channels.get_mut(thread).ok_or_else(gone)?["people"]
            .as_array_mut()
            .ok_or_else(gone)?;
        people.retain(|id| id != user);
        if inside {
            people.push(json!(user));
        }
        Ok(())
    }
    async fn update_channel(&self, channel: &str, body: Value, _reason: &str) -> Result<()> {
        let mut state = self.call("update_channel", channel.into())?;
        let target = state.channels.get_mut(channel).ok_or_else(gone)?;
        for (key, value) in body.as_object().into_iter().flatten() {
            target[key] = value.clone();
        }
        Ok(())
    }
    async fn delete_channel(&self, channel: &str, _reason: &str) -> Result<()> {
        self.call("delete_channel", channel.into())?
            .channels
            .remove(channel)
            .map(|_| ())
            .ok_or_else(gone)
    }
    async fn set_overwrite(
        &self,
        channel: &str,
        id: &str,
        mut body: Value,
        _reason: &str,
    ) -> Result<()> {
        let mut state = self.call("set_overwrite", format!("{channel} {id}"))?;
        let target = state.channels.get_mut(channel).ok_or_else(gone)?;
        body["id"] = json!(id);
        let list = target["permission_overwrites"]
            .as_array_mut()
            .ok_or_else(gone)?;
        list.retain(|o| o["id"] != id);
        list.push(body);
        Ok(())
    }
    async fn delete_overwrite(&self, channel: &str, id: &str, _reason: &str) -> Result<()> {
        let mut state = self.call("delete_overwrite", format!("{channel} {id}"))?;
        let target = state.channels.get_mut(channel).ok_or_else(gone)?;
        target["permission_overwrites"]
            .as_array_mut()
            .ok_or_else(gone)?
            .retain(|o| o["id"] != id);
        Ok(())
    }
    async fn send(&self, channel: &str, mut body: Value, _files: Vec<Upload>) -> Result<Value> {
        let mut state = self.call("send", channel.into())?;
        if !state.channels.contains_key(channel) {
            return Err(gone());
        }
        let id = state.id();
        body["id"] = json!(id);
        body["author"] = json!({"id":BOT,"username":"Guild Desk"});
        state
            .messages
            .entry(channel.into())
            .or_default()
            .insert(0, body.clone());
        Ok(body)
    }
    async fn edit_message(&self, channel: &str, message: &str, _body: Value) -> Result<()> {
        let state = self.call("edit_message", format!("{channel} {message}"))?;
        let found = state
            .messages
            .get(channel)
            .is_some_and(|l| l.iter().any(|m| m["id"] == message));
        if found { Ok(()) } else { Err(gone()) }
    }
    async fn messages(&self, channel: &str, before: Option<&str>) -> Result<Vec<Value>> {
        let state = self.call("messages", channel.into())?;
        let all = state.messages.get(channel).cloned().unwrap_or_default();
        let start = before.map_or(0, |b| {
            all.iter()
                .position(|m| m["id"] == b)
                .map_or(all.len(), |i| i + 1)
        });
        Ok(all.into_iter().skip(start).take(100).collect())
    }
    async fn delete_messages(&self, channel: &str, ids: &[String], _reason: &str) -> Result<()> {
        let mut state = self.call("delete_messages", format!("{channel} {}", ids.join(",")))?;
        if let Some(list) = state.messages.get_mut(channel) {
            list.retain(|m| !ids.iter().any(|id| m["id"] == id.as_str()));
        }
        Ok(())
    }
    async fn dm(&self, user: &str, body: Value) -> Result<()> {
        self.call("dm", user.into())?.dms.push((user.into(), body));
        Ok(())
    }
    async fn update_member(
        &self,
        guild: &str,
        user: &str,
        body: Value,
        _reason: &str,
    ) -> Result<()> {
        let mut state = self.call("update_member", user.into())?;
        let member = state.member_mut(guild, user)?;
        for (key, value) in body.as_object().into_iter().flatten() {
            member[key] = value.clone();
        }
        Ok(())
    }
    async fn kick(&self, guild: &str, user: &str, _reason: &str) -> Result<()> {
        let mut state = self.call("kick", user.into())?;
        state
            .members
            .remove(&(guild.into(), user.into()))
            .map(|_| ())
            .ok_or_else(gone)
    }
    async fn ban(&self, guild: &str, user: &str, _delete_secs: u32, _reason: &str) -> Result<()> {
        let mut state = self.call("ban", user.into())?;
        state.members.remove(&(guild.into(), user.into()));
        state.banned.insert((guild.into(), user.into()));
        Ok(())
    }
    async fn unban(&self, guild: &str, user: &str, _reason: &str) -> Result<()> {
        let mut state = self.call("unban", user.into())?;
        if state.banned.remove(&(guild.into(), user.into())) {
            Ok(())
        } else {
            Err(gone())
        }
    }
    async fn is_banned(&self, guild: &str, user: &str) -> Result<bool> {
        Ok(self
            .call("is_banned", user.into())?
            .banned
            .contains(&(guild.into(), user.into())))
    }
    async fn add_role(&self, guild: &str, user: &str, role: &str, _reason: &str) -> Result<()> {
        let mut state = self.call("add_role", format!("{user} {role}"))?;
        let roles = state.member_mut(guild, user)?["roles"]
            .as_array_mut()
            .ok_or_else(gone)?;
        if !roles.iter().any(|r| r == role) {
            roles.push(json!(role));
        }
        Ok(())
    }
    async fn remove_role(&self, guild: &str, user: &str, role: &str, _reason: &str) -> Result<()> {
        let mut state = self.call("remove_role", format!("{user} {role}"))?;
        state.member_mut(guild, user)?["roles"]
            .as_array_mut()
            .ok_or_else(gone)?
            .retain(|r| r != role);
        Ok(())
    }
    async fn automod_rules(&self, guild: &str) -> Result<Vec<Value>> {
        Ok(self.call("automod_rules", guild.into())?.rules.clone())
    }
    async fn create_automod_rule(
        &self,
        _guild: &str,
        mut body: Value,
        _reason: &str,
    ) -> Result<Value> {
        let mut state = self.call("create_automod_rule", str_of(&body, "name").into())?;
        body["id"] = json!(state.id());
        body["creator_id"] = json!(BOT);
        state.rules.push(body.clone());
        Ok(body)
    }
    async fn update_automod_rule(
        &self,
        _guild: &str,
        rule: &str,
        body: Value,
        _reason: &str,
    ) -> Result<()> {
        let mut state = self.call("update_automod_rule", rule.into())?;
        let target = state
            .rules
            .iter_mut()
            .find(|r| r["id"] == rule)
            .ok_or_else(gone)?;
        for (key, value) in body.as_object().into_iter().flatten() {
            target[key] = value.clone();
        }
        Ok(())
    }
    async fn delete_automod_rule(&self, _guild: &str, rule: &str, _reason: &str) -> Result<()> {
        self.call("delete_automod_rule", rule.into())?
            .rules
            .retain(|r| r["id"] != rule);
        Ok(())
    }
}
