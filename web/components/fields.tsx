"use client";

import { Check, Search } from "lucide-react";
import { useState } from "react";
import { ChannelPick, RolePick } from "@/components/pickers";
import { FloatingLabelInput } from "@/components/ui/floating-label";
import { useT } from "@/lib/i18n";
import type { Channel, Field, Picks, Role } from "@/lib/types";
import { cn, hex } from "@/lib/utils";

export function Text(props: {
  name: string; label: string; value?: string | number; max?: number; required?: boolean; hint?: string; type?: "search"; numeric?: boolean;
  onChange?: (value: string) => void;
}) {
  return (
    <FloatingLabelInput
      name={props.name} label={props.label} defaultValue={props.value === undefined ? undefined : String(props.value)} type={props.type}
      maxLength={props.max} required={props.required} hint={props.hint} inputMode={props.numeric ? "numeric" : undefined} onChange={props.onChange}
    />
  );
}

/** A number the browser checks against the same limits the server does. */
export function NumberField({ name, label, value, min, max }: { name: string; label: string; value?: number; min: number; max?: number }) {
  return (
    <label className="block">
      <span className="label">{label}</span>
      <input className="field h-10" type="number" name={name} defaultValue={value} min={min} max={max} required />
    </label>
  );
}

export function Area({ name, label, value, max, rows = 4, required, onChange, ltr }: {
  name: string; label: string; value?: string; max?: number; rows?: number; required?: boolean; onChange?: (value: string) => void; ltr?: boolean;
}) {
  return (
    <label className="block">
      <span className="label">{label}</span>
      <textarea
        className="field resize-y" name={name} defaultValue={value} maxLength={max} rows={rows} required={required}
        dir={ltr ? "ltr" : "auto"} onChange={(event) => onChange?.(event.target.value)}
      />
    </label>
  );
}

export function Toggle({ name, label, on }: { name: string; label: string; on: boolean }) {
  return (
    <label className="flex cursor-pointer items-center justify-between gap-4 rounded-xl py-1.5">
      <span className="text-sm">{label}</span>
      <input type="checkbox" name={name} defaultChecked={on} className="peer sr-only" />
      <span
        aria-hidden
        className="relative h-6 w-10 shrink-0 rounded-full bg-foreground/10 transition-colors duration-200 after:absolute after:start-0.5 after:top-0.5 after:size-5 after:rounded-full after:bg-white after:transition-[translate,width] after:duration-300 after:ease-[cubic-bezier(.3,1.6,.5,1)] peer-checked:bg-brand peer-checked:after:translate-x-4 peer-focus-visible:outline-2 peer-focus-visible:outline-offset-2 peer-focus-visible:outline-ring peer-active:after:w-6 rtl:peer-checked:after:-translate-x-4"
      />
    </label>
  );
}

export function Color({ name, label, value, onChange }: { name: string; label: string; value: number; onChange?: (value: string) => void }) {
  const [shown, setShown] = useState(hex(value));
  return (
    <label className="flex cursor-pointer items-center justify-between gap-4 py-1.5 text-sm">
      {label}
      <span className="relative flex items-center gap-2 rounded-lg border bg-foreground/[0.05] py-1 ps-1 pe-2.5 font-mono text-xs">
        <span className="size-6 rounded-md" style={{ background: shown }} />
        <span dir="ltr">{shown}</span>
        <input
          type="color" name={name} defaultValue={shown} className="absolute inset-0 cursor-pointer opacity-0"
          onChange={(event) => { setShown(event.target.value); onChange?.(event.target.value); }}
        />
      </span>
    </label>
  );
}

type Option = { value: string; label: string };

export function Select({ name, label, options, value, none, onChange }: {
  name: string; label: string; options: Option[]; value?: string; none?: string; onChange?: (value: string) => void;
}) {
  const missing = value && !options.some((option) => option.value === value);
  return (
    <label className="block">
      <span className="label">{label}</span>
      <select className="field h-10 py-0" name={name} defaultValue={value ?? ""} required={none === undefined} onChange={(event) => onChange?.(event.target.value)}>
        <option value="" disabled={none === undefined}>{none ?? ""}</option>
        {options.map((option) => <option key={option.value} value={option.value}>{option.label}</option>)}
        {/* A value that no longer resolves stays visible instead of being dropped silently. */}
        {missing && <option value={value}>{value}</option>}
      </select>
    </label>
  );
}

