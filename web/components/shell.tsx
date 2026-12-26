"use client";

// Modelled on https://www.odysseyui.com/docs/components/app-shells/app-shell-1:
// collapsible sidebar, search palette, breadcrumb header and an account menu.
import { Dialog } from "@base-ui/react/dialog";
import { Menu } from "@base-ui/react/menu";
import {
  Bell, ChevronsUpDown, DoorOpen, Filter, Gavel, Gift, History, Inbox, Languages, LayoutDashboard, Lightbulb, LogOut, PanelLeft,
  PanelsTopLeft, ScrollText, Search, Settings2, Shield, Tags, Trophy, UserCheck, type LucideIcon,
} from "lucide-react";
import { motion } from "motion/react";
import Link from "next/link";
import { usePathname, useRouter } from "next/navigation";
import { useEffect, useState, type ReactNode } from "react";
import { Avatar } from "@/components/bits";
import { Mark } from "@/components/mark";
import { SpeedDial } from "@/components/ui/speed-dial";
import { Tooltip, TooltipProvider } from "@/components/ui/tooltip";
import { useLang, useT, type T } from "@/lib/i18n";
import type { Shell as ShellData } from "@/lib/types";
import { cn } from "@/lib/utils";

type Item = { path: string; label: string; icon: LucideIcon; show: boolean };

function navigation(t: T, shell: ShellData): { title: string; items: Item[] }[] {
  const { manage, moderate, support } = shell;
  return [
    { title: t("Support", "الدعم"), items: [
      { path: "", label: t("Overview", "نظرة عامة"), icon: LayoutDashboard, show: true },
      { path: "tickets", label: t("Tickets", "التذاكر"), icon: Inbox, show: support },
      { path: "panels", label: t("Ticket panels", "لوحات التذاكر"), icon: PanelsTopLeft, show: manage },
    ] },
    { title: t("Safety", "الأمان"), items: [
      { path: "cases", label: t("Cases", "القضايا"), icon: Gavel, show: moderate },
      { path: "reports", label: t("Reports and appeals", "البلاغات والاستئنافات"), icon: Bell, show: moderate },
      { path: "protection", label: t("Protection", "الحماية"), icon: Shield, show: manage },
      { path: "automod", label: "AutoMod", icon: Filter, show: manage },
      { path: "logging", label: t("Logging", "السجلات"), icon: ScrollText, show: manage },
    ] },
    { title: t("Community", "المجتمع"), items: [
      { path: "welcome", label: t("Welcome", "الترحيب"), icon: DoorOpen, show: manage },
      { path: "roles", label: t("Roles", "الرتب"), icon: Tags, show: manage },
      { path: "verification", label: t("Verification", "التحقق"), icon: UserCheck, show: manage },
      { path: "levels", label: t("Levels and rewards", "المستويات والمكافآت"), icon: Trophy, show: manage },
      { path: "giveaways", label: t("Giveaways", "السحوبات"), icon: Gift, show: manage },
      { path: "suggestions", label: t("Suggestions", "الاقتراحات"), icon: Lightbulb, show: manage },
    ] },
    { title: t("Server", "الخادم"), items: [
      { path: "general", label: t("General", "عام"), icon: Settings2, show: manage },
      { path: "history", label: t("Change history", "سجل التغييرات"), icon: History, show: manage },
    ] },
  ].map((group) => ({ ...group, items: group.items.filter((item) => item.show) })).filter((group) => group.items.length > 0);
}

export function LangLink({ className }: { className?: string }) {
  const lang = useLang();
  // A plain link: the service sets the cookie and sends the reader back here.
  return (
    <a href={`/lang/${lang === "ar" ? "en" : "ar"}`} lang={lang === "ar" ? "en" : "ar"} className={cn("btn btn-ghost btn-sm", className)}>
      <Languages aria-hidden className="size-4" /><span>{lang === "ar" ? "English" : "العربية"}</span>
    </a>
  );
}

