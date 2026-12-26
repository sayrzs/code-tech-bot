//! Form questions, kept as one line each so tickets, applications, the bot and the dashboard
//! share them: `Label`, or `Label | short`, `| one: a, b`, `| many: a, b`, `| file`.
//! A leading `optional` after the bar lets the member skip it.
use crate::{Result, invalid, text_in};
use serde_json::Value;
use tidewire::components::{self as ui, ComponentExt};

#[derive(Debug, PartialEq)]
pub enum Kind {
    Long,
    Short,
    One(Vec<String>),
    Many(Vec<String>),
    File,
}

#[derive(Debug, PartialEq)]
pub struct Question {
    pub label: String,
    pub optional: bool,
    pub kind: Kind,
}

fn choices(list: &str) -> Result<Vec<String>> {
    let options = list
        .split(',')
        .map(|o| text_in(o, 1, 100))
        .collect::<Result<Vec<_>>>()?;
    let distinct: std::collections::HashSet<_> = options.iter().collect();
    if (2..=10).contains(&options.len()) && distinct.len() == options.len() {
        Ok(options)
    } else {
        Err(invalid(
            "Give 2 to 10 different choices, separated by commas.",
            "اكتب من 2 إلى 10 خيارات مختلفة تفصلها فواصل.",
        ))
    }
}

impl Question {
    pub fn parse(line: &str) -> Result<Self> {
        let (label, rule) = line.split_once('|').unwrap_or((line, ""));
        let rule = rule.trim();
        let (optional, rule) = match rule.strip_prefix("optional") {
            Some(rest) => (true, rest.trim()),
            None => (false, rule),
        };
        let kind = match rule.split_once(':') {
            Some(("one", list)) => Kind::One(choices(list)?),
            Some(("many", list)) => Kind::Many(choices(list)?),
            None if rule.is_empty() => Kind::Long,
            None if rule == "short" => Kind::Short,
            None if rule == "file" => Kind::File,
            _ => return Err(invalid("Unknown question type.", "نوع سؤال غير معروف.")),
        };
        Ok(Self {
            label: text_in(label, 1, 45)?,
            optional,
            kind,
        })
    }

    /// The labeled modal field for this question.
    pub fn field(&self, id: &str) -> Value {
        let options = |list: &[String]| list.iter().map(|o| ui::option(o, o)).collect();
        let field = match &self.kind {
            Kind::Long => ui::input(id, true).with("max_length", 1000),
            Kind::Short => ui::input(id, false).with("max_length", 200),
            Kind::One(list) => ui::radio(id, options(list)),
            Kind::Many(list) => ui::checkboxes(id, options(list))
                .choices(u8::from(!self.optional), list.len() as u8),
            Kind::File => ui::upload(id).choices(u8::from(!self.optional), 5),
        };
        ui::label(&self.label, field.required(!self.optional))
    }

    /// Check an answer the way it arrives: text, choices joined by commas, or file links by line.
    pub fn check(&self, answer: &str) -> Result<String> {
        let answer = text_in(answer, 0, 2000)?;
        let known = match &self.kind {
            Kind::One(list) => list.contains(&answer),
            Kind::Many(list) => answer.split(", ").all(|a| list.iter().any(|o| o == a)),
            Kind::File => answer.lines().all(|l| {
                [
                    "https://cdn.discordapp.com/",
                    "https://media.discordapp.net/",
                ]
                .iter()
                .any(|host| l.starts_with(host))
            }),
            _ => true,
        };
        if answer.is_empty() && !self.optional {
            return Err(invalid("Answer every question.", "أجب عن كل الأسئلة."));
        }
        if known || answer.is_empty() {
            Ok(answer)
        } else {
            Err(invalid(
                "Choose one of the listed answers.",
                "اختر من الإجابات المتاحة.",
            ))
        }
    }
}

/// Validate and tidy the lines someone typed. Blank lines are dropped.
pub fn tidy(lines: &[String], most: usize) -> Result<Vec<String>> {
    let lines: Vec<String> = lines
        .iter()
        .map(|l| l.trim().to_owned())
        .filter(|l| !l.is_empty())
        .collect();
    if lines.len() > most {
        return Err(invalid("Too many questions.", "عدد الأسئلة كبير."));
    }
    for line in &lines {
        Question::parse(line)?;
    }
    Ok(lines)
}

const IMAGES: [&str; 5] = [".png", ".jpg", ".jpeg", ".gif", ".webp"];

/// Answers as card blocks: a divider and text for each, pictures as a gallery.
pub fn blocks(answers: &Value) -> Vec<Value> {
    let mut out = vec![];
    // Leaves room for the rest of the card within Discord's 4,000 characters and 40 components.
    let mut budget = 3000usize;
    for pair in answers.as_array().into_iter().flatten() {
        let answer = pair[1].as_str().unwrap_or_default();
        if answer.is_empty() || budget == 0 {
            continue;
        }
        let pictures: Vec<Value> = answer
            .lines()
            .filter(|l| l.starts_with("https://"))
            .filter(|l| {
                let path = l.split('?').next().unwrap_or_default().to_lowercase();
                IMAGES.iter().any(|end| path.ends_with(end))
            })
            .take(5)
            .map(ui::media)
            .collect();
        let shown: String = answer.chars().take(budget.min(900)).collect();
        budget -= shown.chars().count();
        out.push(ui::separator(false));
        out.push(ui::text(&if pictures.is_empty() {
            format!("**{}**\n{shown}", pair[0].as_str().unwrap_or_default())
        } else {
            format!("**{}**", pair[0].as_str().unwrap_or_default())
        }));
        if !pictures.is_empty() {
            out.push(ui::gallery(pictures));
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lines_become_checked_questions() {
        let plain = Question::parse("What happened?").unwrap();
        assert_eq!((plain.kind, plain.optional), (Kind::Long, false));
        let one = Question::parse("Platform | one: PC, Mobile").unwrap();
        assert_eq!(one.check("PC").unwrap(), "PC");
        assert!(one.check("Console").is_err() && one.check("").is_err());
        let many = Question::parse("Days | optional many: Mon, Tue, Wed").unwrap();
        assert!(many.check("Mon, Wed").is_ok() && many.check("").is_ok());
        assert!(many.check("Mon, Sun").is_err());
        let file = Question::parse("Proof | file").unwrap();
        assert!(
            file.check("https://cdn.discordapp.com/attachments/1/2/a.png?ex=1")
                .is_ok()
        );
        assert!(file.check("https://evil.example/a.png").is_err());
        for bad in [
            "",
            "A | one: x",
            "A | one: x, x",
            "A | video",
            &"x".repeat(46),
        ] {
            assert!(Question::parse(bad).is_err(), "{bad}");
        }
    }

    #[test]
    fn every_kind_fits_a_modal() {
        let lines = [
            "A",
            "B | short",
            "C | one: x, y",
            "D | many: x, y",
            "E | optional file",
        ];
        let fields = lines
            .iter()
            .enumerate()
            .map(|(n, l)| Question::parse(l).unwrap().field(&format!("q{n}")))
            .collect();
        ui::modal("a:page:1:0", "Form", fields).unwrap();
    }
}
