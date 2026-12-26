//! The dashboard over HTTP, with PostgreSQL and an in-memory Discord. Needs DATABASE_URL.
use axum::{Router, body::Body, http::Request};
use guild_dashboard::{Web, router, testing::TestProvider};
use guild_shared::{
    App,
    discord::fake::*,
    tickets::{Opened, TypeInput},
};
use sqlx::PgPool;
use std::sync::Arc;
use tower::ServiceExt;

const ORIGIN: &str = "https://desk.example.org";

struct Site {
    app: App,
    router: Router,
}

struct Reply {
    status: u16,
    body: String,
    location: String,
    cookies: Vec<String>,
}

struct User {
    cookie: String,
    csrf: String,
}

async fn site(db: PgPool) -> Site {
    let app = App::new(db, Arc::new(Fake::default()), None, ORIGIN);
    sqlx::query("INSERT INTO guilds VALUES ($1,'Northwind Studio',true)")
        .bind(GUILD)
        .execute(&app.db)
        .await
        .unwrap();
    let web = Web::new(
        app.clone(),
        Arc::new(TestProvider),
        "a test secret that is long enough",
        "9",
    );
    Site {
        app,
        router: router(web),
    }
}

impl Site {
    async fn send(
        &self,
        method: &str,
        path: &str,
        headers: &[(&str, &str)],
        body: String,
    ) -> Reply {
        let mut request = Request::builder().method(method).uri(path);
        for (name, value) in headers {
            request = request.header(*name, *value);
        }
        let response = self
            .router
            .clone()
            .oneshot(request.body(Body::from(body)).unwrap())
            .await
            .unwrap();
        let header = |name: &str| {
            response
                .headers()
                .get_all(name)
                .iter()
                .map(|v| v.to_str().unwrap().to_owned())
                .collect::<Vec<_>>()
        };
        let status = response.status().as_u16();
        let location = header("location").pop().unwrap_or_default();
        let cookies = header("set-cookie");
        let bytes = axum::body::to_bytes(response.into_body(), 4 << 20)
            .await
            .unwrap();
        Reply {
            status,
            body: String::from_utf8_lossy(&bytes).into_owned(),
            location,
            cookies,
        }
    }

    /// Start a login and return the callback path and the cookie binding it to this browser.
    async fn begin(&self) -> (String, String) {
        let start = self.send("GET", "/auth/discord", &[], String::new()).await;
        assert_eq!(start.status, 303);
        let cookie = start.cookies[0].split(';').next().unwrap().to_owned();
        (start.location, cookie)
    }

    async fn login(&self, user: &str) -> User {
        let (callback, binding) = self.begin().await;
        let path = callback.replace("code=1", &format!("code={user}"));
        let done = self
            .send("GET", &path, &[("cookie", &binding)], String::new())
            .await;
        assert_eq!(done.status, 303, "{}", done.body);
        let session = done.cookies.iter().find(|c| c.starts_with("sid=")).unwrap();
        assert!(
            session.contains("HttpOnly")
                && session.contains("Secure")
                && session.contains("SameSite=Lax")
        );
        let cookie = session.split(';').next().unwrap().to_owned();
        let csrf: String = sqlx::query_scalar("SELECT csrf FROM sessions WHERE user_id=$1")
            .bind(user)
            .fetch_one(&self.app.db)
            .await
            .unwrap();
        User { cookie, csrf }
    }

    async fn get(&self, user: &User, path: &str) -> Reply {
        self.send("GET", path, &[("cookie", &user.cookie)], String::new())
            .await
    }

    async fn post(&self, user: &User, path: &str, fields: &[(&str, &str)]) -> Reply {
        let mut form = form_urlencoded::Serializer::new(String::new());
        form.append_pair("csrf", &user.csrf).extend_pairs(fields);
        let headers = [
            ("cookie", user.cookie.as_str()),
            ("origin", ORIGIN),
            ("content-type", "application/x-www-form-urlencoded"),
            ("x-requested-with", "fetch"),
        ];
        self.send("POST", path, &headers, form.finish()).await
    }

