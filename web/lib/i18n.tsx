"use client";

import { createContext, useContext, type ReactNode } from "react";

export type Lang = "en" | "ar";
export type T = (en: string, ar: string) => string;

const LangContext = createContext<Lang>("en");

export function LangProvider({ lang, children }: { lang: Lang; children: ReactNode }) {
  return <LangContext.Provider value={lang}>{children}</LangContext.Provider>;
}

export const useLang = () => useContext(LangContext);

export function useT(): T {
  const lang = useLang();
  return (en, ar) => (lang === "ar" ? ar : en);
}
