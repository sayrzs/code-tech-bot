//! Rank cards: an SVG laid out here, shaped (including Arabic) and rasterised by resvg.
use crate::{App, Error, Lang, Result, levels, settings::Settings};
use base64::{Engine, engine::general_purpose::STANDARD};
use resvg::{tiny_skia, usvg};
use std::{
    fmt::Write,
    sync::{Arc, LazyLock},
    time::Duration,
};
use tokio::sync::Semaphore;

static FONTS: LazyLock<usvg::FontdbResolver> = LazyLock::new(|| {
    usvg::FontdbResolver::new(|| {
        let mut db = usvg::fontdb::Database::new();
        db.load_font_data(include_bytes!("../assets/DejaVuSans.ttf").to_vec());
        db.load_font_data(include_bytes!("../assets/DejaVuSans-Bold.ttf").to_vec());
        db.set_serif_family("DejaVu Sans");
        db
    })
});
// Rasterising is CPU bound; two at a time keeps memory flat under load.
static SLOTS: Semaphore = Semaphore::const_new(2);

pub struct Card {
    pub name: String,
    pub level: i64,
    pub into: i64,
    pub needed: i64,
    pub total: i64,
    pub place: i64,
    pub badges: Vec<String>,
    pub avatar: Option<Vec<u8>>,
    pub background: String,
    pub custom: Option<(String, Vec<u8>)>,
    pub accent: u32,
    pub lang: Lang,
}

pub fn image_mime(data: &[u8]) -> Option<&'static str> {
    if data.starts_with(b"\x89PNG\r\n\x1a\n") {
        Some("image/png")
    } else if data.starts_with(&[0xff, 0xd8, 0xff]) {
        Some("image/jpeg")
    } else {
        None
    }
}

fn parse(svg: &str) -> std::result::Result<usvg::Tree, usvg::Error> {
    let options = usvg::Options {
        font_family: "DejaVu Sans".into(),
        ..Default::default()
    };
    let resolvers = usvg::Resolvers {
        font: &*FONTS,
        ..Default::default()
    };
    usvg::Tree::from_str(svg, &options, &resolvers)
}

/// True if the image parses and is at most 4096 pixels on each side.
pub fn decodes(data: &[u8], mime: &str) -> bool {
    // PNG states its size up front; refuse decompression bombs before decoding.
    if mime == "image/png" {
        let side = |at: usize| {
            data.get(at..at + 4)
                .map_or(u32::MAX, |b| u32::from_be_bytes([b[0], b[1], b[2], b[3]]))
        };
        if side(16) > 4096 || side(20) > 4096 {
            return false;
        }
    }
    let svg = format!(
        r#"<svg xmlns="http://www.w3.org/2000/svg" width="8" height="8"><image width="8" height="8" href="data:{mime};base64,{}"/></svg>"#,
        STANDARD.encode(data)
    );
    parse(&svg).is_ok_and(|tree| tree.root().has_children())
}

fn escape(text: &str) -> String {
    text.chars()
        .filter(|c| !c.is_control())
        .map(|c| match c {
            '&' => "&amp;".to_owned(),
            '<' => "&lt;".to_owned(),
            '>' => "&gt;".to_owned(),
            '"' => "&quot;".to_owned(),
            c => c.to_string(),
        })
        .collect()
}

fn clip(text: &str, max: usize) -> String {
    if text.chars().count() <= max {
        text.to_owned()
    } else {
        text.chars().take(max - 1).chain(['…']).collect()
    }
}

