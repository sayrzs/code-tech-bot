"use client";

import { Plus, Send } from "lucide-react";
import { useState } from "react";
import { ActionForm } from "@/components/action";
import { Card, Empty, Fold } from "@/components/bits";
import { Area, channelOptions, Color, MultiPick, NumberField, roleOptions, Select, Text, Toggle } from "@/components/fields";
import { DiscordCard, SettingsForm } from "@/components/settings-form";
import { Title } from "@/components/shell";
import { useT } from "@/lib/i18n";
import type { Panel, Panels as Data, TicketType } from "@/lib/types";
import { hex } from "@/lib/utils";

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

function TypeForm({ guild, data, type }: { guild: string; data: Data; type?: TicketType }) {
  const t = useT();
  return (
    <ActionForm path={`/api/guilds/${guild}/actions/type.save`} hidden={type && { id: type.id }} revision={type?.revision} clears={!type} guards className="grid gap-x-6 gap-y-4 md:grid-cols-2">
      <Text name="name" label={t("Name", "الاسم")} value={type?.name} max={45} required />
      <Text name="description" label={t("Description", "الوصف")} value={type?.description} max={100} />
      <Select name="category" label={t("Channel category", "فئة القنوات")} options={channelOptions(data.picks.channels, [4])} value={type?.category} />
      <Select name="log_channel" label={t("Log channel", "قناة السجل")} options={channelOptions(data.picks.channels, [0, 5])} value={type?.log_channel ?? ""} none={t("None", "بدون")} />
      <div className="md:col-span-full"><MultiPick name="staff_roles" label={t("Support roles", "رتب الدعم")} options={roleOptions(data.picks.roles)} value={type?.staff_roles ?? []} /></div>
      <div className="md:col-span-full"><Area name="questions" label={t("Intake questions, one per line, up to 5", "أسئلة الاستقبال، سؤال في كل سطر، حتى 5")} value={type?.questions.join("\n")} /></div>
      <NumberField name="max_open" label={t("Open tickets per member", "التذاكر المفتوحة لكل عضو")} value={type?.max_open ?? 1} min={1} max={5} />
      <NumberField name="cooldown" label={t("Cooldown, minutes", "المهلة بالدقائق")} value={type?.cooldown ?? 1} min={0} max={1440} />
      <NumberField name="inactivity" label={t("Close after idle hours, 0 is never", "الإغلاق بعد ساعات خمول، 0 بلا إغلاق")} value={type?.inactivity ?? 0} min={0} max={720} />
      <NumberField name="retention" label={t("Keep transcripts, days", "مدة حفظ المحادثات بالأيام")} value={type?.retention ?? 30} min={1} max={365} />
      <Color name="accent" label={t("Accent", "اللون")} value={type?.accent ?? ACCENT} />
      <Toggle name="enabled" label={t("Enabled", "مفعل")} on={type?.enabled ?? true} />
      <button className="btn btn-main justify-self-start">{t("Save ticket type", "حفظ نوع التذكرة")}</button>
    </ActionForm>
  );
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
        <Select name="channel" label={t("Channel", "القناة")} options={channelOptions(data.picks.channels, [0, 5])} value={panel?.channel} />
        <Color name="accent" label={t("Accent", "اللون")} value={panel?.accent ?? ACCENT} onChange={set("accent")} />
        <button className="btn btn-main justify-self-start"><Send aria-hidden className="flip size-4" />{t("Publish to Discord", "انشر في Discord")}</button>
      </ActionForm>
      <DiscordCard {...draft}><span className="mt-3 block rounded-lg bg-[#1e1f22] px-3 py-2 text-sm text-[#949ba4]">{t("Choose a topic", "اختر موضوعا")}</span></DiscordCard>
    </div>
  );
}