    async fn ticket(&self) -> i64 {
        let input = TypeInput {
            name: "Support".into(),
            description: String::new(),
            category_id: CATEGORY.into(),
            staff_roles: vec![SUPPORT_ROLE.into()],
            log_channel_id: None,
            accent: 0,
            questions: vec!["What happened?".into()],
            enabled: true,
            max_open: 1,
            cooldown_secs: 0,
            inactivity_hours: 0,
            retention_days: 30,
            options: Default::default(),
        };
        self.app
            .save_ticket_type(GUILD, ADMIN, None, input)
            .await
            .unwrap();
        let kind = self.app.ticket_types(GUILD).await.unwrap()[0].id;
        let opened = self
            .app
            .open_ticket(
                GUILD,
                MEMBER,
                kind,
                vec!["<script>alert(1)</script>".into()],
                "k",
            )
            .await
            .unwrap();
        assert!(matches!(opened, Opened::New(_)));
        sqlx::query_scalar("SELECT id FROM tickets")
            .fetch_one(&self.app.db)
            .await
            .unwrap()
    }
}

const PAGES: &[&str] = &[
    "",
    "/tickets",
    "/overview",
    "/panels",
    "/cases",
    "/reports",
    "/protection",
    "/automod",
    "/logging",
    "/welcome",
    "/roles",
    "/verification",
    "/levels",
    "/applications",
    "/giveaways",
    "/suggestions",
    "/general",
    "/history",
];

#[sqlx::test(migrations = "../shared/migrations")]
async fn login_is_bound_and_single_use(db: PgPool) {
    let site = site(db).await;
    let (callback, binding) = site.begin().await;
    let forged = "/auth/discord/callback?code=1&state=forged";
    // No browser cookie, a forged state, then a replay: the failed attempt used up the login.
    for (path, headers) in [
        (callback.as_str(), &[][..]),
        (forged, &[("cookie", binding.as_str())][..]),
        (callback.as_str(), &[("cookie", binding.as_str())][..]),
    ] {
        let refused = site.send("GET", path, headers, String::new()).await;
        assert_eq!(refused.location, "/?problem=signin", "{path}");
        assert!(!refused.cookies.iter().any(|c| c.starts_with("sid=")));
    }

    let (callback, binding) = site.begin().await;
    let headers = [("cookie", binding.as_str())];
    let done = site.send("GET", &callback, &headers, String::new()).await;
    assert!(done.cookies.iter().any(|c| c.starts_with("sid=")));
    let again = site.send("GET", &callback, &headers, String::new()).await;
    assert_eq!(again.location, "/?problem=signin");
}

#[sqlx::test(migrations = "../shared/migrations")]
async fn every_read_is_guarded(db: PgPool) {
    let site = site(db).await;
    let owner = site.login(OWNER).await;
    let member = site.login(MEMBER).await;
    let outsider = site.login(OUTSIDER).await;
    for page in PAGES {
        let path = format!("/api/guilds/{GUILD}{page}");
        let reply = site.get(&owner, &path).await;
        assert_eq!(reply.status, 200, "{path}: {}", reply.body);
        for user in [&member, &outsider] {
            assert_eq!(site.get(user, &path).await.status, 403, "{path}");
        }
        assert_eq!(
            site.get(&owner, &format!("/api/guilds/999{page}"))
                .await
                .status,
            403,
            "other guild {page}"
        );
        let anonymous = site.send("GET", &path, &[], String::new()).await;
        assert_eq!(anonymous.status, 401, "{path}");
    }
    let arabic = site
        .send(
            "GET",
            &format!("/api/guilds/{GUILD}/general"),
            &[("cookie", &format!("{}; lang=ar", owner.cookie))],
            String::new(),
        )
        .await;
    assert!(arabic.body.contains("لغة البوت"));
    assert_eq!(site.get(&owner, "/api/guilds").await.status, 200);
}

