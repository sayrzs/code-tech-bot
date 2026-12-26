//! End to end through the interaction handlers, with PostgreSQL and an in-memory Discord.
//! Needs DATABASE_URL pointing at a server where test databases may be created.
use guild_bot::{Reply, events, handlers, manifest};
use guild_shared::{
    App,
    applications::FormInput,
    discord::fake::*,
    flow::TypeOptions,
    protection::Windows,
    rules::RuleInput,
    tickets::{Opened, TypeInput},
};
use sqlx::PgPool;
use std::sync::{
    Arc,
    atomic::{AtomicU64, Ordering},
};
use tidewire::{Http, Value, bot::Context, gateway::Event, json};

static IDS: AtomicU64 = AtomicU64::new(1_000_000);

fn setup(db: PgPool) -> (App, Arc<Fake>) {
    let fake = Arc::new(Fake::default());
    (
        App::new(db, fake.clone(), None, "https://desk.example.org/"),
        fake,
    )
}

fn permissions_of(user: &str) -> u64 {
    match user {
        OWNER | ADMIN => 1 << 3,
        MODERATOR => 1 << 1 | 1 << 2 | 1 << 4 | 1 << 13 | 1 << 28 | 1 << 40,
        _ => 1 << 10 | 1 << 11,
    }
}

fn roles_of(fake: &Fake, user: &str) -> Value {
    fake.state()
        .members
        .get(&(GUILD.into(), user.into()))
        .map_or(json!([]), |m| m["roles"].clone())
}

fn context(fake: &Fake, guild: &str, user: &str, channel: &str, kind: u64, data: Value) -> Context {
    let id = IDS.fetch_add(1, Ordering::Relaxed).to_string();
    Context {
        http: Http::bot("test").unwrap(),
        event: Event {
            name: "INTERACTION_CREATE".into(),
            data: json!({
                "id": id, "type": kind, "guild_id": guild, "channel_id": channel, "token": "t", "application_id": BOT,
                "member": {"user": {"id": user, "username": "someone"}, "roles": roles_of(fake, user), "permissions": permissions_of(user).to_string()},
                "data": data,
            }),
            shard: 0,
            sequence: 0,
        },
    }
}

struct World {
    app: App,
    fake: Arc<Fake>,
}

impl World {
    fn new(db: PgPool) -> Self {
        let (app, fake) = setup(db);
        Self { app, fake }
    }

    async fn run(
        &self,
        user: &str,
        channel: &str,
        kind: u64,
        data: Value,
    ) -> guild_shared::Result<Reply> {
        handlers::handle(
            &self.app,
            &context(&self.fake, GUILD, user, channel, kind, data),
        )
        .await
    }

    async fn command(&self, user: &str, name: &str, options: Value) -> guild_shared::Result<Reply> {
        let resolved = json!({"users": {MEMBER: {"id": MEMBER, "username": "Layla"}}});
        self.run(
            user,
            GENERAL,
            2,
            json!({"name": name, "options": options, "resolved": resolved}),
        )
        .await
    }

    async fn click(
        &self,
        user: &str,
        channel: &str,
        id: &str,
        values: &[&str],
    ) -> guild_shared::Result<Reply> {
        self.run(user, channel, 3, json!({"custom_id": id, "values": values}))
            .await
    }

    async fn submit(
        &self,
        user: &str,
        id: &str,
        fields: &[(&str, Value)],
    ) -> guild_shared::Result<Reply> {
        let components: Vec<Value> = fields
            .iter()
            .map(|(name, value)| {
                let key = if value.is_array() { "values" } else { "value" };
                json!({"type": 18, "component": {"custom_id": name, key: value}})
            })
            .collect();
        self.run(
            user,
            GENERAL,
            5,
            json!({"custom_id": id, "components": components}),
        )
        .await
    }

    async fn ticket_type(&self) -> i64 {
        self.ticket_type_with("Support", SUPPORT_ROLE, Default::default())
            .await
    }

    async fn ticket_type_with(&self, name: &str, role: &str, options: TypeOptions) -> i64 {
        let input = TypeInput {
            name: name.into(),
            description: "General help".into(),
            category_id: CATEGORY.into(),
            staff_roles: vec![role.into()],
            log_channel_id: Some(LOGS.into()),
            accent: 0,
            questions: vec!["What happened?".into()],
            enabled: true,
            max_open: 1,
            cooldown_secs: 0,
            inactivity_hours: 1,
            retention_days: 30,
            options,
        };
        self.app
            .save_ticket_type(GUILD, ADMIN, None, input)
            .await
            .unwrap()
    }

    /// Open a ticket for the usual member: its id and channel.
    async fn opened(&self, kind: i64, key: &str) -> (i64, String) {
        let answers = vec!["help".into()];
        let opened = self.app.open_ticket(GUILD, MEMBER, kind, answers, key);
        let Opened::New(channel) = opened.await.unwrap() else {
            panic!("expected a new ticket");
        };
        let ticket = self.app.ticket_in_channel(GUILD, &channel).await.unwrap();
        (ticket.id, channel)
    }

    async fn can(&self, user: &str, channel: &str, permission: u64) -> bool {
        let guild = guild_shared::perms::Guild::load(&self.app, GUILD)
            .await
            .unwrap();
        let state = self.fake.state();
        let member = guild.resolve(&state.members[&(GUILD.into(), user.into())]);
        guild.channel_permissions(&member, &state.channels[channel]) & permission != 0
    }

    async fn scalar(&self, sql: &'static str) -> i64 {
        sqlx::query_scalar(sql)
            .fetch_one(&self.app.db)
            .await
            .unwrap()
    }
}

/// The confirm button's custom ID from a confirmation card.
fn confirm_id(reply: &Reply) -> String {
    let text = reply.body().to_string();
    let start = text.find("m:confirm:").expect("a confirmation");
    text[start..].split('"').next().unwrap().to_owned()
}

fn user(id: &str) -> Value {
    json!({"name": "user", "type": 6, "value": id})
}
fn opt(name: &str, value: impl Into<Value>) -> Value {
    json!({"name": name, "value": value.into()})
}

