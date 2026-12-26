import { Landing } from "@/components/landing/landing";
import { api } from "@/lib/api";
import type { Site } from "@/lib/types";

export default async function Home({ searchParams }: { searchParams: Promise<{ next?: string | string[]; problem?: string | string[] }> }) {
  const { next, problem } = await searchParams;
  return <Landing site={await api<Site>("/api/site")} next={typeof next === "string" ? next : "/guilds"} problem={typeof problem === "string" ? problem : undefined} />;
}
