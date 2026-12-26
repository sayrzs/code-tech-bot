"use client";

import { Plus, Send, Upload, X } from "lucide-react";
import { useState } from "react";
import { ActionForm } from "@/components/action";
import { Card, Empty, Fold, Person, Status, Time } from "@/components/bits";
import { Area, channelOptions, MultiPick, NumberField, roleOptions, Select, Text, Toggle } from "@/components/fields";
import { DiscordCard, SettingsForm } from "@/components/settings-form";
import { Title } from "@/components/shell";
import { HaloToggleGroup } from "@/components/ui/halo-toggle-group";
import { useT } from "@/lib/i18n";
import type { Giveaways as GiveawaysData, Levels as LevelsData, RolePanel, Roles as RolesData, Single, Suggestions as SuggestionsData } from "@/lib/types";

const fresh = (text: string) => <span className="inline-flex items-center gap-2 text-muted-foreground"><Plus aria-hidden className="size-4" />{text}</span>;

export function Welcome({ guild, data }: { guild: string; data: Single }) {
  const t = useT();
  return (
    <>
      <Title
        note={t("{user}, {server} and {count} are replaced when a card is sent.", "تستبدل {user} و {server} و {count} عند الإرسال.")}
        action={<ActionForm path={`/api/guilds/${guild}/actions/welcome.test`}><button className="btn"><Send aria-hidden className="flip size-4" />{t("Send a test to the welcome channel", "أرسل تجربة إلى قناة الترحيب")}</button></ActionForm>}
      >
        {t("Welcome", "الترحيب")}
      </Title>
      <SettingsForm guild={guild} {...data} preview={{ title: "join_title", body: "join_message", accent: "accent" }} />
    </>
  );
}

export function Verification({ guild, data }: { guild: string; data: Single }) {
  const t = useT();
  return (
    <>
      <Title
        note={t("Save first. Publishing uses the saved settings.", "احفظ أولا. يستخدم النشر الإعدادات المحفوظة.")}
        action={<ActionForm path={`/api/guilds/${guild}/actions/verification.publish`}><button className="btn btn-main"><Send aria-hidden className="flip size-4" />{t("Publish the message", "انشر الرسالة")}</button></ActionForm>}
      >
        {t("Verification", "التحقق")}
      </Title>
      <SettingsForm guild={guild} {...data} preview={{ title: "title", body: "message", accent: "accent" }} />
    </>
  );
}

export function Roles({ guild, data }: { guild: string; data: RolesData }) {
  const t = useT();
  return (
    <>
      <Title>{t("Roles", "الرتب")}</Title>
      <div className="grid gap-4">
        <SettingsForm guild={guild} form={data.form} picks={data.picks} />
        <Card title={t("Self-assignable role panels", "لوحات الرتب الاختيارية")}>
          {data.panels.map((panel) => <Fold key={panel.id} summary={<span dir="auto">{panel.title}</span>}><RolePanelForm guild={guild} data={data} panel={panel} /></Fold>)}
          <Fold open={data.panels.length === 0} summary={fresh(t("New panel", "لوحة جديدة"))}><RolePanelForm guild={guild} data={data} /></Fold>
        </Card>
      </div>
    </>
  );
}

function RolePanelForm({ guild, data, panel }: { guild: string; data: RolesData; panel?: RolePanel }) {
  const t = useT();
  const [title, setTitle] = useState(panel?.title ?? t("Pick your roles", "اختر رتبك"));
  const [body, setBody] = useState(panel?.body ?? "");
  const [start] = useState({ title, body });
  return (
    <div className="grid gap-6 lg:grid-cols-[minmax(0,1fr)_minmax(0,22rem)]">
      <ActionForm path={`/api/guilds/${guild}/actions/rolepanel.publish`} hidden={panel && { id: panel.id }} revision={panel?.revision} guards className="grid gap-4">
        <Text name="title" label={t("Title", "العنوان")} value={start.title} max={100} required onChange={setTitle} />
        <Area name="body" label={t("Message", "الرسالة")} value={start.body} max={1500} rows={3} onChange={setBody} />
        <MultiPick name="roles" label={t("Roles members can pick", "الرتب المتاحة")} options={roleOptions(data.picks.roles)} value={panel?.roles ?? []} />
        <Toggle name="multiple" label={t("Allow more than one", "السماح بأكثر من رتبة")} on={panel?.multiple ?? true} />
        <Select name="channel" label={t("Channel", "القناة")} options={channelOptions(data.picks.channels, [0, 5])} value={panel?.channel} />
        <button className="btn btn-main justify-self-start"><Send aria-hidden className="flip size-4" />{t("Publish to Discord", "انشر في Discord")}</button>
      </ActionForm>
      <DiscordCard title={title} body={body} accent="#56d6b4" />
    </div>
  );
}