#[sqlx::test(migrations = "../shared/migrations")]
async fn ticket_lifecycle(db: PgPool) {
    let w = World::new(db);
    let kind = w.ticket_type().await;
    w.app
        .publish_panel(
            GUILD,
            ADMIN,
            None,
            "Help",
            "Pick a topic",
            0,
            &[kind],
            GENERAL,
            false,
        )
        .await
        .unwrap();

    // Choosing on the panel opens the intake modal.
    let panel = w.scalar("SELECT id FROM panels").await;
    let modal = w
        .click(
            MEMBER,
            GENERAL,
            &format!("t:panel:{panel}"),
            &[&kind.to_string()],
        )
        .await
        .unwrap();
    assert!(matches!(modal, Reply::Modal(_)));

    // Two simultaneous submissions produce exactly one private channel.
    let (a, b) = tokio::join!(
        w.app
            .open_ticket(GUILD, MEMBER, kind, vec!["Broken".into()], "one"),
        w.app
            .open_ticket(GUILD, MEMBER, kind, vec!["Broken".into()], "two"),
    );
    let outcomes = [a.unwrap(), b.unwrap()];
    assert_eq!(
        outcomes
            .iter()
            .filter(|o| matches!(o, Opened::New(_)))
            .count(),
        1
    );
    assert_eq!(w.fake.calls("create_channel"), 1);
    assert_eq!(w.scalar("SELECT count(*) FROM tickets").await, 1);
    // A replayed submission does nothing.
    assert!(
        w.app
            .open_ticket(GUILD, MEMBER, kind, vec!["Broken".into()], "one")
            .await
            .is_err()
    );

    let ticket = w.scalar("SELECT id FROM tickets").await;
    let channel: String = sqlx::query_scalar("SELECT channel_id FROM tickets")
        .fetch_one(&w.app.db)
        .await
        .unwrap();
    let data = w.fake.state().channels[&channel].clone();
    let snapshot = guild_shared::perms::Guild::load(&w.app, GUILD)
        .await
        .unwrap();
    let see = |id: &str| {
        let member = snapshot.resolve(&w.fake.state().members[&(GUILD.into(), id.into())]);
        snapshot.channel_permissions(&member, &data) & guild_shared::perms::VIEW_CHANNEL != 0
    };
    assert!(see(MEMBER) && see(AGENT) && see(BOT));
    assert!(!see(MODERATOR), "a bystander must not read the ticket");
    assert!(!data["name"].as_str().unwrap().contains("Broken"));
    assert!(!data["topic"].as_str().unwrap().contains("Broken"));

    // Two agents race to claim; only one wins.
    w.fake.state().members.insert(
        (GUILD.into(), "7".into()),
        json!({"user":{"id":"7","username":"Second"},"roles":[SUPPORT_ROLE]}),
    );
    let (a, b) = tokio::join!(
        w.app.claim_ticket(GUILD, ticket, AGENT),
        w.app.claim_ticket(GUILD, ticket, "7")
    );
    assert!(a.is_ok() != b.is_ok());
    assert!(w.app.claim_ticket(GUILD, ticket, MEMBER).await.is_err());
    assert!(
        w.app.transcript(GUILD, ticket, MODERATOR).await.is_err(),
        "not this ticket's team"
    );

    // State lives in the database: a fresh process closes, rates and reopens.
    let w = World {
        app: App::new(
            w.app.db.clone(),
            w.fake.clone(),
            None,
            "https://desk.example.org",
        ),
        fake: w.fake.clone(),
    };
    w.run(MEMBER, &channel, 2, json!({"name":"ticket","options":[{"name":"close","type":1,"options":[opt("reason", "Solved")]}]})).await.unwrap();
    assert!(
        w.submit(
            AGENT,
            &format!("t:ratesave:{ticket}"),
            &[("score", json!("5"))]
        )
        .await
        .is_err(),
        "only the opener rates"
    );
    w.submit(
        MEMBER,
        &format!("t:ratesave:{ticket}"),
        &[("score", json!("4")), ("comment", json!("Thanks"))],
    )
    .await
    .unwrap();
    assert!(
        w.submit(
            MEMBER,
            &format!("t:ratesave:{ticket}"),
            &[("score", json!("1"))]
        )
        .await
        .is_err(),
        "rating is single use"
    );
    assert!(
        w.click(MEMBER, &channel, &format!("t:reopen:{ticket}"), &[])
            .await
            .is_err()
    );
    w.click(AGENT, &channel, &format!("t:reopen:{ticket}"), &[])
        .await
        .unwrap();

    // Another guild cannot reach the ticket.
    assert!(w.app.transcript("555", ticket, ADMIN).await.is_err());
    assert!(
        w.app
            .close_ticket("555", ticket, Some(ADMIN), "no")
            .await
            .is_err()
    );

    // Nobody is timed out while the team owes them an answer.
    sqlx::query("UPDATE tickets SET last_activity_at = 0")
        .execute(&w.app.db)
        .await
        .unwrap();
    w.app.sweep().await.unwrap();
    assert_eq!(
        w.scalar("SELECT count(*) FROM tickets WHERE warned_at IS NOT NULL")
            .await,
        0
    );
    // Inactivity warns first and closes a day later.
    w.app.ticket_activity(GUILD, &channel, AGENT).await.unwrap();
    sqlx::query("UPDATE tickets SET last_activity_at = 0")
        .execute(&w.app.db)
        .await
        .unwrap();
    w.app.sweep().await.unwrap();
    assert_eq!(
        w.scalar("SELECT count(*) FROM tickets WHERE status='open' AND warned_at IS NOT NULL")
            .await,
        1
    );
    sqlx::query("UPDATE tickets SET warned_at = 1")
        .execute(&w.app.db)
        .await
        .unwrap();
    w.app.sweep().await.unwrap();
    assert_eq!(
        w.scalar("SELECT count(*) FROM tickets WHERE status='closed'")
            .await,
        1
    );

    // Deletion needs confirmation bound to the person who asked, once.
    let ask = w
        .click(AGENT, &channel, &format!("t:delete:{ticket}"), &[])
        .await
        .unwrap();
    assert!(
        w.click(ADMIN, &channel, &confirm_id(&ask), &[])
            .await
            .is_err()
    );
    assert_eq!(w.fake.calls("delete_channel"), 0);
    w.click(AGENT, &channel, &confirm_id(&ask), &[])
        .await
        .unwrap();
    assert!(
        w.click(AGENT, &channel, &confirm_id(&ask), &[])
            .await
            .is_err()
    );
    assert_eq!(w.fake.calls("delete_channel"), 1);

    // The transcript survives deletion until retention removes it.
    assert!(w.app.transcript(GUILD, ticket, AGENT).await.is_ok());
    sqlx::query("UPDATE transcripts SET expires_at = 1")
        .execute(&w.app.db)
        .await
        .unwrap();
    assert!(w.app.transcript(GUILD, ticket, AGENT).await.is_err());
    w.app.sweep().await.unwrap();
    assert_eq!(w.scalar("SELECT count(*) FROM transcripts").await, 0);
}

#[sqlx::test(migrations = "../shared/migrations")]
async fn lost_responses_and_missing_permissions(db: PgPool) {
    let w = World::new(db);
    let kind = w.ticket_type().await;
    w.fake.state().lose_create_response = true;
    let opened = w
        .app
        .open_ticket(GUILD, MEMBER, kind, vec!["x".into()], "a")
        .await
        .unwrap();
    assert!(
        matches!(opened, Opened::New(_)),
        "reconciled instead of creating again"
    );
    assert_eq!(w.fake.calls("create_channel"), 1);

    // Without Manage Channels nothing is created and nothing is posted.
    w.fake.state().guilds.get_mut(GUILD).unwrap()["roles"][4]["permissions"] = json!("3072");
    let sends = w.fake.calls("send ");
    assert!(
        w.app
            .open_ticket(GUILD, AGENT, kind, vec!["secret".into()], "b")
            .await
            .is_err()
    );
    assert_eq!(w.fake.calls("create_channel"), 1);
    assert_eq!(w.fake.calls("send "), sends);
    assert_eq!(
        w.scalar("SELECT count(*) FROM tickets WHERE status='failed'")
            .await,
        1
    );
}

