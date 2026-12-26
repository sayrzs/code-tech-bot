"use client";

import { Plus, Send } from "lucide-react";
import { useState } from "react";
import { ActionForm } from "@/components/action";
import { Card, Empty, Fold, priorities } from "@/components/bits";
import { Area, channelOptions, Color, MultiPick, NumberField, roleOptions, Select, Text, Toggle } from "@/components/fields";
import { ChannelPick } from "@/components/pickers";
import { DiscordCard, SettingsForm } from "@/components/settings-form";
import { Title } from "@/components/shell";
import { HaloToggleGroup } from "@/components/ui/halo-toggle-group";
import { Questions } from "@/components/questions";
import { useT } from "@/lib/i18n";
import type { KeywordRule, Panel, Panels as Data, TicketType } from "@/lib/types";
import { cn, hex } from "@/lib/utils";

const ACCENT = 0x56d6b4;

export function Panels({ guild, data }: { guild: string; data: Data }) {
  const t = useT();
  const fresh = (text: string) => <span className="inline-flex items-center gap-2 text-muted-foreground"><Plus aria-hidden className="size-4" />{text}</span>;
  return (
    <>
      <Title note={t("Types decide who answers and what is asked. Panels are the messages members use to open them.", "الأنواع تحدد من يرد وماذا يسأل. اللوحات هي الرسائل التي يفتح منها الأعضاء التذاكر.")}>{t("Ticket panels", "لوحات التذاكر")}</Title>
      <div className="grid gap-4">
        <SettingsForm guild={guild} form={data.form} picks={data.picks} />
        <Card title={t("Ticket types", "أنواع التذاكر")}>
          {data.types.map((type) => (
            <Fold key={type.id} summary={<><span aria-hidden className="size-2.5 rounded-full" style={{ background: hex(type.accent) }} /><span dir="auto">{type.name}</span>{!type.enabled && <span className="text-xs text-muted-foreground">{t("Disabled", "معطل")}</span>}</>}>
              <TypeForm guild={guild} data={data} type={type} />
            </Fold>
          ))}
          <Fold open={data.types.length === 0} summary={fresh(t("New ticket type", "نوع تذكرة جديد"))}><TypeForm guild={guild} data={data} /></Fold>
        </Card>
        {data.types.length > 0 && (
          <Card title={t("Keyword rules", "قواعد الكلمات")}>
            <p className="mb-2 text-sm text-muted-foreground">{t("Reacting to chat needs the Message Content intent, switched on in the Discord developer portal.", "الرد على رسائل الدردشة يحتاج تفعيل Message Content في بوابة مطوري Discord.")}</p>
            {data.rules.map((rule) => (
              <Fold key={rule.id} summary={<><span dir="auto" className="truncate">{rule.words.join(", ")}</span><span dir="auto" className="text-xs text-muted-foreground">{data.types.find((x) => x.id === rule.type_id)?.name}{!rule.enabled && ` · ${t("Disabled", "معطل")}`}</span></>}>
                <RuleForm guild={guild} data={data} rule={rule} />
              </Fold>
            ))}
            <Fold summary={fresh(t("New rule", "قاعدة جديدة"))}><RuleForm guild={guild} data={data} /></Fold>
          </Card>
        )}
        <Card title={t("Panels", "اللوحات")}>
          {data.types.length === 0 ? <Empty>{t("Create a ticket type first.", "أنشئ نوع تذكرة أولا.")}</Empty> : (
            <>
              {data.panels.map((panel) => <Fold key={panel.id} summary={<span dir="auto">{panel.title}</span>}><PanelForm guild={guild} data={data} panel={panel} /></Fold>)}
              <Fold open={data.panels.length === 0} summary={fresh(t("New panel", "لوحة جديدة"))}><PanelForm guild={guild} data={data} /></Fold>
            </>
          )}
        </Card>
      </div>
    </>
  );
}

const TABS = ["basics", "form", "team", "closing", "ratings"] as const;

