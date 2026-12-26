"use client";

import { ArrowRight, Ban, Check, Clock, MessageSquareWarning, Pause, Play, Search } from "lucide-react";
import { AnimatePresence, motion, useInView, useReducedMotion } from "motion/react";
import Link from "next/link";
import { useRef, useState, type ReactNode } from "react";
import { Avatar, Fold } from "@/components/bits";
import { BotPill } from "@/components/live";
import { Mark } from "@/components/mark";
import { LangLink } from "@/components/shell";
import { HaloToggleGroup } from "@/components/ui/halo-toggle-group";
import { SpeedDial } from "@/components/ui/speed-dial";
import { StatusTag } from "@/components/ui/status-tag";
import { TooltipProvider } from "@/components/ui/tooltip";
import { useT } from "@/lib/i18n";
import type { Site } from "@/lib/types";
import { cn } from "@/lib/utils";
import { Product, Unfold, useBeat } from "./product";
import { Scenery } from "./scenery";

const SPRING = { type: "spring", stiffness: 260, damping: 28 } as const;

function Reveal({ children, className, delay = 0 }: { children: ReactNode; className?: string; delay?: number }) {
  const still = useReducedMotion();
  return <motion.div className={className} initial={still ? false : { opacity: 0, y: 36 }} whileInView={{ opacity: 1, y: 0 }} viewport={{ once: true, margin: "-80px" }} transition={{ ...SPRING, delay }}>{children}</motion.div>;
}

