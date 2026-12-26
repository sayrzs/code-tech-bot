"use client";

import { ChevronDown } from "lucide-react";
import { useEffect, useState, type ReactNode } from "react";
import { StatusTag, type TagState } from "@/components/ui/status-tag";
import { useLang, useT, type T } from "@/lib/i18n";
import { cn } from "@/lib/utils";

const states = (t: T): Record<string, TagState> => ({
  pending: { label: t("Pending", "قيد الإنشاء"), tone: "blue", kind: "busy" },
  open: { label: t("Open", "مفتوحة"), tone: "green", kind: "idle" },
  closed: { label: t("Closed", "مغلقة"), tone: "neutral", kind: "done" },
  deleted: { label: t("Deleted", "محذوفة"), tone: "neutral", kind: "failed" },
  failed: { label: t("Failed", "فشلت"), tone: "red", kind: "failed" },
  uncertain: { label: t("Unconfirmed", "غير مؤكدة"), tone: "amber", kind: "busy" },
  succeeded: { label: t("Applied", "نفذت"), tone: "green", kind: "done" },
  revoked: { label: t("Revoked", "ملغاة"), tone: "neutral", kind: "failed" },
  reviewing: { label: t("In review", "قيد المراجعة"), tone: "blue", kind: "idle" },
  resolved: { label: t("Resolved", "تم الحل"), tone: "green", kind: "done" },
  dismissed: { label: t("Dismissed", "مرفوضة"), tone: "neutral", kind: "failed" },
  approved: { label: t("Approved", "مقبول"), tone: "green", kind: "done" },
  denied: { label: t("Denied", "مرفوض"), tone: "red", kind: "failed" },
  implemented: { label: t("Implemented", "منفذ"), tone: "teal", kind: "done" },
  rejected: { label: t("Rejected", "مرفوض"), tone: "red", kind: "failed" },
  drawn: { label: t("Drawn", "تم السحب"), tone: "green", kind: "done" },
  accepted: { label: t("Accepted", "مقبول"), tone: "green", kind: "done" },
  cancelled: { label: t("Cancelled", "ملغى"), tone: "neutral", kind: "failed" },
});

export function Status({ value }: { value: string }) {
  const t = useT();
  const known = states(t);
  const shown = known[value] ? known : { ...known, [value]: { label: value, tone: "neutral" as const } };
  return <StatusTag state={value} states={shown} />;
}

/** Whose turn it is in an open ticket. */
export function Waiting({ on }: { on: "staff" | "member" }) {
  const t = useT();
  return <StatusTag state={on} states={{ staff: { label: t("Needs reply", "بانتظار الرد"), tone: "amber", kind: "idle" }, member: { label: t("Answered", "تم الرد"), tone: "green", kind: "idle" } }} />;
}

export const Tag = ({ children }: { children: ReactNode }) => <span dir="auto" className="shrink-0 rounded-md bg-foreground/8 px-1.5 py-0.5 text-xs text-muted-foreground">{children}</span>;

export const priorities = (t: T) => [t("Low", "منخفضة"), t("Normal", "عادية"), t("High", "عالية"), t("Urgent", "عاجلة")];

export function Priority({ value }: { value: number }) {
  const t = useT();
  return (
    <span className={cn("inline-flex items-center gap-1.5 text-[13px]", ["text-muted-foreground", "text-muted-foreground", "text-warn", "text-bad"][value])}>
      <span aria-hidden className="flex items-end gap-px">
        {[0, 1, 2, 3].map((bar) => <i key={bar} className={cn("w-[3px] rounded-full bg-current", bar > value && "opacity-25")} style={{ height: 4 + bar * 2.5 }} />)}
      </span>
      {priorities(t)[value]}
    </span>
  );
}

export const kinds = (t: T): Record<string, string> => ({
  warn: t("Warn", "تحذير"), timeout: t("Timeout", "إسكات"), untimeout: t("Remove timeout", "رفع الإسكات"),
  kick: t("Kick", "طرد"), ban: t("Ban", "حظر"), unban: t("Unban", "رفع الحظر"), unwarn: t("Remove warning", "إلغاء تحذير"),
});

/** Server time in UTC first, then the reader's own clock once the page is live. */
export function Time({ at, relative }: { at: number; relative?: boolean }) {
  const lang = useLang();
  const [text, setText] = useState(() => new Date(at * 1000).toISOString().slice(0, 16).replace("T", " "));
  useEffect(() => {
    const show = () => {
      const seconds = at - Date.now() / 1000;
      const [size, unit] = ([[86400, "day"], [3600, "hour"], [60, "minute"]] as const).find(([n]) => Math.abs(seconds) >= n) ?? [1, "second"];
      setText(relative && Math.abs(seconds) < 7 * 86400
        ? new Intl.RelativeTimeFormat(lang, { numeric: "auto", style: "short" }).format(Math.round(seconds / size), unit)
        : new Intl.DateTimeFormat(lang, { day: "numeric", month: "short", hour: "2-digit", minute: "2-digit" }).format(at * 1000));
    };
    show();
    const timer = setInterval(show, 30_000);
    return () => clearInterval(timer);
  }, [at, relative, lang]);
  return <time dateTime={new Date(at * 1000).toISOString()} className="text-[13px] whitespace-nowrap text-muted-foreground tabular-nums">{text}</time>;
}

