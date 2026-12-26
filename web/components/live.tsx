"use client";

import Link from "next/link";
import { useEffect, useState } from "react";
import { StatusTag, type TagState } from "@/components/ui/status-tag";
import { useT } from "@/lib/i18n";
import type { Health, Site } from "@/lib/types";

/** The service's own health, asked again every few seconds. Null means it stopped answering. */
export function useHealth(first: Health): Health | null {
  const [health, setHealth] = useState<Health | null>(first);
  useEffect(() => {
    const timer = setInterval(async () => {
      if (document.hidden) return;
      const response = await fetch("/api/site").catch(() => null);
      setHealth(response?.ok ? ((await response.json()) as Site).health : null);
    }, 10_000);
    return () => clearInterval(timer);
  }, []);
  return health;
}

export function BotPill({ first }: { first: Health }) {
  const t = useT();
  const health = useHealth(first);
  return (
    <Link href="/status" className="rounded-full transition-transform duration-300 hover:scale-105">
      <StatusTag className="h-8 px-3.5 text-[13px] backdrop-blur" state={health?.online ? "on" : "off"} states={{ on: { label: t("Bot online", "البوت متصل"), tone: "teal" }, off: { label: t("Bot offline", "البوت غير متصل"), tone: "red", kind: "failed" } }} />
    </Link>
  );
}

export function Live({ first }: { first: Health }) {
  const t = useT();
  const health = useHealth(first);
  const states: Record<"up" | "down", TagState> = { up: { label: t("Working", "يعمل"), tone: "green", kind: "done" }, down: { label: t("Unavailable", "غير متاح"), tone: "red", kind: "failed" } };
  const good = !!health && health.database && health.online;
  const rows: [string, boolean, string][] = [
    [t("Dashboard", "لوحة التحكم"), health !== null, ""],
    [t("Database", "قاعدة البيانات"), !!health?.database, ""],
    [t("Bot", "البوت"), !!health?.online, health?.age != null ? `${t("Shards", "الأجزاء")} ${health.shards} · ${t("last report", "آخر إشارة قبل")} ${health.age} ${t("s ago", "ثانية")}` : t("Has not reported yet", "لم يرسل إشارة بعد")],
  ];
  return (
    <>
      <h1 className="display text-4xl md:text-5xl">{good ? t("Everything is running.", "كل شيء يعمل.") : t("Something is down.", "هناك خلل.")}</h1>
      <ul className="panel mt-10 divide-y px-5">
        {rows.map(([name, up, detail]) => (
          <li key={name} className="flex min-h-16 flex-wrap items-center gap-x-4 gap-y-1 py-3"><b className="font-medium">{name}</b><span className="text-sm text-muted-foreground tabular-nums">{detail}</span><span className="ms-auto"><StatusTag state={up ? "up" : "down"} states={states} /></span></li>
        ))}
      </ul>
      <p className="mt-4 text-sm text-muted-foreground">{t("Checked again every 10 seconds.", "يعاد الفحص كل 10 ثوان.")}</p>
    </>
  );
}
