import Link from "next/link";
import { getT } from "@/lib/api";

export default async function NotFound() {
  const t = await getT();
  return (
    <main className="grid min-h-[70svh] place-items-center p-6 text-center">
      <div>
        <h1 className="display text-3xl">{t("Nothing here", "لا شيء هنا")}</h1>
        <Link className="btn btn-main mt-6" href="/guilds">{t("Your servers", "خوادمك")}</Link>
      </div>
    </main>
  );
}
