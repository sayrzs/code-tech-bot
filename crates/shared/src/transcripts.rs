//! Stored conversations: capture, access and the files people download.
use crate::{
    App, Error, Lang, Result, Text,
    discord::Upload,
    invalid, iso8601, now,
    perms::{Guild, display_name},
    str_of,
    tickets::{Ticket, TicketType, message_text, reference, require_staff},
};
use base64::Engine;
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::{collections::HashMap, sync::LazyLock, time::Duration};

const IMAGE_KINDS: [&str; 4] = ["image/png", "image/jpeg", "image/gif", "image/webp"];
const ONE_IMAGE: usize = 3 << 20;
/// Leaves room for the text and base64 inside Discord's upload limit.
const ALL_IMAGES: usize = 6 << 20;

pub struct Transcript {
    pub ticket: Ticket,
    pub kind: String,
    pub messages: Vec<Value>,
    pub complete: bool,
    pub images: HashMap<String, (String, Vec<u8>)>,
}

/// `<t:1700000000:R>` as a plain UTC time.
fn plain_times(text: &str) -> String {
    let mut out = String::new();
    let mut rest = text;
    while let Some(start) = rest.find("<t:") {
        let (before, tag) = rest.split_at(start);
        out.push_str(before);
        let Some(end) = tag.find('>') else {
            rest = tag;
            break;
        };
        match tag[3..end].split(':').next().map(str::parse) {
            Some(Ok(at)) => out.push_str(&iso8601(at)[..16].replace('T', " ")),
            _ => out.push_str(&tag[..=end]),
        }
        rest = &tag[end + 1..];
    }
    out + rest
}

/// Text as people saw it in Discord: names for mentions, dates for times, no layout marks.
pub fn readable(text: &str, people: &HashMap<String, String>) -> String {
    let lines: Vec<&str> = text
        .lines()
        .map(|line| {
            ["-# ", "### ", "## "]
                .iter()
                .find_map(|mark| line.strip_prefix(mark))
                .unwrap_or(line)
        })
        .collect();
    let text = plain_times(&lines.join("\n")).replace("**", "");
    people.iter().fold(text, |text, (id, name)| {
        text.replace(&format!("<@{id}>"), name)
    })
}

fn escape(text: &str) -> String {
    text.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}

fn stamp(text: &str) -> String {
    text.chars().take(16).collect::<String>().replace('T', " ")
}

impl Transcript {
    /// What the ticket was about and how it ended. Staff notes are never part of a transcript.
    fn facts(&self, lang: Lang) -> Vec<(String, String)> {
        let t = &self.ticket;
        let time = |at: i64| format!("{} UTC", stamp(&iso8601(at)));
        let mut out = vec![(lang.t("Opened", "فتحت").to_owned(), time(t.created_at))];
        if let Some(at) = t.closed_at {
            out.push((lang.t("Closed", "أغلقت").to_owned(), time(at)));
        }
        if let Some(reason) = &t.close_reason {
            out.push((lang.t("Reason", "السبب").to_owned(), reason.clone()));
        }
        for pair in t.answers.as_array().into_iter().flatten() {
            out.push((
                pair[0].as_str().unwrap_or_default().to_owned(),
                pair[1].as_str().unwrap_or_default().to_owned(),
            ));
        }
        if !self.complete {
            out.push((
                lang.t("Note", "ملاحظة").to_owned(),
                lang.t(
                    "Some messages could not be read. This is a partial record.",
                    "تعذرت قراءة بعض الرسائل. هذا سجل جزئي.",
                )
                .to_owned(),
            ));
        }
        out
    }

    /// `html`, `md` or anything else for plain text.
    pub fn file(&self, format: &str, lang: Lang) -> Upload {
        let name = reference(self.ticket.number);
        match format {
            "html" => (format!("{name}.html"), self.html(lang).into_bytes()),
            "md" => (format!("{name}.md"), self.text(lang, true).into_bytes()),
            _ => (format!("{name}.txt"), self.text(lang, false).into_bytes()),
        }
    }

