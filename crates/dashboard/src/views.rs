//! Shared page chrome and form controls.
use guild_shared::{
    Lang,
    settings::{Field, Kind, Module, Settings},
};
use maud::{DOCTYPE, Html, html};
use serde_json::Value;

pub struct Layout<'a> {
    pub lang: Lang,
    pub brand: &'a str,
    pub title: &'a str,
    pub username: Option<&'a str>,
    pub csrf: &'a str,
    pub flash: bool,
    /// Current guild, its name, the visible sections and the active one.
    pub nav: Option<Nav<'a>>,
}

pub struct Nav<'a> {
    pub guild: &'a str,
    pub name: &'a str,
    pub active: &'a str,
    pub manage: bool,
    pub moderate: bool,
    pub support: bool,
}

pub fn icon(name: &str) -> Html {
    html! { svg class="icon" aria-hidden="true" { use href=(format!("/static/icons.svg#{name}")) {} } }
}

fn page(lang: Lang, title: &str, body: Html) -> Html {
    html! {
        (DOCTYPE)
        html lang=(lang.code()) dir=(lang.dir()) {
            head {
                meta charset="utf-8";
                meta name="viewport" content="width=device-width, initial-scale=1";
                meta name="color-scheme" content="light dark";
                title { (title) }
                link rel="stylesheet" href="/static/style.css";
                script src="/static/app.js" defer blocking="render" {}
            }
            body { (body) }
        }
    }
}

fn language_link(lang: Lang) -> Html {
    let (code, label) = match lang {
        Lang::En => ("ar", "العربية"),
        Lang::Ar => ("en", "English"),
    };
    html! { a class="quiet" href=(format!("/lang/{code}")) lang=(code) { (icon("languages")) span { (label) } } }
}

pub fn render(layout: Layout<'_>, content: Html) -> Html {
    let lang = layout.lang;
    let t = |en, ar| lang.t(en, ar);
    let links: &[(&str, &str, &str, &str, u8)] = &[
        ("", "layout-dashboard", "Overview", "نظرة عامة", 0),
        ("tickets", "inbox", "Tickets", "التذاكر", 1),
        (
            "tickets/panels",
            "panels-top-left",
            "Ticket panels",
            "لوحات التذاكر",
            2,
        ),
        ("cases", "gavel", "Cases", "القضايا", 3),
        (
            "reports",
            "flag",
            "Reports and appeals",
            "البلاغات والاستئنافات",
            3,
        ),
        ("protection", "shield", "Protection", "الحماية", 2),
        ("automod", "filter", "AutoMod", "الإشراف التلقائي", 2),
        ("logging", "scroll-text", "Logging", "السجلات", 2),
        ("welcome", "door-open", "Welcome", "الترحيب", 2),
        ("roles", "tags", "Roles", "الرتب", 2),
        ("verification", "badge-check", "Verification", "التحقق", 2),
        (
            "levels",
            "trophy",
            "Levels and rewards",
            "المستويات والمكافآت",
            2,
        ),
        ("giveaways", "gift", "Giveaways", "السحوبات", 2),
        ("suggestions", "lightbulb", "Suggestions", "الاقتراحات", 2),
        ("general", "settings", "General", "عام", 2),
        ("history", "history", "Change history", "سجل التغييرات", 2),
    ];
    let body = html! {
        a class="skip" href="#main" { (t("Skip to content", "تخطى إلى المحتوى")) }
        header class="top" {
            @if layout.nav.is_some() {
                button type="button" class="menu quiet" aria-expanded="false" aria-controls="nav" {
                    (icon("menu")) span class="sr" { (t("Menu", "القائمة")) }
                }
            }
            a class="brand" href="/" { (layout.brand) }
            @if let Some(nav) = &layout.nav { a class="server" href="/guilds" { (nav.name) (icon("chevrons-up-down")) } }
            span class="grow" {}
            (language_link(lang))
            @if let Some(user) = layout.username {
                span class="who" { (user) }
                form method="post" action="/logout" {
                    input type="hidden" name="csrf" value=(layout.csrf);
                    button class="quiet" { (icon("log-out")) span { (t("Sign out", "خروج")) } }
                }
            }
        }
        div class=(if layout.nav.is_some() { "shell" } else { "shell single" }) {
            @if let Some(nav) = &layout.nav {
                nav id="nav" aria-label=(t("Sections", "الأقسام")) {
                    @for (path, symbol, en, ar, need) in links {
                        @if match need { 0 => true, 1 => nav.support, 2 => nav.manage, _ => nav.moderate } {
                            a href=(format!("/guilds/{}{}{}", nav.guild, if path.is_empty() { "" } else { "/" }, path))
                                aria-current=[(nav.active == *path).then_some("page")] {
                                (icon(symbol)) span { (t(en, ar)) }
                            }
                        }
                    }
                }
            }
            main id="main" tabindex="-1" {
                div id="notice" role="status" aria-live="polite" class=(if layout.flash { "notice ok" } else { "notice" }) {
                    @if layout.flash { (t("Saved.", "تم الحفظ.")) }
                }
                (content)
            }
        }
        template id="messages"
            data-unsaved=(t("You have unsaved changes.", "لديك تغييرات غير محفوظة."))
            data-conflict=(t("Your entries are kept. Open the page again in a new tab to compare.", "مدخلاتك محفوظة. افتح الصفحة في تبويب جديد للمقارنة."))
            data-offline=(t("The server could not be reached.", "تعذر الوصول إلى الخادم."))
            data-retry=(t("Try again", "أعد المحاولة"))
            data-saving=(t("Saving", "جار الحفظ")) {}
    };
    page(lang, &format!("{} · {}", layout.title, layout.brand), body)
}