export function duration(t: T, seconds: number): string {
  return seconds < 3600 ? `${Math.max(0, Math.floor(seconds / 60))} ${t("min", "دقيقة")}` : `${(seconds / 3600).toFixed(1)} ${t("h", "ساعة")}`;
}

const HUES = ["#5b7cfa", "#e0699c", "#3aa875", "#c9853a", "#8a6be8", "#3d9dc4", "#d0605e"];

export function Avatar({ name, className }: { name: string; className?: string }) {
  const hue = HUES[[...name].reduce((sum, letter) => sum + letter.codePointAt(0)!, 0) % HUES.length];
  return (
    <span aria-hidden className={cn("grid size-7 shrink-0 place-items-center rounded-full text-xs font-semibold text-white", className)} style={{ background: hue }}>
      {[...name][0]?.toUpperCase()}
    </span>
  );
}

export function GuildIcon({ id, name, icon, className }: { id: string; name: string; icon: string | null; className?: string }) {
  if (!icon) return <Avatar name={name} className={className} />;
  // eslint-disable-next-line @next/next/no-img-element
  return <img src={`https://cdn.discordapp.com/icons/${id}/${icon}.webp?size=128`} alt="" decoding="async" className={cn("size-7 shrink-0 object-cover", className)} />;
}

export function Person({ id, names }: { id: string; names: Record<string, string> }) {
  const name = names[id] ?? id;
  return <span className="inline-flex min-w-0 items-center gap-2"><Avatar name={name} className="size-6 text-[11px]" /><span dir="auto" className="truncate">{name}</span></span>;
}

export function Card({ title, action, children, className }: { title?: ReactNode; action?: ReactNode; children: ReactNode; className?: string }) {
  return (
    <section className={cn("panel animate-rise", className)}>
      {title && <header className="flex min-h-14 items-center justify-between gap-3 border-b px-5 py-2.5"><h2 className="font-medium">{title}</h2>{action}</header>}
      <div className="p-5">{children}</div>
    </section>
  );
}

export const Empty = ({ children }: { children: ReactNode }) => <p className="rounded-xl border border-dashed px-4 py-8 text-center text-sm text-muted-foreground">{children}</p>;

/** A row that opens in place. Smooth height where the browser supports it. */
export function Fold({ summary, open, children }: { summary: ReactNode; open?: boolean; children: ReactNode }) {
  return (
    <details open={open} className="group border-b transition-colors last:border-0 [interpolate-size:allow-keywords] details-content:h-0 details-content:overflow-clip details-content:transition-[height,content-visibility] details-content:transition-discrete details-content:duration-300 open:details-content:h-auto">
      <summary className="flex min-h-13 list-none items-center gap-3 rounded-lg px-1 py-2.5 text-sm hover:bg-foreground/[0.02] [&::-webkit-details-marker]:hidden">
        <span className="flex min-w-0 flex-1 flex-wrap items-center gap-x-3 gap-y-1.5">{summary}</span>
        <ChevronDown aria-hidden className="size-4 shrink-0 text-muted-foreground transition-transform duration-300 group-open:rotate-180" />
      </summary>
      <div className="px-1 pt-2 pb-5">{children}</div>
    </details>
  );
}

export function Problems({ list }: { list: string[] }) {
  return (
    <ul className="grid gap-2">
      {list.map((text) => <li key={text} dir="auto" className="flex gap-3 rounded-xl bg-warn/[0.08] px-4 py-3 text-sm"><span aria-hidden className="mt-1.5 size-1.5 shrink-0 rounded-full bg-warn" />{text}</li>)}
    </ul>
  );
}

export function Table({ head, children }: { head: string[]; children: ReactNode }) {
  return (
    <div className="relative -mx-5 overflow-x-auto px-5">
      <table className="w-full text-start text-sm [&_td]:py-2.5 [&_td]:pe-5 [&_th]:pe-5 [&_tbody_tr]:border-t">
        <thead><tr>{head.map((text, i) => <th key={i} scope="col" className="pb-2.5 text-start text-xs font-normal whitespace-nowrap text-muted-foreground">{text}</th>)}</tr></thead>
        <tbody>{children}</tbody>
      </table>
    </div>
  );
}