function TypeForm({ guild, data, type }: { guild: string; data: Data; type?: TicketType }) {
  const t = useT();
  const [tab, setTab] = useState<(typeof TABS)[number]>("basics");
  const o = type?.options;
  const { channels, roles } = data.picks;
  const none = t("None", "بدون");
  const names = { basics: t("Basics", "الأساسيات"), form: t("Form", "النموذج"), team: t("Team", "الفريق"), closing: t("Closing", "الإغلاق"), ratings: t("Ratings", "التقييم") };
  const days = [t("Monday", "الاثنين"), t("Tuesday", "الثلاثاء"), t("Wednesday", "الأربعاء"), t("Thursday", "الخميس"), t("Friday", "الجمعة"), t("Saturday", "السبت"), t("Sunday", "الأحد")];
  // Every tab stays in the form, so saving always sends the whole type. A field that fails its check opens its tab.
  const page = (name: (typeof TABS)[number]) => ({
    role: "tabpanel", "aria-label": names[name], onInvalidCapture: () => setTab(name),
    className: cn("grid content-start gap-x-6 gap-y-4 md:grid-cols-2", tab !== name && "sr-only"), inert: tab !== name,
  });
  return (
    <ActionForm path={`/api/guilds/${guild}/actions/type.save`} hidden={type && { id: type.id }} revision={type?.revision} clears={!type} guards className="relative grid grid-cols-[minmax(0,1fr)] gap-5">
      <div className="-m-1 overflow-x-auto p-1"><HaloToggleGroup className="max-w-none" value={tab} onValueChange={(next) => setTab(next as typeof tab)} items={TABS.map((value) => ({ value, label: names[value] }))} /></div>
      <div {...page("basics")}>
        <Text name="name" label={t("Name", "الاسم")} value={type?.name} max={45} required />
        <Text name="description" label={t("Description", "الوصف")} value={type?.description} max={100} />
        <ChannelPick name="category" label={t("Channel category", "فئة القنوات")} channels={channels} types={[4]} value={type?.category || (o?.thread_channel ? "" : undefined)} none={t("None, only for threads", "بدون، للثريدات فقط")} />
        <ChannelPick name="thread_channel" label={t("Open as private threads in", "فتحها كثريدات خاصة في")} channels={channels} types={[0]} value={o?.thread_channel ?? ""} none={t("No, use channels", "لا، استخدم القنوات")} />
        <ChannelPick name="log_channel" label={t("Log channel", "قناة السجل")} channels={channels} value={type?.log_channel ?? ""} none={none} />
        <Text name="channel_name" label={t("Channel name: {number}, {user}, {type}", "اسم القناة: {number} و{user} و{type}")} value={o?.channel_name ?? "ticket-{number}"} max={60} required />
        <Color name="accent" label={t("Accent", "اللون")} value={type?.accent ?? ACCENT} />
        <div className="md:col-span-full"><Area name="welcome" label={t("Welcome message, {user} mentions the member", "رسالة الترحيب، {user} تشير إلى العضو")} value={o?.welcome} max={1000} rows={3} /></div>
        <Toggle name="enabled" label={t("Enabled", "مفعل")} on={type?.enabled ?? true} />
      </div>
      <div {...page("form")}>
        <div className="md:col-span-full"><Questions value={type?.questions ?? []} most={5} /></div>
        <NumberField name="max_open" label={t("Open tickets per member", "التذاكر المفتوحة لكل عضو")} value={type?.max_open ?? 1} min={1} max={5} />
        <NumberField name="cooldown" label={t("Cooldown, minutes", "المهلة بالدقائق")} value={type?.cooldown ?? 1} min={0} max={1440} />
      </div>
      <div {...page("team")}>
        <div className="md:col-span-full"><MultiPick name="staff_roles" label={t("Support roles", "رتب الدعم")} options={roleOptions(roles)} value={type?.staff_roles ?? []} /></div>
        <Select
          name="claim_mode" label={t("When someone claims a ticket", "عند استلام تذكرة")} value={o?.claim_mode ?? "open"}
          options={[{ value: "open", label: t("The team can still reply", "يبقى الرد متاحا للفريق") }, { value: "read", label: t("The team can only read", "يقرأ الفريق فقط") }, { value: "private", label: t("Hidden from the team", "تخفى عن الفريق") }]}
        />
        <Select
          name="utc_offset" label={t("Time zone", "المنطقة الزمنية")} value={String(o?.utc_offset ?? 0)}
          options={Array.from({ length: 53 }, (_, i) => (i - 24) * 30).map((minutes) => ({ value: String(minutes), label: `UTC${minutes < 0 ? "-" : "+"}${Math.floor(Math.abs(minutes) / 60)}:${String(Math.abs(minutes) % 60).padStart(2, "0")}` }))}
        />
        <Clock name="hours_from" label={t("Support starts, empty is always", "بداية الدعم، فارغ يعني دائما")} value={o?.hours_from} />
        <Clock name="hours_to" label={t("Support ends", "نهاية الدعم")} value={o?.hours_to} />
        <div className="md:col-span-full"><MultiPick name="days" label={t("Working days, none is every day", "أيام العمل، بلا اختيار يعني كل يوم")} options={days.map((label, i) => ({ value: String(i), label }))} value={(o?.days ?? []).map(String)} /></div>
        <Toggle name="hours_strict" label={t("Refuse new tickets outside those hours", "رفض التذاكر الجديدة خارج هذه الأوقات")} on={o?.hours_strict ?? false} />
        <Toggle name="auto_assign" label={t("Give new tickets to staff on duty, in turn", "توزيع التذاكر الجديدة على المناوبين بالدور")} on={o?.auto_assign ?? false} />
        <Toggle name="ping" label={t("Mention the support roles on new tickets", "الإشارة إلى رتب الدعم عند فتح تذكرة")} on={o?.ping ?? false} />
        <Toggle name="anonymous" label={t("Hide who sent dashboard and saved replies", "إخفاء مرسل ردود اللوحة والردود المحفوظة")} on={o?.anonymous ?? false} />
      </div>
      <div {...page("closing")}>
        <NumberField name="inactivity" label={t("Hours the member may stay silent, 0 is forever", "ساعات صمت العضو المسموحة، 0 بلا حد")} value={type?.inactivity ?? 0} min={0} max={720} />
        <NumberField name="delete_hours" label={t("Delete the channel after hours closed, 0 keeps it", "حذف القناة بعد ساعات من الإغلاق، 0 يبقيها")} value={o?.delete_hours ?? 0} min={0} max={720} />
        <NumberField name="retention" label={t("Keep transcripts, days", "مدة حفظ المحادثات بالأيام")} value={type?.retention ?? 30} min={1} max={365} />
        <span className="max-md:hidden" />
        <Toggle name="member_close" label={t("Members can close their own tickets", "يمكن للأعضاء إغلاق تذاكرهم")} on={o?.member_close ?? true} />
        <Toggle name="close_on_leave" label={t("Close when the member leaves the server", "الإغلاق عند مغادرة العضو")} on={o?.close_on_leave ?? false} />
        <Toggle name="save_transcript" label={t("Post the transcript to the log channel", "نشر نسخة المحادثة في قناة السجل")} on={o?.save_transcript ?? false} />
        <Toggle name="keep_images" label={t("Keep copies of images in transcripts", "حفظ نسخ الصور مع المحادثات")} on={o?.keep_images ?? false} />
      </div>
      <div {...page("ratings")}>
        <div className="md:col-span-full"><Toggle name="dm" label={t("Message the member on close, with rating and transcript buttons", "مراسلة العضو عند الإغلاق مع زري التقييم والنسخة")} on={o?.dm ?? true} /></div>
        <ChannelPick name="review_channel" label={t("Report ratings in", "الإبلاغ عن التقييمات في")} channels={channels} value={o?.review_channel ?? ""} none={none} />
        <Select
          name="low_rating" label={t("Which ratings to report", "التقييمات التي يبلغ عنها")} value={String(o?.low_rating ?? 2)}
          options={[1, 2, 3, 4].map((n) => ({ value: String(n), label: `${n} / 5 ${t("or lower", "أو أقل")}` })).concat({ value: "5", label: t("All of them", "كلها") })}
        />
      </div>
      <button className="btn btn-main justify-self-start">{t("Save ticket type", "حفظ نوع التذكرة")}</button>
    </ActionForm>
  );
}