pub fn error_page(lang: Lang, message: &str) -> Html {
    page(
        lang,
        message,
        html! {
            main class="center" {
                h1 { (message) }
                p { a href="/guilds" { (lang.t("Back to your servers", "العودة إلى خوادمك")) } }
            }
        },
    )
}

fn login_url(next: &str) -> String {
    format!(
        "/auth/discord?next={}",
        form_urlencoded::byte_serialize(next.as_bytes()).collect::<String>()
    )
}

/// Shown when a page that needs an identity is opened without one.
pub fn sign_in(lang: Lang, brand: &str, next: &str) -> Html {
    page(
        lang,
        brand,
        html! {
            main class="center" {
                h1 { (brand) }
                p { a class="button primary" href=(login_url(next)) { (lang.t("Sign in with Discord", "الدخول عبر Discord")) } }
                p class="hint" { (lang.t("Reads your name and server list only.", "يقرأ اسمك وقائمة خوادمك فقط.")) }
            }
        },
    )
}

pub struct Health {
    pub database: bool,
    /// Shard count and seconds since the bot last reported.
    pub heartbeat: Option<(i32, i64)>,
}

impl Health {
    fn online(&self) -> bool {
        self.heartbeat.is_some_and(|(_, age)| age < 90)
    }
}

fn status_line(lang: Lang, health: &Health) -> Html {
    let (class, text) = if health.online() {
        ("pulse ok", lang.t("Bot online", "البوت متصل"))
    } else {
        ("pulse bad", lang.t("Bot offline", "البوت غير متصل"))
    };
    html! { a class="status-pill" href="/status" data-live="pill" { span class=(class) {} (text) } }
}

fn public_header(lang: Lang, brand: &str, health: &Health) -> Html {
    html! {
        header class="top" {
            a class="brand" href="/" { (brand) }
            span class="grow" {}
            (status_line(lang, health))
            (language_link(lang))
        }
    }
}

