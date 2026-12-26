"use client";

import { Menu } from "@base-ui/react/menu";
import { Check, Palette } from "lucide-react";
import { useState } from "react";
import { useT } from "@/lib/i18n";

/** Colours shown in the menu: background, card, accent. */
const SWATCHES = {
  aurora: ["#090b10", "#56d6b4"], midnight: ["#0b0e1d", "#7c9bff"], ember: ["#150f0c", "#ff9a5c"], rose: ["#140d13", "#f58ac0"], light: ["#f8f9fb", "#0c8f71"],
} as const;

export function ThemePicker() {
  const t = useT();
  const [chosen, setChosen] = useState<string | undefined>();
  const names = { aurora: t("Aurora", "شفق"), midnight: t("Midnight", "منتصف الليل"), ember: t("Ember", "جمر"), rose: t("Rose", "وردي"), light: t("Light", "فاتح") };
  const choose = (theme: string) => {
    const root = document.documentElement;
    root.dataset.theme = theme;
    root.classList.toggle("dark", theme !== "light");
    document.cookie = `theme=${theme}; path=/; max-age=31536000; samesite=lax`;
    setChosen(theme);
  };
  return (
    <Menu.Root onOpenChange={() => setChosen(document.documentElement.dataset.theme)}>
      <Menu.Trigger aria-label={t("Theme", "المظهر")} className="btn btn-ghost btn-sm px-2"><Palette aria-hidden className="size-4" /></Menu.Trigger>
      <Menu.Portal>
        <Menu.Positioner align="end" sideOffset={8} className="z-50">
          <Menu.Popup className="min-w-44 origin-(--transform-origin) rounded-xl border bg-raised p-1 text-sm shadow-xl shadow-black/30 transition-[transform,opacity] duration-150 data-ending-style:scale-95 data-ending-style:opacity-0 data-starting-style:scale-95 data-starting-style:opacity-0">
            <Menu.RadioGroup value={chosen} onValueChange={choose}>
              {(Object.keys(SWATCHES) as (keyof typeof SWATCHES)[]).map((theme) => (
                <Menu.RadioItem key={theme} value={theme} closeOnClick={false} className="flex h-9 cursor-pointer items-center gap-3 rounded-lg px-2.5 outline-none data-highlighted:bg-foreground/8">
                  <span aria-hidden className="size-5 rounded-full border border-foreground/20" style={{ background: `linear-gradient(135deg, ${SWATCHES[theme][0]} 50%, ${SWATCHES[theme][1]} 50%)` }} />
                  <span className="flex-1">{names[theme]}</span>
                  <Menu.RadioItemIndicator><Check className="size-4 text-brand" /></Menu.RadioItemIndicator>
                </Menu.RadioItem>
              ))}
            </Menu.RadioGroup>
          </Menu.Popup>
        </Menu.Positioner>
      </Menu.Portal>
    </Menu.Root>
  );
}
