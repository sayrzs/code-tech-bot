//! A local dashboard on sample data with a stand-in Discord, for browser testing and screenshots.
//! Never deploy this: anyone who reaches it can sign in as any sample user.
//! Needs DATABASE_URL pointing at an empty, disposable database.
use guild_dashboard::{Web, router, testing::TestProvider};
use guild_shared::{
    App,
    applications::FormInput,
    connect,
    discord::fake::*,
    migrate,
    moderation::{Kind, Sanction},
    tickets::TypeInput,
};
use serde_json::json;
use std::{net::SocketAddr, sync::Arc};

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error + Send + Sync>> {
    let db = connect(&std::env::var("DATABASE_URL")?).await?;
    migrate(&db).await?;
    // The address the browser uses: the Next.js app in front of this server.
    let origin = std::env::var("DASHBOARD_URL").unwrap_or_else(|_| "http://127.0.0.1:3000".into());
    let fake = Arc::new(Fake::default());
    let app = App::new(db.clone(), fake, None, &origin);
    seed(&app).await?;
    let web = Web::new(
        app,
        Arc::new(TestProvider),
        "demo only secret, not for deployment",
        "9",
    );
    let listener = tokio::net::TcpListener::bind("127.0.0.1:8080").await?;
    axum::serve(
        listener,
        router(web).into_make_service_with_connect_info::<SocketAddr>(),
    )
    .await?;
    Ok(())
}

async fn seed(app: &App) -> Result<(), Box<dyn std::error::Error + Send + Sync>> {
    sqlx::query("INSERT INTO guilds VALUES ($1,'Northwind Studio',true)")
        .bind(GUILD)
        .execute(&app.db)
        .await?;
    sqlx::query("INSERT INTO bot_status VALUES (1,1,0,$1)")
        .bind(guild_shared::now() + 3600)
        .execute(&app.db)
        .await?;
    let roles = json!([MOD_ROLE]);
    app.save_settings(
        GUILD,
        "moderation",
        [("moderator_roles".to_owned(), roles)]
            .into_iter()
            .collect(),
        0,
        ADMIN,
    )
    .await?;
    app.set_setting(GUILD, "welcome", "join_channel", json!(GENERAL), ADMIN)
        .await?;
    app.set_setting(GUILD, "welcome", "join_enabled", json!(true), ADMIN)
        .await?;
    for (name, description, question) in [
        (
            "Support",
            "Help with your account or the server",
            "What happened?",
        ),
        (
            "Partnerships",
            "Collaboration requests",
            "Tell us about your project",
        ),
    ] {
        let input = TypeInput {
            name: name.into(),
            description: description.into(),
            category_id: CATEGORY.into(),
            staff_roles: vec![SUPPORT_ROLE.into()],
            log_channel_id: Some(LOGS.into()),
            accent: 0x1f5f58,
            questions: vec![question.into()],
            enabled: true,
            max_open: 3,
            cooldown_secs: 0,
            inactivity_hours: 48,
            retention_days: 30,
            options: Default::default(),
        };
        app.save_ticket_type(GUILD, ADMIN, None, input).await?;
    }
    let types: Vec<i64> = app
        .ticket_types(GUILD)
        .await?
        .iter()
        .map(|t| t.id)
        .collect();
    app.open_ticket(
        GUILD,
        MEMBER,
        types[0],
        vec!["I cannot see the announcements channel.".into()],
        "a",
    )
    .await?;
    app.open_ticket(
        GUILD,
        MEMBER,
        types[1],
        vec!["We run a design meetup and would like to co-host.".into()],
        "b",
    )
    .await?;
    let first: i64 = sqlx::query_scalar("SELECT min(id) FROM tickets")
        .fetch_one(&app.db)
        .await?;
    app.claim_ticket(GUILD, first, AGENT).await?;
    app.save_reply(
        GUILD,
        ADMIN,
        "greeting",
        "Thanks for reaching out. We are looking into it now.",
    )
    .await?;
    app.reply_ticket(
        GUILD,
        first,
        AGENT,
        "Thanks for reaching out. Which role do you have?",
    )
    .await?;
    app.add_note(
        GUILD,
        first,
        AGENT,
        "Probably missing the Announcements role.",
    )
    .await?;
    app.set_priority(GUILD, first, AGENT, 2).await?;
    sqlx::query("UPDATE tickets SET first_response_at=created_at+540 WHERE id=$1")
        .bind(first)
        .execute(&app.db)
        .await?;
    app.publish_panel(
        GUILD,
        ADMIN,
        None,
        "Support",
        "Choose a topic to open a private ticket.",
        0x1f5f58,
        &types,
        GENERAL,
        true,
    )
    .await?;
    let warn = Sanction {
        kind: Kind::Warn,
        target: MEMBER.into(),
        reason: "Repeated off-topic links".into(),
        seconds: 0,
    };
    app.sanction(GUILD, MODERATOR, warn, "warn").await?;
    app.submit_report(GUILD, AGENT, MEMBER, "Posting invite links in chat", "")
        .await?;
    app.set_setting(GUILD, "suggestions", "channel", json!(GENERAL), ADMIN)
        .await?;
    app.set_setting(GUILD, "suggestions", "enabled", json!(true), ADMIN)
        .await?;
    app.suggest(
        GUILD,
        MEMBER,
        "A weekly thread for sharing work in progress",
    )
    .await?;
    let form = FormInput {
        title: "Staff application".into(),
        description: "Help us look after the community.".into(),
        accent: 0x5b7cfa,
        questions: vec![
            "Why do you want to join?".into(),
            "Your time zone | short".into(),
            "Experience | one: None, Some, A lot".into(),
        ],
        channel: GENERAL.into(),
        review_channel: LOGS.into(),
        reviewer_roles: vec![MOD_ROLE.into()],
        cooldown_days: 7,
        enabled: true,
        ..Default::default()
    };
    let form = app.save_form(GUILD, ADMIN, None, form).await?;
    app.application_page(GUILD, form, AGENT, true).await?;
    let answers = ["I like helping people.", "UTC+3", "Some"].map(str::to_owned);
    app.answer_application(GUILD, form, AGENT, 0, answers.into())
        .await?;
    app.create_giveaway(GUILD, ADMIN, GENERAL, "One month of Nitro", 2, 86_400, None)
        .await?;
    Ok(())
}
