"use client";

import { useT } from "@/lib/i18n";

export default function Problem({ reset }: { reset: () => void }) {
  const t = useT();
  return (
    <main className="grid min-h-[70svh] place-items-center p-6 text-center">
      <div>
        <h1 className="display text-3xl">{t("This page did not load", "تعذر تحميل الصفحة")}</h1>
        <p className="mt-3 text-muted-foreground">{t("Discord or the service did not answer. Nothing was changed.", "لم يستجب Discord أو الخدمة. لم يتغير شيء.")}</p>
        <button className="btn btn-main mt-6" onClick={reset}>{t("Try again", "حاول مجددا")}</button>
      </div>
    </main>
  );
}