export function Landing({ site, next, problem }: { site: Site; next: string; problem?: string }) {
  const t = useT();
  const [paused, setPaused] = useState(false);
  const words = [t("Tickets", "التذاكر"), t("Raids", "الغارات"), t("Appeals", "الاستئنافات"), t("Giveaways", "السحوبات")];
  const word = words[useBeat(2400, paused) % words.length]!;
  const signedIn = !!site.username;
  const enter = signedIn ? "/guilds" : `/auth/discord?next=${encodeURIComponent(next)}`;
  const actions = (
    <div className="flex flex-wrap justify-center gap-3">
      <a href={site.invite} className="btn btn-main group h-12 rounded-full px-6 text-[15px] hover:rounded-2xl">{t("Add to Discord", "أضفه إلى Discord")}<ArrowRight aria-hidden className="flip size-4 transition-[translate] duration-300 group-hover:translate-x-1 rtl:group-hover:-translate-x-1" /></a>
      <a href={enter} className="btn h-12 rounded-full border-white/20 bg-white/10 px-6 text-[15px] hover:rounded-2xl hover:bg-white/20">{signedIn ? t("Open dashboard", "افتح لوحة التحكم") : t("Sign in with Discord", "الدخول عبر Discord")}</a>
    </div>
  );
  return (
    <TooltipProvider>
      <div data-theme="aurora" className="dark bg-background text-foreground">
      <header className="fixed inset-x-0 top-4 z-40 mx-auto flex h-14 w-[min(66rem,calc(100%-1.5rem))] items-center gap-1 rounded-2xl border bg-background/90 ps-4 pe-2">
        <Link href="/" className="me-3 flex min-w-0 items-center gap-2.5 font-medium"><Mark alive /><span className="truncate">{site.brand}</span></Link>
        <nav aria-label={t("Site", "الموقع")} className="hidden md:flex">
          {[["#features", t("Features", "الميزات")], ["#commands", t("Commands", "الأوامر")], ["#pricing", t("Pricing", "الأسعار")], ["/status", t("Status", "الحالة")]].map(([href, label]) => <a key={href} href={href} className="btn btn-ghost btn-sm">{label}</a>)}
        </nav>
        <LangLink className="ms-auto max-sm:[&_span]:sr-only" />
        <a href={enter} className="btn btn-main btn-sm h-10 rounded-xl px-4">{signedIn ? t("Dashboard", "اللوحة") : t("Sign in", "دخول")}</a>
      </header>

      <main>
        <section className="relative isolate overflow-hidden">
          <div className="absolute inset-0 -z-10"><Scenery /></div>
          <div className="mx-auto max-w-5xl px-5 pt-32 text-center sm:pt-40">
            {problem && (
              <p role="alert" className="mx-auto mb-6 w-fit rounded-xl border bg-raised px-4 py-2.5 text-sm">
                {problem === "signin" ? t("Sign-in was not completed. Try again.", "لم يكتمل تسجيل الدخول. حاول مجددا.") : t("Sign in to continue.", "سجل الدخول للمتابعة.")}
              </p>
            )}
            <BotPill first={site.health} />
            <h1 className="display mt-6 text-[clamp(3.2rem,11vw,7.5rem)]">
              <span className="sr-only">{t("Your Discord server, handled.", "خادمك على Discord تحت السيطرة.")}</span>
              <span aria-hidden className="block">
                <span className="relative block h-[1.15em] overflow-visible">
                  <AnimatePresence initial={false}>
                    <motion.span key={word} className="absolute inset-x-0 block" initial={{ opacity: 0, y: "0.45em", filter: "blur(6px)", scale: 0.94 }} animate={{ opacity: 1, y: 0, filter: "blur(0px)", scale: 1 }} exit={{ opacity: 0, y: "-0.45em", filter: "blur(6px)", scale: 0.94 }} transition={{ type: "spring", stiffness: 170, damping: 22 }}>
                      {word}{t(",", "")}
                    </motion.span>
                  </AnimatePresence>
                </span>
                <span className="block text-[#9fe8d0]">{t("handled.", "تحت السيطرة.")}</span>
              </span>
            </h1>
            <p className="mx-auto mt-6 max-w-xl text-lg text-pretty text-[#c5d3dc]">{t("One bot for support, safety and community, with a dashboard your whole team can use. In English and Arabic.", "بوت واحد للدعم والأمان والمجتمع، مع لوحة تحكم يستخدمها فريقك كله. بالعربية والإنجليزية.")}</p>
            <div className="mt-8">{actions}</div>
            <button type="button" onClick={() => setPaused(!paused)} aria-label={paused ? t("Play animation", "شغل الحركة") : t("Pause animation", "أوقف الحركة")} className="btn btn-ghost btn-sm mt-4 px-2 text-white/60 motion-reduce:hidden">{paused ? <Play className="size-4" /> : <Pause className="size-4" />}</button>
          </div>
          <div className="mx-auto mt-10 max-w-6xl px-4 pb-20"><Unfold><Product brand={site.brand} /></Unfold></div>
        </section>

        <section id="features" className="mx-auto max-w-6xl scroll-mt-20 px-5 py-24">
          <Reveal><h2 className="display max-w-3xl text-[clamp(2.2rem,5.5vw,4rem)]">{t("Built for the people who answer.", "صمم لمن يجيبون.")}</h2></Reveal>
          <div className="mt-12 grid gap-4 md:grid-cols-6">
            <Reveal className="md:col-span-4"><TicketTile /></Reveal>
            <Reveal className="md:col-span-2" delay={0.06}><DialTile /></Reveal>
            <Reveal className="md:col-span-3"><RaidTile /></Reveal>
            <Reveal className="md:col-span-3" delay={0.06}><LanguageTile /></Reveal>
          </div>
        </section>

        <Commands site={site} />
        <Pricing invite={site.invite} />

        <section className="mx-auto grid max-w-6xl gap-10 px-5 py-24 md:grid-cols-[1fr_1.4fr]">
          <Reveal><h2 className="display text-[clamp(2.2rem,5vw,3.5rem)]">{t("Before you add it", "قبل أن تضيفه")}</h2></Reveal>
          <Reveal>
            {[
              [t("What permissions does it need?", "ما الصلاحيات المطلوبة؟"), t("The invite asks for what the features use: channels, roles, messages, moderation, the audit log and server settings. It never asks for Administrator.", "تطلب الدعوة ما تستخدمه الميزات: القنوات والرتب والرسائل والإشراف وسجل التدقيق وإعدادات الخادم. ولا تطلب صلاحية المسؤول أبدا.")],
              [t("Who can use the dashboard?", "من يستخدم لوحة التحكم؟"), t("Members with Manage Server see everything. Moderators and support staff see only their own work, and every change checks their roles again.", "من يملك إدارة الخادم يرى كل شيء. ويرى المشرفون وفريق الدعم عملهم فقط، وتفحص رتبهم مع كل تغيير.")],
              [t("Who can read a ticket?", "من يقرأ التذكرة؟"), t("The member who opened it, people you add and the team that handles it. Transcripts are deleted after the number of days you set.", "من فتحها ومن تضيفه والفريق المسؤول عنها. وتحذف النسخ بعد عدد الأيام الذي تحدده.")],
              [t("Will protection act on its own?", "هل تتصرف الحماية وحدها؟"), t("Not at first. It starts in simulation, which writes down what it would have done. You turn that off when you trust it.", "ليس في البداية. تبدأ بالمحاكاة وتسجل ما كانت ستفعله، ثم توقفها أنت عندما تثق بها.")],
            ].map(([question, answer]) => <Fold key={question} summary={<span className="py-1.5 text-base">{question}</span>}><p className="max-w-prose text-muted-foreground">{answer}</p></Fold>)}
          </Reveal>
        </section>

        <section className="px-5 py-28 text-center">
          <Reveal className="grid justify-items-center gap-8"><Mark alive className="size-16" /><h2 className="display text-[clamp(2.4rem,7vw,5rem)]">{t("Give your mods the night off.", "امنح مشرفيك ليلة راحة.")}</h2>{actions}</Reveal>
        </section>
      </main>

      <footer className="overflow-hidden border-t">
        <div className="mx-auto flex max-w-6xl flex-wrap items-center gap-x-6 gap-y-3 px-5 py-6 text-sm text-muted-foreground">
          <BotPill first={site.health} /><Link href="/status" className="hover:text-foreground">{t("Status", "الحالة")}</Link><Link href="/appeals" className="hover:text-foreground">{t("Appeal a ban", "استأنف حظرا")}</Link><LangLink className="ms-auto" />
        </div>
        <p aria-hidden className="display bg-linear-to-b from-white/15 to-transparent bg-clip-text text-center text-[clamp(3.5rem,17vw,15rem)] leading-[0.85] whitespace-nowrap text-transparent">{site.brand}</p>
      </footer>
      </div>
    </TooltipProvider>
  );
}

