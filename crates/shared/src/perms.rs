//! Discord permission math and hierarchy rules, computed from fresh REST data.
use crate::{App, Result, denied, str_of};
use serde_json::Value;

pub const KICK_MEMBERS: u64 = 1 << 1;
pub const BAN_MEMBERS: u64 = 1 << 2;
pub const ADMINISTRATOR: u64 = 1 << 3;
pub const MANAGE_CHANNELS: u64 = 1 << 4;
pub const MANAGE_GUILD: u64 = 1 << 5;
pub const VIEW_AUDIT_LOG: u64 = 1 << 7;
pub const VIEW_CHANNEL: u64 = 1 << 10;
pub const SEND_MESSAGES: u64 = 1 << 11;
pub const MANAGE_MESSAGES: u64 = 1 << 13;
pub const EMBED_LINKS: u64 = 1 << 14;
pub const ATTACH_FILES: u64 = 1 << 15;
pub const READ_MESSAGE_HISTORY: u64 = 1 << 16;
pub const MANAGE_ROLES: u64 = 1 << 28;
pub const MANAGE_WEBHOOKS: u64 = 1 << 29;
pub const MENTION_EVERYONE: u64 = 1 << 17;
pub const MANAGE_THREADS: u64 = 1 << 34;
pub const CREATE_PRIVATE_THREADS: u64 = 1 << 36;
pub const SEND_MESSAGES_IN_THREADS: u64 = 1 << 38;
pub const MODERATE_MEMBERS: u64 = 1 << 40;

pub const PRIVILEGED: u64 = KICK_MEMBERS
    | BAN_MEMBERS
    | ADMINISTRATOR
    | MANAGE_CHANNELS
    | MANAGE_GUILD
    | VIEW_AUDIT_LOG
    | MANAGE_MESSAGES
    | MANAGE_ROLES
    | MANAGE_WEBHOOKS
    | MODERATE_MEMBERS
    | MENTION_EVERYONE
    | 1 << 27; // manage nicknames

/// Only for ticket types that open private threads.
pub const THREAD_NEEDS: u64 = CREATE_PRIVATE_THREADS | MANAGE_THREADS | SEND_MESSAGES_IN_THREADS;

pub const BOT_NEEDS: &[(u64, &str)] = &[
    (VIEW_CHANNEL, "View Channels"),
    (SEND_MESSAGES, "Send Messages"),
    (ATTACH_FILES, "Attach Files"),
    (READ_MESSAGE_HISTORY, "Read Message History"),
    (MANAGE_CHANNELS, "Manage Channels"),
    (MANAGE_ROLES, "Manage Roles"),
    (MANAGE_MESSAGES, "Manage Messages"),
    (MODERATE_MEMBERS, "Moderate Members"),
    (KICK_MEMBERS, "Kick Members"),
    (BAN_MEMBERS, "Ban Members"),
    (VIEW_AUDIT_LOG, "View Audit Log"),
    (MANAGE_GUILD, "Manage Server"),
];

fn bits(value: &Value) -> u64 {
    value.as_str().and_then(|s| s.parse().ok()).unwrap_or(0)
}

/// One consistent read of a guild, its roles and the bot's own membership.
pub struct Guild {
    pub id: String,
    pub data: Value,
    pub bot: Member,
}

#[derive(Clone, Debug)]
pub struct Member {
    pub id: String,
    pub name: String,
    pub roles: Vec<String>,
    pub permissions: u64,
    pub position: u64,
    pub owner: bool,
}

impl Member {
    pub fn has(&self, permission: u64) -> bool {
        self.owner || self.permissions & (ADMINISTRATOR | permission) != 0
    }
    pub fn manages_guild(&self) -> bool {
        self.has(MANAGE_GUILD)
    }
    pub fn in_any(&self, roles: &[String]) -> bool {
        self.roles.iter().any(|r| roles.contains(r))
    }
}

pub fn avatar_url(user: &Value) -> String {
    let id = str_of(user, "id");
    match user["avatar"].as_str() {
        Some(hash) => format!("https://cdn.discordapp.com/avatars/{id}/{hash}.png?size=512"),
        None => format!(
            "https://cdn.discordapp.com/embed/avatars/{}.png",
            (id.parse::<u64>().unwrap_or(0) >> 22) % 6
        ),
    }
}

pub fn display_name(member: &Value) -> String {
    ["nick", "global_name", "username"]
        .iter()
        .find_map(|k| member[*k].as_str().or_else(|| member["user"][*k].as_str()))
        .unwrap_or("Unknown")
        .to_owned()
}

