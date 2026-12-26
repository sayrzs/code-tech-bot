//! The 38 slash commands and one message action: names, typed options, default permissions and Arabic descriptions.
use guild_shared::perms;
use tidewire::{
    Result, Value,
    commands::{Argument, Command, Kind},
    json,
};

use Kind::{Boolean, Channel, Integer, Role, String as Str, Subcommand, User};

fn arg(kind: Kind, name: &str, description: &str) -> Argument {
    Argument::new(kind, name, description)
}
fn req(kind: Kind, name: &str, description: &str) -> Argument {
    arg(kind, name, description).required()
}
fn sub(name: &str, description: &str, options: Vec<Argument>) -> Argument {
    options
        .into_iter()
        .fold(arg(Subcommand, name, description), Argument::option)
}
fn cmd(name: &str, description: &str, permission: u64, options: Vec<Argument>) -> Command {
    let command = options
        .into_iter()
        .fold(Command::slash(name, description), Command::option);
    if permission == 0 {
        command
    } else {
        command.permissions(permission)
    }
}
fn text_channel(name: &str) -> Argument {
    arg(Channel, name, "Text channel").channel_types(&[0, 5])
}
fn reason() -> Argument {
    req(Str, "reason", "Reason")
}
fn member() -> Argument {
    req(User, "user", "Member")
}
fn case_number() -> Argument {
    req(Integer, "number", "Case number")
}