pub fn svg(card: &Card) -> String {
    let rtl = card.lang == Lang::Ar;
    // Mirror horizontal positions for right-to-left.
    let x = |left: i32| if rtl { 934 - left } else { left };
    let (start, end) = if rtl {
        ("end", "start")
    } else {
        ("start", "end")
    };
    let (base, ink, muted) = match card.background.as_str() {
        "paper" => ("#f3f0e8", "#1d2025", "#5d626b"),
        "pine" => ("#12312b", "#f2f5f4", "#a9bfb8"),
        _ => ("#1c2128", "#f1f3f5", "#9aa4af"),
    };
    let accent = format!("#{:06x}", card.accent & 0xff_ffff);
    let mut out = format!(
        r##"<svg xmlns="http://www.w3.org/2000/svg" width="934" height="282" font-family="DejaVu Sans"><rect width="934" height="282" fill="{base}"/>"##
    );
    let (mut ink, mut muted) = (ink, muted);
    if card.background == "custom"
        && let Some((mime, data)) = &card.custom
    {
        let _ = write!(
            out,
            r##"<image width="934" height="282" preserveAspectRatio="xMidYMid slice" href="data:{mime};base64,{}"/><rect width="934" height="282" fill="#000" opacity="0.55"/>"##,
            STANDARD.encode(data)
        );
        (ink, muted) = ("#ffffff", "#d5d8dc");
    }
    let _ = write!(
        out,
        r#"<rect x="{}" width="8" height="282" fill="{accent}"/>"#,
        if rtl { 926 } else { 0 }
    );
    let avatar_x = x(48) - if rtl { 140 } else { 0 };
    let _ = write!(
        out,
        r#"<clipPath id="a"><circle cx="{}" cy="112" r="70"/></clipPath>"#,
        avatar_x + 70
    );
    match card
        .avatar
        .as_deref()
        .and_then(|d| image_mime(d).map(|m| (m, d)))
    {
        Some((mime, data)) => {
            let _ = write!(
                out,
                r#"<image x="{avatar_x}" y="42" width="140" height="140" clip-path="url(#a)" href="data:{mime};base64,{}"/>"#,
                STANDARD.encode(data)
            );
        }
        None => {
            let initial = card
                .name
                .chars()
                .next()
                .unwrap_or('?')
                .to_uppercase()
                .to_string();
            let _ = write!(
                out,
                r#"<circle cx="{0}" cy="112" r="70" fill="{accent}"/><text x="{0}" y="134" font-size="60" font-weight="bold" text-anchor="middle" fill="{base}">{1}</text>"#,
                avatar_x + 70,
                escape(&initial)
            );
        }
    }
    let lang = card.lang;
    let _ = write!(
        out,
        r#"<text x="{}" y="92" font-size="38" font-weight="bold" text-anchor="{start}" fill="{ink}">{}</text>"#,
        x(220),
        escape(&clip(&card.name, 22))
    );
    let _ = write!(
        out,
        r#"<text x="{}" y="134" font-size="22" text-anchor="{start}" fill="{muted}">{}</text>"#,
        x(220),
        escape(&format!(
            "{} {}  ·  {} {}",
            lang.t("Level", "المستوى"),
            card.level,
            lang.t("Rank", "الترتيب"),
            card.place
        ))
    );
    let _ = write!(
        out,
        r#"<text x="{}" y="134" font-size="20" text-anchor="{end}" direction="ltr" fill="{muted}">{} / {} XP</text>"#,
        x(886),
        card.into,
        card.needed
    );
    let fill = (666 * card.into.clamp(0, card.needed) / card.needed.max(1)) as i32;
    let _ = write!(
        out,
        r##"<rect x="220" y="152" width="666" height="14" rx="3" fill="{muted}" opacity="0.28"/>"##
    );
    // A zero width is not a valid rectangle.
    if fill > 0 {
        let _ = write!(
            out,
            r#"<rect x="{}" y="152" width="{fill}" height="14" rx="3" fill="{accent}"/>"#,
            if rtl { 934 - 220 - fill } else { 220 }
        );
    }
    if rtl {
        // The track is mirrored with the fill.
        out = out.replace(
            r#"<rect x="220" y="152" width="666""#,
            r#"<rect x="48" y="152" width="666""#,
        );
    }
    let badges = if card.badges.is_empty() {
        lang.t("No badges yet", "لا توجد شارات بعد").to_owned()
    } else {
        card.badges
            .iter()
            .take(4)
            .map(|b| clip(b, 18))
            .collect::<Vec<_>>()
            .join("  ·  ")
    };
    let _ = write!(
        out,
        r#"<text x="{}" y="232" font-size="20" text-anchor="{start}" fill="{ink}">{}</text><text x="{}" y="256" font-size="16" text-anchor="{start}" fill="{muted}">{}</text></svg>"#,
        x(48),
        escape(&badges),
        x(48),
        escape(&format!(
            "{} {}",
            lang.t("Total XP", "مجموع النقاط"),
            card.total
        ))
    );
    out
}