export function Levels({ guild, data }: { guild: string; data: LevelsData }) {
  const t = useT();
  const act = `/api/guilds/${guild}/actions`;
  const [board, setBoard] = useState<"top" | "weekly">("top");
  const list = data[board];
  const most = Math.max(1, ...list.map((x) => x.xp));
  const role = (id: string) => data.picks.roles.find((r) => r.id === id)?.name ?? id;
  const remove = <button aria-label={t("Remove", "إزالة")} className="btn btn-ghost btn-sm px-2"><X className="size-4" /></button>;
  return (
    <>
      <Title>{t("Levels and rewards", "المستويات والمكافآت")}</Title>
      <div className="grid items-start gap-4 lg:grid-cols-2">
        <Card title={t("Rank card", "بطاقة الرتبة")}>
          {/* Drawn by the service from the saved settings; the revision reloads it after a save. */}
          {/* eslint-disable-next-line @next/next/no-img-element */}
          <img src={`/api/guilds/${guild}/levels/preview.png?r=${data.form.revision}`} alt={t("Your rank card with the saved settings", "بطاقة رتبتك بالإعدادات المحفوظة")} width={900} height={280} className="h-auto w-full rounded-xl" />
          <ActionForm path={`/api/guilds/${guild}/background`} upload clears className="mt-4 flex flex-wrap items-center gap-3">
            <input type="file" name="image" accept="image/png,image/jpeg" required aria-label={t("Background image", "صورة الخلفية")} className="min-w-0 flex-1 text-sm text-muted-foreground file:me-3 file:rounded-lg file:border-0 file:bg-muted file:px-3 file:py-2 file:text-foreground" />
            <button className="btn"><Upload aria-hidden className="size-4" />{t("Upload", "رفع")}</button>
            <p className="w-full text-xs text-muted-foreground">{t("PNG or JPEG up to 1 MB. Set the background setting to Custom to use it.", "PNG أو JPEG حتى 1 ميغابايت. اختر مخصص في إعداد الخلفية لاستخدامها.")}</p>
          </ActionForm>
        </Card>
        <Card title={t("Leaderboard", "المتصدرون")} action={<HaloToggleGroup value={board} onValueChange={(next) => setBoard(next as typeof board)} items={[{ value: "top", label: t("All time", "الكل") }, { value: "weekly", label: t("This week", "هذا الأسبوع") }]} />}>
          {list.length === 0 && <Empty>{t("No activity yet.", "لا نشاط بعد.")}</Empty>}
          <ol className="grid gap-1">
            {list.map((x, i) => (
              <li key={x.user} className="relative flex h-10 items-center gap-3 overflow-hidden rounded-xl px-3 text-sm">
                <span aria-hidden className="absolute inset-y-0 start-0 rounded-xl bg-brand/10 transition-[width] duration-500" style={{ width: `${(x.xp / most) * 100}%` }} />
                <span className="relative w-4 text-muted-foreground tabular-nums">{i + 1}</span><span className="relative flex-1"><Person id={x.user} names={data.names} /></span><span className="relative tabular-nums">{x.xp} XP</span>
              </li>
            ))}
          </ol>
        </Card>
        <div className="lg:col-span-full"><SettingsForm guild={guild} form={data.form} picks={data.picks} /></div>
        <Card title={t("Level rewards", "مكافآت المستويات")}>
          <ul className="divide-y">
            {data.rewards.map((r) => <li key={r.role} className="flex items-center gap-3 py-2 text-sm"><span className="w-20 text-muted-foreground tabular-nums">{t("Level", "المستوى")} {r.level}</span><span className="flex-1">{"\u200e@"}{role(r.role)}</span><ActionForm path={`${act}/reward.remove`} hidden={{ role: r.role }}>{remove}</ActionForm></li>)}
          </ul>
          <ActionForm path={`${act}/reward.set`} clears className="mt-3 grid grid-cols-[1fr_6rem_auto] items-end gap-3">
            <Select name="role" label={t("Role", "الرتبة")} options={roleOptions(data.picks.roles)} />
            <NumberField name="level" label={t("Level", "المستوى")} min={1} max={500} />
            <button className="btn">{t("Add", "أضف")}</button>
          </ActionForm>
        </Card>
        <Card title={t("Badges", "الأوسمة")}>
          <ul className="divide-y">
            {data.badges.map((b) => (
              <li key={b.id} className="flex items-center gap-3 py-2 text-sm">
                <span className="min-w-0 flex-1"><b dir="auto" className="font-medium">{b.name}</b> <span dir="auto" className="text-muted-foreground">{b.description}</span></span>
                <span className="text-xs text-muted-foreground tabular-nums">{b.metric === "level" ? t("Level", "المستوى") : t("Messages", "الرسائل")} {b.threshold}</span>
                <ActionForm path={`${act}/badge.remove`} hidden={{ id: b.id }}>{remove}</ActionForm>
              </li>
            ))}
          </ul>
          <Fold summary={fresh(t("New badge", "وسام جديد"))}>
            <ActionForm path={`${act}/badge.add`} clears className="grid gap-3 sm:grid-cols-2">
              <Text name="name" label={t("Name", "الاسم")} max={24} required />
              <Text name="description" label={t("Description", "الوصف")} max={100} />
              <Select name="metric" label={t("Earned by", "المقياس")} value="level" options={[{ value: "level", label: t("Level", "المستوى") }, { value: "messages", label: t("Messages", "الرسائل") }]} />
              <NumberField name="threshold" label={t("Threshold", "الحد")} min={1} />
              <button className="btn justify-self-start">{t("Add badge", "أضف وساما")}</button>
            </ActionForm>
          </Fold>
        </Card>
      </div>
    </>
  );
}

