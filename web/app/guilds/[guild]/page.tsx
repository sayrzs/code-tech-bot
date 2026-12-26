import { Overview } from "@/components/sections/overview";
import { api } from "@/lib/api";
import type { Overview as Data } from "@/lib/types";

export default async function Page({ params }: { params: Promise<{ guild: string }> }) {
  const { guild } = await params;
  return <Overview guild={guild} data={await api<Data>(`/api/guilds/${guild}/overview`)} />;
}
