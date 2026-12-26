import "server-only";
import { cookies, headers } from "next/headers";
import { notFound, redirect } from "next/navigation";
import { cache } from "react";
import type { Lang, T } from "./i18n";

const API = process.env.API_URL ?? "http://127.0.0.1:8080";

/** Read from the Rust service as the person making this request. Repeated reads in one render are shared. */
export const api = cache(async <R>(path: string): Promise<R> => {
  const incoming = await headers();
  const response = await fetch(API + path, {
    cache: "no-store",
    headers: { cookie: incoming.get("cookie") ?? "", "accept-language": incoming.get("accept-language") ?? "" },
  });
  if (response.ok) return response.json();
  if (response.status === 401) redirect(`/?problem=session&next=${encodeURIComponent(incoming.get("x-path") ?? "/guilds")}`);
  if (response.status === 403) redirect("/guilds?problem=access");
  if (response.status === 404) notFound();
  throw new Error(`The service answered ${response.status} for ${path}`);
}) as <R>(path: string) => Promise<R>;

export async function getLang(): Promise<Lang> {
  const chosen = (await cookies()).get("lang")?.value ?? (await headers()).get("accept-language") ?? "";
  return chosen.startsWith("ar") ? "ar" : "en";
}

export const THEMES = ["aurora", "midnight", "ember", "rose", "light"] as const;

export async function getTheme(): Promise<string> {
  const chosen = (await cookies()).get("theme")?.value;
  return THEMES.find((theme) => theme === chosen) ?? "aurora";
}

export async function getT(): Promise<T> {
  const lang = await getLang();
  return (en, ar) => (lang === "ar" ? ar : en);
}
