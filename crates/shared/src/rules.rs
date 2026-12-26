//! Work the desk does by itself: keyword rules and handing new tickets to whoever is on duty.
use crate::{
    App, Error, Result, Text, denied, invalid, now,
    perms::Guild,
    str_of, text_in,
    tickets::{Opened, Source, Ticket, TicketType, is_staff},
};
use serde::Serialize;
use serde_json::{Value, json};
use tidewire::components as ui;

/// Words that point to a ticket type. In chat they can offer or open a ticket; in a new ticket of
/// that type they set the priority or a tag.
#[derive(sqlx::FromRow, Serialize, Clone, Debug)]
pub struct KeywordRule {
    pub id: i64,
    pub type_id: i64,
    pub words: Vec<String>,
    /// Empty means every channel.
    pub channels: Vec<String>,
    /// `none`, `offer` or `open`.
    pub action: String,
    pub priority: Option<i32>,
    pub tag: String,
    pub enabled: bool,
    pub revision: i32,
}

pub struct RuleInput {
    pub type_id: i64,
    pub words: String,
    pub channels: Vec<String>,
    pub action: String,
    pub priority: Option<i32>,
    pub tag: String,
    pub enabled: bool,
}

/// Lower case words with single spaces around them, so whole words and phrases can be found.
fn plain(text: &str) -> String {
    let mut out = String::from(" ");
    for word in text
        .to_lowercase()
        .split(|c: char| !c.is_alphanumeric())
        .filter(|w| !w.is_empty())
    {
        out.push_str(word);
        out.push(' ');
    }
    out
}

impl KeywordRule {
    fn finds(&self, plain_text: &str) -> bool {
        self.words.iter().any(|w| plain_text.contains(&plain(w)))
    }
}

impl App {
    pub async fn keyword_rules(&self, guild: &str) -> Result<Vec<KeywordRule>> {
        Ok(
            sqlx::query_as("SELECT * FROM keyword_rules WHERE guild_id=$1 ORDER BY id")
                .bind(guild)
                .fetch_all(&self.db)
                .await?,
        )
    }

    pub async fn save_rule(
        &self,
        guild: &str,
        actor: &str,
        existing: Option<(i64, i32)>,
        input: RuleInput,
    ) -> Result<()> {
        self.ticket_type(guild, input.type_id).await?;
        let mut words: Vec<String> = Vec::new();
        for word in input.words.split([',', '،', '\n']) {
            let word = text_in(&word.to_lowercase(), 0, 60)?;
            if plain(&word).len() > 1 && !words.contains(&word) {
                words.push(word);
            }
        }
        if words.is_empty() || words.len() > 30 {
            return Err(invalid(
                "Enter 1 to 30 words, separated by commas.",
                "أدخل من 1 إلى 30 كلمة مفصولة بفواصل.",
            ));
        }
        let tag = text_in(&input.tag.to_lowercase(), 0, 24)?;
        if !matches!(input.action.as_str(), "none" | "offer" | "open")
            || input.priority.is_some_and(|p| !(0..=3).contains(&p))
            || (input.action == "none" && input.priority.is_none() && tag.is_empty())
        {
            return Err(invalid(
                "Choose what this rule does.",
                "اختر ما تفعله هذه القاعدة.",
            ));
        }
        let channels = self.discord.channels(guild).await?;
        if input.channels.len() > 25
            || !input
                .channels
                .iter()
                .all(|id| channels.iter().any(|c| c["id"] == id.as_str()))
        {
            return Err(invalid(
                "Choose channels from this server.",
                "اختر قنوات من هذا الخادم.",
            ));
        }
        if existing.is_none() && self.keyword_rules(guild).await?.len() >= 25 {
            return Err(invalid(
                "A server can have 25 keyword rules.",
                "الحد الأقصى 25 قاعدة كلمات.",
            ));
        }
        let (id, revision) = existing.unzip();
        let sql = if existing.is_some() {
            "UPDATE keyword_rules SET type_id=$2, words=$3, channels=$4, action=$5, priority=$6, tag=$7, enabled=$8,
             revision=revision+1 WHERE guild_id=$1 AND id=$9 AND revision=$10"
        } else {
            "INSERT INTO keyword_rules (guild_id, type_id, words, channels, action, priority, tag, enabled)
             SELECT $1,$2,$3,$4,$5,$6,$7,$8 WHERE $9::bigint IS NULL AND $10::int IS NULL"
        };
        let done = sqlx::query(sql)
            .bind(guild)
            .bind(input.type_id)
            .bind(&words)
            .bind(input.channels)
            .bind(input.action)
            .bind(input.priority)
            .bind(tag)
            .bind(input.enabled)
            .bind(id)
            .bind(revision)
            .execute(&self.db)
            .await?;
        if done.rows_affected() == 0 {
            return Err(Error::Conflict);
        }
        self.audit(guild, actor, "keyword_rule.saved", &words[0])
            .await
    }

