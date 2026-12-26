"use client";

import { motion, useReducedMotion, useScroll, useTransform } from "motion/react";

// A fixed scatter, so the server and the browser draw the same sky.
const STARS = Array.from({ length: 130 }, (_, i) => {
  const roll = (n: number) => { const x = Math.sin(i * 127.1 + n * 311.7) * 43758.5453; return x - Math.floor(x); };
  return { x: Math.round(roll(1) * 1440), y: Math.round(roll(2) ** 1.4 * 560), r: roll(3) > 0.88 ? 1.5 : 0.7 + Math.round(roll(4) * 5) / 10 };
  // Keep the sky clear behind the headline, where a star reads as punctuation.
}).filter((s) => s.y < 110 || s.x < 380 || s.x > 1060);

// Soft lights drawn once as gradients. Only their transform changes, which the graphics card does alone.
const LIGHTS = [
  { at: "start-[-10%] top-[16%] h-72 w-[75%]", colour: "#4fe3b6", move: "drift-a 18s" },
  { at: "end-[-12%] top-[6%] h-80 w-[70%]", colour: "#5fb8ff", move: "drift-b 24s" },
  { at: "start-[22%] top-[30%] h-60 w-[60%]", colour: "#7be8c8", move: "drift-b 21s" },
];

const pine = (x: number, base: number, h: number) =>
  [0, 1, 2, 3].map((n) => { const top = base - h + n * h * 0.2; const w = h * (0.1 + n * 0.055); return `M${x} ${top} L${x + w} ${top + h * 0.36} L${x - w} ${top + h * 0.36} Z`; }).join(" ");
const FOREST = [[24, 250, 150], [78, 262, 112], [128, 256, 172], [186, 272, 96], [236, 270, 128], [300, 284, 74], [1122, 286, 70], [1180, 274, 118], [1236, 268, 90], [1292, 258, 164], [1350, 262, 110], [1408, 250, 158]]
  .map(([x, base, h]) => pine(x!, base!, h!)).join(" ");

export function Scenery() {
  const still = useReducedMotion();
  const { scrollY } = useScroll();
  const far = useTransform(scrollY, [0, 900], [0, 130]);
  const mid = useTransform(scrollY, [0, 900], [0, 70]);
  const sky = useTransform(scrollY, [0, 900], [0, 200]);
  return (
    <div aria-hidden className="pointer-events-none absolute inset-x-0 top-0 h-[1040px] overflow-hidden bg-[linear-gradient(#05070d,#0a1428_24%,#133450_52%,#2f6a72_72%,#8fb39a_86%,#090b10_100%)]">
      <motion.div style={still ? undefined : { y: sky }} className="absolute inset-0 will-change-transform">
        {LIGHTS.map((light) => (
          <span key={light.colour} className={`absolute rounded-full opacity-35 will-change-transform ${light.at}`} style={{ background: `radial-gradient(closest-side, ${light.colour}, transparent)`, animation: `${light.move} ease-in-out infinite alternate` }} />
        ))}
        {/* Three layers twinkle instead of a hundred separate stars. */}
        {[0, 1, 2].map((layer) => (
          <svg key={layer} viewBox="0 0 1440 900" preserveAspectRatio="xMidYMin slice" className="absolute inset-0 size-full will-change-[opacity]" style={{ animation: `twinkle 6s ${layer * 2}s ease-in-out infinite` }}>
            {STARS.filter((_, i) => i % 3 === layer).map((s, i) => <circle key={i} cx={s.x} cy={s.y} r={s.r} fill="#fff" />)}
          </svg>
        ))}
      </motion.div>
      <motion.svg style={still ? undefined : { y: far }} viewBox="0 0 1440 420" preserveAspectRatio="none" className="absolute inset-x-0 bottom-24 will-change-transform h-[430px] w-full">
        <path fill="#21485a" d="M0 300 L95 214 L150 246 L262 118 L318 176 L352 150 L470 268 L560 220 L668 296 L780 236 L872 276 L985 160 L1040 208 L1118 96 L1190 180 L1236 152 L1352 262 L1440 206 L1440 420 L0 420Z" />
        <path fill="#dcebe2" fillOpacity=".55" d="M262 118 L318 176 L352 150 L385 183 L340 196 L312 214 L286 178 L252 206 L212 175Z M1118 96 L1190 180 L1236 152 L1262 178 L1216 196 L1176 222 L1140 172 L1104 200 L1066 168Z M985 160 L1018 188 L992 202 L968 192 L952 194Z" />
      </motion.svg>
      <motion.svg style={still ? undefined : { y: mid }} viewBox="0 0 1440 360" preserveAspectRatio="none" className="absolute inset-x-0 bottom-10 will-change-transform h-[330px] w-full">
        <path fill="#16343f" d="M0 196 L120 128 L214 190 L330 144 L468 246 L610 204 L760 262 L905 210 L1024 250 L1150 142 L1266 204 L1360 150 L1440 190 L1440 360 L0 360Z" />
      </motion.svg>
      <svg viewBox="0 0 1440 320" preserveAspectRatio="none" className="absolute inset-x-0 bottom-0 h-[290px] w-full" fill="#090b10">
        <path d="M0 236 C 160 226 260 262 420 278 S 760 292 900 288 S 1180 262 1300 246 S 1400 236 1440 234 L1440 320 L0 320Z" />
        <path d={FOREST} />
      </svg>
    </div>
  );
}