#[sqlx::test(migrations = "../shared/migrations")]
async fn delegated_staff_see_only_their_queues(db: PgPool) {
    let site = site(db).await;
    let ticket = site.ticket().await;
    let moderator_settings = [("moderator_roles".to_owned(), serde_json::json!([MOD_ROLE]))]
        .into_iter()
        .collect();
    site.app
        .save_settings(GUILD, "moderation", moderator_settings, 0, ADMIN)
        .await
        .unwrap();
    let agent = site.login(AGENT).await;
    let moderator = site.login(MODERATOR).await;
    let status = async |user: &User, page: &str| {
        site.get(user, &format!("/api/guilds/{GUILD}{page}"))
            .await
            .status
    };
    assert_eq!(status(&agent, "/tickets").await, 200);
    assert_eq!(status(&agent, &format!("/tickets/{ticket}")).await, 200);
    for page in ["/cases", "/reports", "/protection", "/general", "/panels"] {
        assert_eq!(status(&agent, page).await, 403, "{page}");
    }
    assert_eq!(status(&moderator, "/cases").await, 200);
    assert_eq!(status(&moderator, "/reports").await, 200);
    for page in ["/tickets", "/protection", "/logging"] {
        assert_eq!(status(&moderator, page).await, 403, "{page}");
    }
    let denied = site
        .post(
            &moderator,
            &format!("/api/guilds/{GUILD}/actions/ticket.claim"),
            &[("id", &ticket.to_string())],
        )
        .await;
    assert_eq!(denied.status, 403);
    let denied = site
        .post(
            &agent,
            &format!("/api/guilds/{GUILD}/settings/general"),
            &[("language", "ar"), ("revision", "0")],
        )
        .await;
    assert_eq!(denied.status, 403);
    let claimed = site
        .post(
            &agent,
            &format!("/api/guilds/{GUILD}/actions/ticket.claim"),
            &[("id", &ticket.to_string())],
        )
        .await;
    assert_eq!(claimed.status, 200, "{}", claimed.body);
    assert_eq!(
        site.app
            .ticket(GUILD, ticket)
            .await
            .unwrap()
            .claimed_by
            .as_deref(),
        Some(AGENT)
    );
}

#[sqlx::test(migrations = "../shared/migrations")]
async fn writes_need_token_origin_and_current_revision(db: PgPool) {
    let site = site(db).await;
    let owner = site.login(OWNER).await;
    let path = format!("/api/guilds/{GUILD}/settings/general");
    let fields = [("language", "ar"), ("revision", "0")];
    let forged = User {
        cookie: owner.cookie.clone(),
        csrf: "wrong".into(),
    };
    assert_eq!(site.post(&forged, &path, &fields).await.status, 403);
    let headers = [
        ("cookie", owner.cookie.as_str()),
        ("origin", "https://evil.example"),
        ("content-type", "application/x-www-form-urlencoded"),
    ];
    let body = format!("csrf={}&language=ar&revision=0", owner.csrf);
    assert_eq!(site.send("POST", &path, &headers, body).await.status, 403);
    assert_eq!(site.app.lang(GUILD).await.unwrap(), guild_shared::Lang::En);

    assert_eq!(site.post(&owner, &path, &fields).await.status, 200);
    assert_eq!(site.app.lang(GUILD).await.unwrap(), guild_shared::Lang::Ar);
    let stale = site
        .post(&owner, &path, &[("language", "en"), ("revision", "0")])
        .await;
    assert_eq!(stale.status, 409, "{}", stale.body);
    assert_eq!(site.app.lang(GUILD).await.unwrap(), guild_shared::Lang::Ar);
    assert_eq!(
        site.post(&owner, &path, &[("language", "fr"), ("revision", "1")])
            .await
            .status,
        422
    );

    // A change made by the bot shows up in the dashboard.
    site.app
        .set_setting(
            GUILD,
            "guide",
            "title",
            serde_json::json!("From the bot"),
            ADMIN,
        )
        .await
        .unwrap();
    let page = site
        .get(&owner, &format!("/api/guilds/{GUILD}/general"))
        .await;
    assert!(page.body.contains("From the bot"));
    let history = site
        .get(&owner, &format!("/api/guilds/{GUILD}/history"))
        .await;
    assert!(history.body.contains("From the bot"));
}

