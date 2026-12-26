import { notFound } from "next/navigation";
import type { ComponentType } from "react";
import * as sections from "@/components/sections/all";
import { api } from "@/lib/api";

type Props = { params: Promise<{ guild: string; section: string }>; searchParams: Promise<Record<string, string | string[] | undefined>> };

// Each section reads the endpoint of the same name.
const PAGES: Record<string, ComponentType<{ guild: string; data: never; query: Record<string, string> }>> = {
  tickets: sections.Tickets, panels: sections.Panels, cases: sections.Cases, reports: sections.Reports, protection: sections.Protection,
  automod: sections.Automod, logging: sections.Logging, welcome: sections.Welcome, roles: sections.Roles, verification: sections.Verification,
  levels: sections.Levels, applications: sections.Applications, giveaways: sections.Giveaways, suggestions: sections.Suggestions, general: sections.General, history: sections.History,
};

export default async function Page({ params, searchParams }: Props) {
  const { guild, section } = await params;
  if (!Object.hasOwn(PAGES, section)) notFound();
  const Section = PAGES[section]!;
  const query = Object.fromEntries(Object.entries(await searchParams).filter((pair): pair is [string, string] => typeof pair[1] === "string"));
  const data = await api<never>(`/api/guilds/${guild}/${section}?${new URLSearchParams(query)}`);
  return <Section guild={guild} data={data} query={query} />;
}
