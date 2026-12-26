import { Inbox, Plus } from "lucide-react";
import { Empty, GuildIcon } from "@/components/bits";
import { PublicPage } from "@/components/public";
import { NavLink } from "@/components/shell";
import { api, getT } from "@/lib/api";
import type { Site } from "@/lib/types";

type Guild = { id: string; name: string; icon: string | null };
type Listed = Guild & { open: number; manage: boolean };

export default async function Servers({ searchParams }: { searchParams: Promise<{ problem?: string }> }) {
  const [t, site, { listed, addable, invite }, { problem }] = await Promise.all([
    getT(), api<Site>("/api/site"), api<{ listed: Listed[]; addable: Guild[]; invite: string }>("/api/guilds"), searchParams,
  ]);
  return (
    <PublicPage site={site} wide>
      <h1 className="display text-4xl">{t("Your servers", "خوادمك")}</h1>
      {problem === "access" && <p role="alert" className="mt-5 rounded-xl bg-warn/10 px-4 py-3 text-sm">{t("You do not have access to that page.", "ليس لديك حق الوصول إلى تلك الصفحة.")}</p>}
      {listed.length + addable.length === 0 && <div className="mt-8"><Empty>{t("No server here grants you access. You need Manage Server, or a staff role configured by an administrator.", "لا يمنحك أي خادم هنا حق الوصول. تحتاج صلاحية إدارة الخادم أو رتبة طاقم يحددها مسؤول.")}</Empty></div>}
      <ul className="mt-8 grid gap-4 sm:grid-cols-2 lg:grid-cols-3">
        {listed.map((guild) => (
          <li key={guild.id}>
            <NavLink href={`/guilds/${guild.id}`} className="panel relative isolate flex h-40 flex-col justify-end overflow-hidden p-5 transition-[transform,border-color] duration-200 hover:-translate-y-1 hover:border-brand/50">
              {/* The server's own icon, enlarged, colours the card. */}
              <GuildIcon id={guild.id} name={guild.name} icon={guild.icon} className="absolute inset-0 -z-20 size-full scale-125 rounded-none opacity-35 blur-2xl" />
              <span aria-hidden className="absolute inset-0 -z-10 bg-linear-to-t from-card via-card/70 to-transparent" />
              <GuildIcon id={guild.id} name={guild.name} icon={guild.icon} className="mb-3 size-12 rounded-2xl text-lg" />
              <b dir="auto" className="block truncate text-lg font-medium">{guild.name}</b>
              <span className="flex items-center gap-1.5 text-sm text-muted-foreground"><Inbox aria-hidden className="size-3.5" />{guild.open} {t("open tickets", "تذاكر مفتوحة")}{!guild.manage && ` · ${t("Staff", "طاقم")}`}</span>
            </NavLink>
          </li>
        ))}
        {addable.map((guild) => (
          <li key={guild.id}>
            <a href={`${invite}&guild_id=${guild.id}`} className="group flex h-40 flex-col justify-end rounded-2xl border border-dashed p-5 transition-colors duration-200 hover:border-brand/60 hover:bg-card">
              <GuildIcon id={guild.id} name={guild.name} icon={guild.icon} className="mb-3 size-12 rounded-2xl text-lg opacity-50 transition-opacity group-hover:opacity-100" />
              <b dir="auto" className="block truncate text-lg font-medium text-muted-foreground">{guild.name}</b>
              <span className="flex items-center gap-1.5 text-sm text-brand"><Plus aria-hidden className="size-3.5" />{t("Add the bot", "أضف البوت")}</span>
            </a>
          </li>
        ))}
      </ul>
    </PublicPage>
  );
}