#[sqlx::test(migrations = "../shared/migrations")]
async fn transcripts_and_appeals_stay_private(db: PgPool) {
    let site = site(db).await;
    let ticket = site.ticket().await;
    let owner = site.login(OWNER).await;
    let member = site.login(MEMBER).await;
    let page = site
        .get(&owner, &format!("/api/guilds/{GUILD}/tickets/{ticket}"))
        .await;
    // Raw text in JSON; the page escapes it when it renders.
    let page: serde_json::Value = serde_json::from_str(&page.body).unwrap();
    assert_eq!(page["answers"][0][1], "<script>alert(1)</script>");
    let path = format!("/api/guilds/{GUILD}/tickets/{ticket}/transcript");
    assert_eq!(site.get(&member, &path).await.status, 403);
    assert_eq!(site.get(&owner, &path).await.status, 200);
    assert_eq!(
        site.get(&owner, &format!("/api/guilds/{GUILD}/tickets/999"))
            .await
            .status,
        404
    );

    let case = site
        .post(
            &owner,
            &format!("/api/guilds/{GUILD}/actions/case.create"),
            &[
                ("kind", "ban"),
                ("target", MEMBER),
                ("reason", "spam"),
                ("confirm", "yes"),
                ("key", "one"),
            ],
        )
        .await;
    assert_eq!(case.status, 200, "{}", case.body);
    let reference = site.app.case(GUILD, 1).await.unwrap().public_ref;
    let form = site
        .get(&member, &format!("/api/appeals?ref={reference}"))
        .await;
    assert_eq!(form.status, 200);
    let sent = site
        .post(
            &member,
            "/api/appeals",
            &[
                ("reference", &reference),
                ("statement", "I would like a second look."),
            ],
        )
        .await;
    assert_eq!(sent.status, 200, "{}", sent.body);
    let appeal = &site.app.appeals(Some(GUILD), None).await.unwrap()[0];
    site.app
        .review_appeal(
            GUILD,
            OWNER,
            appeal.id,
            appeal.revision,
            "reviewing",
            "secret staff note",
            "We are looking",
        )
        .await
        .unwrap();
    let mine = site.get(&member, "/api/appeals").await;
    assert!(mine.body.contains("We are looking") && !mine.body.contains("secret staff note"));

    let out = site.post(&member, "/logout", &[]).await;
    assert_eq!(out.status, 303);
    assert_eq!(site.get(&member, "/api/guilds").await.status, 401);
}

#[sqlx::test(migrations = "../shared/migrations")]
async fn a_save_reaches_a_separate_bot_process(db: PgPool) {
    let site = site(db.clone()).await;
    // A second App stands for the bot: its own settings cache, the same database.
    let bot = App::new(db, Arc::new(Fake::default()), None, ORIGIN);
    let listener = bot.clone();
    let watching = tokio::spawn(async move { listener.watch_settings().await });
    assert_eq!(bot.settings(GUILD, "guide").await.unwrap().revision, 0);
    tokio::time::sleep(std::time::Duration::from_millis(200)).await;

    let owner = site.login(OWNER).await;
    let headers = [
        ("cookie", owner.cookie.as_str()),
        ("origin", ORIGIN),
        ("x-csrf-token", owner.csrf.as_str()),
        ("content-type", "application/json"),
        ("x-requested-with", "fetch"),
    ];
    let path = format!("/api/guilds/{GUILD}/guide");
    let body = r#"{"revision":0,"data":{"title":"From the web"}}"#.to_owned();
    let saved = site.send("PUT", &path, &headers, body.clone()).await;
    assert_eq!(saved.status, 200, "{}", saved.body);
    assert_eq!(site.send("PUT", &path, &headers, body).await.status, 409);

    let mut title = String::new();
    for _ in 0..50 {
        title = bot
            .settings(GUILD, "guide")
            .await
            .unwrap()
            .str("title")
            .to_owned();
        if title == "From the web" {
            break;
        }
        tokio::time::sleep(std::time::Duration::from_millis(100)).await;
    }
    assert_eq!(title, "From the web");
    watching.abort();
}