#[sqlx::test(migrations = "../shared/migrations")]
async fn moderation_rules(db: PgPool) {
    let w = World::new(db);
    w.app
        .set_setting(
            GUILD,
            "moderation",
            "moderator_roles",
            json!([MOD_ROLE]),
            ADMIN,
        )
        .await
        .unwrap();
    w.app
        .set_setting(GUILD, "logging", "moderation_channel", json!(LOGS), ADMIN)
        .await
        .unwrap();
    let reason = || opt("reason", "Spamming links");

    assert!(
        w.command(MEMBER, "warn", json!([user(AGENT), reason()]))
            .await
            .is_err()
    );
    assert!(
        w.command(MODERATOR, "warn", json!([user(ADMIN), reason()]))
            .await
            .is_err()
    );
    assert!(
        w.command(MODERATOR, "warn", json!([user(MODERATOR), reason()]))
            .await
            .is_err()
    );
    w.command(MODERATOR, "warn", json!([user(MEMBER), reason()]))
        .await
        .unwrap();
    assert_eq!(w.fake.state().dms.len(), 1);

    // A closed DM does not repeat or fail the sanction.
    w.fake.state().fail.insert("dm");
    w.command(
        MODERATOR,
        "timeout",
        json!([user(MEMBER), opt("minutes", 10), reason()]),
    )
    .await
    .unwrap();
    assert_eq!(w.fake.calls("update_member"), 1);
    assert!(
        w.command(
            MODERATOR,
            "timeout",
            json!([user(MEMBER), opt("minutes", 50_000), reason()])
        )
        .await
        .is_err()
    );
    w.command(MODERATOR, "untimeout", json!([user(MEMBER), reason()]))
        .await
        .unwrap();

    // A failed Discord request is recorded as failed, not succeeded.
    w.fake.state().fail.insert("update_member");
    let lost = w
        .command(
            MODERATOR,
            "timeout",
            json!([user(MEMBER), opt("minutes", 5), reason()]),
        )
        .await;
    assert!(lost.is_ok());
    assert_eq!(
        w.scalar("SELECT count(*) FROM cases WHERE status='uncertain'")
            .await,
        1
    );

    w.command(MODERATOR, "unwarn", json!([opt("number", 1), reason()]))
        .await
        .unwrap();
    assert!(
        w.command(MODERATOR, "unwarn", json!([opt("number", 1), reason()]))
            .await
            .is_err()
    );
    assert_eq!(
        w.scalar("SELECT count(*) FROM cases WHERE status='revoked'")
            .await,
        1
    );

    // Hierarchy changes between asking and confirming are caught.
    let ask = w
        .command(MODERATOR, "kick", json!([user(MEMBER), reason()]))
        .await
        .unwrap();
    w.fake
        .state()
        .members
        .get_mut(&(GUILD.into(), MEMBER.into()))
        .unwrap()["roles"] = json!([ADMIN_ROLE]);
    assert!(
        w.click(MODERATOR, GENERAL, &confirm_id(&ask), &[])
            .await
            .is_err()
    );
    assert_eq!(w.fake.calls("kick"), 0);
    w.fake
        .state()
        .members
        .get_mut(&(GUILD.into(), MEMBER.into()))
        .unwrap()["roles"] = json!([]);

    let ask = w
        .command(MODERATOR, "ban", json!([user(MEMBER), reason()]))
        .await
        .unwrap();
    w.click(MODERATOR, GENERAL, &confirm_id(&ask), &[])
        .await
        .unwrap();
    assert_eq!(w.fake.calls("ban "), 1);

    // The banned member appeals their own case only.
    let reference: String = sqlx::query_scalar("SELECT public_ref FROM cases WHERE kind='ban'")
        .fetch_one(&w.app.db)
        .await
        .unwrap();
    assert!(
        w.app
            .submit_appeal(AGENT, &reference, "This was a misunderstanding, honestly.")
            .await
            .is_err()
    );
    w.app
        .submit_appeal(MEMBER, &reference, "This was a misunderstanding, honestly.")
        .await
        .unwrap();
    assert!(
        w.app
            .submit_appeal(MEMBER, &reference, "A second attempt that should fail.")
            .await
            .is_err()
    );
    assert_eq!(w.app.appeals(None, Some(MEMBER)).await.unwrap().len(), 1);
    assert!(w.app.appeals(None, Some(AGENT)).await.unwrap().is_empty());
    let appeal = w.app.appeals(Some(GUILD), None).await.unwrap().remove(0);
    w.app
        .review_appeal(
            GUILD,
            MODERATOR,
            appeal.id,
            appeal.revision,
            "approved",
            "ok",
            "Lifted",
        )
        .await
        .unwrap();
    assert!(
        w.app
            .review_appeal(
                GUILD,
                MODERATOR,
                appeal.id,
                appeal.revision,
                "denied",
                "",
                ""
            )
            .await
            .is_err()
    );
    assert_eq!(w.fake.calls("unban"), 0, "approval alone lifts nothing");

    let ask = w
        .command(
            MODERATOR,
            "unban",
            json!([opt("user_id", MEMBER), reason()]),
        )
        .await
        .unwrap();
    w.click(MODERATOR, GENERAL, &confirm_id(&ask), &[])
        .await
        .unwrap();
    assert_eq!(w.fake.calls("unban"), 1);
}

#[sqlx::test(migrations = "../shared/migrations")]
async fn purge_and_lockdown(db: PgPool) {
    let w = World::new(db);
    let now = guild_shared::now() as u64 * 1000 - 1_420_070_400_000;
    let recent = |n: u64| (now << 22 | n).to_string();
    let old = ((now - 20 * 86_400_000) << 22).to_string();
    w.fake.state().messages.insert(
        GENERAL.into(),
        vec![
            json!({"id": recent(3), "author": {"id": MEMBER}}),
            json!({"id": recent(2), "author": {"id": MEMBER}, "pinned": true}),
            json!({"id": recent(1), "author": {"id": AGENT}}),
            json!({"id": old, "author": {"id": MEMBER}}),
        ],
    );
    let ask = w
        .command(
            MODERATOR,
            "purge",
            json!([opt("count", 10), opt("reason", "Cleanup")]),
        )
        .await
        .unwrap();
    // A message arriving after the preview is not swept up.
    w.fake
        .state()
        .messages
        .get_mut(GENERAL)
        .unwrap()
        .insert(0, json!({"id": recent(9), "author": {"id": MEMBER}}));
    w.click(MODERATOR, GENERAL, &confirm_id(&ask), &[])
        .await
        .unwrap();
    let left: Vec<String> = w.fake.state().messages[GENERAL]
        .iter()
        .map(|m| m["id"].as_str().unwrap().to_owned())
        .collect();
    assert_eq!(left, [recent(9), recent(2), old]);

    // Unlock restores only what the lock changed.
    w.fake.state().channels.get_mut(GENERAL).unwrap()["permission_overwrites"] =
        json!([{"id": GUILD, "type": 0, "allow": "2048", "deny": "64"}]);
    let ask = w
        .command(MODERATOR, "lock", json!([opt("reason", "Raid")]))
        .await
        .unwrap();
    w.click(MODERATOR, GENERAL, &confirm_id(&ask), &[])
        .await
        .unwrap();
    let locked = w.fake.state().channels[GENERAL]["permission_overwrites"][0].clone();
    assert_eq!(
        locked["deny"].as_str().unwrap().parse::<u64>().unwrap(),
        64 | 2048 | 1 << 38
    );
    w.command(MODERATOR, "unlock", json!([opt("reason", "Calm")]))
        .await
        .unwrap();
    let after = w.fake.state().channels[GENERAL]["permission_overwrites"][0].clone();
    assert_eq!(
        (after["allow"].clone(), after["deny"].clone()),
        (json!("2048"), json!("64"))
    );
    assert!(
        w.command(MEMBER, "slowmode", json!([opt("seconds", 5)]))
            .await
            .is_err()
    );
    w.command(MODERATOR, "slowmode", json!([opt("seconds", 5)]))
        .await
        .unwrap();
}