    fn text(&self, lang: Lang, markdown: bool) -> String {
        let (title, bold) = if markdown { ("# ", "**") } else { ("", "") };
        let mut out = format!("{title}{} {:04}\n\n", self.kind, self.ticket.number);
        for (key, value) in self.facts(lang) {
            out.push_str(&format!("{bold}{key}:{bold} {value}  \n"));
        }
        for m in &self.messages {
            out.push_str(&format!(
                "\n{bold}{}{bold} [{}]\n{}\n",
                str_of(m, "author"),
                stamp(str_of(m, "at")),
                str_of(m, "content")
            ));
            for file in files(m) {
                out.push_str(&format!("[file: {file}]\n"));
            }
        }
        out
    }

    pub fn html(&self, lang: Lang) -> String {
        let title = format!("{} {:04}", escape(&self.kind), self.ticket.number);
        let (code, dir) = if lang == Lang::Ar {
            ("ar", "rtl")
        } else {
            ("en", "ltr")
        };
        let mut out = format!(
            "<!doctype html><html lang=\"{code}\" dir=\"{dir}\"><meta charset=\"utf-8\"><meta name=\"robots\" content=\"noindex\"><meta name=\"viewport\" content=\"width=device-width\">\
             <title>{title}</title><style>body{{margin:0;background:#0d1117;color:#dbe2ea;font:15px/1.55 system-ui,sans-serif}}\
             main{{max-width:760px;margin:auto;padding:32px 20px}}h1{{font-size:24px}}dl{{background:#161b22;border-radius:14px;padding:16px 20px}}\
             dt,time{{color:#8b98a7;font-size:13px}}dd{{margin:0 0 10px;white-space:pre-line}}article{{padding:10px 0;border-top:1px solid #222a35}}\
             p{{margin:2px 0;white-space:pre-line;overflow-wrap:anywhere}}img{{display:block;max-width:100%;border-radius:10px;margin-top:8px}}</style><main><h1>{title}</h1><dl>"
        );
        for (key, value) in self.facts(lang) {
            out.push_str(&format!(
                "<dt>{}</dt><dd dir=\"auto\">{}</dd>",
                escape(&key),
                escape(&value)
            ));
        }
        out.push_str("</dl>");
        for m in &self.messages {
            out.push_str(&format!(
                "<article><b dir=\"auto\">{}</b> <time>{}</time><p dir=\"auto\">{}</p>",
                escape(str_of(m, "author")),
                escape(&stamp(str_of(m, "at"))),
                escape(str_of(m, "content"))
            ));
            for file in files(m) {
                out.push_str(&format!("<time>[{}]</time>", escape(file)));
            }
            for id in m["images"].as_array().into_iter().flatten() {
                if let Some((kind, data)) = id.as_str().and_then(|id| self.images.get(id)) {
                    out.push_str(&format!(
                        "<img alt=\"\" src=\"data:{kind};base64,{}\">",
                        base64::engine::general_purpose::STANDARD.encode(data)
                    ));
                }
            }
            out.push_str("</article>");
        }
        out + "</main></html>"
    }
}

fn token_hash(token: &str) -> Vec<u8> {
    Sha256::digest(token.as_bytes()).to_vec()
}