fn commands() -> Vec<Command> {
    const MANAGE: u64 = perms::MANAGE_GUILD;
    const MOD: u64 = perms::MODERATE_MEMBERS;
    let duration = || req(Integer, "minutes", "Duration in minutes");
    let giveaway_id = || req(Integer, "id", "Giveaway ID");
    let log_kind = req(Str, "type", "Log type")
        .choice("Moderation", "moderation_channel")
        .choice("Support", "support_channel")
        .choice("Protection", "protection_channel")
        .choice("Members", "member_channel");
    let status = req(Str, "status", "Decision")
        .choice("Approved", "approved")
        .choice("Rejected", "rejected")
        .choice("Implemented", "implemented")
        .choice("Open", "open");
    let metric = req(Str, "measure", "What is counted")
        .choice("Messages", "messages")
        .choice("XP", "xp")
        .choice("Level", "level");
    vec![
        cmd(
            "ticket-setup",
            "Set up ticket types and panels",
            MANAGE,
            vec![],
        ),
        cmd(
            "ticket",
            "Open and manage support tickets",
            0,
            vec![
                sub(
                    "open",
                    "Open a ticket",
                    vec![arg(User, "for", "Staff only: the member to open it for")],
                ),
                sub("claim", "Claim this ticket", vec![]),
                sub("unclaim", "Release your claim", vec![]),
                sub(
                    "transfer",
                    "Hand this ticket to another agent",
                    vec![member()],
                ),
                sub("add", "Add a member to this ticket", vec![member()]),
                sub("remove", "Remove a member from this ticket", vec![member()]),
                sub(
                    "rename",
                    "Rename this ticket channel",
                    vec![req(Str, "name", "New name")],
                ),
                sub("close", "Close this ticket", vec![reason()]),
                sub(
                    "ask-close",
                    "Ask the member if this ticket is solved",
                    vec![
                        reason(),
                        arg(
                            Integer,
                            "hours",
                            "Close by itself after this many hours of silence",
                        ),
                    ],
                ),
                sub("move", "Move this ticket to another type", vec![]),
                sub(
                    "merge",
                    "Merge this ticket into another by the same member",
                    vec![req(Integer, "into", "Number of the ticket to keep")],
                ),
                sub(
                    "tags",
                    "Set the tags of this ticket",
                    vec![req(Str, "tags", "Tags, separated by commas")],
                ),
                sub(
                    "duty",
                    "Take new tickets automatically, or stop",
                    vec![req(Boolean, "on", "Whether you take new tickets")],
                ),
                sub(
                    "share",
                    "Make a public link to the transcript",
                    vec![arg(Integer, "days", "Days the link works, 1 to 30")],
                ),
                sub("unshare", "Turn off public links to this ticket", vec![]),
                sub("reopen", "Reopen this ticket", vec![]),
                sub("transcript", "Get the transcript", vec![]),
                sub("delete", "Delete this ticket channel", vec![]),
                sub(
                    "priority",
                    "Set how urgent this ticket is",
                    vec![
                        req(Str, "level", "Priority")
                            .choice("Low", "0")
                            .choice("Normal", "1")
                            .choice("High", "2")
                            .choice("Urgent", "3"),
                    ],
                ),
                sub(
                    "note",
                    "Add a staff-only note",
                    vec![req(Str, "text", "Note")],
                ),
                sub(
                    "reply",
                    "Send a saved reply",
                    vec![req(Str, "name", "Saved reply name")],
                ),
                sub(
                    "block",
                    "Stop a member opening tickets",
                    vec![member(), reason()],
                ),
                sub("unblock", "Let a member open tickets again", vec![member()]),
            ],
        ),
        Command::message("Open a ticket"),
        cmd("apply", "Fill in an application form", 0, vec![]),
        cmd("warn", "Warn a member", MOD, vec![member(), reason()]),
        cmd("warnings", "Show warning history", MOD, vec![member()]),
        cmd(
            "unwarn",
            "Remove a warning",
            MOD,
            vec![case_number(), reason()],
        ),
        cmd(
            "timeout",
            "Time out a member",
            MOD,
            vec![member(), duration(), reason()],
        ),
        cmd(
            "untimeout",
            "Remove a timeout",
            MOD,
            vec![member(), reason()],
        ),
        cmd(
            "kick",
            "Kick a member",
            perms::KICK_MEMBERS,
            vec![member(), reason()],
        ),
        cmd(
            "ban",
            "Ban a user",
            perms::BAN_MEMBERS,
            vec![
                member(),
                reason(),
                arg(
                    Integer,
                    "delete_days",
                    "Days of messages to delete (0 to 7)",
                ),
            ],
        ),
        cmd(
            "unban",
            "Lift a ban",
            perms::BAN_MEMBERS,
            vec![req(Str, "user_id", "User ID"), reason()],
        ),
        cmd(
            "purge",
            "Delete recent messages",
            perms::MANAGE_MESSAGES,
            vec![
                req(Integer, "count", "How many messages (1 to 100)"),
                reason(),
                arg(User, "user", "Only from this member"),
            ],
        ),
        cmd(
            "lock",
            "Stop members posting in a channel",
            perms::MANAGE_CHANNELS,
            vec![reason(), text_channel("channel")],
        ),
        cmd(
            "unlock",
            "Restore a locked channel",
            perms::MANAGE_CHANNELS,
            vec![reason(), text_channel("channel")],
        ),
        cmd(
            "slowmode",
            "Set channel slowmode",
            perms::MANAGE_CHANNELS,
            vec![
                req(
                    Integer,
                    "seconds",
                    "Seconds between messages (0 turns it off)",
                ),
                text_channel("channel"),
            ],
        ),
        cmd(
            "case",
            "Look up a moderation case",
            MOD,
            vec![case_number()],
        ),
        cmd("report", "Privately report a member", 0, vec![member()]),
        cmd(
            "appeal",
            "Appeal an action taken against you",
            0,
            vec![req(Str, "reference", "Case reference from the notice")],
        ),
        cmd(
            "automod",
            "Manage Discord AutoMod rules",
            MANAGE,
            vec![
                sub("list", "Show rules", vec![]),
                sub(
                    "keyword",
                    "Block keywords",
                    vec![
                        req(Str, "name", "Rule name"),
                        req(Str, "words", "Comma separated words"),
                    ],
                ),
                sub(
                    "mentions",
                    "Block mention spam",
                    vec![
                        req(Str, "name", "Rule name"),
                        req(Integer, "limit", "Mentions allowed (1 to 50)"),
                    ],
                ),
                sub(
                    "spam",
                    "Block suspected spam",
                    vec![req(Str, "name", "Rule name")],
                ),
                sub(
                    "toggle",
                    "Enable or disable a rule",
                    vec![
                        req(Str, "rule", "Rule ID"),
                        req(Boolean, "enabled", "Enabled"),
                    ],
                ),
                sub(
                    "delete",
                    "Delete a rule made by this bot",
                    vec![req(Str, "rule", "Rule ID")],
                ),
            ],
        ),
        cmd(
            "antinuke",
            "Protect against destructive actions",
            MANAGE,
            vec![
                sub("status", "Show settings and diagnostics", vec![]),
                sub("enable", "Turn anti-nuke on", vec![]),
                sub("disable", "Turn anti-nuke off", vec![]),
                sub(
                    "simulate",
                    "Log without punishing",
                    vec![req(Boolean, "enabled", "Enabled")],
                ),
                sub(
                    "trust",
                    "Trust a member or role",
                    vec![arg(User, "user", "Member"), arg(Role, "role", "Role")],
                ),
                sub(
                    "untrust",
                    "Remove trust",
                    vec![arg(User, "user", "Member"), arg(Role, "role", "Role")],
                ),
                sub("test", "Record a simulated incident", vec![]),
            ],
        ),
        cmd(
            "logs",
            "Configure log channels",
            MANAGE,
            vec![
                sub("view", "Show log settings", vec![]),
                sub(
                    "set",
                    "Choose a log channel",
                    vec![log_kind, text_channel("channel")],
                ),
            ],
        ),
        cmd(
            "welcome",
            "Configure welcome messages",
            MANAGE,
            vec![
                sub("view", "Show settings", vec![]),
                sub(
                    "edit",
                    "Edit the welcome message",
                    vec![text_channel("channel")],
                ),
                sub("test", "Send a test welcome", vec![]),
                sub("disable", "Turn welcome messages off", vec![]),
            ],
        ),
        cmd(
            "verify",
            "Set up member verification",
            MANAGE,
            vec![
                sub(
                    "setup",
                    "Choose the role and channel",
                    vec![
                        req(Role, "role", "Verified role"),
                        req(Channel, "channel", "Text channel").channel_types(&[0, 5]),
                    ],
                ),
                sub("publish", "Post the verification card", vec![]),
                sub("disable", "Turn verification off", vec![]),
            ],
        ),
        cmd(
            "roles",
            "Self-assignable role panels",
            perms::MANAGE_ROLES,
            vec![
                sub(
                    "create",
                    "Create a role panel",
                    vec![
                        req(Str, "title", "Panel title"),
                        req(Str, "description", "Panel text"),
                        req(Channel, "channel", "Text channel").channel_types(&[0, 5]),
                        req(Boolean, "multiple", "Allow several roles"),
                    ],
                ),
                sub("list", "Show role panels", vec![]),
            ],
        ),
        cmd(
            "rank",
            "Show a rank card",
            0,
            vec![arg(User, "user", "Member")],
        ),
        cmd(
            "levels",
            "Configure levels",
            MANAGE,
            vec![
                sub("view", "Show settings and rewards", vec![]),
                sub("enable", "Start awarding XP", vec![]),
                sub("disable", "Stop awarding XP", vec![]),
                sub(
                    "reward",
                    "Give a role at a level (0 removes it)",
                    vec![req(Role, "role", "Role"), req(Integer, "level", "Level")],
                ),
            ],
        ),
        cmd(
            "leaderboard",
            "Top members by XP",
            0,
            vec![
                arg(Str, "period", "Time period")
                    .choice("All time", "all")
                    .choice("This week", "week"),
            ],
        ),
        cmd(
            "badges",
            "Achievement badges",
            0,
            vec![
                sub(
                    "view",
                    "Show earned badges",
                    vec![arg(User, "user", "Member")],
                ),
                sub(
                    "create",
                    "Create a badge (needs Manage Server)",
                    vec![
                        req(Str, "name", "Badge name"),
                        metric,
                        req(Integer, "threshold", "Amount needed"),
                    ],
                ),
            ],
        ),
        cmd(
            "giveaway",
            "Run giveaways",
            0,
            vec![
                sub(
                    "create",
                    "Start a giveaway, or leave empty for a form",
                    vec![
                        arg(Str, "prize", "Prize"),
                        arg(Integer, "minutes", "Duration in minutes"),
                        arg(Integer, "winners", "Number of winners"),
                        text_channel("channel"),
                        arg(Role, "role", "Required role"),
                    ],
                ),
                sub("end", "Draw now", vec![giveaway_id()]),
                sub("cancel", "Cancel without a draw", vec![giveaway_id()]),
                sub("reroll", "Draw new winners", vec![giveaway_id()]),
            ],
        ),
        cmd(
            "suggest",
            "Server suggestions",
            0,
            vec![
                sub(
                    "submit",
                    "Send a suggestion",
                    vec![req(Str, "idea", "Your idea")],
                ),
                sub(
                    "decide",
                    "Set a decision (staff)",
                    vec![
                        req(Integer, "number", "Suggestion number"),
                        status,
                        arg(Str, "note", "Staff note"),
                    ],
                ),
            ],
        ),
        cmd("help", "Commands you can use", 0, vec![]),
        cmd("serverinfo", "About this server", 0, vec![]),
        cmd(
            "userinfo",
            "About a member",
            0,
            vec![arg(User, "user", "Member")],
        ),
        cmd(
            "avatar",
            "Show an avatar",
            0,
            vec![arg(User, "user", "Member")],
        ),
        cmd("guide", "Read the server guide", 0, vec![]),
        cmd("ping", "Check the bot", 0, vec![]),
        cmd("dashboard", "Open the web dashboard", 0, vec![]),
        cmd(
            "setup",
            "Configure the server guide and language",
            MANAGE,
            vec![],
        ),
    ]
}