    pub async fn delete_rule(&self, guild: &str, actor: &str, id: i64) -> Result<()> {
        let done = sqlx::query("DELETE FROM keyword_rules WHERE guild_id=$1 AND id=$2")
            .bind(guild)
            .bind(id)
            .execute(&self.db)
            .await?;
        if done.rows_affected() == 0 {
            return Err(Error::NotFound);
        }
        self.audit(guild, actor, "keyword_rule.deleted", &id.to_string())
            .await
    }

    /// A chat message from a person: the first rule that matches offers or opens a ticket.
    pub async fn screen_keywords(&self, message: &Value) -> Result<()> {
        let (guild, channel, content) = (
            str_of(message, "guild_id"),
            str_of(message, "channel_id"),
            str_of(message, "content"),
        );
        if content.is_empty() {
            return Ok(());
        }
        let rules: Vec<KeywordRule> = sqlx::query_as(
            "SELECT * FROM keyword_rules WHERE guild_id=$1 AND enabled AND action <> 'none'
             AND (channels = '{}' OR $2 = ANY(channels)) AND NOT EXISTS (
               SELECT 1 FROM tickets WHERE channel_id=$2 AND guild_id=$1) ORDER BY id",
        )
        .bind(guild)
        .bind(channel)
        .fetch_all(&self.db)
        .await?;
        if rules.is_empty() {
            return Ok(());
        }
        let text = plain(content);
        let Some(rule) = rules.iter().find(|r| r.finds(&text)) else {
            return Ok(());
        };
        let user = str_of(&message["author"], "id");
        let kind = self.ticket_type(guild, rule.type_id).await?;
        let staff = message["member"]["roles"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(Value::as_str)
            .any(|role| kind.staff_roles.iter().any(|r| r == role));
        // One answer per person, rule and ten minutes keeps a busy channel quiet.
        if staff
            || !kind.enabled
            || !self
                .once(&format!("rule:{}:{user}:{}", rule.id, now() / 600))
                .await?
        {
            return Ok(());
        }
        let lang = self.lang(guild).await?;
        let id = str_of(message, "id");
        let blocks = if rule.action == "open" {
            let link = format!("https://discord.com/channels/{guild}/{channel}/{id}");
            let quote: String = content.chars().take(1000).collect();
            let source = Source {
                link: &link,
                quote: Some(&quote),
            };
            match self
                .open_ticket_as(guild, user, user, kind.id, vec![], Some(source), id)
                .await
            {
                Ok(Opened::New(ticket)) => vec![ui::text(&format!(
                    "<@{user}> {} <#{ticket}>",
                    lang.t("a ticket is open for you:", "فتحت لك تذكرة:")
                ))],
                // They already have one, are blocked or must wait: nothing to add in public.
                Ok(Opened::Existing(_)) => return Ok(()),
                Err(error) if error.is_expected() => return Ok(()),
                Err(error) => return Err(error),
            }
        } else {
            vec![
                ui::text(&format!(
                    "<@{user}> {}",
                    lang.t(
                        "it looks like our team can help with this.",
                        "يبدو أن فريقنا يستطيع مساعدتك في هذا."
                    )
                )),
                ui::row(vec![ui::button(
                    &format!("t:key:{}", kind.id),
                    lang.t("Open a ticket", "افتح تذكرة"),
                    ui::Style::Primary,
                )]),
            ]
        };
        let mut card = ui::message(vec![ui::container(blocks, Some(kind.accent as u32))])?;
        card["allowed_mentions"] = json!({"parse": [], "users": [user]});
        card["message_reference"] = json!({"message_id": id, "fail_if_not_exists": false});
        self.discord.send(channel, card, vec![]).await?;
        Ok(())
    }

    /// What happens to every new ticket: rules for its type, then an assignee.
    pub(crate) async fn sort_ticket(&self, kind: &TicketType, id: i64) -> Result<()> {
        let ticket = self.ticket(&kind.guild_id, id).await?;
        let mut text = String::new();
        for pair in ticket.answers.as_array().into_iter().flatten() {
            text.push_str(pair[1].as_str().unwrap_or_default());
            text.push('\n');
        }
        let text = plain(&text);
        let mut priority = None;
        let mut tags = ticket.tags.clone();
        for rule in self.keyword_rules(&kind.guild_id).await? {
            if rule.enabled && rule.type_id == kind.id && rule.finds(&text) {
                priority = priority.max(rule.priority);
                if !rule.tag.is_empty() && !tags.contains(&rule.tag) && tags.len() < 8 {
                    tags.push(rule.tag);
                }
            }
        }
        if priority.is_some() || tags != ticket.tags {
            sqlx::query("UPDATE tickets SET priority=coalesce($2, priority), tags=$3 WHERE id=$1")
                .bind(id)
                .bind(priority)
                .bind(&tags)
                .execute(&self.db)
                .await?;
        }
        if kind.options.auto_assign {
            self.assign_on_duty(kind, &ticket).await?;
        }
        Ok(())
    }

    /// The person on duty with the fewest open tickets, then whoever waited longest.
    async fn assign_on_duty(&self, kind: &TicketType, ticket: &Ticket) -> Result<()> {
        let guild = kind.guild_id.as_str();
        let people: Vec<String> = sqlx::query_scalar(
            "SELECT d.user_id FROM ticket_duty d WHERE d.guild_id=$1 AND d.user_id <> $2
             ORDER BY (SELECT count(*) FROM tickets t WHERE t.guild_id=$1 AND t.status='open' AND t.claimed_by=d.user_id),
               d.last_at, d.since LIMIT 25",
        )
        .bind(guild)
        .bind(&ticket.opener_id)
        .fetch_all(&self.db)
        .await?;
        if people.is_empty() {
            return Ok(());
        }
        let snapshot = Guild::load(self, guild).await?;
        for user in people {
            // Roles are read now, so someone who left the team is passed over.
            let Some(raw) = self.discord.member(guild, &user).await? else {
                continue;
            };
            if !is_staff(kind, &snapshot.resolve(&raw)) {
                continue;
            }
            if self.change_claim(kind, ticket, Some(&user)).await? {
                sqlx::query("UPDATE ticket_duty SET last_at=$3 WHERE guild_id=$1 AND user_id=$2")
                    .bind(guild)
                    .bind(&user)
                    .bind(now())
                    .execute(&self.db)
                    .await?;
                if let Some(channel) = ticket.channel_id.as_deref() {
                    let lang = self.lang(guild).await?;
                    let text = format!("{} <@{user}>", lang.t("Assigned to", "كلف بها"));
                    let mut card = ui::message(vec![ui::text(&text)])?;
                    card["allowed_mentions"] = json!({"parse": [], "users": [user]});
                    self.discord.send(channel, card, vec![]).await?;
                }
                self.support_log(kind, ticket, Text::new("assigned to", "كلف بها"), &user)
                    .await;
            }
            break;
        }
        Ok(())
    }

    /// Staff say for themselves whether they take new tickets.
    pub async fn set_duty(&self, guild: &str, user: &str, on: bool) -> Result<()> {
        if !on {
            sqlx::query("DELETE FROM ticket_duty WHERE guild_id=$1 AND user_id=$2")
                .bind(guild)
                .bind(user)
                .execute(&self.db)
                .await?;
            return Ok(());
        }
        let member = Guild::load(self, guild)
            .await?
            .require_member(self, user)
            .await?;
        if !self
            .ticket_types(guild)
            .await?
            .iter()
            .any(|kind| is_staff(kind, &member))
        {
            return Err(denied(
                "Only support staff can go on duty.",
                "المناوبة لفريق الدعم فقط.",
            ));
        }
        sqlx::query(
            "INSERT INTO ticket_duty (guild_id, user_id, since) VALUES ($1,$2,$3) ON CONFLICT DO NOTHING",
        )
        .bind(guild)
        .bind(user)
        .bind(now())
        .execute(&self.db)
        .await?;
        Ok(())
    }

    pub async fn on_duty(&self, guild: &str) -> Result<Vec<String>> {
        Ok(
            sqlx::query_scalar("SELECT user_id FROM ticket_duty WHERE guild_id=$1 ORDER BY since")
                .bind(guild)
                .fetch_all(&self.db)
                .await?,
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn whole_words_and_phrases_match() {
        let rule = |words: &[&str]| KeywordRule {
            id: 1,
            type_id: 1,
            words: words.iter().map(|w| w.to_string()).collect(),
            channels: vec![],
            action: "offer".into(),
            priority: None,
            tag: String::new(),
            enabled: true,
            revision: 1,
        };
        assert!(rule(&["refund"]).finds(&plain("I want a REFUND!")));
        assert!(!rule(&["fund"]).finds(&plain("I want a refund")));
        assert!(rule(&["not working"]).finds(&plain("it is not, working")));
        assert!(rule(&["استرداد"]).finds(&plain("أريد استرداد، من فضلك")));
    }
}