function Tile({ title, text, children, className }: { title: string; text: string; children: ReactNode; className?: string }) {
  return (
    <article className="panel flex h-full flex-col overflow-hidden transition-[border-radius,border-color] duration-500 hover:rounded-[2rem] hover:border-white/20">
      <div className={cn("relative grid min-h-72 flex-1 place-items-center overflow-hidden p-6", className)}>{children}</div>
      <div className="p-6 pt-0"><h3 className="text-xl font-medium tracking-tight">{title}</h3><p className="mt-1.5 text-pretty text-muted-foreground">{text}</p></div>
    </article>
  );
}

/** One ticket living its life: the tag changes in place and the card grows with it. */
function TicketTile() {
  const t = useT();
  const step = useBeat(1900) % 4;
  const stage = (["wait", "claimed", "answered", "closed"] as const)[step]!;
  const lines = [
    { who: "Layla", text: t("I cannot see the announcements channel.", "لا أرى قناة الإعلانات.") },
    { who: "Sami", text: t("Claimed. You were missing a role, try now.", "استلمتها. كانت تنقصك رتبة، جرب الآن.") },
    { who: "Layla", text: t("It works, thank you!", "يعمل الآن، شكرا!") },
  ].slice(0, Math.min(step + 1, 3));
  return (
    <Tile title={t("Nothing gets lost", "لا شيء يضيع")} text={t("Forms before the channel opens, then claims, priorities, private notes, saved replies, transcripts and ratings.", "نماذج قبل فتح القناة، ثم استلام وأولويات وملاحظات خاصة وردود محفوظة ونسخ وتقييمات.")} className="min-h-80 content-start">
      <motion.div layout transition={SPRING} className="w-full max-w-md overflow-hidden rounded-2xl border bg-raised p-4">
        <motion.div layout="position" className="flex items-center justify-between"><b className="font-medium">{t("Support", "الدعم")} <span className="text-muted-foreground tabular-nums">#0042</span></b>
          <StatusTag state={stage} states={{ wait: { label: t("Waiting", "بالانتظار"), tone: "amber", kind: "busy" }, claimed: { label: t("Claimed by Sami", "استلمها سامي"), tone: "blue", kind: "idle" }, answered: { label: t("Answered", "تم الرد"), tone: "teal", kind: "idle" }, closed: { label: t("Closed, rated 5 of 5", "أغلقت، التقييم 5 من 5"), tone: "green", kind: "done" } }} />
        </motion.div>
        <ul className="mt-4 grid gap-3">
          <AnimatePresence initial={false}>
            {lines.map((line, i) => <motion.li key={i} layout="position" initial={{ opacity: 0, y: 14, scale: 0.95 }} animate={{ opacity: 1, y: 0, scale: 1 }} exit={{ opacity: 0 }} transition={SPRING} className="flex gap-3 text-sm"><Avatar name={line.who} /><span><b className="block font-medium">{line.who}</b><span className="text-neutral-300">{line.text}</span></span></motion.li>)}
          </AnimatePresence>
        </ul>
      </motion.div>
    </Tile>
  );
}