const ARABIC: &[(&str, &str)] = &[
    (
        "Set up ticket types and panels",
        "إعداد أنواع التذاكر واللوحات",
    ),
    (
        "Open and manage support tickets",
        "فتح تذاكر الدعم وإدارتها",
    ),
    ("Open a ticket", "فتح تذكرة"),
    ("Claim this ticket", "استلام هذه التذكرة"),
    ("Release your claim", "إلغاء استلامك"),
    (
        "Hand this ticket to another agent",
        "تحويل التذكرة إلى موظف آخر",
    ),
    ("Add a member to this ticket", "إضافة عضو إلى التذكرة"),
    ("Remove a member from this ticket", "إزالة عضو من التذكرة"),
    ("Rename this ticket channel", "تغيير اسم قناة التذكرة"),
    ("Close this ticket", "إغلاق التذكرة"),
    ("Fill in an application form", "تعبئة نموذج تقديم"),
    ("Reopen this ticket", "إعادة فتح التذكرة"),
    ("Get the transcript", "الحصول على نسخة المحادثة"),
    ("Delete this ticket channel", "حذف قناة التذكرة"),
    ("Set how urgent this ticket is", "تحديد أولوية التذكرة"),
    ("Priority", "الأولوية"),
    ("Add a staff-only note", "إضافة ملاحظة للطاقم فقط"),
    ("Note", "الملاحظة"),
    ("Send a saved reply", "إرسال رد محفوظ"),
    ("Saved reply name", "اسم الرد المحفوظ"),
    ("Stop a member opening tickets", "منع عضو من فتح التذاكر"),
    (
        "Let a member open tickets again",
        "السماح لعضو بفتح التذاكر مجددا",
    ),
    ("New name", "الاسم الجديد"),
    ("Member", "العضو"),
    ("Reason", "السبب"),
    ("Case number", "رقم القضية"),
    ("Text channel", "قناة نصية"),
    ("Warn a member", "تحذير عضو"),
    ("Show warning history", "عرض سجل التحذيرات"),
    ("Remove a warning", "إزالة تحذير"),
    ("Time out a member", "إسكات عضو مؤقتا"),
    ("Remove a timeout", "رفع الإسكات"),
    ("Kick a member", "طرد عضو"),
    ("Ban a user", "حظر مستخدم"),
    ("Lift a ban", "رفع الحظر"),
    ("Duration in minutes", "المدة بالدقائق"),
    (
        "Days of messages to delete (0 to 7)",
        "أيام الرسائل المحذوفة (0 إلى 7)",
    ),
    ("User ID", "معرف المستخدم"),
    ("Delete recent messages", "حذف الرسائل الأخيرة"),
    ("How many messages (1 to 100)", "عدد الرسائل (1 إلى 100)"),
    ("Only from this member", "من هذا العضو فقط"),
    (
        "Stop members posting in a channel",
        "منع الأعضاء من الكتابة في قناة",
    ),
    ("Restore a locked channel", "فتح قناة مقفلة"),
    ("Set channel slowmode", "ضبط الوضع البطيء"),
    (
        "Seconds between messages (0 turns it off)",
        "الثواني بين الرسائل (0 للإيقاف)",
    ),
    (
        "Staff only: the member to open it for",
        "للطاقم فقط: العضو الذي تفتح له",
    ),
    (
        "Ask the member if this ticket is solved",
        "سؤال العضو إن حلت التذكرة",
    ),
    (
        "Close by itself after this many hours of silence",
        "الإغلاق تلقائيا بعد هذا العدد من ساعات الصمت",
    ),
    (
        "Move this ticket to another type",
        "نقل التذكرة إلى نوع آخر",
    ),
    (
        "Merge this ticket into another by the same member",
        "دمج التذكرة في أخرى للعضو نفسه",
    ),
    ("Number of the ticket to keep", "رقم التذكرة التي ستبقى"),
    ("Set the tags of this ticket", "تحديد وسوم التذكرة"),
    (
        "Take new tickets automatically, or stop",
        "استقبال التذاكر الجديدة تلقائيا أو التوقف",
    ),
    ("Whether you take new tickets", "هل تستقبل التذاكر الجديدة"),
    (
        "Make a public link to the transcript",
        "إنشاء رابط عام لنسخة المحادثة",
    ),
    (
        "Days the link works, 1 to 30",
        "أيام عمل الرابط، من 1 إلى 30",
    ),
    (
        "Turn off public links to this ticket",
        "إيقاف الروابط العامة لهذه التذكرة",
    ),
    ("Tags, separated by commas", "الوسوم مفصولة بفواصل"),
    ("Look up a moderation case", "البحث عن قضية إشراف"),
    ("Privately report a member", "الإبلاغ عن عضو بسرية"),
    ("Appeal an action taken against you", "استئناف إجراء بحقك"),
    (
        "Case reference from the notice",
        "رمز القضية الوارد في الإشعار",
    ),
    (
        "Manage Discord AutoMod rules",
        "إدارة قواعد الإشراف التلقائي",
    ),
    ("Show rules", "عرض القواعد"),
    ("Block keywords", "حظر كلمات"),
    ("Block mention spam", "حظر الإشارات المزعجة"),
    ("Block suspected spam", "حظر الرسائل المزعجة"),
    ("Enable or disable a rule", "تفعيل قاعدة أو تعطيلها"),
    ("Delete a rule made by this bot", "حذف قاعدة أنشأها البوت"),
    ("Rule name", "اسم القاعدة"),
    ("Comma separated words", "كلمات مفصولة بفواصل"),
    ("Mentions allowed (1 to 50)", "الإشارات المسموحة (1 إلى 50)"),
    ("Rule ID", "معرف القاعدة"),
    ("Enabled", "مفعل"),
    (
        "Protect against destructive actions",
        "الحماية من الأفعال التخريبية",
    ),
    ("Show settings and diagnostics", "عرض الإعدادات والتشخيص"),
    ("Turn anti-nuke on", "تفعيل مكافحة التخريب"),
    ("Turn anti-nuke off", "إيقاف مكافحة التخريب"),
    ("Log without punishing", "التسجيل دون عقوبة"),
    ("Trust a member or role", "الوثوق بعضو أو رتبة"),
    ("Remove trust", "إلغاء الوثوق"),
    ("Record a simulated incident", "تسجيل حادثة تجريبية"),
    ("Role", "الرتبة"),
    ("Configure log channels", "إعداد قنوات السجلات"),
    ("Show log settings", "عرض إعدادات السجلات"),
    ("Choose a log channel", "اختيار قناة سجل"),
    ("Log type", "نوع السجل"),
    ("Configure welcome messages", "إعداد رسائل الترحيب"),
    ("Show settings", "عرض الإعدادات"),
    ("Edit the welcome message", "تعديل رسالة الترحيب"),
    ("Send a test welcome", "إرسال ترحيب تجريبي"),
    ("Turn welcome messages off", "إيقاف رسائل الترحيب"),
    ("Set up member verification", "إعداد التحقق من الأعضاء"),
    ("Choose the role and channel", "اختيار الرتبة والقناة"),
    ("Verified role", "رتبة المتحقق"),
    ("Post the verification card", "نشر بطاقة التحقق"),
    ("Turn verification off", "إيقاف التحقق"),
    ("Self-assignable role panels", "لوحات الرتب الاختيارية"),
    ("Create a role panel", "إنشاء لوحة رتب"),
    ("Panel title", "عنوان اللوحة"),
    ("Panel text", "نص اللوحة"),
    ("Allow several roles", "السماح بعدة رتب"),
    ("Show role panels", "عرض لوحات الرتب"),
    ("Show a rank card", "عرض بطاقة الرتبة"),
    ("Configure levels", "إعداد المستويات"),
    ("Show settings and rewards", "عرض الإعدادات والمكافآت"),
    ("Start awarding XP", "بدء منح النقاط"),
    ("Stop awarding XP", "إيقاف منح النقاط"),
    (
        "Give a role at a level (0 removes it)",
        "منح رتبة عند مستوى (0 للإزالة)",
    ),
    ("Level", "المستوى"),
    ("Top members by XP", "الأعضاء الأعلى نقاطا"),
    ("Time period", "الفترة"),
    ("Achievement badges", "شارات الإنجاز"),
    ("Show earned badges", "عرض الشارات المكتسبة"),
    (
        "Create a badge (needs Manage Server)",
        "إنشاء شارة (تتطلب إدارة الخادم)",
    ),
    ("Badge name", "اسم الشارة"),
    ("What is counted", "ما الذي يحتسب"),
    ("Amount needed", "المقدار المطلوب"),
    ("Run giveaways", "إدارة السحوبات"),
    (
        "Start a giveaway, or leave empty for a form",
        "بدء سحب، أو اتركه فارغا لنموذج",
    ),
    ("Prize", "الجائزة"),
    ("Number of winners", "عدد الفائزين"),
    ("Required role", "الرتبة المطلوبة"),
    ("Draw now", "السحب الآن"),
    ("Cancel without a draw", "إلغاء دون سحب"),
    ("Draw new winners", "سحب فائزين جدد"),
    ("Giveaway ID", "معرف السحب"),
    ("Server suggestions", "اقتراحات الخادم"),
    ("Send a suggestion", "إرسال اقتراح"),
    ("Your idea", "فكرتك"),
    ("Set a decision (staff)", "تحديد القرار (الفريق)"),
    ("Suggestion number", "رقم الاقتراح"),
    ("Decision", "القرار"),
    ("Staff note", "ملاحظة الفريق"),
    ("Commands you can use", "الأوامر المتاحة لك"),
    ("About this server", "معلومات الخادم"),
    ("About a member", "معلومات عضو"),
    ("Show an avatar", "عرض الصورة الرمزية"),
    ("Read the server guide", "قراءة دليل الخادم"),
    ("Check the bot", "فحص البوت"),
    ("Open the web dashboard", "فتح لوحة التحكم"),
    (
        "Configure the server guide and language",
        "إعداد دليل الخادم واللغة",
    ),
];

