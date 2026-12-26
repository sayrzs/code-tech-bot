"use client";

import { Combobox } from "@base-ui/react/combobox";
import { Check, ChevronDown, Hash, Megaphone, AtSign, Folder, X } from "lucide-react";
import { useTouch } from "@/components/action";
import { useT } from "@/lib/i18n";
import type { Channel, Role } from "@/lib/types";
import { hex } from "@/lib/utils";

type Item = { value: string; label: string; color?: number; type?: number };
type Group = { value: string; items: Item[] };

const Icon = ({ item }: { item: Item }) => {
  if (item.type === 4) return <Folder aria-hidden className="size-4 shrink-0 text-muted-foreground" />;
  if (item.type === 5) return <Megaphone aria-hidden className="size-4 shrink-0 text-muted-foreground" />;
  if (item.type !== undefined) return <Hash aria-hidden className="size-4 shrink-0 text-muted-foreground" />;
  return <AtSign aria-hidden className="size-4 shrink-0" style={{ color: item.color ? hex(item.color) : undefined }} />;
};

/** A dropdown with a search box. Channels are grouped by category, in the order Discord shows them. */
function Picker({ name, label, groups, value, none }: { name: string; label: string; groups: Group[]; value?: string; none?: string }) {
  const t = useT();
  const touch = useTouch();
  const all = groups.flatMap((group) => group.items);
  // A value that no longer exists stays visible instead of being dropped silently.
  const start = value ? (all.find((item) => item.value === value) ?? { value, label: value }) : null;
  return (
    <div>
      <Combobox.Root autoHighlight items={groups} defaultValue={start} name={name} required={none === undefined} onValueChange={touch}>
        <Combobox.Label className="label">{label}</Combobox.Label>
        <div className="relative">
          <Combobox.Trigger className="field flex h-10 items-center gap-2 py-0 pe-9 text-start data-popup-open:border-ring">
            <Combobox.Value>
              {(item: Item | null) => item ? <><Icon item={item} /><span dir="auto" className="truncate">{item.label}</span></> : <span className="text-muted-foreground">{none ?? t("Choose", "اختر")}</span>}
            </Combobox.Value>
            <ChevronDown aria-hidden className="absolute end-3 size-4 text-muted-foreground" />
          </Combobox.Trigger>
          {none !== undefined && <Combobox.Clear aria-label={t("Clear", "مسح")} className="absolute end-9 top-1/2 -translate-y-1/2 rounded p-1 text-muted-foreground hover:text-foreground"><X className="size-3.5" /></Combobox.Clear>}
        </div>
        <Combobox.Portal>
          <Combobox.Positioner sideOffset={6} className="z-50">
            <Combobox.Popup className="flex max-h-80 w-(--anchor-width) min-w-60 origin-(--transform-origin) flex-col overflow-hidden rounded-xl border bg-raised text-sm shadow-xl shadow-black/30 transition-[transform,opacity] duration-150 data-ending-style:scale-97 data-ending-style:opacity-0 data-starting-style:scale-97 data-starting-style:opacity-0">
              <Combobox.Input placeholder={t("Search", "بحث")} aria-label={`${t("Search", "بحث")}: ${label}`} className="h-10 shrink-0 border-b bg-transparent px-3 outline-none placeholder:text-muted-foreground" />
              <Combobox.Empty className="px-3 text-muted-foreground not-empty:py-5 not-empty:text-center">{t("Nothing matches.", "لا نتائج.")}</Combobox.Empty>
              <Combobox.List className="overflow-y-auto overscroll-contain p-1 empty:hidden">
                {(group: Group) => (
                  <Combobox.Group key={group.value} items={group.items}>
                    {group.value && <Combobox.GroupLabel dir="auto" className="px-2.5 pt-2.5 pb-1 text-xs text-muted-foreground">{group.value}</Combobox.GroupLabel>}
                    <Combobox.Collection>
                      {(item: Item) => (
                        <Combobox.Item key={item.value} value={item} className="flex h-9 cursor-pointer items-center gap-2 rounded-lg px-2.5 outline-none data-highlighted:bg-foreground/8">
                          <Icon item={item} /><span dir="auto" className="flex-1 truncate">{item.label}</span>
                          <Combobox.ItemIndicator><Check className="size-4 text-brand" /></Combobox.ItemIndicator>
                        </Combobox.Item>
                      )}
                    </Combobox.Collection>
                  </Combobox.Group>
                )}
              </Combobox.List>
            </Combobox.Popup>
          </Combobox.Positioner>
        </Combobox.Portal>
      </Combobox.Root>
    </div>
  );
}

export function ChannelPick({ channels, types = [0, 5], ...rest }: { name: string; label: string; channels: Channel[]; types?: number[]; value?: string; none?: string }) {
  const groups = new Map<string, Item[]>();
  for (const c of channels.filter((c) => types.includes(c.type))) {
    const key = c.parent ?? "";
    groups.set(key, [...(groups.get(key) ?? []), { value: c.id, label: c.name, type: c.type }]);
  }
  return <Picker {...rest} groups={[...groups].map(([value, items]) => ({ value, items }))} />;
}

export function RolePick({ roles, ...rest }: { name: string; label: string; roles: Role[]; value?: string; none?: string }) {
  return <Picker {...rest} groups={[{ value: "", items: roles.map((r) => ({ value: r.id, label: r.name, color: r.color })) }]} />;
}