export function Account({ username, csrf, compact }: { username: string; csrf: string; compact?: boolean }) {
  const t = useT();
  const signOut = async () => {
    await fetch("/logout", { method: "POST", redirect: "manual", headers: { "x-csrf-token": csrf } });
    location.assign("/");
  };
  return (
    <Menu.Root>
      <Menu.Trigger aria-label={username} className={cn("flex items-center gap-2.5 rounded-xl p-1.5 text-start text-sm transition-colors hover:bg-white/5 data-popup-open:bg-white/5", !compact && "w-full")}>
        <Avatar name={username} />
        {!compact && <><span className="min-w-0 flex-1 truncate">{username}</span><ChevronsUpDown aria-hidden className="size-4 text-muted-foreground" /></>}
      </Menu.Trigger>
      <Menu.Portal>
        <Menu.Positioner side="top" align="start" sideOffset={8} className="z-50">
          <Menu.Popup className="min-w-48 origin-(--transform-origin) rounded-xl border bg-raised p-1 text-sm shadow-2xl shadow-black/60 transition-[transform,opacity] duration-150 data-ending-style:scale-95 data-ending-style:opacity-0 data-starting-style:scale-95 data-starting-style:opacity-0">
            <Menu.Item render={<Link href="/guilds" />} className="flex h-9 cursor-pointer items-center rounded-lg px-3 outline-none data-highlighted:bg-white/8">{t("Your servers", "خوادمك")}</Menu.Item>
            <Menu.Item render={<Link href="/appeals" />} className="flex h-9 cursor-pointer items-center rounded-lg px-3 outline-none data-highlighted:bg-white/8">{t("Your appeals", "استئنافاتك")}</Menu.Item>
            <Menu.Item onClick={signOut} className="flex h-9 cursor-pointer items-center gap-2 rounded-lg px-3 outline-none data-highlighted:bg-white/8"><LogOut aria-hidden className="size-4" />{t("Sign out", "خروج")}</Menu.Item>
          </Menu.Popup>
        </Menu.Positioner>
      </Menu.Portal>
    </Menu.Root>
  );
}

function Palette({ open, onOpenChange, groups, base }: { open: boolean; onOpenChange: (open: boolean) => void; groups: ReturnType<typeof navigation>; base: string }) {
  const t = useT();
  const router = useRouter();
  const [query, setQuery] = useState("");
  const [at, setAt] = useState(0);
  const found = groups.flatMap((g) => g.items).filter((item) => `${item.label} ${item.path}`.toLowerCase().includes(query.trim().toLowerCase()));
  const go = (item?: Item) => {
    if (!item) return;
    onOpenChange(false);
    setQuery("");
    router.push(item.path ? `${base}/${item.path}` : base);
  };
  return (
    <Dialog.Root open={open} onOpenChange={onOpenChange}>
      <Dialog.Portal>
        <Dialog.Backdrop className="fixed inset-0 z-50 bg-black/60 backdrop-blur-sm transition-opacity data-ending-style:opacity-0 data-starting-style:opacity-0" />
        <Dialog.Popup className="fixed inset-x-4 top-[14vh] z-50 mx-auto max-w-lg overflow-hidden rounded-2xl border bg-card shadow-2xl shadow-black transition-[transform,opacity] duration-200 ease-[cubic-bezier(.2,1.2,.4,1)] data-ending-style:scale-95 data-ending-style:opacity-0 data-starting-style:scale-95 data-starting-style:opacity-0">
          <Dialog.Title className="sr-only">{t("Go to a page", "انتقل إلى صفحة")}</Dialog.Title>
          <div className="flex items-center gap-3 border-b px-4">
            <Search aria-hidden className="size-4 text-muted-foreground" />
            <input
              autoFocus role="combobox" aria-expanded aria-controls="palette" aria-activedescendant={found[at] && `go-${found[at].path}`} aria-label={t("Search pages", "ابحث في الصفحات")}
              placeholder={t("Search pages", "ابحث في الصفحات")} value={query} className="h-13 w-full bg-transparent outline-none"
              onChange={(event) => { setQuery(event.target.value); setAt(0); }}
              onKeyDown={(event) => {
                if (event.key === "ArrowDown") { event.preventDefault(); setAt((n) => Math.min(n + 1, found.length - 1)); }
                if (event.key === "ArrowUp") { event.preventDefault(); setAt((n) => Math.max(n - 1, 0)); }
                if (event.key === "Enter") go(found[at]);
              }}
            />
          </div>
          <ul id="palette" role="listbox" className="max-h-80 overflow-y-auto p-2">
            {found.map((item, index) => (
              <li key={item.path} id={`go-${item.path}`} role="option" aria-selected={index === at} onPointerMove={() => setAt(index)} onClick={() => go(item)} className={cn("flex h-10 cursor-pointer items-center gap-3 rounded-xl px-3 text-sm", index === at && "bg-white/8")}>
                <item.icon aria-hidden className="size-4 text-muted-foreground" />{item.label}
              </li>
            ))}
            {found.length === 0 && <li className="p-6 text-center text-sm text-muted-foreground">{t("No page matches.", "لا صفحة مطابقة.")}</li>}
          </ul>
        </Dialog.Popup>
      </Dialog.Portal>
    </Dialog.Root>
  );
}

