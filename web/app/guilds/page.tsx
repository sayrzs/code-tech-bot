import { ArrowRight, Plus } from "lucide-react";
import Link from "next/link";
import { Avatar, Empty } from "@/components/bits";
import { PublicPage } from "@/components/public";
import { api, getT } from "@/lib/api";
import type { Site } from "@/lib/types";

type Guild = { id: string; name: string; icon: string | null };

function Icon({ guild }: { guild: Guild }) {
  // eslint-disable-next-line @next/next/no-img-element
  return guild.icon ? <img src={`https://cdn.discordapp.com/icons/${guild.id}/${guild.icon}.webp?size=96`} alt="" className="size-11 rounded-2xl" /> : <Avatar name={guild.name} className="size-11 rounded-2xl text-base" />;
}

export default async function Servers({ searchParams }: { searchParams: Promise<{ problem?: string }> }) {
  const t = await getT();
  const { listed, addable, invite } = await api<{ listed: Guild[]; addable: Guild[]; invite: string }>("/api/guilds");
  const denied = (await searchParams).problem === "access";
  return (
    <PublicPage site={await api<Site>("/api/site")}>
      <h1 className="display text-4xl">{t("Your servers", "خوادمك")}</h1>
      {denied && <p role="alert" className="mt-5 rounded-xl bg-warn/10 px-4 py-3 text-sm">{t("You do not have access to that page.", "ليس لديك حق الوصول إلى تلك الصفحة.")}</p>}
      <div className="mt-8 grid gap-3">
        {listed.length + addable.length === 0 && <Empty>{t("No server here grants you access. You need Manage Server, or a staff role configured by an administrator.", "لا يمنحك أي خادم هنا حق الوصول. تحتاج صلاحية إدارة الخادم أو رتبة طاقم يحددها مسؤول.")}</Empty>}
        {listed.map((guild) => (
          <Link key={guild.id} href={`/guilds/${guild.id}`} className="group panel flex items-center gap-4 p-4 transition-[transform,background-color] duration-300 hover:-translate-y-0.5 hover:bg-raised">
            <Icon guild={guild} /><b dir="auto" className="min-w-0 flex-1 truncate font-medium">{guild.name}</b>
            <ArrowRight aria-hidden className="flip size-5 text-muted-foreground transition-[translate] duration-300 group-hover:translate-x-1 rtl:group-hover:-translate-x-1" />
          </Link>
        ))}
        {addable.map((guild) => (
          <div key={guild.id} className="flex items-center gap-4 rounded-2xl border border-dashed p-4">
            <Icon guild={guild} /><b dir="auto" className="min-w-0 flex-1 truncate font-medium text-muted-foreground">{guild.name}</b>
            <a href={`${invite}&guild_id=${guild.id}`} className="btn"><Plus aria-hidden className="size-4" />{t("Add the bot", "أضف البوت")}</a>
          </div>
        ))}
      </div>
    </PublicPage>
  );
}
