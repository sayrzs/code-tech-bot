"use client";

import { useState } from "react";
import { ActionForm } from "@/components/action";
import { SettingField } from "@/components/fields";
import { useT } from "@/lib/i18n";
import type { Form, Picks } from "@/lib/types";
import { hex } from "@/lib/utils";

/** The card roughly as Discord will show it. */
export function DiscordCard({ title, body, accent, children }: { title: string; body: string; accent: string; children?: React.ReactNode }) {
  const t = useT();
  return (
    <aside className="self-start lg:sticky lg:top-20" aria-label={t("Preview", "معاينة")}>
      <p className="label">{t("Preview in Discord", "المعاينة في Discord")}</p>
      <div className="rounded-2xl bg-[#313338] p-4 text-[#dbdee1]">
        <div className="rounded-lg border-s-4 bg-[#2b2d31] p-4 transition-colors duration-300" style={{ borderInlineStartColor: accent }}>
          <strong dir="auto" className="block text-base text-white wrap-break-word">{title}</strong>
          <p dir="auto" className="mt-1.5 text-sm whitespace-pre-line wrap-break-word">{body}</p>
          {children}
        </div>
      </div>
    </aside>
  );
}

export type PreviewKeys = { title: string; body: string; accent: string };

export function SettingsForm({ guild, form, picks, preview }: { guild: string; form: Form; picks: Picks; preview?: PreviewKeys }) {
  const t = useT();
  const start = Object.fromEntries(form.fields.map((f) => [f.key, f.kind === "color" ? hex(f.value) : String(f.value)]));
  const [draft, setDraft] = useState(start);
  const toggles = form.fields.filter((f) => f.kind === "toggle");
  const rest = form.fields.filter((f) => f.kind !== "toggle");
  const update = (key: string, value: string) => setDraft((now) => ({ ...now, [key]: value }));

  return (
    <section className="panel animate-rise">
      <h2 className="border-b px-5 py-4 font-medium">{form.title}</h2>
      <div className={preview ? "grid gap-6 p-5 lg:grid-cols-[minmax(0,1fr)_minmax(0,22rem)]" : "p-5"}>
        <ActionForm path={`/api/guilds/${guild}/settings/${form.module}`} revision={form.revision} guards className="grid gap-5">
          {toggles.length > 0 && (
            <div className={`grid gap-x-10 gap-y-1 rounded-xl bg-white/[0.02] px-4 py-2 ${toggles.length > 1 ? "md:grid-cols-2" : ""}`}>
              {toggles.map((field) => <SettingField key={field.key} field={field} picks={picks} onChange={update} />)}
            </div>
          )}
          <div className={preview ? "grid gap-4" : "grid gap-x-6 gap-y-4 md:grid-cols-2"}>
            {rest.map((field) => (
              <div key={field.key} className={["para", "roles", "channels", "users"].includes(field.kind) ? "md:col-span-full" : ""}>
                <SettingField field={field} picks={picks} onChange={update} />
              </div>
            ))}
          </div>
          <div className="sticky bottom-3 flex items-center gap-4 rounded-2xl border bg-raised/90 p-2.5 backdrop-blur">
            <button className="btn btn-main">{t("Save changes", "حفظ التغييرات")}</button>
            <span className="text-xs text-muted-foreground tabular-nums">{t("Revision", "المراجعة")} {form.revision}</span>
          </div>
        </ActionForm>
        {preview && <DiscordCard title={draft[preview.title] ?? ""} body={draft[preview.body] ?? ""} accent={draft[preview.accent] ?? ""} />}
      </div>
    </section>
  );
}
