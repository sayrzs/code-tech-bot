"use client";

import { ArrowUpRight } from "lucide-react";
import Link from "next/link";
import { Card, duration, Empty, kinds, Person, Problems, Time } from "@/components/bits";
import { Title } from "@/components/shell";
import { StatusTag } from "@/components/ui/status-tag";
import { Tooltip } from "@/components/ui/tooltip";
import { useLang, useT } from "@/lib/i18n";
import type { Overview as Data } from "@/lib/types";

export function Overview({ guild, data }: { guild: string; data: Data }) {
  const t = useT();
  const { health, tickets, cases, names = {}, problems } = data;
  const base = `/guilds/${guild}`;
  return (
    <>
      <Title
        note={!health.online && t("Changes are saved and apply when the bot reconnects.", "التغييرات تحفظ وتطبق عند عودة البوت.")}
        action={
          <StatusTag
            state={health.online ? "on" : "off"}
            states={{ on: { label: `${t("Bot connected", "البوت متصل")} · ${t("shards", "الأجزاء")} ${health.shards ?? 0}`, tone: "green", kind: "idle" }, off: { label: t("Bot offline", "البوت غير متصل"), tone: "red", kind: "failed" } }}
          />
        }
      >
        {t("Overview", "نظرة عامة")}
      </Title>
      <div className="grid gap-4 lg:grid-cols-5">
        {!!problems?.length && <Card title={t("Needs attention", "يحتاج انتباهك")} className="lg:col-span-full"><Problems list={problems} /></Card>}
        {tickets && (
          <Card
            className="lg:col-span-3" title={t("Tickets opened, last 14 days", "التذاكر المفتوحة خلال 14 يوما")}
            action={<Link href={`${base}/tickets`} className="btn btn-ghost btn-sm">{t("Open queue", "افتح القائمة")}<ArrowUpRight aria-hidden className="flip size-4" /></Link>}
          >
            <Bars data={tickets.daily} />
            <dl className="mt-6 grid grid-cols-3 gap-4 border-t pt-5">
              {[
                [t("Open now", "مفتوحة الآن"), tickets.open],
                [t("Unclaimed", "غير مستلمة"), tickets.unclaimed],
                [t("First response, 30 days", "أول رد، 30 يوما"), tickets.response === null ? t("No data yet", "لا بيانات بعد") : duration(t, tickets.response)],
              ].map(([label, value]) => <div key={label}><dt className="text-xs text-muted-foreground">{label}</dt><dd className="mt-1 text-xl font-medium tracking-tight tabular-nums">{value}</dd></div>)}
            </dl>
          </Card>
        )}
        {cases && (
          <Card
            className={tickets ? "lg:col-span-2" : "lg:col-span-full"} title={t("Recent cases", "أحدث القضايا")}
            action={<Link href={`${base}/cases`} className="btn btn-ghost btn-sm">{t("All", "الكل")}<ArrowUpRight aria-hidden className="flip size-4" /></Link>}
          >
            {cases.length === 0 && <Empty>{t("No moderation cases yet.", "لا توجد قضايا إشراف بعد.")}</Empty>}
            <ul className="-my-2 divide-y">
              {cases.map((c) => (
                <li key={c.number} className="py-3 text-sm">
                  <div className="flex items-center justify-between gap-3"><Person id={c.target} names={names} /><Time at={c.at} relative /></div>
                  <p className="mt-1 ps-8 text-muted-foreground"><span className="text-foreground">{kinds(t)[c.kind]}</span> · <span dir="auto">{c.reason}</span></p>
                </li>
              ))}
            </ul>
          </Card>
        )}
      </div>
    </>
  );
}

function Bars({ data }: { data: { at: number; count: number }[] }) {
  const t = useT();
  const lang = useLang();
  const top = Math.max(1, ...data.map((d) => d.count));
  const day = (at: number) => new Intl.DateTimeFormat(lang, { day: "numeric", month: "short", timeZone: "UTC" }).format(at * 1000);
  return (
    <figure>
      <ol className="flex h-36 items-end gap-1.5 border-b">
        {data.map((d, index) => (
          <li key={d.at} className="h-full flex-1">
            <Tooltip content={`${day(d.at)}: ${d.count}`}>
              <button type="button" aria-label={`${day(d.at)}: ${d.count} ${t("tickets", "تذاكر")}`} className="group flex size-full cursor-default items-end">
                <span className="w-full origin-bottom rounded-t-[4px] bg-brand/80 transition-colors [animation:grow_.6s_cubic-bezier(.2,.8,.2,1)_both] group-hover:bg-brand" style={{ height: d.count ? `${(d.count / top) * 100}%` : 2, opacity: d.count ? 1 : 0.25, animationDelay: `${index * 25}ms` }} />
              </button>
            </Tooltip>
          </li>
        ))}
      </ol>
      <figcaption className="mt-2 flex justify-between text-xs text-muted-foreground"><span>{day(data[0]!.at)}</span><span>{t("Most in a day", "الأكثر في يوم")}: {top}</span><span>{day(data.at(-1)!.at)}</span></figcaption>
    </figure>
  );
}
