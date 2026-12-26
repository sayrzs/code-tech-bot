"use client";

import { Card, Empty, Fold, Person, Time } from "@/components/bits";
import { SettingsForm } from "@/components/settings-form";
import { Title } from "@/components/shell";
import { useT } from "@/lib/i18n";
import type { General as GeneralData, History as HistoryData } from "@/lib/types";

export function General({ guild, data }: { guild: string; data: GeneralData }) {
  const t = useT();
  return (
    <>
      <Title>{t("General", "عام")}</Title>
      <div className="grid gap-4">
        {data.forms.map((form) => <SettingsForm key={form.module} guild={guild} form={form} picks={data.picks} preview={form.module === "guide" ? { title: "title", body: "body", accent: "accent" } : undefined} />)}
      </div>
    </>
  );
}

export function History({ data }: { data: HistoryData }) {
  const t = useT();
  return (
    <>
      <Title>{t("Change history", "سجل التغييرات")}</Title>
      <Card>
        {data.list.length === 0 && <Empty>{t("No changes recorded yet.", "لا تغييرات بعد.")}</Empty>}
        {data.list.map((x, i) => (
          <Fold key={i} summary={<><b className="font-medium">{x.module}</b><span className="text-muted-foreground tabular-nums">{t("revision", "مراجعة")} {x.revision}</span><Person id={x.actor} names={data.names} /><Time at={x.at} relative /></>}>
            <dl dir="ltr" className="grid gap-2 font-mono text-xs">
              {x.changes.map((c) => (
                <div key={c.field} className="grid gap-1 rounded-xl bg-foreground/[0.04] p-3 sm:grid-cols-[10rem_1fr]">
                  <dt className="text-muted-foreground">{c.field}</dt>
                  <dd className="wrap-anywhere"><del className="text-bad/80 no-underline">{JSON.stringify(c.before) ?? "null"}</del><br /><ins className="text-brand no-underline">{JSON.stringify(c.after)}</ins></dd>
                </div>
              ))}
            </dl>
          </Fold>
        ))}
      </Card>
    </>
  );
}
