import type { Metadata } from "next";
import type { ReactNode } from "react";
import { ActionProvider } from "@/components/action";
import { api, getLang, getTheme } from "@/lib/api";
import { LangProvider } from "@/lib/i18n";
import type { Site } from "@/lib/types";
import "./globals.css";

export async function generateMetadata(): Promise<Metadata> {
  const { brand } = await api<Site>("/api/site");
  return { title: { default: brand, template: `%s · ${brand}` } };
}

export default async function RootLayout({ children }: { children: ReactNode }) {
  const [lang, theme] = await Promise.all([getLang(), getTheme()]);
  const { csrf } = await api<Site>("/api/site");
  return (
    <html lang={lang} dir={lang === "ar" ? "rtl" : "ltr"} data-theme={theme} className={theme === "light" ? "" : "dark"}>
      <body>
        <LangProvider lang={lang}>
          <ActionProvider csrf={csrf ?? ""}>{children}</ActionProvider>
        </LangProvider>
      </body>
    </html>
  );
}