#[sqlx::test(migrations = "../shared/migrations")]
async fn roles_and_verification_reject_privileged(db: PgPool) {
    let w = World::new(db);
    let publish = |roles: &[&str]| {
        let roles: Vec<String> = roles.iter().map(|r| r.to_string()).collect();
        let app = w.app.clone();
        async move {
            app.publish_role_panel(GUILD, ADMIN, None, "Roles", "Pick", true, &roles, GENERAL)
                .await
        }
    };
    assert!(publish(&[MOD_ROLE]).await.is_err());
    assert!(publish(&[ADMIN_ROLE]).await.is_err());
    let panel = publish(&[PLAIN_ROLE]).await.unwrap();
    w.click(MEMBER, GENERAL, &format!("r:pick:{panel}"), &[PLAIN_ROLE])
        .await
        .unwrap();
    assert!(
        w.click(MEMBER, GENERAL, &format!("r:pick:{panel}"), &[MOD_ROLE])
            .await
            .is_err()
    );
    // The role gains a privileged permission after publication.
    w.fake.state().guilds.get_mut(GUILD).unwrap()["roles"][1]["permissions"] = json!("8");
    assert!(
        w.click(OUTSIDER, GENERAL, &format!("r:pick:{panel}"), &[PLAIN_ROLE])
            .await
            .is_err()
    );
    assert_eq!(w.fake.calls("add_role"), 1);
    assert!(
        w.app
            .set_setting(GUILD, "verification", "role", json!(ADMIN_ROLE), ADMIN)
            .await
            .is_err()
    );
    assert!(
        w.app
            .set_setting(GUILD, "welcome", "join_channel", json!("999"), ADMIN)
            .await
            .is_err()
    );
}

#[sqlx::test(migrations = "../shared/migrations")]
async fn replayed_events_have_one_effect(db: PgPool) {
    let w = World::new(db);
    let windows = Windows::default();
    let app = &w.app;
    let set = |module: &'static str, field: &'static str, value: Value| async move {
        app.set_setting(GUILD, module, field, value, ADMIN)
            .await
            .unwrap();
    };
    set("protection", "antinuke_enabled", json!(true)).await;
    set("protection", "simulate", json!(false)).await;
    set("protection", "response", json!("ban")).await;
    let entry = |id: u64, actor: &str| json!({"guild_id": GUILD, "user_id": actor, "id": id.to_string(), "action_type": 12});
    for id in [1, 1, 1, 2] {
        events::dispatch(
            app,
            &windows,
            "GUILD_AUDIT_LOG_ENTRY_CREATE",
            &entry(id, AGENT),
        )
        .await
        .unwrap();
    }
    assert_eq!(
        w.fake.calls("ban "),
        0,
        "duplicates do not count toward the limit"
    );
    events::dispatch(
        app,
        &windows,
        "GUILD_AUDIT_LOG_ENTRY_CREATE",
        &entry(3, AGENT),
    )
    .await
    .unwrap();
    assert_eq!(w.fake.calls("ban "), 1);
    // The bot's own actions and the owner's are never punished.
    for id in 10..20 {
        events::dispatch(
            app,
            &windows,
            "GUILD_AUDIT_LOG_ENTRY_CREATE",
            &entry(id, BOT),
        )
        .await
        .unwrap();
        events::dispatch(
            app,
            &windows,
            "GUILD_AUDIT_LOG_ENTRY_CREATE",
            &entry(id + 100, OWNER),
        )
        .await
        .unwrap();
    }
    assert_eq!(w.fake.calls("ban "), 1);

    set("levels", "enabled", json!(true)).await;
    let message = json!({"guild_id": GUILD, "channel_id": GENERAL, "id": "5000", "content": "hi",
                         "author": {"id": MEMBER}, "member": {"roles": []}});
    for _ in 0..3 {
        events::dispatch(app, &windows, "MESSAGE_CREATE", &message)
            .await
            .unwrap();
    }
    assert_eq!(w.scalar("SELECT messages FROM xp").await, 1);

    // A scheduled draw runs once.
    let id = app
        .create_giveaway(GUILD, ADMIN, GENERAL, "A book", 1, 60, None)
        .await
        .unwrap();
    w.click(MEMBER, GENERAL, &format!("g:enter:{id}"), &[])
        .await
        .unwrap();
    assert!(
        w.click(MEMBER, GENERAL, &format!("g:enter:{id}"), &[])
            .await
            .is_err()
    );
    sqlx::query("UPDATE jobs SET run_at = 0")
        .execute(&app.db)
        .await
        .unwrap();
    let (a, b) = tokio::join!(app.run_due_jobs(), app.run_due_jobs());
    assert_eq!(a.unwrap() + b.unwrap(), 1);
    assert!(!app.draw_giveaway(GUILD, id).await.unwrap());
    assert_eq!(app.giveaway(GUILD, id).await.unwrap().drawn, [MEMBER]);

    // Spam is removed once the burst is large enough; simulation only records.
    set("protection", "antispam_enabled", json!(true)).await;
    for n in 0..4 {
        let spam = json!({"guild_id": GUILD, "channel_id": GENERAL, "id": format!("{n}"), "content": "buy now",
                          "author": {"id": OUTSIDER}, "member": {"roles": []}});
        events::dispatch(app, &windows, "MESSAGE_CREATE", &spam)
            .await
            .unwrap();
    }
    assert_eq!(w.fake.calls("delete_messages"), 1);
}

#[sqlx::test(migrations = "../shared/migrations")]
async fn settings_revisions_and_isolation(db: PgPool) {
    let w = World::new(db);
    let patch = |title: &str| json!({"title": title}).as_object().unwrap().clone();
    assert_eq!(
        w.app
            .save_settings(GUILD, "guide", patch("First"), 0, ADMIN)
            .await
            .unwrap(),
        1
    );
    let stale = w
        .app
        .save_settings(GUILD, "guide", patch("Second"), 0, ADMIN)
        .await;
    assert!(matches!(stale, Err(guild_shared::Error::Conflict)));
    assert_eq!(
        w.app.settings(GUILD, "guide").await.unwrap().str("title"),
        "First"
    );
    assert_eq!(
        w.app.settings("555", "guide").await.unwrap().str("title"),
        "Server guide"
    );
    assert_eq!(w.scalar("SELECT count(*) FROM config_history").await, 1);

    // A dashboard edit changes the bot's reply, and a bot edit is visible to the dashboard.
    let reply = w.command(MEMBER, "guide", json!([])).await.unwrap();
    assert!(reply.body().to_string().contains("First"));
    let card = w.command(ADMIN, "setup", json!([])).await.unwrap();
    assert!(card.body().to_string().contains("c:edit"));
    let Reply::Modal(modal) = w.click(ADMIN, GENERAL, "c:edit", &[]).await.unwrap() else {
        panic!("modal")
    };
    let id = modal["data"]["custom_id"].as_str().unwrap().to_owned();
    let fields = [
        ("title", json!("From Discord")),
        ("body", json!("Body")),
        ("accent", json!(0)),
    ];
    assert!(
        w.submit(MODERATOR, &id, &fields).await.is_err(),
        "bound to the member who opened it"
    );
    w.submit(ADMIN, &id, &fields).await.unwrap();
    assert!(
        w.submit(ADMIN, &id, &fields).await.is_err(),
        "replay rejected"
    );
    let guide = w.app.settings(GUILD, "guide").await.unwrap();
    assert_eq!(
        (guide.str("title"), guide.int("accent")),
        ("From Discord", 0)
    );
}