pub fn status_page(lang: Lang, brand: &str, health: &Health) -> Html {
    let row = |label: &str, ok: bool, detail: String| {
        html! {
            li { span class=(if ok { "pulse ok" } else { "pulse bad" }) {} strong { (label) } span class="grow" {} span { (detail) } }
        }
    };
    let up = lang.t("Working", "يعمل");
    let down = lang.t("Unavailable", "غير متاح");
    page(
        lang,
        &format!("{} · {brand}", lang.t("Status", "الحالة")),
        html! {
            (public_header(lang, brand, health))
            main class="landing narrow" {
                h1 { (lang.t("Status", "الحالة")) }
                ul class="status-list" data-live="status" {
                    (row(lang.t("Dashboard", "لوحة التحكم"), true, up.into()))
                    (row(lang.t("Database", "قاعدة البيانات"), health.database, if health.database { up.into() } else { down.into() }))
                    (row(lang.t("Bot", "البوت"), health.online(), match health.heartbeat {
                        Some((shards, age)) => format!("{} {shards} · {} {age} {}", lang.t("Shards", "الأجزاء"), lang.t("last report", "آخر إشارة قبل"), lang.t("s ago", "ثانية")),
                        None => lang.t("Has not reported yet", "لم يرسل إشارة بعد").into(),
                    }))
                }
                p class="hint" { (lang.t("This page updates by itself.", "تتحدث هذه الصفحة تلقائيا.")) }
            }
        },
    )
}

pub fn landing(
    lang: Lang,
    brand: &str,
    next: &str,
    signed_in: bool,
    invite: &str,
    health: &Health,
) -> Html {
    let t = |en, ar| lang.t(en, ar);
    let scenes = [
        (
            t("Panel", "اللوحة"),
            t("Contact support", "تواصل مع الدعم"),
            t(
                "Choose a topic to open a private ticket.",
                "اختر موضوعا لفتح تذكرة خاصة.",
            ),
            t("Choose a topic", "اختر موضوعا"),
        ),
        (
            t("Intake", "الاستقبال"),
            t("Support", "الدعم"),
            t(
                "What happened? I cannot see the announcements channel.",
                "ماذا حدث؟ لا أرى قناة الإعلانات.",
            ),
            t("Submit", "إرسال"),
        ),
        (
            t("Ticket", "التذكرة"),
            "ticket-0042",
            t(
                "A private channel for you and the support team. Claimed, high priority.",
                "قناة خاصة لك ولفريق الدعم. مستلمة، أولوية عالية.",
            ),
            t("Close", "إغلاق"),
        ),
        (
            t("Closed", "الإغلاق"),
            t("Ticket closed", "أغلقت التذكرة"),
            t(
                "The transcript is saved. How was the help?",
                "حفظت المحادثة. كيف كانت المساعدة؟",
            ),
            t("Rate support", "قيم الدعم"),
        ),
    ];
    let features = [
        (
            "inbox",
            t("Tickets", "التذاكر"),
            t(
                "Panels, intake forms, priorities, staff notes, saved replies, transcripts and ratings.",
                "لوحات ونماذج وأولويات وملاحظات وردود محفوظة ونسخ وتقييمات.",
            ),
        ),
        (
            "gavel",
            t("Moderation", "الإشراف"),
            t(
                "Warnings, timeouts, bans, cases, reports and appeals with a full history.",
                "تحذيرات وإسكات وحظر وقضايا وبلاغات واستئنافات بسجل كامل.",
            ),
        ),
        (
            "shield",
            t("Protection", "الحماية"),
            t(
                "Anti-nuke, anti-raid, anti-spam and AutoMod, with a safe simulation mode.",
                "مكافحة التخريب والغارات والإزعاج مع وضع محاكاة آمن.",
            ),
        ),
        (
            "trophy",
            t("Community", "المجتمع"),
            t(
                "Welcome cards, roles, verification, suggestions, giveaways and levels.",
                "ترحيب ورتب وتحقق واقتراحات وسحوبات ومستويات.",
            ),
        ),
    ];
    let actions = html! {
        div class="actions" {
            @if signed_in { a class="button primary" href="/guilds" { (t("Open dashboard", "افتح لوحة التحكم")) } }
            @else { a class="button primary" href=(login_url(next)) { (t("Sign in with Discord", "الدخول عبر Discord")) } }
            a class="button" href=(invite) { (t("Add to your server", "أضفه إلى خادمك")) }
        }
    };
    page(
        lang,
        brand,
        html! {
            (public_header(lang, brand, health))
            main class="landing" {
                section class="hero" {
                    div class="rise" {
                        h1 { (brand) }
                        p class="lead" { (t("Support tickets, moderation and community tools for your Discord server, in English and Arabic.",
                            "تذاكر الدعم والإشراف وأدوات المجتمع لخادمك على Discord بالعربية والإنجليزية.")) }
                        (actions)
                    }
                    div class="stage rise" data-stage {
                        div class="discord" {
                            @for (n, (_, title, body, action)) in scenes.iter().enumerate() {
                                div class=(if n == 0 { "scene active" } else { "scene" }) {
                                    div class=(format!("card tone-{n}")) {
                                        strong class="scene-title" { (title) }
                                        p class="scene-body" { (body) }
                                        span class="scene-action" { (action) }
                                    }
                                }
                            }
                        }
                        div class="steps" role="group" aria-label=(t("Ticket steps", "خطوات التذكرة")) {
                            @for (n, (step, ..)) in scenes.iter().enumerate() {
                                button type="button" data-step=(n) aria-pressed=(if n == 0 { "true" } else { "false" }) { (step) }
                            }
                            button type="button" class="quiet" data-pause aria-pressed="false" { (t("Pause", "إيقاف")) }
                        }
                        p class="hint" { (t("An example of the ticket flow.", "مثال على مسار التذكرة.")) }
                    }
                }
                section class="features" {
                    @for (symbol, title, text) in features {
                        div class="reveal" { (icon(symbol)) h2 { (title) } p { (text) } }
                    }
                }
                section class="closing reveal" { h2 { (t("Set it up on your server", "جهزه في خادمك")) } (actions) }
            }
        },
    )
}

