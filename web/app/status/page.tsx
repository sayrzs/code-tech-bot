import type { Metadata } from "next";
import { Live } from "@/components/live";
import { PublicPage } from "@/components/public";
import { api, getT } from "@/lib/api";
import type { Site } from "@/lib/types";

export async function generateMetadata(): Promise<Metadata> {
  return { title: (await getT())("Status", "الحالة") };
}

export default async function StatusPage() {
  const site = await api<Site>("/api/site");
  return <PublicPage site={site}><Live first={site.health} /></PublicPage>;
}