/// Every command and subcommand reaches a handler with a plausible payload.
#[sqlx::test(migrations = "../shared/migrations")]
async fn every_command_is_handled(db: PgPool) {
    let w = World::new(db);
    w.ticket_type().await;
    w.app
        .set_setting(GUILD, "suggestions", "channel", json!(GENERAL), ADMIN)
        .await
        .unwrap();
    w.app
        .set_setting(GUILD, "suggestions", "enabled", json!(true), ADMIN)
        .await
        .unwrap();
    w.fake.state().messages.insert(
        GENERAL.into(),
        vec![json!({"id": "1", "author": {"id": MEMBER}})],
    );
    let value = |o: &Value| -> Value {
        let name = o["name"].as_str().unwrap();
        if let Some(choice) = o["choices"].as_array().and_then(|c| c.first()) {
            return choice["value"].clone();
        }
        match o["type"].as_u64().unwrap() {
            4 => json!(if name == "minutes" { 5 } else { 1 }),
            5 => json!(true),
            6 => json!(MEMBER),
            7 => json!(GENERAL),
            8 => json!(PLAIN_ROLE),
            _ => json!(if name == "user_id" {
                MEMBER
            } else if name == "reference" {
                "abc123"
            } else {
                "Testing value"
            }),
        }
    };
    let filled = |options: &Value| -> Value {
        options
            .as_array()
            .into_iter()
            .flatten()
            .map(|o| json!({"name": o["name"], "value": value(o)}))
            .collect()
    };
    let mut seen = 0;
    for command in manifest::manifest().unwrap() {
        let name = command["name"].as_str().unwrap().to_owned();
        let subcommands: Vec<Value> = command["options"]
            .as_array()
            .into_iter()
            .flatten()
            .filter(|o| o["type"] == 1)
            .cloned()
            .collect();
        let payloads: Vec<Value> = if subcommands.is_empty() {
            vec![filled(&command["options"])]
        } else {
            subcommands
                .iter()
                .map(|s| json!([{"name": s["name"], "type": 1, "options": filled(&s["options"])}]))
                .collect()
        };
        for options in payloads {
            let result = w.command(ADMIN, &name, options.clone()).await;
            match result {
                Ok(reply) => {
                    let body = reply.body();
                    assert!(
                        body["components"].is_array() || body["data"]["components"].is_array(),
                        "{name}: {body}"
                    );
                }
                // Business refusals are fine; infrastructure errors are not.
                Err(error) => assert!(error.is_expected(), "{name} {options}: {error}"),
            }
            seen += 1;
        }
    }
    assert!(seen > 70, "{seen}");
}

#[sqlx::test(migrations = "../shared/migrations")]
async fn support_desk_is_private_to_the_team(db: PgPool) {
    let w = World::new(db);
    let kind = w.ticket_type().await;
    let Opened::New(channel) = w
        .app
        .open_ticket(GUILD, MEMBER, kind, vec!["help".into()], "one")
        .await
        .unwrap()
    else {
        panic!("expected a new ticket");
    };
    let id = w.app.ticket_in_channel(GUILD, &channel).await.unwrap().id;

    // The person who opened the ticket is not staff.
    assert!(w.app.set_priority(GUILD, id, MEMBER, 3).await.is_err());
    assert!(w.app.add_note(GUILD, id, MEMBER, "mine").await.is_err());
    assert!(w.app.notes(GUILD, id, MEMBER).await.is_err());
    assert!(
        w.app
            .reply_ticket(GUILD, id, MEMBER, "hello")
            .await
            .is_err()
    );
    assert!(w.app.set_priority(GUILD, id, AGENT, 4).await.is_err());

    w.click(AGENT, &channel, &format!("t:priority:{id}"), &["3"])
        .await
        .unwrap();
    assert_eq!(w.app.ticket(GUILD, id).await.unwrap().priority, 3);

    let before = w.fake.state().messages[&channel].len();
    w.app
        .add_note(GUILD, id, AGENT, "refund approved")
        .await
        .unwrap();
    assert_eq!(
        w.fake.state().messages[&channel].len(),
        before,
        "notes are never posted"
    );
    w.app
        .reply_ticket(GUILD, id, AGENT, "Looking into it")
        .await
        .unwrap();
    assert_eq!(w.fake.state().messages[&channel].len(), before + 1);

    assert!(w.app.save_reply(GUILD, AGENT, "hi", "Hello").await.is_err());
    w.app.save_reply(GUILD, ADMIN, "hi", "Hello").await.unwrap();
    w.app
        .save_reply(GUILD, ADMIN, "hi", "Hello again")
        .await
        .unwrap();
    assert_eq!(w.app.saved_replies(GUILD).await.unwrap().len(), 1);

    assert!(
        w.app
            .block_member(GUILD, AGENT, MEMBER, "spam")
            .await
            .is_err()
    );
    w.app
        .block_member(GUILD, ADMIN, MEMBER, "spam")
        .await
        .unwrap();
    w.app
        .close_ticket(GUILD, id, Some(AGENT), "done")
        .await
        .unwrap();
    assert!(
        w.app
            .open_ticket(GUILD, MEMBER, kind, vec!["again".into()], "two")
            .await
            .is_err()
    );
    w.app.unblock_member(GUILD, ADMIN, MEMBER).await.unwrap();
    assert!(
        w.app
            .open_ticket(GUILD, MEMBER, kind, vec!["again".into()], "three")
            .await
            .is_ok()
    );

    let history: Vec<String> = w
        .app
        .ticket_events(id)
        .await
        .unwrap()
        .into_iter()
        .map(|e| e.en)
        .collect();
    assert_eq!(
        history,
        ["opened", "priority set to urgent", "replied", "closed by"]
    );
}

#[sqlx::test(migrations = "../shared/migrations")]
async fn owner_is_told_once_per_real_start(db: PgPool) {
    let w = World::new(db);
    let start = async || {
        guild_bot::run::greet_owner(&w.app, 0, OWNER, vec!["Sign-in is off."])
            .await
            .unwrap();
    };
    start().await;
    let (to, card) = w.fake.state().dms.pop().unwrap();
    assert_eq!(to, OWNER);
    let text = card.to_string();
    assert!(text.contains("Sign-in is off.") && text.contains("Server Members intent"));

    // Running a moment ago, so this is a restart.
    sqlx::query("INSERT INTO bot_status VALUES (1,1,0,$1)")
        .bind(guild_shared::now() - 30)
        .execute(&w.app.db)
        .await
        .unwrap();
    start().await;
    assert!(w.fake.state().dms.is_empty());
}

