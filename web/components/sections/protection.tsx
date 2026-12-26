"use client";

import { FlaskConical } from "lucide-react";
import { useState } from "react";
import { ActionForm } from "@/components/action";
import { Card, Empty, Fold, Person, Problems, Table, Time } from "@/components/bits";
import { Area, Confirm, MultiPick, NumberField, roleOptions, Select, Text } from "@/components/fields";
import { ChannelPick } from "@/components/pickers";
import { SettingsForm } from "@/components/settings-form";
import { Title } from "@/components/shell";
import { StatusTag } from "@/components/ui/status-tag";
import { useT } from "@/lib/i18n";
import type { Automod as AutomodData, Protection as Data, Single } from "@/lib/types";

export function Protection({ guild, data }: { guild: string; data: Data }) {
  const t = useT();
  return (
    <>
      <Title
        note={t("The simulation writes a marked test incident. No member is affected.", "تسجل المحاكاة حادثة تجريبية دون التأثير على أي عضو.")}
        action={<ActionForm path={`/api/guilds/${guild}/actions/protection.simulate`}><button className="btn"><FlaskConical aria-hidden className="size-4 text-brand" />{t("Run a safe simulation", "تشغيل محاكاة آمنة")}</button></ActionForm>}
      >
        {t("Protection", "الحماية")}
      </Title>
      <div className="grid gap-4">
        {data.problems.length > 0 && <Card title={t("Permissions to fix", "صلاحيات تحتاج إصلاحا")}><Problems list={data.problems} /></Card>}
        <SettingsForm guild={guild} form={data.form} picks={data.picks} />
        <Card title={t("Protection log", "سجل الحماية")}>
          {data.incidents.length === 0 ? <Empty>{t("No incidents recorded.", "لا توجد حوادث.")}</Empty> : (
            <Table head={[t("Date", "التاريخ"), t("Type", "النوع"), t("Actor", "المنفذ"), t("Detail", "التفاصيل"), t("Response", "الاستجابة")]}>
              {data.incidents.map((i, n) => (
                <tr key={n}><td><Time at={i.at} /></td><td className="whitespace-nowrap">{i.kind}</td><td><Person id={i.actor} names={data.names} /></td><td dir="auto" className="min-w-48">{i.detail}</td>
                  <td className="whitespace-nowrap">{i.response} {i.simulated && <span className="ms-1 rounded-md bg-foreground/8 px-1.5 py-0.5 text-xs text-muted-foreground">{t("Simulated", "محاكاة")}</span>}</td></tr>
              ))}
            </Table>
          )}
        </Card>
      </div>
    </>
  );
}

export function Automod({ guild, data }: { guild: string; data: AutomodData }) {
  const t = useT();
  const [trigger, setTrigger] = useState("keyword");
  const act = `/api/guilds/${guild}/actions`;
  const states = { on: { label: t("On", "مفعلة"), tone: "green" as const }, off: { label: t("Off", "معطلة"), tone: "neutral" as const } };
  return (
    <>
      <Title note={t("These rules run inside Discord, even when the bot is offline.", "تعمل هذه القواعد داخل Discord حتى عند توقف البوت.")}>AutoMod</Title>
      <div className="grid items-start gap-4 lg:grid-cols-2">
        <Card title={t("Rules on this server", "قواعد الخادم")}>
          {data.rules.length === 0 && <Empty>{t("No AutoMod rules yet.", "لا توجد قواعد بعد.")}</Empty>}
          {data.rules.map((rule) => (
            <Fold key={rule.id} summary={<><span dir="auto">{rule.name}</span><StatusTag state={rule.enabled ? "on" : "off"} states={states} /></>}>
              {rule.ours ? (
                <div className="grid gap-4">
                  <ActionForm path={`${act}/automod.toggle`} hidden={{ rule: rule.id, enabled: String(!rule.enabled) }}><button className="btn btn-sm">{rule.enabled ? t("Turn off", "تعطيل") : t("Turn on", "تفعيل")}</button></ActionForm>
                  <ActionForm path={`${act}/automod.delete`} hidden={{ rule: rule.id }} className="grid justify-items-start gap-3"><Confirm /><button className="btn btn-bad btn-sm">{t("Delete", "حذف")}</button></ActionForm>
                </div>
              ) : <p className="text-sm text-muted-foreground">{t("Managed outside this bot", "تدار خارج هذا البوت")}</p>}
            </Fold>
          ))}
        </Card>
        <Card title={t("New rule", "قاعدة جديدة")}>
          <ActionForm path={`${act}/automod.create`} clears className="grid gap-4">
            <Text name="name" label={t("Name", "الاسم")} max={100} required />
            <Select name="trigger" label={t("Trigger", "المشغل")} value="keyword" onChange={setTrigger} options={[{ value: "keyword", label: t("Blocked words", "كلمات محظورة") }, { value: "mention", label: t("Mention spam", "إغراق الإشارات") }, { value: "spam", label: t("Spam content", "محتوى مزعج") }]} />
            {trigger === "keyword" && <Area name="words" label={t("Blocked words, one per line", "الكلمات المحظورة، كلمة في كل سطر")} required />}
            {trigger === "mention" && <NumberField name="limit" label={t("Mention limit", "حد الإشارات")} value={5} min={1} max={50} />}
            <ChannelPick name="alert_channel" label={t("Alert channel", "قناة التنبيه")} channels={data.picks.channels} none={t("None", "بدون")} />
            <MultiPick name="exempt_roles" label={t("Exempt roles", "رتب مستثناة")} options={roleOptions(data.picks.roles)} value={[]} />
            <button className="btn btn-main justify-self-start">{t("Create rule", "أنشئ القاعدة")}</button>
          </ActionForm>
        </Card>
      </div>
    </>
  );
}

export function Logging({ guild, data }: { guild: string; data: Single }) {
  const t = useT();
  return <><Title>{t("Logging", "السجلات")}</Title><SettingsForm guild={guild} {...data} /></>;
}