export function Giveaways({ guild, data, query }: { guild: string; data: GiveawaysData; query: Record<string, string> }) {
  const t = useT();
  const act = (name: string) => `/api/guilds/${guild}/actions/giveaway.${name}`;
  return (
    <>
      <Title>{t("Giveaways", "السحوبات")}</Title>
      <div className="grid gap-4">
        <section key={query.new} className="panel animate-rise px-5 py-2">
          <Fold open={query.new === "1" || data.list.length === 0} summary={fresh(t("New giveaway", "سحب جديد"))}>
            <ActionForm path={act("create")} clears className="grid gap-x-6 gap-y-4 md:grid-cols-2">
              <Text name="prize" label={t("Prize", "الجائزة")} max={200} required />
              <Select name="channel" label={t("Channel", "القناة")} options={channelOptions(data.picks.channels, [0, 5])} />
              <NumberField name="winners" label={t("Winners", "عدد الفائزين")} value={1} min={1} max={20} />
              <NumberField name="minutes" label={t("Length, minutes", "المدة بالدقائق")} value={1440} min={1} />
              <Select name="role" label={t("Required role", "الرتبة المطلوبة")} options={roleOptions(data.picks.roles)} none={t("None", "بدون")} />
              <button className="btn btn-main self-end justify-self-start">{t("Start giveaway", "ابدأ السحب")}</button>
            </ActionForm>
          </Fold>
        </section>
        {data.list.length > 0 && (
          <Card title={t("All giveaways", "كل السحوبات")}>
            <ul className="-my-3 divide-y">
              {data.list.map((g) => (
                <li key={g.id} className="flex flex-wrap items-center gap-x-4 gap-y-2 py-3 text-sm">
                  <b dir="auto" className="font-medium">{g.prize}</b><Status value={g.status} />
                  <span className="text-muted-foreground tabular-nums">{g.entries} {t("entries", "مشاركة")}</span><Time at={g.ends_at} relative />
                  {g.drawn.length > 0 && <span dir="auto" className="text-muted-foreground">{t("Winners", "الفائزون")}: {g.drawn.join(", ")}</span>}
                  <span className="ms-auto flex gap-2">
                    {g.status === "running" && <><ActionForm path={act("end")} hidden={{ id: g.id }}><button className="btn btn-sm">{t("End now", "إنهاء الآن")}</button></ActionForm><ActionForm path={act("cancel")} hidden={{ id: g.id }}><button className="btn btn-bad btn-sm">{t("Cancel", "إلغاء")}</button></ActionForm></>}
                    {g.status === "ended" && <ActionForm path={act("reroll")} hidden={{ id: g.id }}><button className="btn btn-sm">{t("Reroll", "إعادة السحب")}</button></ActionForm>}
                  </span>
                </li>
              ))}
            </ul>
          </Card>
        )}
        <SettingsForm guild={guild} form={data.form} picks={data.picks} />
      </div>
    </>
  );
}

export function Suggestions({ guild, data }: { guild: string; data: SuggestionsData }) {
  const t = useT();
  const options = [{ value: "approved", label: t("Approved", "مقبول") }, { value: "implemented", label: t("Implemented", "منفذ") }, { value: "rejected", label: t("Rejected", "مرفوض") }];
  return (
    <>
      <Title>{t("Suggestions", "الاقتراحات")}</Title>
      <div className="grid gap-4">
        <Card>
          {data.list.length === 0 && <Empty>{t("No suggestions yet. Members send them with /suggest.", "لا اقتراحات بعد. يرسلها الأعضاء عبر /suggest.")}</Empty>}
          {data.list.map((s) => (
            <Fold key={s.id} summary={<><span className="text-muted-foreground tabular-nums">#{s.number}</span><span dir="auto" className="min-w-0 flex-1 truncate">{s.body}</span><span dir="ltr" className="text-xs text-muted-foreground tabular-nums">+{s.up} / -{s.down}</span><Status value={s.status} /></>}>
              <p dir="auto" className="mb-3 text-sm whitespace-pre-line">{s.body}</p>
              <div className="mb-4 text-sm"><Person id={s.author} names={data.names} /></div>
              <ActionForm path={`/api/guilds/${guild}/actions/suggestion.decide`} hidden={{ id: s.id }} className="grid items-end gap-4 sm:grid-cols-[12rem_1fr_auto]">
                <Select name="status" label={t("Decision", "القرار")} options={options} value={options.some((o) => o.value === s.status) ? s.status : "approved"} />
                <label><span className="label">{t("Note", "ملاحظة")}</span><input name="note" defaultValue={s.note} maxLength={500} className="field h-10" /></label>
                <button className="btn btn-main">{t("Save decision", "حفظ القرار")}</button>
              </ActionForm>
            </Fold>
          ))}
        </Card>
        <SettingsForm guild={guild} form={data.form} picks={data.picks} />
      </div>
    </>
  );
}