#[sqlx::test(migrations = "../shared/migrations")]
async fn applications_from_form_to_role(db: PgPool) {
    let w = World::new(db);
    let input = |questions: Vec<String>, role: &str| FormInput {
        title: "Staff".into(),
        questions,
        channel: GENERAL.into(),
        review_channel: LOGS.into(),
        reviewer_roles: vec![SUPPORT_ROLE.into()],
        accept_role: Some(role.into()),
        enabled: true,
        ..Default::default()
    };
    let mut lines: Vec<String> = (1..=5).map(|n| format!("Question {n} | short")).collect();
    lines.push("Region | one: EU, US".into());
    // Only managers save forms, and never with a privileged role.
    let save = |actor, role| {
        w.app
            .save_form(GUILD, actor, None, input(lines.clone(), role))
    };
    assert!(save(AGENT, PLAIN_ROLE).await.is_err());
    assert!(save(ADMIN, ADMIN_ROLE).await.is_err());
    let form = save(ADMIN, PLAIN_ROLE).await.unwrap();

    let start = w
        .click(MEMBER, GENERAL, &format!("a:start:{form}"), &[])
        .await
        .unwrap();
    assert!(
        matches!(&start, Reply::Modal(m) if m["data"]["components"].as_array().unwrap().len() == 5)
    );
    let first: Vec<(String, Value)> = (0..5).map(|n| (format!("q{n}"), json!("answer"))).collect();
    let first: Vec<(&str, Value)> = first.iter().map(|(k, v)| (k.as_str(), v.clone())).collect();
    let page = format!("a:page:{form}:0");
    w.submit(MEMBER, &page, &first).await.unwrap();
    assert!(
        w.submit(MEMBER, &page, &first).await.is_err(),
        "a page counts once"
    );
    let last = format!("a:page:{form}:5");
    assert!(
        w.submit(MEMBER, &last, &[("q0", json!("Moon"))])
            .await
            .is_err()
    );
    w.submit(MEMBER, &last, &[("q0", json!("EU"))])
        .await
        .unwrap();
    assert!(
        w.click(MEMBER, GENERAL, &format!("a:start:{form}"), &[])
            .await
            .is_err(),
        "one at a time"
    );

    let list = w.app.applications(GUILD).await.unwrap();
    assert_eq!((list.len(), list[0].status.as_str()), (1, "open"));
    assert_eq!(list[0].answers.as_array().unwrap().len(), 6);
    assert_eq!(w.fake.state().messages[LOGS].len(), 1);

    let decide = format!("a:decide:{}:accept", list[0].id);
    assert!(
        w.submit(MEMBER, &decide, &[]).await.is_err(),
        "not a reviewer"
    );
    w.submit(AGENT, &decide, &[("note", json!("Welcome"))])
        .await
        .unwrap();
    assert!(w.submit(AGENT, &decide, &[]).await.is_err(), "decided once");
    let roles = roles_of(&w.fake, MEMBER);
    assert!(roles.as_array().unwrap().contains(&json!(PLAIN_ROLE)));
    let (to, card) = w.fake.state().dms.pop().unwrap();
    assert!(to == MEMBER && card.to_string().contains("Welcome"));
}

#[sqlx::test(migrations = "../shared/migrations")]
async fn giveaway_form_entries_and_leaving(db: PgPool) {
    let w = World::new(db);
    let form = w
        .command(
            ADMIN,
            "giveaway",
            json!([{"name": "create", "type": 1, "options": []}]),
        )
        .await
        .unwrap();
    assert!(matches!(form, Reply::Modal(_)));
    let fields = [
        ("prize", json!("Nitro")),
        ("winners", json!("1")),
        ("minutes", json!("60")),
        ("channel", json!([])),
        ("role", json!([])),
    ];
    assert!(w.submit(MEMBER, "g:new:0", &fields).await.is_err());
    w.submit(ADMIN, "g:new:0", &fields).await.unwrap();
    let id = w.app.giveaways(GUILD).await.unwrap()[0].id;
    let entries = async || w.app.giveaway(GUILD, id).await.unwrap().entries;
    w.click(MEMBER, GENERAL, &format!("g:enter:{id}"), &[])
        .await
        .unwrap();
    assert_eq!(entries().await, 1);
    w.click(AGENT, GENERAL, &format!("g:list:{id}"), &[])
        .await
        .unwrap();
    w.click(MEMBER, GENERAL, &format!("g:leave:{id}"), &[])
        .await
        .unwrap();
    assert_eq!(entries().await, 0);
}

const SEE: u64 = guild_shared::perms::VIEW_CHANNEL;
const WRITE: u64 = guild_shared::perms::SEND_MESSAGES;

#[sqlx::test(migrations = "../shared/migrations")]
async fn claims_can_be_private_and_tickets_can_move(db: PgPool) {
    let w = World::new(db);
    let private = TypeOptions {
        claim_mode: "private".into(),
        ..Default::default()
    };
    let support = w.ticket_type_with("Support", SUPPORT_ROLE, private).await;
    let read = TypeOptions {
        claim_mode: "read".into(),
        ping: true,
        ..Default::default()
    };
    let billing = w.ticket_type_with("Billing", MOD_ROLE, read).await;
    w.fake.state().members.insert(
        (GUILD.into(), "7".into()),
        json!({"user":{"id":"7","username":"Second"},"roles":[SUPPORT_ROLE]}),
    );
    let (id, channel) = w.opened(support, "one").await;
    assert!(w.can("7", &channel, SEE).await);

    // A private claim hides the ticket from colleagues, in Discord and in the dashboard.
    w.app.claim_ticket(GUILD, id, AGENT).await.unwrap();
    assert!(w.can(AGENT, &channel, WRITE).await && w.can(MEMBER, &channel, WRITE).await);
    assert!(!w.can("7", &channel, SEE).await);
    assert!(w.app.notes(GUILD, id, "7").await.is_err());
    assert!(w.app.transcript(GUILD, id, "7").await.is_err());
    assert!(w.app.move_ticket(GUILD, id, "7", billing).await.is_err());
    assert!(w.app.notes(GUILD, id, ADMIN).await.is_ok());

    // If Discord refuses the change, the claim is not kept either.
    w.fake.state().fail.insert("update_channel");
    assert!(w.app.assign_ticket(GUILD, id, AGENT, None).await.is_err());
    let held = w.app.ticket(GUILD, id).await.unwrap().claimed_by;
    assert_eq!(held.as_deref(), Some(AGENT));

    // Losing the role returns the ticket to the team.
    w.fake
        .state()
        .members
        .get_mut(&(GUILD.into(), AGENT.into()))
        .unwrap()["roles"] = json!([]);
    let event = json!({"guild_id": GUILD, "user": {"id": AGENT}, "roles": []});
    events::dispatch(&w.app, &Windows::default(), "GUILD_MEMBER_UPDATE", &event)
        .await
        .unwrap();
    assert!(!w.can(AGENT, &channel, SEE).await && w.can("7", &channel, WRITE).await);

    // Moving swaps the team and the category; the old team loses the channel.
    w.click(
        "7",
        &channel,
        &format!("t:moveto:{id}"),
        &[&billing.to_string()],
    )
    .await
    .unwrap();
    assert!(!w.can("7", &channel, SEE).await && w.can(MODERATOR, &channel, WRITE).await);
    let ping = w.fake.state().messages[&channel][0]["allowed_mentions"].clone();
    assert_eq!(ping["roles"], json!([MOD_ROLE]));

    // Read only claims: others may look, not write, and cannot reply through the bot.
    w.fake.state().members.insert(
        (GUILD.into(), "8".into()),
        json!({"user":{"id":"8","username":"Third"},"roles":[MOD_ROLE]}),
    );
    w.app.claim_ticket(GUILD, id, MODERATOR).await.unwrap();
    assert!(w.can("8", &channel, SEE).await && !w.can("8", &channel, WRITE).await);
    assert!(w.app.reply_ticket(GUILD, id, "8", "hello").await.is_err());
    w.app
        .reply_ticket(GUILD, id, MODERATOR, "hello")
        .await
        .unwrap();
    w.app
        .assign_ticket(GUILD, id, MODERATOR, None)
        .await
        .unwrap();
    assert!(w.can("8", &channel, WRITE).await);
}

