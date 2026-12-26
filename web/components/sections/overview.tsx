"use client";

import { Switch } from "@base-ui/react/switch";
import { ArrowUpRight, Check, CircleDot, DoorOpen, Gift, Inbox, Lightbulb, Shield, Tags, Trophy, UserCheck, Users, type LucideIcon } from "lucide-react";
import { startTransition, useOptimistic } from "react";
import { useAction } from "@/components/action";
import { Card, duration, Empty, GuildIcon, kinds, Person, Problems, Time } from "@/components/bits";
import { NavLink } from "@/components/shell";
import { StatusTag } from "@/components/ui/status-tag";
import { Tooltip } from "@/components/ui/tooltip";
import { useLang, useT } from "@/lib/i18n";
import type { Overview as Data } from "@/lib/types";
import { cn } from "@/lib/utils";

export function Overview({ guild, data }: { guild: string; data: Data }) {
  const t = useT();
  const lang = useLang();
  const { health, guild: server, tickets, cases, names = {}, problems, modules, steps } = data;
  const base = `/guilds/${guild}`;
  const count = (value: number | null) => (value === null ? "-" : new Intl.NumberFormat(lang).format(value));
  const facts: [LucideIcon, string, string][] = [
    [Users, t("Members", "الأعضاء"), count(server.members)],
    [CircleDot, t("Online", "متصلون"), count(server.online)],
    [Tags, t("Roles", "الرتب"), count(server.roles)],
  ];
  return (
    <>
      <header className="panel mb-4 overflow-hidden">
        <div aria-hidden className="h-24 bg-cover bg-center sm:h-32" style={{ backgroundImage: server.banner ? `url(https://cdn.discordapp.com/banners/${guild}/${server.banner}.webp?size=1024)` : "radial-gradient(120% 180% at 15% 0, color-mix(in srgb, var(--brand) 45%, var(--card)), var(--card) 70%)" }} />
        <div className="flex flex-wrap items-end gap-x-5 gap-y-4 px-5 pb-5">
          <GuildIcon id={guild} name={server.name} icon={server.icon} className="-mt-10 size-20 rounded-3xl border-4 border-card text-2xl" />
          <div className="me-auto min-w-0">
            <h1 dir="auto" className="display truncate pb-1 text-2xl">{server.name}</h1>
            <StatusTag
              state={health.online ? "on" : "off"}
              states={{ on: { label: `${t("Bot connected", "البوت متصل")} · ${t("shards", "الأجزاء")} ${health.shards ?? 0}`, tone: "green", kind: "idle" }, off: { label: t("Bot offline", "البوت غير متصل"), tone: "red", kind: "failed" } }}
            />
          </div>
          <dl className="flex gap-7">
            {facts.map(([Icon, label, value]) => <div key={label}><dt className="flex items-center gap-1.5 text-xs text-muted-foreground"><Icon aria-hidden className="size-3.5" />{label}</dt><dd className="mt-0.5 text-lg font-medium tabular-nums">{value}</dd></div>)}
          </dl>
        </div>
      </header>
      <div className="grid gap-4 lg:grid-cols-5">
        {!!problems?.length && <Card title={t("Needs attention", "يحتاج انتباهك")} className="lg:col-span-full"><Problems list={problems} /></Card>}
        {steps && Object.values(steps).includes(false) && <Steps base={base} steps={steps} />}
        {modules && <Modules guild={guild} modules={modules} />}
        {tickets && (
          <Card
            className="lg:col-span-3" title={t("Tickets opened, last 14 days", "التذاكر المفتوحة خلال 14 يوما")}
            action={<NavLink href={`${base}/tickets`} className="btn btn-ghost btn-sm">{t("Open queue", "افتح القائمة")}<ArrowUpRight aria-hidden className="flip size-4" /></NavLink>}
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
            action={<NavLink href={`${base}/cases`} className="btn btn-ghost btn-sm">{t("All", "الكل")}<ArrowUpRight aria-hidden className="flip size-4" /></NavLink>}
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

/** What is left before the server is ready. Disappears when everything is done. */
function Steps({ base, steps }: { base: string; steps: NonNullable<Data["steps"]> }) {
  const t = useT();
  const list: [boolean, string, string][] = [
    [steps.types, t("Create a ticket type", "أنشئ نوع تذكرة"), "panels"],
    [steps.panels, t("Publish a ticket panel", "انشر لوحة تذاكر"), "panels"],
    [steps.logs, t("Choose a moderation log channel", "اختر قناة سجل الإشراف"), "logging"],
    [steps.moderators, t("Choose moderator roles", "اختر رتب المشرفين"), "general"],
  ];
  const done = list.filter(([ok]) => ok).length;
  return (
    <Card className="lg:col-span-full" title={t("Finish setting up", "أكمل الإعداد")} action={<span className="text-sm text-muted-foreground tabular-nums">{done} / {list.length}</span>}>
      <ul className="grid gap-2 sm:grid-cols-2">
        {list.map(([ok, label, path]) => (
          <li key={label}>
            <NavLink href={`${base}/${path}`} className="flex h-12 items-center gap-3 rounded-xl bg-foreground/[0.04] px-4 text-sm transition-colors hover:bg-foreground/[0.08]">
              <span aria-hidden className={cn("grid size-5 place-items-center rounded-full border", ok && "border-transparent bg-brand text-background")}>{ok && <Check className="size-3.5" />}</span>
              <span className={cn("flex-1", ok && "text-muted-foreground line-through")}>{label}</span>
              {!ok && <ArrowUpRight aria-hidden className="flip size-4 text-muted-foreground" />}
            </NavLink>
          </li>
        ))}
      </ul>
    </Card>
  );
}

/** One switch per module. It moves at once and goes back if the service refuses. */
function Modules({ guild, modules }: { guild: string; modules: NonNullable<Data["modules"]> }) {
  const t = useT();
  const run = useAction();
  const [now, flip] = useOptimistic(modules, (list, module: string) => list.map((m) => (m.module === module ? { ...m, on: !m.on } : m)));
  const about: Record<string, [LucideIcon, string, string]> = {
    tickets: [Inbox, t("Tickets", "التذاكر"), "panels"], welcome: [DoorOpen, t("Welcome", "الترحيب"), "welcome"], verification: [UserCheck, t("Verification", "التحقق"), "verification"],
    levels: [Trophy, t("Levels", "المستويات"), "levels"], suggestions: [Lightbulb, t("Suggestions", "الاقتراحات"), "suggestions"], giveaways: [Gift, t("Giveaways", "السحوبات"), "giveaways"],
    protection: [Shield, t("Anti-raid", "مكافحة الغارات"), "protection"],
  };
  const toggle = (module: string, on: boolean) => startTransition(async () => {
    flip(module);
    await run(`/api/guilds/${guild}/actions/module.switch`, new URLSearchParams({ module, on: String(on) }));
  });
  return (
    <Card className="lg:col-span-full" title={t("Modules", "الوحدات")}>
      <ul className="grid gap-2 sm:grid-cols-2 lg:grid-cols-4">
        {now.map(({ module, on }) => {
          const [Icon, label, path] = about[module]!;
          return (
            <li key={module} className={cn("flex h-14 items-center gap-3 rounded-xl border px-3.5 transition-colors duration-200", on ? "border-brand/30 bg-brand/[0.08]" : "bg-foreground/[0.03]")}>
              <Icon aria-hidden className={cn("size-4.5 shrink-0", on ? "text-brand" : "text-muted-foreground")} />
              <NavLink href={`/guilds/${guild}/${path}`} className="flex-1 truncate text-sm font-medium hover:underline">{label}</NavLink>
              <Switch.Root checked={on} onCheckedChange={(next) => toggle(module, next)} aria-label={label} className="relative h-6 w-10 shrink-0 cursor-pointer rounded-full bg-foreground/15 transition-colors duration-200 data-checked:bg-brand">
                <Switch.Thumb className="block size-5 translate-x-0.5 rounded-full bg-white shadow transition-transform duration-200 data-checked:translate-x-4.5 rtl:-translate-x-0.5 rtl:data-checked:-translate-x-4.5" />
              </Switch.Root>
            </li>
          );
        })}
      </ul>
    </Card>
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