pub fn empty(text: &str) -> Html {
    html! { p class="empty" { (text) } }
}

/// A named choice from a server: channel or role.
pub struct Pick {
    pub id: String,
    pub name: String,
    pub kind: u64,
}

pub struct Picks {
    pub channels: Vec<Pick>,
    pub roles: Vec<Pick>,
}

fn options(list: &[Pick], types: Option<&[u64]>, selected: &[&str], prefix: &str) -> Html {
    html! {
        @for p in list.iter().filter(|p| types.is_none_or(|t| t.contains(&p.kind))) {
            option value=(p.id) selected[selected.contains(&p.id.as_str())] { (prefix) (p.name) }
        }
        // Keep a value that no longer resolves visible instead of silently dropping it.
        @for id in selected.iter().filter(|id| !id.is_empty() && !list.iter().any(|p| p.id == **id)) {
            option value=(id) selected { (id) }
        }
    }
}

pub fn select(
    name: &str,
    label: &str,
    list: &[Pick],
    types: Option<&[u64]>,
    selected: &str,
    none: Option<&str>,
) -> Html {
    // The mark keeps the sigil in front of the name in right-to-left pages.
    let prefix = if types.is_some() {
        "\u{200e}#"
    } else {
        "\u{200e}@"
    };
    html! {
        label { span { (label) }
            select name=(name) required[none.is_none()] {
                @if let Some(none) = none { option value="" { (none) } }
                (options(list, types, &[selected], prefix))
            }
        }
    }
}

pub fn multi(
    name: &str,
    label: &str,
    list: &[Pick],
    types: Option<&[u64]>,
    selected: &[String],
) -> Html {
    let selected: Vec<&str> = selected.iter().map(String::as_str).collect();
    // The mark keeps the sigil in front of the name in right-to-left pages.
    let prefix = if types.is_some() {
        "\u{200e}#"
    } else {
        "\u{200e}@"
    };
    html! {
        label { span { (label) }
            select name=(name) multiple size="6" { (options(list, types, &selected, prefix)) }
        }
    }
}

