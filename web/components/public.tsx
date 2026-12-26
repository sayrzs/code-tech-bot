import Link from "next/link";
import type { ReactNode } from "react";
import { Mark } from "@/components/mark";
import { Account, LangLink } from "@/components/shell";
import type { Site } from "@/lib/types";

/** The frame of pages that belong to no server. */
export function PublicPage({ site, children }: { site: Site; children: ReactNode }) {
  return (
    <>
      <header className="mx-auto flex h-16 max-w-3xl items-center gap-2 px-5">
        <Link href="/" className="me-auto flex items-center gap-2.5 font-medium"><Mark />{site.brand}</Link>
        <LangLink />
        {site.username && site.csrf && <Account username={site.username} csrf={site.csrf} compact />}
      </header>
      <main className="mx-auto max-w-3xl animate-rise px-5 pt-10 pb-24">{children}</main>
    </>
  );
}