// The mark keeps the sigil in front of the name in right-to-left pages.
export const channelOptions = (channels: Channel[], types: number[]): Option[] =>
  channels.filter((c) => types.includes(c.type)).map((c) => ({ value: c.id, label: `\u200e#${c.name}` }));
export const roleOptions = (roles: Role[]): Option[] => roles.map((r) => ({ value: r.id, label: `\u200e@${r.name}` }));

export function MultiPick({ name, label, options, value }: { name: string; label: string; options: Option[]; value: string[] }) {
  const t = useT();
  const [query, setQuery] = useState("");
  const [chosen, setChosen] = useState(new Set(value));
  const all = [...options, ...value.filter((id) => !options.some((o) => o.value === id)).map((id) => ({ value: id, label: id }))];
  const toggle = (id: string) => {
    const next = new Set(chosen);
    if (!next.delete(id)) next.add(id);
    setChosen(next);
  };
  return (
    <fieldset>
      <legend className="label">{label} <span className="text-muted-foreground tabular-nums">({chosen.size})</span></legend>
      <div className="rounded-xl bg-foreground/[0.05] p-2">
        {all.length > 8 && (
          <div className="mb-2 flex items-center gap-2 px-1 text-muted-foreground">
            <Search className="size-3.5" aria-hidden />
            {/* No name, so the search text is never sent. */}
            <input aria-label={t("Filter", "تصفية")} placeholder={t("Filter", "تصفية")} className="w-full bg-transparent text-sm outline-none" value={query} onChange={(event) => setQuery(event.target.value)} />
          </div>
        )}
        <div className="flex max-h-44 flex-wrap gap-1.5 overflow-y-auto">
          {all.map((option) => {
            const on = chosen.has(option.value);
            const hidden = !on && !option.label.toLowerCase().includes(query.toLowerCase());
            return (
              <label key={option.value} className={cn("inline-flex h-8 cursor-pointer items-center gap-1.5 rounded-full border px-3 text-[13px] transition-colors has-focus-visible:outline-2 has-focus-visible:outline-ring", on ? "border-brand/40 bg-brand/15 text-foreground" : "text-muted-foreground hover:text-foreground", hidden && "hidden")}>
                <input type="checkbox" className="sr-only" name={name} value={option.value} checked={on} onChange={() => toggle(option.value)} />
                {on && <Check className="size-3.5 text-brand" aria-hidden />}
                {option.label}
              </label>
            );
          })}
          {all.length === 0 && <p className="p-1 text-sm text-muted-foreground">{t("Nothing to choose from.", "لا يوجد ما تختاره.")}</p>}
        </div>
      </div>
    </fieldset>
  );
}

export function Confirm() {
  const t = useT();
  return (
    <label className="flex cursor-pointer items-start gap-2.5 text-sm text-muted-foreground">
      <input type="checkbox" name="confirm" value="yes" required className="mt-0.5 size-4 accent-[var(--brand)]" />
      {t("I understand this takes effect on the server.", "أفهم أن الإجراء ينفذ على الخادم.")}
    </label>
  );
}

export function SettingField({ field, picks, onChange }: { field: Field; picks: Picks; onChange: (key: string, value: string) => void }) {
  const t = useT();
  const { key, label } = field;
  const none = t("None", "بدون");
  const report = (value: string) => onChange(key, value);
  switch (field.kind) {
    case "toggle": return <Toggle name={key} label={label} on={field.value} />;
    case "line": return <Text name={key} label={label} value={field.value} max={field.max} onChange={report} />;
    case "para": return <Area name={key} label={label} value={field.value} max={field.max} onChange={report} />;
    case "int": return <NumberField name={key} label={label} value={field.value} min={field.min} max={field.max} />;
    case "color": return <Color name={key} label={label} value={field.value} onChange={report} />;
    case "channel": return <ChannelPick name={key} label={label} channels={picks.channels} types={field.types} value={field.value} none={none} />;
    case "role": return <RolePick name={key} label={label} roles={picks.roles} value={field.value} none={none} />;
    case "channels": return <MultiPick name={key} label={label} options={channelOptions(picks.channels, field.types)} value={field.value} />;
    case "roles": return <MultiPick name={key} label={label} options={roleOptions(picks.roles)} value={field.value} />;
    case "users": return <Area name={key} label={`${label}. ${t("One user ID per line.", "معرف مستخدم في كل سطر.")}`} value={field.value.join("\n")} rows={3} ltr />;
    case "choice": return <Select name={key} label={label} options={field.choices} value={field.value} />;
  }
}
