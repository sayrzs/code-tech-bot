"use client";

import { Inbox, LayoutDashboard, Search, Shield, Trophy, Gavel, Gift } from "lucide-react";
import { AnimatePresence, motion, useReducedMotion, useScroll, useTransform } from "motion/react";
import { useEffect, useRef, useState } from "react";
import { Avatar, Priority, Status } from "@/components/bits";
import { useT } from "@/lib/i18n";
import { cn } from "@/lib/utils";

/** Counts up while the page is visible and motion is welcome. */
export function useBeat(milliseconds: number, paused = false): number {
  const still = useReducedMotion();
  const [beat, setBeat] = useState(0);
  useEffect(() => {
    if (still || paused) return;
    const timer = setInterval(() => { if (!document.hidden) setBeat((n) => n + 1); }, milliseconds);
    return () => clearInterval(timer);
  }, [milliseconds, paused, still]);
  return beat;
}

/** Lies flat and stands up as you scroll into it, driven by its own position. */
export function Unfold({ children }: { children: React.ReactNode }) {
  const still = useReducedMotion();
  const ref = useRef<HTMLDivElement>(null);
  const { scrollYProgress } = useScroll({ target: ref, offset: ["start end", "start 12%"] });
  const rotateX = useTransform(scrollYProgress, [0, 1], [52, 0]);
  const scale = useTransform(scrollYProgress, [0, 1], [0.86, 1]);
  return (
    <div ref={ref} className="[perspective:1400px]">
      <motion.div style={still ? undefined : { rotateX, scale }} className="origin-top will-change-transform">{children}</motion.div>
    </div>
  );
}

export function Product({ brand }: { brand: string }) {
  const t = useT();
  const beat = useBeat(2200);
  const people = ["Layla", "Omar", "Mina", "Theo", "Yara", "Jonas"];
  const topics = [t("Cannot see a channel", "لا أرى قناة"), t("Appeal a ban", "استئناف حظر"), t("Billing question", "سؤال فواتير"), t("Report a member", "بلاغ عن عضو"), t("Partnership", "شراكة"), t("Lost my roles", "فقدت رتبي")];
  // A new ticket arrives every third beat; between arrivals the newest one is claimed, then closed.
  const arrived = Math.floor(beat / 3);
  const rows = Array.from({ length: 6 }, (_, i) => {
    const n = arrived + 5 - i;
    const step = i === 0 ? beat % 3 : 2;
    const closed = i > 3;
    return { n, who: people[n % 6]!, topic: topics[n % 6]!, priority: [2, 0, 1, 3, 0, 1][n % 6]!, status: closed ? "closed" : "open", staff: step > 0 || i > 0 ? ["Sami", "Noor"][n % 2]! : null };
  });
  const nav = [LayoutDashboard, Inbox, Gavel, Shield, Trophy, Gift];
  return (
    <figure>
      <div className="flex h-[26rem] overflow-hidden rounded-t-2xl border border-white/15 bg-background text-start shadow-[0_-20px_120px_-20px_#56d6b455] sm:h-[31rem] sm:rounded-2xl">
        <div aria-hidden className="hidden w-52 shrink-0 flex-col gap-1 border-e p-3 md:flex">
          <div className="mb-3 flex items-center gap-2.5"><Avatar name="Northwind" className="size-8 rounded-[10px]" /><div><b className="block text-sm font-medium">Northwind</b><small className="block text-xs text-muted-foreground">{brand}</small></div></div>
          {[t("Overview", "نظرة عامة"), t("Tickets", "التذاكر"), t("Cases", "القضايا"), t("Protection", "الحماية"), t("Levels", "المستويات"), t("Giveaways", "السحوبات")].map((label, i) => {
            const Icon = nav[i]!;
            return <span key={label} className={cn("flex h-9 items-center gap-2.5 rounded-xl px-3 text-sm text-muted-foreground", i === 1 && "bg-white/8 text-foreground")}><Icon className={cn("size-4", i === 1 && "text-brand")} />{label}</span>;
          })}
        </div>
        <div className="min-w-0 flex-1 p-4 sm:p-6">
          <div className="mb-5 flex items-center gap-3"><b className="display text-2xl">{t("Tickets", "التذاكر")}</b><span aria-hidden className="ms-auto hidden h-9 w-44 items-center gap-2 rounded-xl bg-white/5 px-3 text-sm text-muted-foreground sm:flex"><Search className="size-4" />{t("Search", "بحث")}</span></div>
          <ul className="grid gap-1.5">
            <AnimatePresence initial={false} mode="popLayout">
              {rows.map((row) => (
                <motion.li
                  key={row.n} layout initial={{ opacity: 0, y: -30, scale: 0.96 }} animate={{ opacity: 1, y: 0, scale: 1 }} exit={{ opacity: 0, scale: 0.96 }} transition={{ type: "spring", stiffness: 300, damping: 30 }}
                  className="grid h-14 grid-cols-[auto_minmax(0,1fr)_auto] items-center gap-3 rounded-xl border bg-card px-3 text-sm lg:grid-cols-[auto_minmax(0,1fr)_6rem_6rem_6rem]"
                >
                  <Avatar name={row.who} />
                  <span className="min-w-0"><b className="block truncate font-medium">{row.topic}</b><small className="block text-xs text-muted-foreground tabular-nums">{row.who} · #{407 + row.n}</small></span>
                  <span><Status value={row.status} /></span>
                  <span className="hidden lg:block"><Priority value={row.priority} /></span>
                  <span className="hidden text-muted-foreground lg:block">
                    <AnimatePresence mode="popLayout" initial={false}><motion.span key={row.staff ?? "none"} initial={{ opacity: 0, y: 8, filter: "blur(3px)" }} animate={{ opacity: 1, y: 0, filter: "blur(0px)" }} exit={{ opacity: 0, y: -8, filter: "blur(3px)" }} className="block">{row.staff ?? t("Unclaimed", "غير مستلمة")}</motion.span></AnimatePresence>
                  </span>
                </motion.li>
              ))}
            </AnimatePresence>
          </ul>
        </div>
      </div>
      <figcaption className="mt-3 text-center text-xs text-muted-foreground">{t("The ticket queue with example data", "قائمة التذاكر ببيانات توضيحية")}</figcaption>
    </figure>
  );
}