function RuleForm({ guild, data, rule }: { guild: string; data: Data; rule?: KeywordRule }) {
  const t = useT();
  const act = `/api/guilds/${guild}/actions`;
  return (
    <div className="grid gap-4">
      <ActionForm path={`${act}/rule.save`} hidden={rule && { id: rule.id }} revision={rule?.revision} clears={!rule} guards className="grid gap-x-6 gap-y-4 md:grid-cols-2">
        <div className="md:col-span-full"><Area name="words" label={t("Words or phrases, separated by commas", "كلمات أو عبارات تفصلها فواصل")} value={rule?.words.join(", ")} max={1500} rows={2} required /></div>
        <Select name="type" label={t("Ticket type", "نوع التذكرة")} value={String(rule?.type_id ?? data.types[0]!.id)} options={data.types.map((x) => ({ value: String(x.id), label: x.name }))} />
        <Select
          name="action" label={t("When someone writes them in chat", "عندما يكتبها أحد في الدردشة")} value={rule?.action ?? "offer"}
          options={[{ value: "offer", label: t("Reply with an Open a ticket button", "الرد بزر فتح تذكرة") }, { value: "open", label: t("Open a ticket at once", "فتح تذكرة فورا") }, { value: "none", label: t("Do nothing", "لا شيء") }]}
        />
        <div className="md:col-span-full"><MultiPick name="channels" label={t("Only in these channels, none is everywhere", "في هذه القنوات فقط، بلا اختيار يعني الكل")} options={channelOptions(data.picks.channels, [0, 5])} value={rule?.channels ?? []} /></div>
        <Select name="priority" label={t("Priority of tickets with these words", "أولوية التذاكر التي تحويها")} value={rule?.priority == null ? "" : String(rule.priority)} none={t("Leave as it is", "دون تغيير")} options={priorities(t).map((label, i) => ({ value: String(i), label }))} />
        <Text name="tag" label={t("Tag them with", "وسمها بـ")} value={rule?.tag} max={24} />
        <Toggle name="enabled" label={t("Enabled", "مفعل")} on={rule?.enabled ?? true} />
        <button className="btn btn-main justify-self-start md:col-start-1">{t("Save rule", "احفظ القاعدة")}</button>
      </ActionForm>
      {rule && <ActionForm path={`${act}/rule.delete`} hidden={{ id: rule.id }}><button className="btn btn-bad btn-sm">{t("Delete rule", "احذف القاعدة")}</button></ActionForm>}
    </div>
  );
}

