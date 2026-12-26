"use client";

// The speed dial of https://lab.xevrion.dev/lab/gooey-menu, reworked to take its own items and links.
import { Plus } from "lucide-react";
import { motion, useReducedMotion } from "motion/react";
import Link from "next/link";
import { useId, useRef, useState, type ReactNode } from "react";
import { Tooltip } from "@/components/ui/tooltip";
import { cn } from "@/lib/utils";

export type DialItem = { label: string; icon: ReactNode; href?: string; onSelect?: () => void };

const SPRING = { type: "spring", stiffness: 340, damping: 22, mass: 0.9 } as const;
const SNAP = { type: "spring", stiffness: 420, damping: 30 } as const;
const SIZE = 48;
const STEP = 60;

export function SpeedDial({ items, label, className }: { items: DialItem[]; label: string; className?: string }) {
  const [open, setOpen] = useState(false);
  const still = useReducedMotion();
  const goo = useId().replace(/[^a-z0-9]/gi, "");
  const trigger = useRef<HTMLButtonElement>(null);
  const move = (index: number) =>
    still ? { duration: 0 } : open ? { ...SPRING, delay: index * 0.05 } : { ...SNAP, delay: (items.length - 1 - index) * 0.03 };
  const at = (index: number) => ({ y: open ? -STEP * (index + 1) : 0, scale: open ? 1 : 0.6 });
  const spot = "absolute inset-x-0 bottom-0 size-12 rounded-full";

  return (
    <div
      className={cn("relative size-12", className)}
      onKeyDown={(event) => { if (event.key === "Escape" && open) { setOpen(false); trigger.current?.focus(); } }}
      onBlur={(event) => { if (!event.currentTarget.contains(event.relatedTarget)) setOpen(false); }}
    >
      <svg aria-hidden className="absolute size-0">
        <filter id={goo} x="-50%" y="-50%" width="200%" height="200%">
          <feGaussianBlur in="SourceGraphic" stdDeviation="7" result="blur" />
          <feColorMatrix in="blur" values="1 0 0 0 0  0 1 0 0 0  0 0 1 0 0  0 0 0 22 -10" result="goo" />
          <feComposite in="SourceGraphic" in2="goo" operator="atop" />
        </filter>
      </svg>
      {/* The liquid: shapes that come near each other melt together. */}
      <div aria-hidden className="pointer-events-none absolute inset-x-[-20px] bottom-[-20px] p-5" style={{ height: SIZE + STEP * items.length + 40, filter: still ? undefined : `url(#${goo})` }}>
        <div className="relative size-full">
          <div className={cn(spot, "bg-foreground")} />
          {items.map((item, index) => <motion.div key={item.label} initial={false} animate={at(index)} transition={move(index)} className={cn(spot, "bg-foreground")} />)}
        </div>
      </div>
      {items.map((item, index) => {
        const props = {
          "aria-label": item.label, tabIndex: open ? 0 : -1, className: "grid size-full place-items-center rounded-full text-background",
          onClick: () => { setOpen(false); item.onSelect?.(); },
        };
        return (
          <motion.div key={item.label} initial={false} animate={{ ...at(index), opacity: open ? 1 : 0 }} transition={move(index)} inert={!open} className={spot}>
            <Tooltip content={item.label} side="inline-end">
              {item.href ? <Link href={item.href} {...props}>{item.icon}</Link> : <button type="button" {...props}>{item.icon}</button>}
            </Tooltip>
          </motion.div>
        );
      })}
      <button ref={trigger} type="button" aria-label={label} aria-expanded={open} onClick={() => setOpen(!open)} className={cn(spot, "grid place-items-center text-background active:scale-95")}>
        <motion.span initial={false} animate={{ rotate: open ? 45 : 0 }} transition={still ? { duration: 0 } : SNAP}><Plus className="size-5" /></motion.span>
      </button>
    </div>
  );
}
