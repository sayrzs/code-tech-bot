import { TicketDesk } from "@/components/sections/ticket-desk";
import { api } from "@/lib/api";
import type { TicketDetail } from "@/lib/types";

export default async function Page({ params }: { params: Promise<{ guild: string; id: string }> }) {
  const { guild, id } = await params;
  return <TicketDesk guild={guild} data={await api<TicketDetail>(`/api/guilds/${guild}/tickets/${encodeURIComponent(id)}`)} />;
}