fn control(lang: Lang, field: &Field, value: &Value, picks: &Picks) -> Html {
    let label = lang.t(field.label.en, field.label.ar);
    let text = value.as_str().unwrap_or_default();
    let ids: Vec<String> = value
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|v| v.as_str().map(str::to_owned))
        .collect();
    let none = lang.t("None", "بدون");
    let preview = match field.key {
        "title" | "join_title" => Some("title"),
        "message" | "join_message" | "body" => Some("body"),
        "accent" => Some("accent"),
        _ => None,
    };
    match field.kind {
        Kind::Toggle => html! {
            label class="check" { input type="checkbox" name=(field.key) checked[value.as_bool().unwrap_or(false)]; span { (label) } }
        },
        Kind::Line(max) => html! {
            label { span { (label) } input type="text" name=(field.key) value=(text) maxlength=(max) data-preview=[preview]; }
        },
        Kind::Para(max) => html! {
            label { span { (label) } textarea name=(field.key) maxlength=(max) rows="5" data-preview=[preview] { (text) } }
        },
        Kind::Int(min, max) => html! {
            label { span { (label) } input type="number" name=(field.key) value=(value.as_i64().unwrap_or(min)) min=(min) max=(max) required; }
        },
        Kind::Color => html! {
            label class="color" { span { (label) }
                input type="color" name=(field.key) value=(format!("#{:06x}", value.as_u64().unwrap_or(0))) data-preview=[preview];
            }
        },
        Kind::Channel(types) => select(
            field.key,
            label,
            &picks.channels,
            Some(types),
            text,
            Some(none),
        ),
        Kind::Channels(types) => multi(field.key, label, &picks.channels, Some(types), &ids),
        Kind::Role => select(field.key, label, &picks.roles, None, text, Some(none)),
        Kind::Roles => multi(field.key, label, &picks.roles, None, &ids),
        Kind::Users => html! {
            label { span { (label) }
                textarea name=(field.key) rows="3" dir="ltr" inputmode="numeric" { (ids.join("\n")) }
                small { (lang.t("One user ID per line.", "معرف مستخدم في كل سطر.")) }
            }
        },
        Kind::Choice(choices) => html! {
            label { span { (label) }
                select name=(field.key) {
                    @for (key, name) in choices { option value=(key) selected[*key == text] { (lang.t(name.en, name.ar)) } }
                }
            }
        },
    }
}

/// The Discord card as it will roughly appear. Scripts keep it in step with the form.
pub fn preview(lang: Lang, title: &str, body: &str, accent: u32) -> Html {
    html! {
        aside class="preview" aria-label=(lang.t("Preview", "معاينة")) {
            p class="hint" { (lang.t("Preview in Discord", "المعاينة في Discord")) }
            div class="discord" {
                div class="card" data-accent=(format!("#{accent:06x}")) {
                    strong data-out="title" dir="auto" { (title) }
                    p data-out="body" dir="auto" { (body) }
                }
            }
        }
    }
}

/// A settings module as a form with its revision, so a stale save is rejected.
pub fn settings_form(
    lang: Lang,
    guild: &str,
    csrf: &str,
    module: &Module,
    settings: &Settings,
    picks: &Picks,
    preview_of: Option<(&str, &str, &str)>,
) -> Html {
    let form = html! {
        form class="settings" method="post" action=(format!("/guilds/{guild}/settings/{}", module.key)) data-guard {
            input type="hidden" name="csrf" value=(csrf);
            input type="hidden" name="revision" value=(settings.revision);
            @for field in module.fields { (control(lang, field, &settings.data[field.key], picks)) }
            div class="bar" {
                button class="primary" { (lang.t("Save changes", "حفظ التغييرات")) }
                span class="hint" { (lang.t("Revision", "المراجعة")) " " (settings.revision) }
            }
        }
    };
    html! {
        section {
            h2 { (lang.t(module.title.en, module.title.ar)) }
            @if let Some((title, body, accent)) = preview_of {
                (split(lang, form, preview(lang, settings.str(title), settings.str(body), settings.int(accent) as u32)))
            } @else { (form) }
        }
    }
}

/// Fields beside the preview on wide screens; two tabs on narrow ones.
pub fn split(lang: Lang, form: Html, preview: Html) -> Html {
    html! {
        div class="split" data-view="edit" {
            div class="tabs" role="group" {
                button type="button" data-tab="edit" aria-pressed="true" { (lang.t("Edit", "تعديل")) }
                button type="button" data-tab="preview" aria-pressed="false" { (lang.t("Preview", "معاينة")) }
            }
            (form) (preview)
        }
    }
}