function DialTile() {
  const t = useT();
  const options = [
    { label: t("Warn", "تحذير"), icon: <MessageSquareWarning className="size-4.5" /> },
    { label: t("Time out", "إسكات"), icon: <Clock className="size-4.5" /> },
    { label: t("Ban", "حظر"), icon: <Ban className="size-4.5" /> },
  ];
  const [last, setLast] = useState<string | null>(null);
  return (
    <Tile title={t("Act in one press", "تصرف بضغطة")} text={t("Every action becomes a numbered case with a reason, and members can appeal it.", "كل إجراء يصبح قضية مرقمة بسبب، ويمكن للعضو استئنافها.")} className="min-h-80 place-items-end justify-items-center bg-[radial-gradient(circle_at_50%_110%,#56d6b422,transparent_60%)] pb-10">
      <p aria-live="polite" className="absolute top-6 text-sm text-muted-foreground">{last ? `${t("Case", "القضية")} #1042: ${last}` : t("Try it. Nothing is sent.", "جربه. لن يرسل شيء.")}</p>
      <SpeedDial label={t("Example actions", "إجراءات توضيحية")} items={options.map((o) => ({ ...o, onSelect: () => setLast(o.label) }))} />
    </Tile>
  );
}

function RaidTile() {
  const t = useT();
  const ref = useRef<HTMLDivElement>(null);
  const seen = useInView(ref, { amount: 0.6 });
  const bars = [6, 10, 5, 12, 8, 14, 9, 62, 88, 100, 74, 7, 4, 6, 4, 5];
  return (
    <Tile title={t("Raids end in seconds", "الغارات تنتهي في ثوان")} text={t("A burst of new accounts or deleted channels trips the limit you chose, and the response is written down.", "موجة حسابات جديدة أو حذف قنوات تتجاوز الحد الذي اخترته، ويسجل الرد.")}>
      <div ref={ref} role="img" aria-label={t("Example: a burst of joins that triggers a lock", "مثال: موجة انضمام تفعل الإقفال")} className="flex h-48 w-full items-end gap-1.5">
        {bars.map((height, i) => <motion.i key={i} className={cn("flex-1 origin-bottom rounded-t-[4px]", height > 50 ? "bg-bad" : "bg-white/15")} style={{ height: `${height}%` }} initial={false} animate={{ scaleY: seen ? 1 : 0.02 }} transition={{ type: "spring", stiffness: 220, damping: 22, delay: seen ? i * 0.05 : 0 }} />)}
      </div>
      <motion.span initial={false} animate={{ opacity: seen ? 1 : 0, y: seen ? 0 : 10, scale: seen ? 1 : 0.9 }} transition={{ ...SPRING, delay: seen ? 0.75 : 0 }} className="absolute top-6 rounded-full bg-bad/15 px-3 py-1 text-[13px] text-bad">{t("Joins locked", "أقفل الانضمام")}</motion.span>
    </Tile>
  );
}