fn files(message: &Value) -> impl Iterator<Item = &str> {
    message["files"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(Value::as_str)
}

/// Fetch one image, only ever from Discord's own file hosts.
async fn image(url: &str) -> Option<Vec<u8>> {
    static CLIENT: LazyLock<reqwest::Client> = LazyLock::new(|| {
        reqwest::Client::builder()
            .timeout(Duration::from_secs(8))
            .redirect(reqwest::redirect::Policy::none())
            .build()
            .unwrap_or_default()
    });
    if !url.starts_with("https://cdn.discordapp.com/")
        && !url.starts_with("https://media.discordapp.net/")
    {
        return None;
    }
    let response = CLIENT.get(url).send().await.ok()?.error_for_status().ok()?;
    if response
        .content_length()
        .is_none_or(|n| n > ONE_IMAGE as u64)
    {
        return None;
    }
    response.bytes().await.ok().map(|b| b.to_vec())
}

impl App {
    /// Store the text of up to 2,000 recent messages, and copies of images when `images` is set.
    pub(crate) async fn snapshot_transcript(
        &self,
        ticket: &Ticket,
        kind: &TicketType,
        images: bool,
    ) -> Result<()> {
        let Some(channel) = ticket.channel_id.as_deref() else {
            return Ok(());
        };
        let mut lines: Vec<Value> = Vec::new();
        let mut pictures: Vec<(String, String, String)> = Vec::new();
        let mut people: HashMap<String, String> = HashMap::new();
        let mut before: Option<String> = None;
        let mut complete = true;
        for page in 0..20 {
            let batch = self.discord.messages(channel, before.as_deref()).await?;
            for message in &batch {
                let author = &message["author"];
                let content = str_of(message, "content");
                for user in message["mentions"].as_array().into_iter().flatten() {
                    people.insert(str_of(user, "id").into(), display_name(user));
                }
                people.insert(str_of(author, "id").into(), display_name(author));
                let mut files: Vec<&str> = Vec::new();
                let mut shown: Vec<&str> = Vec::new();
                for a in message["attachments"].as_array().into_iter().flatten() {
                    files.extend(a["filename"].as_str());
                    if let Some(kind) = IMAGE_KINDS.iter().find(|k| a["content_type"] == **k) {
                        let id = str_of(a, "id");
                        shown.push(id);
                        pictures.push((id.into(), (*kind).into(), str_of(a, "url").into()));
                    }
                }
                // Empty content from a person means the Message Content intent is unavailable.
                if content.is_empty()
                    && files.is_empty()
                    && author["bot"] != true
                    && message["components"].as_array().is_none_or(Vec::is_empty)
                {
                    complete = false;
                }
                lines.push(json!({
                    "author": author["global_name"].as_str().or_else(|| author["username"].as_str()).unwrap_or("Unknown"),
                    "at": message["timestamp"], "content": message_text(message), "files": files, "images": shown,
                }));
            }
            before = batch.last().map(|m| str_of(m, "id").to_owned());
            if batch.len() < 100 {
                break;
            }
            if page == 19 {
                complete = false;
            }
        }
        // Names the messages mention without carrying them, such as staff who replied through the bot.
        let mut unknown: Vec<String> = Vec::new();
        for line in &lines {
            for tail in str_of(line, "content").split("<@").skip(1) {
                let id: String = tail.chars().take_while(char::is_ascii_digit).collect();
                if !id.is_empty() && !people.contains_key(&id) && !unknown.contains(&id) {
                    unknown.push(id);
                }
            }
        }
        for id in unknown.into_iter().take(20) {
            if let Ok(user) = self.discord.user(&id).await {
                people.insert(id, display_name(&user));
            }
        }
        for line in &mut lines {
            line["content"] = json!(readable(str_of(line, "content"), &people));
        }
        lines.reverse();
        sqlx::query(
            "INSERT INTO transcripts VALUES ($1,$2,$3,$4,$5)
             ON CONFLICT (ticket_id) DO UPDATE SET messages=$3, complete=$4, expires_at=$5",
        )
        .bind(ticket.id)
        .bind(&ticket.guild_id)
        .bind(Value::Array(lines))
        .bind(complete)
        .bind(now() + i64::from(kind.retention_days) * 86_400)
        .execute(&self.db)
        .await?;
        if !images || !kind.options.keep_images {
            return Ok(());
        }
        let mut room = ALL_IMAGES;
        for (id, kind, url) in pictures {
            let Some(data) = image(&url).await.filter(|d| d.len() <= room) else {
                continue;
            };
            room -= data.len();
            sqlx::query(
                "INSERT INTO transcript_images VALUES ($1,$2,$3,$4) ON CONFLICT DO NOTHING",
            )
            .bind(ticket.id)
            .bind(id)
            .bind(kind)
            .bind(data)
            .execute(&self.db)
            .await?;
        }
        Ok(())
    }

    pub(crate) async fn stored_transcript(&self, ticket: Ticket) -> Result<Transcript> {
        let (messages, complete): (Value, bool) = sqlx::query_as(
            "SELECT messages, complete FROM transcripts WHERE ticket_id=$1 AND expires_at > $2",
        )
        .bind(ticket.id)
        .bind(now())
        .fetch_optional(&self.db)
        .await?
        .ok_or(Error::NotFound)?;
        let images: Vec<(String, String, Vec<u8>)> =
            sqlx::query_as("SELECT id, kind, data FROM transcript_images WHERE ticket_id=$1")
                .bind(ticket.id)
                .fetch_all(&self.db)
                .await?;
        let kind = self.ticket_type(&ticket.guild_id, ticket.type_id).await?;
        Ok(Transcript {
            kind: kind.name,
            messages: messages.as_array().cloned().unwrap_or_default(),
            complete,
            images: images
                .into_iter()
                .map(|(id, kind, data)| (id, (kind, data)))
                .collect(),
            ticket,
        })
    }

    /// A link that shows this conversation to anyone who has it. Only its hash is stored, so it
    /// can be shown once.
    pub async fn share_transcript(
        &self,
        guild: &str,
        id: i64,
        actor: &str,
        days: i64,
    ) -> Result<String> {
        if !(1..=30).contains(&days) {
            return Err(invalid("Choose 1 to 30 days.", "اختر من 1 إلى 30 يوما."));
        }
        let (ticket, kind, _) = self.team_ticket(guild, id, actor).await?;
        if ticket.status == "open" {
            self.snapshot_transcript(&ticket, &kind, false).await?;
        }
        let number = reference(ticket.number);
        self.stored_transcript(ticket).await?;
        let token = format!(
            "{:032x}{:032x}",
            rand::random::<u128>(),
            rand::random::<u128>()
        );
        sqlx::query("INSERT INTO transcript_links VALUES ($1,$2,$3,$4)")
            .bind(token_hash(&token))
            .bind(id)
            .bind(actor)
            .bind(now() + days * 86_400)
            .execute(&self.db)
            .await?;
        self.audit(guild, actor, "ticket.shared", &number).await?;
        self.ticket_event(
            id,
            actor,
            Text::new("public link made by", "أنشأ رابطا عاما"),
        )
        .await?;
        Ok(format!("{}/t/{token}", self.dashboard_url))
    }

    pub async fn unshare_transcript(&self, guild: &str, id: i64, actor: &str) -> Result<()> {
        self.team_ticket(guild, id, actor).await?;
        sqlx::query("DELETE FROM transcript_links WHERE ticket_id=$1")
            .bind(id)
            .execute(&self.db)
            .await?;
        self.ticket_event(
            id,
            actor,
            Text::new("public links removed by", "ألغى الروابط العامة"),
        )
        .await
    }

    /// Links that still work.
    pub async fn shared_links(&self, id: i64) -> Result<i64> {
        Ok(sqlx::query_scalar(
            "SELECT count(*) FROM transcript_links WHERE ticket_id=$1 AND expires_at > $2",
        )
        .bind(id)
        .bind(now())
        .fetch_one(&self.db)
        .await?)
    }

    /// The page behind a public link.
    pub async fn shared_transcript(&self, token: &str) -> Result<String> {
        let ticket: Ticket = sqlx::query_as(
            "SELECT t.* FROM tickets t JOIN transcript_links l ON l.ticket_id=t.id
             WHERE l.token_hash=$1 AND l.expires_at > $2",
        )
        .bind(token_hash(token))
        .bind(now())
        .fetch_optional(&self.db)
        .await?
        .ok_or(Error::NotFound)?;
        let lang = self.lang(&ticket.guild_id).await?;
        Ok(self.stored_transcript(ticket).await?.html(lang))
    }

    /// The transcript, for staff who may handle the ticket or its opener. Access is logged.
    pub async fn transcript(&self, guild: &str, id: i64, actor: &str) -> Result<Transcript> {
        let ticket = self.ticket(guild, id).await?;
        let kind = self.ticket_type(guild, ticket.type_id).await?;
        if actor != ticket.opener_id {
            let snapshot = Guild::load(self, guild).await?;
            require_staff(&kind, &ticket, &snapshot.require_member(self, actor).await?)?;
        }
        if ticket.status == "open" {
            self.snapshot_transcript(&ticket, &kind, false).await?;
        }
        let transcript = self.stored_transcript(ticket).await?;
        let name = reference(transcript.ticket.number);
        self.audit(guild, actor, "ticket.transcript", &name).await?;
        Ok(transcript)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn discord_times_become_text() {
        assert_eq!(plain_times("a <t:0:R> b"), "a 1970-01-01 00:00 b");
        assert_eq!(plain_times("<t:x> <t:5"), "<t:x> <t:5");
        let people = HashMap::from([("4".to_owned(), "Layla".to_owned())]);
        assert_eq!(readable("## Hi\n-# <@4> **ok**", &people), "Hi\nLayla ok");
    }

    #[tokio::test]
    async fn images_only_come_from_discord() {
        for url in [
            "http://cdn.discordapp.com/a.png",
            "https://cdn.discordapp.com.evil.example/a.png",
            "http://127.0.0.1/a.png",
        ] {
            assert!(image(url).await.is_none());
        }
    }
}
