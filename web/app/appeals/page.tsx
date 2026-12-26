import type { Metadata } from "next";
import { AppealForm } from "@/components/appeal-form";
import { PublicPage } from "@/components/public";
import { api, getT } from "@/lib/api";
import type { Site } from "@/lib/types";

export async function generateMetadata(): Promise<Metadata> {
  return { title: (await getT())("Appeals", "الاستئنافات") };
}

export default async function Appeals({ searchParams }: { searchParams: Promise<{ ref?: string | string[] }> }) {
  const t = await getT();
  const site = await api<Site>("/api/site");
  const ref = (await searchParams).ref;
  const reference = typeof ref === "string" ? ref : "";
  return (
    <PublicPage site={site}>
      <h1 className="display text-4xl">{t("Appeals", "الاستئنافات")}</h1>
      <p className="mt-3 text-muted-foreground">{t("Ask a server's staff to look again at an action taken against you.", "اطلب من طاقم الخادم إعادة النظر في إجراء اتخذ ضدك.")}</p>
      {site.username ? <AppealForm reference={reference} list={(await api<{ list: { case: number; kind: string; status: string; decision: string }[] }>("/api/appeals")).list} /> : (
        <a href={`/auth/discord?next=${encodeURIComponent(`/appeals?ref=${encodeURIComponent(reference)}`)}`} className="btn btn-main mt-8">{t("Sign in with Discord", "الدخول عبر Discord")}</a>
      )}
    </PublicPage>
  );
}