export function Shell({ shell, children }: { shell: ShellData; children: ReactNode }) {
  const t = useT();
  const groups = navigation(t, shell);
  const base = `/guilds/${shell.id}`;
  const path = usePathname();
  const section = path.slice(base.length + 1).split("/")[0] ?? "";
  const [wide, setWide] = useState(true);
  const [palette, setPalette] = useState(false);
  const [drawer, setDrawer] = useState(false);

  useEffect(() => setDrawer(false), [path]);
  useEffect(() => {
    const keys = (event: KeyboardEvent) => {
      if (!(event.metaKey || event.ctrlKey)) return;
      if (event.key === "k") { event.preventDefault(); setPalette((on) => !on); }
      if (event.key === "b") { event.preventDefault(); setWide((on) => !on); }
    };
    addEventListener("keydown", keys);
    return () => removeEventListener("keydown", keys);
  }, []);

  const current = groups.flatMap((g) => g.items).find((item) => item.path === section);
  const sidebar = (full: boolean, id: string) => (
    <>
      <Link href="/guilds" aria-label={t("Switch server", "تبديل الخادم")} className="flex h-12 items-center gap-2.5 rounded-xl px-1.5 transition-colors hover:bg-white/5">
        <Avatar name={shell.name} className="size-8 rounded-[10px] text-sm" />
        {full && <><span className="min-w-0 flex-1"><b dir="auto" className="block truncate text-sm font-medium">{shell.name}</b><small className="block text-xs text-muted-foreground">{shell.brand}</small></span><ChevronsUpDown aria-hidden className="size-4 text-muted-foreground" /></>}
      </Link>
      <Tooltip content={t("Search pages", "ابحث في الصفحات")} side="inline-end" disabled={full}>
        <button type="button" onClick={() => { setDrawer(false); setPalette(true); }} aria-label={t("Search pages", "ابحث في الصفحات")} className="mt-3 flex h-9 w-full items-center gap-2.5 rounded-xl bg-white/[0.05] px-3 text-sm text-muted-foreground transition-colors hover:text-foreground">
          <Search aria-hidden className="size-4 shrink-0" />{full && <><span className="flex-1 text-start">{t("Search", "بحث")}</span><kbd dir="ltr" className="font-sans text-xs">Ctrl K</kbd></>}
        </button>
      </Tooltip>
      <nav aria-label={t("Server pages", "صفحات الخادم")} className="-mx-1 mt-4 flex-1 overflow-x-hidden overflow-y-auto px-1 pb-4">
        {groups.map((group) => (
          <div key={group.title} className="mb-4">
            {full ? <p className="mb-1 px-3 text-xs text-muted-foreground">{group.title}</p> : <hr className="mx-2 mb-2" />}
            {group.items.map((item) => {
              const active = item.path === section;
              return (
                <Tooltip key={item.path} content={item.label} side="inline-end" disabled={full}>
                  <Link href={item.path ? `${base}/${item.path}` : base} aria-label={item.label} aria-current={active ? "page" : undefined} className={cn("relative flex h-9 items-center gap-2.5 rounded-xl px-3 text-sm transition-colors", active ? "text-foreground" : "text-muted-foreground hover:text-foreground")}>
                    {active && <motion.span layoutId={`here-${id}`} aria-hidden className="absolute inset-0 rounded-xl bg-white/[0.08]" transition={{ type: "spring", stiffness: 420, damping: 34 }} />}
                    <item.icon aria-hidden className={cn("relative size-4 shrink-0", active && "text-brand")} />
                    {full && <span className="relative truncate">{item.label}</span>}
                  </Link>
                </Tooltip>
              );
            })}
          </div>
        ))}
      </nav>
      <Account username={shell.username} csrf={shell.csrf} compact={!full} />
    </>
  );

  return (
    <TooltipProvider>
      <a href="#main" className="sr-only focus:not-sr-only focus:fixed focus:start-3 focus:top-3 focus:z-50 focus:rounded-lg focus:bg-foreground focus:px-3 focus:py-2 focus:text-background">{t("Skip to content", "تخط إلى المحتوى")}</a>
      <div className="flex min-h-svh">
        <motion.aside initial={false} animate={{ width: wide ? 256 : 68 }} transition={{ type: "spring", stiffness: 380, damping: 36 }} className="sticky top-0 hidden h-svh shrink-0 flex-col overflow-hidden p-3 lg:flex">
          {sidebar(wide, "side")}
        </motion.aside>
        <Dialog.Root open={drawer} onOpenChange={setDrawer}>
          <Dialog.Portal>
            <Dialog.Backdrop className="fixed inset-0 z-40 bg-black/60 transition-opacity data-ending-style:opacity-0 data-starting-style:opacity-0" />
            <Dialog.Popup className="fixed inset-y-0 start-0 z-40 flex w-72 flex-col border-e bg-background p-3 transition-transform duration-300 ease-[cubic-bezier(.2,.9,.3,1)] data-ending-style:-translate-x-full data-starting-style:-translate-x-full rtl:data-ending-style:translate-x-full rtl:data-starting-style:translate-x-full">
              <Dialog.Title className="sr-only">{t("Menu", "القائمة")}</Dialog.Title>
              {sidebar(true, "drawer")}
            </Dialog.Popup>
          </Dialog.Portal>
        </Dialog.Root>
        <div className="min-w-0 flex-1 lg:py-2 lg:pe-2">
          <div className="min-h-full bg-[#0d1016] lg:rounded-3xl lg:border">
            <header className="sticky top-0 z-30 flex h-14 items-center gap-1 border-b bg-[#0d1016]/85 px-3 backdrop-blur lg:rounded-t-3xl lg:px-4">
              <button type="button" className="btn btn-ghost btn-sm px-2 lg:hidden" aria-label={t("Menu", "القائمة")} onClick={() => setDrawer(true)}><PanelLeft className="flip size-4" /></button>
              <button type="button" className="btn btn-ghost btn-sm hidden px-2 lg:inline-flex" aria-label={t("Collapse sidebar", "طي القائمة")} aria-pressed={!wide} onClick={() => setWide(!wide)}><PanelLeft className="flip size-4" /></button>
              <ol aria-label={t("You are here", "موقعك")} className="flex min-w-0 flex-1 items-center gap-2 px-1 text-sm">
                <li dir="auto" className="hidden truncate text-muted-foreground sm:block">{shell.name}</li>
                <li aria-hidden className="hidden text-muted-foreground sm:block">/</li>
                <li className="truncate font-medium">{current?.label}</li>
              </ol>
              <LangLink className="max-sm:[&_span]:sr-only" />
              <Link href="/" aria-label={shell.brand} className="p-1.5"><Mark className="size-5" /></Link>
            </header>
            <main id="main" tabIndex={-1} className="mx-auto w-full max-w-6xl p-4 pb-28 outline-none md:p-8 md:pb-28">{children}</main>
          </div>
        </div>
      </div>
      <Palette open={palette} onOpenChange={setPalette} groups={groups} base={base} />
      {shell.moderate && (
        <SpeedDial
          label={t("Quick actions", "إجراءات سريعة")} className="fixed end-8 bottom-8 z-20 max-lg:hidden"
          items={[
            { label: t("Act on a member", "إجراء ضد عضو"), icon: <Gavel className="size-4.5" />, href: `${base}/cases?new=1` },
            ...(shell.manage ? [
              { label: t("Start a giveaway", "ابدأ سحبا"), icon: <Gift className="size-4.5" />, href: `${base}/giveaways?new=1` },
              { label: t("Edit ticket panels", "عدل لوحات التذاكر"), icon: <PanelsTopLeft className="size-4.5" />, href: `${base}/panels` },
            ] : []),
          ]}
        />
      )}
    </TooltipProvider>
  );
}

export function Title({ children, note, action }: { children: ReactNode; note?: ReactNode; action?: ReactNode }) {
  return (
    <div className="mb-6 flex flex-wrap items-center justify-between gap-4">
      <div><h1 className="display text-[1.75rem]">{children}</h1>{note && <p className="mt-2 text-sm text-muted-foreground">{note}</p>}</div>
      {action}
    </div>
  );
}