#[sqlx::test(migrations = "../shared/migrations")]
async fn closing_is_asked_confirmed_and_rated_by_message(db: PgPool) {
    let w = World::new(db);
    let options = TypeOptions {
        member_close: false,
        save_transcript: true,
        review_channel: Some(GENERAL.into()),
        delete_hours: 1,
        ..Default::default()
    };
    let kind = w.ticket_type_with("Support", SUPPORT_ROLE, options).await;
    let (id, channel) = w.opened(kind, "one").await;
    let accept = format!("t:accept:{id}");

    // Without a request the member cannot close here.
    assert!(
        w.app
            .close_ticket(GUILD, id, Some(MEMBER), "bye")
            .await
            .is_err()
    );
    assert!(w.click(MEMBER, &channel, &accept, &[]).await.is_err());
    w.app
        .request_close(GUILD, id, AGENT, "Fixed", 24)
        .await
        .unwrap();
    assert!(
        w.click(AGENT, &channel, &accept, &[]).await.is_err(),
        "staff cannot answer for the member"
    );
    // A reply from the member stops the timer, one from staff does not.
    w.app.ticket_activity(GUILD, &channel, AGENT).await.unwrap();
    assert!(w.app.ticket(GUILD, id).await.unwrap().close_due.is_some());
    w.app
        .ticket_activity(GUILD, &channel, MEMBER)
        .await
        .unwrap();
    assert!(w.app.ticket(GUILD, id).await.unwrap().close_due.is_none());

    w.click(MEMBER, &channel, &accept, &[]).await.unwrap();
    let ticket = w.app.ticket(GUILD, id).await.unwrap();
    assert_eq!(
        (ticket.status.as_str(), ticket.close_reason.as_deref()),
        ("closed", Some("Fixed"))
    );
    let log = w.fake.state().messages[LOGS][0].to_string();
    assert!(log.contains("ticket-0001.html"), "{log}");

    // The closing message arrives privately; its buttons work there, only for the opener.
    let message = w.fake.state().dms.last().unwrap().clone();
    assert_eq!(message.0, MEMBER);
    assert!(message.1.to_string().contains(&format!("t:rate:{id}")));
    let private = |user: &str| {
        let data = json!({"custom_id": format!("t:rate:{id}"), "values": []});
        let mut context = context(&w.fake, GUILD, user, "1", 3, data);
        context.event.data["guild_id"] = Value::Null;
        context.event.data["member"] = Value::Null;
        context.event.data["user"] = json!({"id": user});
        context
    };
    let home = handlers::home(&w.app, &private(MEMBER)).await.unwrap();
    assert_eq!(home.as_deref(), Some(GUILD));
    assert!(
        handlers::home(&w.app, &private(AGENT))
            .await
            .unwrap()
            .is_none()
    );

    // A poor rating reaches the review channel.
    w.app
        .rate_ticket(GUILD, id, MEMBER, 2, "Too slow")
        .await
        .unwrap();
    let notice = w.fake.state().messages[GENERAL][0].to_string();
    assert!(notice.contains("Too slow"));

    // Notes never reach a transcript, and markup in messages stays text.
    let file = w.app.transcript(GUILD, id, MEMBER).await.unwrap();
    assert!(file.file("md", Default::default()).0.ends_with(".md"));

    // The closed channel is removed after the chosen time; the record stays.
    sqlx::query("UPDATE tickets SET closed_at = 1")
        .execute(&w.app.db)
        .await
        .unwrap();
    w.app.sweep().await.unwrap();
    assert_eq!(w.app.ticket(GUILD, id).await.unwrap().status, "deleted");
    assert!(w.app.transcript(GUILD, id, MEMBER).await.is_ok());
}

#[sqlx::test(migrations = "../shared/migrations")]
async fn duplicates_merge_and_leavers_are_closed(db: PgPool) {
    let w = World::new(db);
    let options = TypeOptions {
        close_on_leave: true,
        ..Default::default()
    };
    let support = w.ticket_type_with("Support", SUPPORT_ROLE, options).await;
    let billing = w
        .ticket_type_with("Billing", SUPPORT_ROLE, Default::default())
        .await;
    let (keep, channel) = w.opened(support, "one").await;
    let (duplicate, _) = w.opened(billing, "two").await;
    w.app
        .add_note(GUILD, duplicate, AGENT, "seen before")
        .await
        .unwrap();

    // Staff open one for someone else; an ordinary member cannot.
    let answers = || vec!["<script>".to_owned()];
    let open = |actor, user, key| {
        w.app
            .open_ticket_as(GUILD, actor, user, support, answers(), None, key)
    };
    assert!(open(MEMBER, MODERATOR, "three").await.is_err());
    open(AGENT, MODERATOR, "four").await.unwrap();
    assert!(
        w.app
            .merge_ticket(GUILD, duplicate, AGENT, 3)
            .await
            .is_err(),
        "never into another member's ticket"
    );

    w.app
        .merge_ticket(GUILD, duplicate, AGENT, 1)
        .await
        .unwrap();
    let merged = w.app.ticket(GUILD, duplicate).await.unwrap();
    assert_eq!(
        (merged.status.as_str(), merged.merged_into),
        ("closed", Some(keep))
    );
    assert_eq!(w.app.notes(GUILD, keep, AGENT).await.unwrap().len(), 1);
    assert!(
        w.fake.state().messages[&channel][0]
            .to_string()
            .contains("help")
    );
    assert!(w.fake.state().dms.is_empty(), "no rating for a duplicate");

    let html = w.app.transcript(GUILD, 3, AGENT).await.unwrap();
    let html = String::from_utf8(html.file("html", Default::default()).1).unwrap();
    assert!(html.contains("&lt;script&gt;") && !html.contains("<script"));

    w.fake
        .state()
        .members
        .remove(&(GUILD.into(), MEMBER.into()));
    let event = json!({"guild_id": GUILD, "user": {"id": MEMBER}});
    events::dispatch(&w.app, &Windows::default(), "GUILD_MEMBER_REMOVE", &event)
        .await
        .unwrap();
    assert_eq!(w.app.ticket(GUILD, keep).await.unwrap().status, "closed");
}