fn localize(node: &mut Value) {
    if let Some(english) = node["description"].as_str()
        && let Some((_, arabic)) = ARABIC.iter().find(|(en, _)| *en == english)
    {
        node["description_localizations"] = json!({"ar": arabic});
    }
    if let Some(options) = node["options"].as_array_mut() {
        options.iter_mut().for_each(localize);
    }
}

pub fn manifest() -> Result<Vec<Value>> {
    commands()
        .into_iter()
        .map(|command| {
            let mut body = command.build()?;
            localize(&mut body);
            // Guild only.
            body["contexts"] = json!([0]);
            Ok(body)
        })
        .collect()
}

/// Names, types, required flags and choices of an option tree, for read-back comparison.
fn shape(node: &Value) -> Vec<(String, u64, bool, usize, Value)> {
    node["options"]
        .as_array()
        .into_iter()
        .flatten()
        .map(|o| {
            (
                o["name"].as_str().unwrap_or_default().to_owned(),
                o["type"].as_u64().unwrap_or(0),
                o["required"] == true,
                o["choices"].as_array().map_or(0, Vec::len),
                json!(shape(o)),
            )
        })
        .collect()
}

/// Commands that are missing or differ in what Discord returned.
pub fn mismatches(expected: &[Value], registered: &[Value]) -> Vec<String> {
    expected
        .iter()
        .filter(|want| {
            !registered.iter().any(|got| {
                got["name"] == want["name"]
                    && got["type"] == want["type"]
                    && shape(got) == shape(want)
            })
        })
        .filter_map(|c| c["name"].as_str().map(str::to_owned))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn descriptions<'a>(node: &'a Value, out: &mut Vec<&'a Value>) {
        out.push(node);
        for child in node["options"].as_array().into_iter().flatten() {
            descriptions(child, out);
        }
    }

    #[test]
    fn every_command_is_valid_and_localized() {
        let all = manifest().unwrap();
        assert_eq!(all.len(), 39);
        let names: std::collections::HashSet<_> =
            all.iter().map(|c| c["name"].as_str().unwrap()).collect();
        assert_eq!(names.len(), 39);
        for command in all.iter().filter(|c| c["type"] == 1) {
            let mut nodes = vec![];
            descriptions(command, &mut nodes);
            for node in nodes {
                assert!(
                    node["description_localizations"]["ar"].is_string(),
                    "{}",
                    node["description"]
                );
            }
            // Discord allows 8,000 characters per command.
            assert!(command.to_string().len() < 8000, "{}", command["name"]);
        }
    }

    #[test]
    fn read_back_detects_changes() {
        let expected = manifest().unwrap();
        assert!(mismatches(&expected, &expected).is_empty());
        let mut got = expected.clone();
        got[1]["options"][0]["name"] = json!("start");
        got.pop();
        assert_eq!(mismatches(&expected, &got), ["ticket", "setup"]);
    }
}