impl Guild {
    pub async fn load(app: &App, id: &str) -> Result<Self> {
        let bot_id = str_of(app.me().await?, "id");
        let (data, raw) = tokio::try_join!(app.discord.guild(id), app.discord.member(id, bot_id))?;
        let raw = raw.ok_or(crate::Error::NotFound)?;
        let mut guild = Self {
            id: id.to_owned(),
            data,
            bot: Member {
                id: String::new(),
                name: String::new(),
                roles: vec![],
                permissions: 0,
                position: 0,
                owner: false,
            },
        };
        guild.bot = guild.resolve(&raw);
        Ok(guild)
    }

    pub fn name(&self) -> &str {
        str_of(&self.data, "name")
    }

    pub fn icon(&self) -> Option<String> {
        let hash = self.data["icon"].as_str()?;
        Some(format!(
            "https://cdn.discordapp.com/icons/{}/{hash}.png?size=256",
            self.id
        ))
    }

    pub fn roles(&self) -> &[Value] {
        self.data["roles"].as_array().map_or(&[], Vec::as_slice)
    }

    pub fn role(&self, id: &str) -> Option<&Value> {
        self.roles().iter().find(|r| r["id"] == id)
    }

    pub fn resolve(&self, raw: &Value) -> Member {
        let id = str_of(&raw["user"], "id").to_owned();
        let roles: Vec<String> = raw["roles"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(|r| r.as_str().map(str::to_owned))
            .collect();
        let mut permissions = self.role(&self.id).map_or(0, |r| bits(&r["permissions"]));
        let mut position = 0;
        for role in roles.iter().filter_map(|r| self.role(r)) {
            permissions |= bits(&role["permissions"]);
            position = position.max(role["position"].as_u64().unwrap_or(0));
        }
        let owner = self.data["owner_id"] == id;
        Member {
            name: display_name(raw),
            id,
            roles,
            permissions,
            position,
            owner,
        }
    }

    pub async fn member(&self, app: &App, user: &str) -> Result<Option<Member>> {
        Ok(app
            .discord
            .member(&self.id, user)
            .await?
            .map(|raw| self.resolve(&raw)))
    }

    pub async fn require_member(&self, app: &App, user: &str) -> Result<Member> {
        self.member(app, user).await?.ok_or_else(|| {
            denied(
                "That user is not a member of this server.",
                "هذا المستخدم ليس عضوا في الخادم.",
            )
        })
    }

    /// Effective permissions in a channel, following Discord's documented order.
    pub fn channel_permissions(&self, member: &Member, channel: &Value) -> u64 {
        if member.owner || member.permissions & ADMINISTRATOR != 0 {
            return u64::MAX;
        }
        let overwrites = channel["permission_overwrites"]
            .as_array()
            .map_or(&[][..], Vec::as_slice);
        let find = |id: &str| overwrites.iter().find(|o| o["id"] == id);
        let mut p = member.permissions;
        if let Some(o) = find(&self.id) {
            p = p & !bits(&o["deny"]) | bits(&o["allow"]);
        }
        let (mut allow, mut deny) = (0, 0);
        for o in member.roles.iter().filter_map(|r| find(r)) {
            allow |= bits(&o["allow"]);
            deny |= bits(&o["deny"]);
        }
        p = p & !deny | allow;
        if let Some(o) = find(&member.id) {
            p = p & !bits(&o["deny"]) | bits(&o["allow"]);
        }
        if p & VIEW_CHANNEL == 0 { 0 } else { p }
    }

    pub fn require_bot(&self, permission: u64) -> Result<()> {
        if self.bot.has(permission) {
            Ok(())
        } else {
            Err(denied(
                "The bot lacks the Discord permission needed for this action.",
                "البوت لا يملك صلاحية ديسكورد اللازمة لهذا الإجراء.",
            ))
        }
    }

    pub fn missing_bot_permissions(&self) -> Vec<&'static str> {
        BOT_NEEDS
            .iter()
            .filter(|(bit, _)| !self.bot.has(*bit))
            .map(|(_, name)| *name)
            .collect()
    }

    /// Both the actor and the bot must outrank the target.
    pub fn check_hierarchy(
        &self,
        actor: &Member,
        target: &Member,
        protected: &[String],
    ) -> Result<()> {
        if target.id == actor.id {
            return Err(denied(
                "You cannot act on yourself.",
                "لا يمكنك تنفيذ الإجراء على نفسك.",
            ));
        }
        if target.id == self.bot.id {
            return Err(denied(
                "I cannot act on myself.",
                "لا يمكنني تنفيذ الإجراء على نفسي.",
            ));
        }
        if target.owner {
            return Err(denied(
                "The server owner is protected.",
                "مالك الخادم محمي.",
            ));
        }
        if target.in_any(protected) {
            return Err(denied(
                "That member holds a protected role.",
                "هذا العضو يملك رتبة محمية.",
            ));
        }
        if !actor.owner && target.position >= actor.position {
            return Err(denied(
                "That member's highest role is equal to or above yours.",
                "أعلى رتبة لهذا العضو مساوية لرتبتك أو أعلى منها.",
            ));
        }
        if target.position >= self.bot.position {
            return Err(denied(
                "That member's highest role is equal to or above the bot's.",
                "أعلى رتبة لهذا العضو مساوية لرتبة البوت أو أعلى منها.",
            ));
        }
        Ok(())
    }