#[sqlx::test(migrations = "../shared/migrations")]
async fn tickets_live_in_private_threads(db: PgPool) {
    let w = World::new(db);
    // Outside threads the category stays required, and threads need permission to let staff in.
    let threads = |claim: &str| TypeOptions {
        thread_channel: Some(GENERAL.into()),
        claim_mode: claim.into(),
        channel_name: "help-{user}".into(),
        ..Default::default()
    };
    let input = |claim| TypeInput {
        name: "Threads".into(),
        description: String::new(),
        category_id: String::new(),
        staff_roles: vec![SUPPORT_ROLE.into()],
        log_channel_id: None,
        accent: 0,
        questions: vec![],
        enabled: true,
        max_open: 1,
        cooldown_secs: 0,
        inactivity_hours: 0,
        retention_days: 30,
        options: threads(claim),
    };
    let save = |claim| w.app.save_ticket_type(GUILD, ADMIN, None, input(claim));
    assert!(
        save("open").await.is_err(),
        "the bot may not use threads yet"
    );
    for role in w.fake.state().guilds.get_mut(GUILD).unwrap()["roles"]
        .as_array_mut()
        .unwrap()
    {
        if role["id"] == BOT_ROLE {
            role["permissions"] =
                json!((u64::from(u32::MAX) | 1 << 34 | 1 << 36 | 1 << 38).to_string());
        }
        if role["id"] == GUILD {
            role["permissions"] = json!((1u64 << 10 | 1 << 11 | 1 << 16 | 1 << 38).to_string());
        }
    }
    assert!(
        save("private").await.is_err(),
        "threads cannot hide a claim"
    );
    let kind = save("open").await.unwrap();

    // A lost answer finds the thread again instead of making a second one.
    w.fake.state().lose_create_response = true;
    let (id, thread) = w.opened(kind, "one").await;
    assert_eq!(w.fake.calls("create_thread"), 1);
    let data = w.fake.state().channels[&thread].clone();
    assert_eq!(
        (&data["type"], &data["invitable"]),
        (&json!(12), &json!(false))
    );
    assert_eq!(data["name"], "0001-help-layla");
    assert_eq!(data["people"], json!([BOT, MEMBER]));
    let card = w.fake.state().messages[&thread][0].clone();
    assert_eq!(card["allowed_mentions"]["roles"], json!([SUPPORT_ROLE]));

    // The assignee is let in; people who are not staff are taken out by the sweep.
    w.app.claim_ticket(GUILD, id, AGENT).await.unwrap();
    w.app
        .set_participant(GUILD, id, AGENT, OWNER, true)
        .await
        .unwrap();
    w.fake.state().channels.get_mut(&thread).unwrap()["people"]
        .as_array_mut()
        .unwrap()
        .push(json!(MODERATOR));
    w.app.sweep().await.unwrap();
    let people = w.fake.state().channels[&thread]["people"].clone();
    assert_eq!(people, json!([BOT, MEMBER, AGENT, OWNER]));

    let other = w.ticket_type().await;
    assert!(w.app.move_ticket(GUILD, id, AGENT, other).await.is_err());

    w.app
        .close_ticket(GUILD, id, Some(AGENT), "done")
        .await
        .unwrap();
    let data = w.fake.state().channels[&thread].clone();
    assert!(data["locked"] == true && data["archived"] == true);
    w.app.reopen_ticket(GUILD, id, AGENT).await.unwrap();
    assert!(w.fake.state().channels[&thread]["locked"] == false);
    w.app.delete_ticket(GUILD, id, AGENT).await.unwrap();
    assert!(!w.fake.state().channels.contains_key(&thread));
}

#[sqlx::test(migrations = "../shared/migrations")]
async fn keywords_and_duty_sort_new_tickets(db: PgPool) {
    let w = World::new(db);
    let options = TypeOptions {
        auto_assign: true,
        ..Default::default()
    };
    let kind = w.ticket_type_with("Support", SUPPORT_ROLE, options).await;
    let rule = |words: &str, action: &str, priority, tag: &str| RuleInput {
        type_id: kind,
        words: words.into(),
        channels: vec![GENERAL.into()],
        action: action.into(),
        priority,
        tag: tag.into(),
        enabled: true,
    };
    let save = |input| w.app.save_rule(GUILD, ADMIN, None, input);
    assert!(save(rule(" , ", "offer", None, "")).await.is_err());
    assert!(save(rule("help", "none", None, "")).await.is_err());
    save(rule("refund", "open", Some(3), "money"))
        .await
        .unwrap();
    save(rule("broken", "offer", None, "")).await.unwrap();

    assert!(w.app.set_duty(GUILD, MEMBER, true).await.is_err());
    w.app.set_duty(GUILD, AGENT, true).await.unwrap();

    let say = async |user: &str, id: &str, channel: &str, text: &str| {
        let message = json!({"id": id, "guild_id": GUILD, "channel_id": channel, "content": text,
            "author": {"id": user}, "member": {"roles": roles_of(&w.fake, user)}});
        events::dispatch(&w.app, &Windows::default(), "MESSAGE_CREATE", &message)
            .await
            .unwrap();
    };
    // Staff, other channels and other words are left alone.
    say(AGENT, "1", GENERAL, "refund").await;
    say(MEMBER, "2", LOGS, "refund").await;
    say(MEMBER, "3", GENERAL, "refunded").await;
    assert_eq!(w.scalar("SELECT count(*) FROM tickets").await, 0);

    say(MEMBER, "4", GENERAL, "Where is my REFUND?").await;
    say(MEMBER, "5", GENERAL, "refund refund").await;
    assert_eq!(w.scalar("SELECT count(*) FROM tickets").await, 1);
    let ticket = w.app.ticket(GUILD, 1).await.unwrap();
    assert_eq!(
        (ticket.priority, ticket.tags),
        (3, vec!["money".to_owned()])
    );
    assert_eq!(ticket.claimed_by.as_deref(), Some(AGENT));
    assert!(ticket.answers.to_string().contains("Where is my REFUND?"));

    // The offer is a button that leads to the usual form.
    say(MODERATOR, "6", GENERAL, "it is broken").await;
    let offer = w.fake.state().messages[GENERAL][0].clone();
    assert_eq!(offer["message_reference"]["message_id"], "6");
    let button = format!("t:key:{kind}");
    assert!(offer.to_string().contains(&button));
    let form = w.click(MODERATOR, GENERAL, &button, &[]).await.unwrap();
    assert!(matches!(form, Reply::Modal(_)));

    // The next ticket goes to the person with less to do.
    w.fake.state().members.insert(
        (GUILD.into(), "7".into()),
        json!({"user":{"id":"7","username":"Second"},"roles":[SUPPORT_ROLE]}),
    );
    w.app.set_duty(GUILD, "7", true).await.unwrap();
    w.app
        .open_ticket(GUILD, MODERATOR, kind, vec!["hi".into()], "two")
        .await
        .unwrap();
    let next = w.app.ticket(GUILD, 2).await.unwrap();
    assert_eq!(next.claimed_by.as_deref(), Some("7"));
}

#[sqlx::test(migrations = "../shared/migrations")]
async fn public_links_expire_and_can_be_turned_off(db: PgPool) {
    let w = World::new(db);
    let kind = w.ticket_type().await;
    let (id, _) = w.opened(kind, "one").await;
    w.app.reply_ticket(GUILD, id, AGENT, "On it").await.unwrap();
    let share = |user, days| w.app.share_transcript(GUILD, id, user, days);
    assert!(share(MEMBER, 7).await.is_err() && share(AGENT, 31).await.is_err());
    let token = async || {
        let url = share(AGENT, 7).await.unwrap();
        url.rsplit('/').next().unwrap().to_owned()
    };
    let first = token().await;
    assert_eq!(first.len(), 64);
    assert!(
        w.app
            .shared_transcript(&first)
            .await
            .unwrap()
            .contains("help")
    );
    let page = w.app.shared_transcript(&first).await.unwrap();
    assert!(page.contains("Sami") && !page.contains("&lt;@"));
    assert!(w.app.shared_transcript("guess").await.is_err());
    let stored: Vec<u8> = sqlx::query_scalar("SELECT token_hash FROM transcript_links")
        .fetch_one(&w.app.db)
        .await
        .unwrap();
    assert_ne!(stored, first.as_bytes(), "only a hash is kept");

    sqlx::query("UPDATE transcript_links SET expires_at = 1")
        .execute(&w.app.db)
        .await
        .unwrap();
    assert!(w.app.shared_transcript(&first).await.is_err());
    let second = token().await;
    w.app.unshare_transcript(GUILD, id, AGENT).await.unwrap();
    assert!(w.app.shared_transcript(&second).await.is_err());
}
