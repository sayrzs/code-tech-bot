"use client";

import { animate, motion, useMotionValue, useReducedMotion } from "motion/react";
import { useEffect } from "react";
import { cn } from "@/lib/utils";

/** Twelve points each, so every shape can morph into the next one: ticket, message, shield, star. */
const SHAPES = [
  "M8 16 L32 16 L56 16 L56 26 L50 32 L56 38 L56 48 L32 48 L8 48 L8 38 L14 32 L8 26 Z",
  "M10 12 L32 12 L54 12 L58 16 L58 30 L58 40 L54 44 L32 44 L22 56 L20 44 L6 40 L6 16 Z",
  "M32 6 L44 11 L56 14 L55 26 L52 40 L43 51 L32 58 L21 51 L12 40 L9 26 L8 14 L20 11 Z",
  "M32 6 L39 22 L57 24 L44 36 L48 55 L32 45 L16 55 L20 36 L7 24 L25 22 L32 6 L32 6 Z",
];

export function Mark({ className, alive = false }: { className?: string; alive?: boolean }) {
  const still = useReducedMotion();
  const d = useMotionValue(SHAPES[0]);
  useEffect(() => {
    if (!alive || still) return;
    const loop = [...SHAPES, SHAPES[0]!].flatMap((shape) => [shape, shape]);
    const play = animate(d, loop, { duration: 14, repeat: Infinity, ease: "easeInOut", times: loop.map((_, i) => (Math.floor(i / 2) + (i % 2) * 0.6) / (SHAPES.length + 0.6)) });
    return () => play.stop();
  }, [alive, still, d]);
  return (
    <svg viewBox="0 0 64 64" aria-hidden className={cn("size-6 shrink-0 fill-brand stroke-brand stroke-4", className)} strokeLinejoin="round">
      <motion.path d={d} />
    </svg>
  );
}