    /// A role this member may hand out through the bot: assignable, and below their own highest role.
    pub fn check_grantable(&self, member: &Member, role: &str) -> Result<()> {
        self.check_assignable(role)?;
        let position = self
            .role(role)
            .and_then(|r| r["position"].as_u64())
            .unwrap_or(u64::MAX);
        if member.has(MANAGE_ROLES) && (member.owner || position < member.position) {
            Ok(())
        } else {
            Err(denied(
                "You need Manage Roles, and the role must be below your highest one.",
                "تحتاج إدارة الرتب، ويجب أن تكون الرتبة أدنى من أعلى رتبة لديك.",
            ))
        }
    }

    /// A role members may receive through panels, verification, rewards or welcome.
    pub fn check_assignable(&self, role_id: &str) -> Result<()> {
        let role = self.role(role_id).ok_or(crate::Error::NotFound)?;
        let safe = role_id != self.id
            && role["managed"] != true
            && bits(&role["permissions"]) & PRIVILEGED == 0
            && role["position"].as_u64().unwrap_or(u64::MAX) < self.bot.position;
        if safe {
            Ok(())
        } else {
            Err(denied(
                "That role is managed, privileged or above the bot, so it cannot be handed out.",
                "هذه الرتبة مدارة أو ذات صلاحيات أو أعلى من البوت، ولا يمكن منحها.",
            ))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::discord::fake::*;
    use serde_json::json;

    fn guild() -> Guild {
        let fake = Fake::default();
        let state = fake.state();
        let mut guild = Guild {
            id: GUILD.into(),
            data: state.guilds[GUILD].clone(),
            bot: Member {
                id: String::new(),
                name: String::new(),
                roles: vec![],
                permissions: 0,
                position: 0,
                owner: false,
            },
        };
        guild.bot = guild.resolve(&state.members[&(GUILD.into(), BOT.into())]);
        guild
    }

    fn member(guild: &Guild, id: &str, roles: &[&str]) -> Member {
        guild.resolve(&json!({"user":{"id":id},"roles":roles}))
    }

    #[test]
    fn hierarchy_protects_owner_peers_and_self() {
        let g = guild();
        let moderator = member(&g, MODERATOR, &[MOD_ROLE]);
        let plain = member(&g, MEMBER, &[]);
        let admin = member(&g, ADMIN, &[ADMIN_ROLE]);
        assert!(g.check_hierarchy(&moderator, &plain, &[]).is_ok());
        assert!(g.check_hierarchy(&moderator, &moderator, &[]).is_err());
        assert!(g.check_hierarchy(&moderator, &admin, &[]).is_err());
        assert!(
            g.check_hierarchy(&moderator, &member(&g, "7", &[MOD_ROLE]), &[])
                .is_err()
        );
        assert!(
            g.check_hierarchy(&admin, &member(&g, OWNER, &[]), &[])
                .is_err()
        );
        let protected = [SUPPORT_ROLE.to_owned()];
        assert!(
            g.check_hierarchy(&admin, &member(&g, "8", &[SUPPORT_ROLE]), &protected)
                .is_err()
        );
    }

    #[test]
    fn overwrites_and_assignable_roles() {
        let g = guild();
        let plain = member(&g, MEMBER, &[]);
        let support = member(&g, AGENT, &[SUPPORT_ROLE]);
        let channel = json!({"permission_overwrites":[
            {"id":GUILD,"type":0,"allow":"0","deny":VIEW_CHANNEL.to_string()},
            {"id":SUPPORT_ROLE,"type":0,"allow":VIEW_CHANNEL.to_string(),"deny":"0"}]});
        assert_eq!(g.channel_permissions(&plain, &channel), 0);
        assert_ne!(g.channel_permissions(&support, &channel) & VIEW_CHANNEL, 0);
        assert!(g.check_assignable(PLAIN_ROLE).is_ok());
        for role in [GUILD, MOD_ROLE, ADMIN_ROLE, BOT_ROLE] {
            assert!(g.check_assignable(role).is_err(), "{role}");
        }
    }
}
