"use client";

import { Check, Plus, Send, X } from "lucide-react";
import { useState } from "react";
import { ActionForm } from "@/components/action";
import { Card, Empty, Fold, Person, Status, Time } from "@/components/bits";
import { Area, Color, Confirm, MultiPick, NumberField, roleOptions, Text, Toggle } from "@/components/fields";
import { ChannelPick, RolePick } from "@/components/pickers";
import { Questions } from "@/components/questions";
import { DiscordCard } from "@/components/settings-form";
import { Title } from "@/components/shell";
import { useT } from "@/lib/i18n";
import type { ApplicationForm, Applications as Data } from "@/lib/types";
import { hex } from "@/lib/utils";

const ACCENT = 0x5b7cfa;

export function Applications({ guild, data }: { guild: string; data: Data }) {
  const t = useT();
  const title = (id: number) => data.forms.find((form) => form.id === id)?.title;
  return (
    <>
      <Title note={t("Members apply from a button or with /apply. Reviewers accept or deny here or in Discord.", "يقدم الأعضاء من زر أو عبر /apply. ويقبل المراجعون أو يرفضون هنا أو في Discord.")}>{t("Applications", "طلبات التقديم")}</Title>
      <div className="grid gap-4">
        <Card title={t("Received", "الواردة")}>
          {data.list.length === 0 && <Empty>{t("No applications yet.", "لا طلبات بعد.")}</Empty>}
          {data.list.map((a) => (
            <Fold key={a.id} summary={<><Person id={a.user} names={data.names} /><span dir="auto" className="text-muted-foreground">{title(a.form)}</span><Status value={a.status} /><Time at={a.at} relative /></>}>
              <dl className="grid gap-3 text-sm">
                {a.answers.map(([question, answer], i) => <div key={i}><dt dir="auto" className="text-muted-foreground">{question}</dt><dd dir="auto" className="mt-0.5 whitespace-pre-line wrap-anywhere">{answer || "-"}</dd></div>)}
                {a.decision && <div><dt className="text-muted-foreground">{t("Message sent", "الرسالة المرسلة")}</dt><dd dir="auto" className="mt-0.5">{a.decision}</dd></div>}
              </dl>
              {a.status === "open" && <Decide guild={guild} id={a.id} />}
            </Fold>
          ))}
        </Card>
        <Card title={t("Forms", "النماذج")}>
          {data.forms.map((form) => (
            <Fold key={form.id} summary={<><span aria-hidden className="size-2.5 rounded-full" style={{ background: hex(form.accent) }} /><span dir="auto">{form.title}</span>{!form.enabled && <span className="text-xs text-muted-foreground">{t("Closed", "مغلق")}</span>}</>}>
              <Editor guild={guild} data={data} form={form} />
            </Fold>
          ))}
          <Fold open={data.forms.length === 0} summary={<span className="inline-flex items-center gap-2 text-muted-foreground"><Plus aria-hidden className="size-4" />{t("New form", "نموذج جديد")}</span>}><Editor guild={guild} data={data} /></Fold>
        </Card>
      </div>
    </>
  );
}

function Decide({ guild, id }: { guild: string; id: number }) {
  const t = useT();
  const [accept, setAccept] = useState(true);
  return (
    <ActionForm path={`/api/guilds/${guild}/actions/application.${accept ? "accept" : "deny"}`} hidden={{ id }} className="mt-5 flex flex-wrap items-end gap-2">
      <label className="min-w-52 flex-1"><span className="label">{t("Message to the applicant (optional)", "رسالة لمقدم الطلب (اختياري)")}</span><input name="note" maxLength={1000} dir="auto" className="field h-10" /></label>
      <button className="btn btn-main" onClick={() => setAccept(true)}><Check aria-hidden className="size-4" />{t("Accept", "قبول")}</button>
      <button className="btn btn-bad" onClick={() => setAccept(false)}><X aria-hidden className="size-4" />{t("Deny", "رفض")}</button>
    </ActionForm>
  );
}

function Editor({ guild, data, form }: { guild: string; data: Data; form?: ApplicationForm }) {
  const t = useT();
  const [draft, setDraft] = useState({ title: form?.title ?? t("Staff application", "طلب انضمام للطاقم"), body: form?.description ?? t("Tell us about yourself.", "حدثنا عن نفسك."), accent: hex(form?.accent ?? ACCENT) });
  const [start] = useState(draft);
  const set = (key: keyof typeof draft) => (value: string) => setDraft((now) => ({ ...now, [key]: value }));
  return (
    <div className="grid gap-6 lg:grid-cols-[minmax(0,1fr)_minmax(0,20rem)]">
      <div>
        <ActionForm path={`/api/guilds/${guild}/actions/form.save`} hidden={form && { id: form.id }} revision={form?.revision} clears={!form} guards className="grid gap-4">
          <Text name="title" label={t("Title", "العنوان")} value={start.title} max={100} required onChange={set("title")} />
          <Area name="description" label={t("Description", "الوصف")} value={start.body} max={1500} rows={3} onChange={set("body")} />
          <Questions value={form?.questions ?? []} most={15} />
          <div className="grid gap-4 sm:grid-cols-2">
            <ChannelPick name="channel" label={t("Post the Apply button in", "انشر زر التقديم في")} channels={data.picks.channels} value={form?.channel} />
            <ChannelPick name="review_channel" label={t("Send answers to", "أرسل الإجابات إلى")} channels={data.picks.channels} value={form?.review_channel} />
            <RolePick name="accept_role" label={t("Role given when accepted", "الرتبة عند القبول")} roles={data.picks.roles} value={form?.accept_role ?? ""} none={t("None", "بدون")} />
            <NumberField name="cooldown_days" label={t("Days before applying again", "أيام قبل التقديم مجددا")} value={form?.cooldown_days ?? 7} min={0} max={365} />
          </div>
          <MultiPick name="reviewer_roles" label={t("Reviewer roles", "رتب المراجعين")} options={roleOptions(data.picks.roles)} value={form?.reviewer_roles ?? []} />
          <Color name="accent" label={t("Accent", "اللون")} value={form?.accent ?? ACCENT} onChange={set("accent")} />
          <Toggle name="enabled" label={t("Accepting applications", "استقبال الطلبات")} on={form?.enabled ?? true} />
          <button className="btn btn-main justify-self-start"><Send aria-hidden className="flip size-4" />{t("Save and publish", "احفظ وانشر")}</button>
        </ActionForm>
        {form && (
          <Fold summary={<span className="text-muted-foreground">{t("Delete this form and its applications", "حذف النموذج وطلباته")}</span>}>
            <ActionForm path={`/api/guilds/${guild}/actions/form.delete`} hidden={{ id: form.id }} className="grid justify-items-start gap-3"><Confirm /><button className="btn btn-bad btn-sm">{t("Delete", "حذف")}</button></ActionForm>
          </Fold>
        )}
      </div>
      <DiscordCard {...draft}><span className="mt-3 inline-block rounded-lg bg-[#248046] px-4 py-2 text-sm font-medium text-white">{t("Apply", "قدم الآن")}</span></DiscordCard>
    </div>
  );
}