function LanguageTile() {
  const t = useT();
  const [lang, setLang] = useState("ar");
  const ar = lang === "ar";
  return (
    <Tile title={t("English and Arabic, properly", "العربية والإنجليزية كما يجب")} text={t("Commands, messages, rank cards and this whole dashboard, right to left included.", "الأوامر والرسائل وبطاقات الرتب ولوحة التحكم كاملة، من اليمين إلى اليسار.")} className="content-center gap-6">
      <HaloToggleGroup value={lang} onValueChange={setLang} items={[{ value: "en", label: "English" }, { value: "ar", label: "العربية" }]} />
      <motion.div layout dir={ar ? "rtl" : "ltr"} lang={lang} transition={SPRING} className="flex w-full max-w-sm items-center gap-4 rounded-2xl border bg-raised p-4">
        <motion.span layout><Avatar name="Layla" className="size-12 text-base" /></motion.span>
        <motion.div layout className="min-w-0 flex-1">
          <div className="flex justify-between text-sm"><b className="font-medium">{ar ? "ليلى" : "Layla"}</b><span className="text-muted-foreground">{ar ? "المستوى 14" : "Level 14"}</span></div>
          <div className="mt-2.5 h-2 overflow-hidden rounded-full bg-white/10"><motion.div layout className="h-full w-2/3 rounded-full bg-brand" /></div>
        </motion.div>
        <motion.b layout className="display text-2xl text-brand">#3</motion.b>
      </motion.div>
    </Tile>
  );
}