pub fn png(svg: &str) -> Result<Vec<u8>> {
    let failed = |e: String| Error::Internal(format!("rank card: {e}"));
    let tree = parse(svg).map_err(|e| failed(e.to_string()))?;
    let mut pixmap = tiny_skia::Pixmap::new(934, 282).ok_or_else(|| failed("pixmap".into()))?;
    resvg::render(
        &tree,
        tiny_skia::Transform::identity(),
        &mut pixmap.as_mut(),
    );
    pixmap.encode_png().map_err(|e| failed(e.to_string()))
}

async fn fetch_avatar(user: &str, hash: &str) -> Option<Vec<u8>> {
    static CLIENT: LazyLock<reqwest::Client> = LazyLock::new(|| {
        reqwest::Client::builder()
            .timeout(Duration::from_secs(3))
            .build()
            .unwrap_or_default()
    });
    let safe = |s: &str| !s.is_empty() && s.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_');
    if !safe(user) || !safe(hash) {
        return None;
    }
    let url = format!("https://cdn.discordapp.com/avatars/{user}/{hash}.png?size=128");
    let response = CLIENT.get(url).send().await.ok()?.error_for_status().ok()?;
    if response.content_length().is_none_or(|n| n > 512 * 1024) {
        return None;
    }
    response.bytes().await.ok().map(|b| b.to_vec())
}

impl App {
    /// PNG and matching alt text for one member's rank card.
    pub async fn rank_card(
        &self,
        guild: &str,
        user: &str,
        name: &str,
        avatar: Option<&str>,
    ) -> Result<(Vec<u8>, String)> {
        let rank = self.rank(guild, user).await?;
        let settings: Arc<Settings> = self.settings(guild, "levels").await?;
        let lang = self.lang(guild).await?;
        let (level, into, needed) = levels::progress(rank.standing.xp);
        let avatar = match avatar {
            Some(hash) => fetch_avatar(user, hash).await,
            None => None,
        };
        let background = settings.str("card_background").to_owned();
        let custom = if background == "custom" {
            self.background(guild).await?
        } else {
            None
        };
        let alt = format!(
            "{name}: {} {level}, {} {}, {into} / {needed} XP",
            lang.t("level", "المستوى"),
            lang.t("rank", "الترتيب"),
            rank.place
        );
        let card = Card {
            name: name.to_owned(),
            level,
            into,
            needed,
            total: rank.standing.xp,
            place: rank.place,
            badges: rank.badges,
            avatar,
            background,
            custom,
            accent: settings.int("card_accent") as u32,
            lang,
        };
        let _slot = SLOTS
            .acquire()
            .await
            .map_err(|e| Error::Internal(e.to_string()))?;
        let image = tokio::task::spawn_blocking(move || png(&svg(&card)))
            .await
            .map_err(|e| Error::Internal(e.to_string()))??;
        Ok((image, alt))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn card(lang: Lang, name: &str) -> Card {
        Card {
            name: name.into(),
            level: 7,
            into: 210,
            needed: 695,
            total: 2180,
            place: 3,
            badges: vec![if lang == Lang::Ar {
                "مساعد".into()
            } else {
                "Helper".into()
            }],
            avatar: None,
            background: "slate".into(),
            custom: None,
            accent: 0x2f6b5f,
            lang,
        }
    }

    #[test]
    fn renders_both_languages_and_rejects_bad_images() {
        for (lang, name, file) in [
            (Lang::En, "Layla <script>", "rank-en.png"),
            (Lang::Ar, "ليلى العتيبي", "rank-ar.png"),
        ] {
            let image = png(&svg(&card(lang, name))).unwrap();
            assert_eq!(image_mime(&image), Some("image/png"));
            assert!(image.len() > 3000);
            assert!(decodes(&image, "image/png"));
            if let Ok(dir) = std::env::var("RANK_CARD_OUT") {
                std::fs::write(format!("{dir}/{file}"), image).unwrap();
            }
        }
        assert!(!decodes(b"\x89PNG\r\n\x1a\nbroken", "image/png"));
        assert!(!svg(&card(Lang::En, "<b>")).contains("<b>"));
    }
}