function Clock({ name, label, value }: { name: string; label: string; value?: string }) {
  return <label className="block"><span className="label">{label}</span><input type="time" name={name} defaultValue={value} className="field h-10 py-0" /></label>;
}

function PanelForm({ guild, data, panel }: { guild: string; data: Data; panel?: Panel }) {
  const t = useT();
  const [draft, setDraft] = useState({
    title: panel?.title ?? t("Support", "الدعم"),
    body: panel?.body ?? t("Choose a topic to open a private ticket.", "اختر موضوعا لفتح تذكرة خاصة."),
    accent: hex(panel?.accent ?? ACCENT),
  });
  const [start] = useState(draft);
  const set = (key: keyof typeof draft) => (value: string) => setDraft((now) => ({ ...now, [key]: value }));
  return (
    <div className="grid gap-6 lg:grid-cols-[minmax(0,1fr)_minmax(0,22rem)]">
      <ActionForm path={`/api/guilds/${guild}/actions/panel.publish`} hidden={panel && { id: panel.id }} revision={panel?.revision} guards className="grid gap-4">
        <Text name="title" label={t("Title", "العنوان")} value={start.title} max={100} required onChange={set("title")} />
        <Area name="body" label={t("Message", "الرسالة")} value={start.body} max={1500} required onChange={set("body")} />
        <MultiPick name="types" label={t("Ticket types", "أنواع التذاكر")} options={data.types.map((x) => ({ value: String(x.id), label: x.name }))} value={(panel?.types ?? data.types.map((x) => x.id)).map(String)} />
        <ChannelPick name="channel" label={t("Channel", "القناة")} channels={data.picks.channels} value={panel?.channel} />
        <Color name="accent" label={t("Accent", "اللون")} value={panel?.accent ?? ACCENT} onChange={set("accent")} />
        <Toggle name="buttons" label={t("Show a button per type instead of a menu", "زر لكل نوع بدلا من القائمة")} on={panel?.buttons ?? false} />
        <button className="btn btn-main justify-self-start"><Send aria-hidden className="flip size-4" />{t("Publish to Discord", "انشر في Discord")}</button>
      </ActionForm>
      <DiscordCard {...draft}><span className="mt-3 block rounded-lg bg-[#1e1f22] px-3 py-2 text-sm text-[#949ba4]">{t("Choose a topic", "اختر موضوعا")}</span></DiscordCard>
    </div>
  );
}