function Commands({ site }: { site: Site }) {
  const t = useT();
  const [query, setQuery] = useState("");
  const wanted = query.trim().toLowerCase().replace(/^\//, "");
  const found = site.commands.filter((c) => `${c.name} ${c.text}`.toLowerCase().includes(wanted));
  return (
    <section id="commands" className="mx-auto max-w-6xl scroll-mt-20 px-5 py-24">
      <Reveal className="flex flex-wrap items-end justify-between gap-6">
        <h2 className="display text-[clamp(2.2rem,5vw,3.5rem)]">{t(`${site.commands.length} commands`, `${site.commands.length} أمرا`)}</h2>
        <label className="flex h-12 w-full max-w-sm items-center gap-3 rounded-full border bg-card px-5 transition-colors focus-within:border-ring"><Search aria-hidden className="size-4 text-muted-foreground" /><input type="search" aria-label={t("Search commands", "ابحث في الأوامر")} placeholder={t("ticket, ban, rank", "ticket أو ban أو rank")} value={query} onChange={(event) => setQuery(event.target.value)} className="w-full bg-transparent outline-none" /></label>
      </Reveal>
      <ul className="mt-10 grid h-88 auto-rows-min gap-px overflow-y-auto rounded-2xl border bg-card p-2 sm:grid-cols-2 lg:grid-cols-3" tabIndex={0} aria-label={t("Commands", "الأوامر")}>
        <AnimatePresence mode="popLayout" initial={false}>
          {found.map((c) => <motion.li key={c.name} layout="position" initial={{ opacity: 0, scale: 0.94 }} animate={{ opacity: 1, scale: 1 }} exit={{ opacity: 0, scale: 0.94 }} transition={{ duration: 0.2 }} className="rounded-xl px-4 py-3 transition-colors hover:bg-white/5"><code dir="ltr" className="inline-block font-sans font-medium"><span className="text-brand">/</span>{c.name}</code><p className="text-sm text-muted-foreground">{c.text}</p></motion.li>)}
        </AnimatePresence>
        {found.length === 0 && <li className="col-span-full p-10 text-center text-muted-foreground">{t("No command matches.", "لا أمر مطابق.")}</li>}
      </ul>
    </section>
  );
}

/** Coloured cards after odysseyui.com's Pricing 6. Nothing is charged for, so nothing here pretends to be. */
function Pricing({ invite }: { invite: string }) {
  const t = useT();
  const cards = [
    { name: t("Support", "الدعم"), text: t("For the team that answers", "للفريق الذي يجيب"), tone: "bg-[#0d3b34]", a: "bg-[#2fbf96]", b: "bg-[#0e6d8c]", list: [t("Ticket types, forms and panels", "أنواع تذاكر ونماذج ولوحات"), t("Priorities, notes and saved replies", "أولويات وملاحظات وردود محفوظة"), t("Transcripts and ratings", "نسخ المحادثات والتقييمات"), t("Staff statistics", "إحصاءات الطاقم")] },
    { name: t("Safety", "الأمان"), text: t("For the team that keeps watch", "للفريق الذي يحرس"), tone: "bg-[#16254f]", a: "bg-[#4c7dff]", b: "bg-[#6fc3ff]", list: [t("Anti-raid, anti-nuke and anti-spam", "مكافحة الغارات والتخريب والإزعاج"), t("Cases, reports and appeals", "قضايا وبلاغات واستئنافات"), t("AutoMod from the dashboard", "AutoMod من لوحة التحكم"), t("Logs for every action", "سجل لكل إجراء")] },
    { name: t("Community", "المجتمع"), text: t("For everyone else", "للجميع"), tone: "bg-[#4a2510]", a: "bg-[#f08a3c]", b: "bg-[#ffc65c]", list: [t("Levels, rewards and rank cards", "مستويات ومكافآت وبطاقات رتب"), t("Welcome cards and verification", "بطاقات ترحيب وتحقق"), t("Giveaways and suggestions", "سحوبات واقتراحات"), t("Role panels and badges", "لوحات رتب وأوسمة")] },
  ];
  return (
    <section id="pricing" className="mx-auto max-w-6xl scroll-mt-20 px-5 py-24">
      <Reveal className="flex flex-wrap items-end justify-between gap-6">
        <h2 className="display text-[clamp(2.2rem,5vw,3.5rem)]">{t("All of it. Free.", "كل شيء. مجانا.")}</h2>
        <p className="max-w-sm text-pretty text-muted-foreground">{t("There is no paid plan and nothing is locked. Adding the bot turns on all three.", "لا توجد خطة مدفوعة ولا ميزات مقفلة. إضافة البوت تفعل الثلاثة.")}</p>
      </Reveal>
      <div className="mt-12 grid gap-4 md:grid-cols-3">
        {cards.map((card, i) => (
          <Reveal key={card.name} delay={i * 0.07} className="group rounded-[1.6rem] border bg-card p-1.5">
            <div className={cn("relative isolate overflow-hidden rounded-[1.25rem] border border-white/10 p-6", card.tone)}>
              <span aria-hidden className={cn("absolute -end-10 -top-16 -z-10 size-52 rounded-full opacity-60 blur-3xl transition-transform duration-1000 group-hover:-translate-x-16 group-hover:translate-y-10", card.a)} />
              <span aria-hidden className={cn("absolute -start-12 -bottom-20 -z-10 size-48 rounded-full opacity-40 blur-3xl transition-transform duration-1000 group-hover:translate-x-20", card.b)} />
              <h3 className="text-xl font-medium">{card.name}</h3><p className="mt-1 text-sm text-white/75">{card.text}</p>
              <p className="display mt-10 text-5xl">{t("Free", "مجاني")}</p>
              <a href={invite} className="btn mt-6 w-full border-white/15 bg-white/15 hover:bg-white/25">{t("Add to Discord", "أضفه إلى Discord")}</a>
            </div>
            <ul className="grid gap-3 p-5 text-sm">{card.list.map((x) => <li key={x} className="flex gap-2.5"><Check aria-hidden className="mt-0.5 size-4 shrink-0 text-brand" />{x}</li>)}</ul>
          </Reveal>
        ))}
      </div>
    </section>
  );
}