#[sqlx::test(migrations = "../shared/migrations")]
async fn uploads_are_checked_and_writes_are_limited(db: PgPool) {
    let site = site(db).await;
    let owner = site.login(OWNER).await;
    let path = format!("/api/guilds/{GUILD}/background");
    let upload = async |token: &str, file: &str| {
        let body = format!(
            "--x\r\nContent-Disposition: form-data; name=\"csrf\"\r\n\r\n{token}\r\n--x\r\nContent-Disposition: form-data; name=\"image\"; filename=\"a.png\"\r\n\r\n{file}\r\n--x--\r\n"
        );
        let headers = [
            ("cookie", owner.cookie.as_str()),
            ("origin", ORIGIN),
            ("content-type", "multipart/form-data; boundary=x"),
            ("x-requested-with", "fetch"),
        ];
        site.send("POST", &path, &headers, body).await.status
    };
    assert_eq!(upload("wrong", "data").await, 403);
    assert_eq!(upload(&owner.csrf, "not an image").await, 422);

    let mut last = 0;
    for _ in 0..61 {
        let stale = [("language", "en"), ("revision", "9")];
        last = site
            .post(
                &owner,
                &format!("/api/guilds/{GUILD}/settings/general"),
                &stale,
            )
            .await
            .status;
    }
    assert_eq!(last, 429);
}

#[sqlx::test(migrations = "../shared/migrations")]
async fn site_health_and_ticket_desk(db: PgPool) {
    let site = site(db).await;
    let anonymous = site.send("GET", "/api/site", &[], String::new()).await;
    assert_eq!(anonymous.status, 200);
    assert!(anonymous.body.contains("Guild Desk") && anonymous.body.contains(r#""online":false"#));
    sqlx::query("INSERT INTO bot_status VALUES (1,2,0,$1)")
        .bind(guild_shared::now())
        .execute(&site.app.db)
        .await
        .unwrap();
    let status = site.send("GET", "/api/site", &[], String::new()).await;
    assert!(status.body.contains(r#""online":true"#) && status.body.contains(r#""shards":2"#));

    let ticket = site.ticket().await;
    let agent = site.login(AGENT).await;
    let owner = site.login(OWNER).await;
    let act = |name: &str| format!("/api/guilds/{GUILD}/actions/{name}");
    let id = ticket.to_string();
    for (name, extra) in [
        ("ticket.priority", ("priority", "3")),
        ("ticket.note", ("note", "check <b>logs</b>")),
        ("ticket.reply", ("body", "On it")),
    ] {
        let done = site.post(&agent, &act(name), &[("id", &id), extra]).await;
        assert_eq!(done.status, 200, "{name}: {}", done.body);
    }
    // Delegated staff cannot manage saved replies or the block list.
    assert_eq!(
        site.post(&agent, &act("reply.save"), &[("name", "a"), ("body", "b")])
            .await
            .status,
        403
    );
    assert_eq!(
        site.post(
            &agent,
            &act("block.add"),
            &[("user", MEMBER), ("reason", "x")]
        )
        .await
        .status,
        403
    );
    assert_eq!(
        site.post(
            &owner,
            &act("reply.save"),
            &[("name", "greet"), ("body", "Hello there")]
        )
        .await
        .status,
        200
    );
    assert_eq!(
        site.post(
            &owner,
            &act("block.add"),
            &[("user", MEMBER), ("reason", "repeated spam")]
        )
        .await
        .status,
        200
    );

    let page = site
        .get(&agent, &format!("/api/guilds/{GUILD}/tickets/{ticket}"))
        .await;
    for expected in [
        r#""priority":3"#,
        "check <b>logs",
        "On it",
        "priority set to urgent",
        "greet",
    ] {
        assert!(page.body.contains(expected), "{expected}");
    }
    let queue = site
        .get(&owner, &format!("/api/guilds/{GUILD}/tickets?priority=3"))
        .await;
    assert!(
        queue.body.contains("repeated spam") && queue.body.contains(&format!(r#""id":{ticket},"#))
    );
    let none = site
        .get(&owner, &format!("/api/guilds/{GUILD}/tickets?priority=0"))
        .await;
    assert!(none.body.contains(r#""list":[]"#));
}
