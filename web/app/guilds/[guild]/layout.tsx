import type { Metadata } from "next";
import type { ReactNode } from "react";
import { Shell } from "@/components/shell";
import { api } from "@/lib/api";
import type { Shell as ShellData } from "@/lib/types";

type Props = { params: Promise<{ guild: string }>; children: ReactNode };

export async function generateMetadata({ params }: Props): Promise<Metadata> {
  return { title: (await api<ShellData>(`/api/guilds/${(await params).guild}`)).name };
}

export default async function GuildLayout({ params, children }: Props) {
  return <Shell shell={await api<ShellData>(`/api/guilds/${(await params).guild}`)}>{children}</Shell>;
}
