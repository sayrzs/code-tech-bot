"use client";

import { motion, useReducedMotion, useScroll, useTransform } from "motion/react";

// A fixed scatter, so the server and the browser draw the same sky.
const STARS = Array.from({ length: 130 }, (_, i) => {
  const roll = (n: number) => { const x = Math.sin(i * 127.1 + n * 311.7) * 43758.5453; return x - Math.floor(x); };
  return { x: Math.round(roll(1) * 1440), y: Math.round(roll(2) ** 1.4 * 560), r: roll(3) > 0.88 ? 1.5 : 0.7 + Math.round(roll(4) * 5) / 10, delay: Math.round(roll(5) * 60) / 10 };
  // Keep the sky clear behind the headline, where a star reads as punctuation.
}).filter((s) => s.y < 110 || s.x < 380 || s.x > 1060);

const RIBBONS = [
  { fill: "url(#aurora-a)", seconds: 15, shapes: [
    "M-60 360 C 220 170 420 440 720 270 S 1180 130 1500 260 L1500 330 C 1180 230 1000 380 720 380 S 240 320 -60 470 Z",
    "M-60 260 C 220 340 420 170 720 320 S 1180 330 1500 140 L1500 260 C 1180 430 1000 250 720 420 S 240 420 -60 360 Z",
  ] },
  { fill: "url(#aurora-b)", seconds: 21, shapes: [
    "M-60 190 C 300 310 520 80 820 210 S 1240 310 1500 110 L1500 170 C 1240 390 1000 250 820 280 S 300 380 -60 260 Z",
    "M-60 270 C 300 100 520 290 820 130 S 1240 110 1500 240 L1500 310 C 1240 180 1000 340 820 200 S 300 200 -60 340 Z",
  ] },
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
      <motion.svg style={still ? undefined : { y: sky }} viewBox="0 0 1440 900" preserveAspectRatio="xMidYMin slice" className="absolute inset-0 size-full">
        <defs>
          <linearGradient id="aurora-a"><stop stopColor="#3ddcb0" stopOpacity="0" /><stop offset=".45" stopColor="#56f0c0" /><stop offset="1" stopColor="#3b8fd8" stopOpacity="0" /></linearGradient>
          <linearGradient id="aurora-b"><stop stopColor="#4aa3ff" stopOpacity="0" /><stop offset=".55" stopColor="#7fd8ff" /><stop offset="1" stopColor="#56f0c0" stopOpacity="0" /></linearGradient>
          <filter id="soft" x="-10%" y="-50%" width="120%" height="200%"><feGaussianBlur stdDeviation="26" /></filter>
        </defs>
        {STARS.map((s, i) => <circle key={i} cx={s.x} cy={s.y} r={s.r} fill="#fff" style={{ animation: `twinkle 5s ${s.delay}s ease-in-out infinite` }} />)}
        <g filter="url(#soft)" opacity=".42">
          {RIBBONS.map((r) => <motion.path key={r.fill} d={r.shapes[0]} fill={r.fill} animate={still ? undefined : { d: [...r.shapes, r.shapes[0]!] }} transition={{ duration: r.seconds, repeat: Infinity, ease: "easeInOut" }} />)}
        </g>
      </motion.svg>
      <motion.svg style={still ? undefined : { y: far }} viewBox="0 0 1440 420" preserveAspectRatio="none" className="absolute inset-x-0 bottom-24 h-[430px] w-full">
        <path fill="#21485a" d="M0 300 L95 214 L150 246 L262 118 L318 176 L352 150 L470 268 L560 220 L668 296 L780 236 L872 276 L985 160 L1040 208 L1118 96 L1190 180 L1236 152 L1352 262 L1440 206 L1440 420 L0 420Z" />
        <path fill="#dcebe2" fillOpacity=".55" d="M262 118 L318 176 L352 150 L385 183 L340 196 L312 214 L286 178 L252 206 L212 175Z M1118 96 L1190 180 L1236 152 L1262 178 L1216 196 L1176 222 L1140 172 L1104 200 L1066 168Z M985 160 L1018 188 L992 202 L968 192 L952 194Z" />
      </motion.svg>
      <motion.svg style={still ? undefined : { y: mid }} viewBox="0 0 1440 360" preserveAspectRatio="none" className="absolute inset-x-0 bottom-10 h-[330px] w-full">
        <path fill="#16343f" d="M0 196 L120 128 L214 190 L330 144 L468 246 L610 204 L760 262 L905 210 L1024 250 L1150 142 L1266 204 L1360 150 L1440 190 L1440 360 L0 360Z" />
      </motion.svg>
      <svg viewBox="0 0 1440 320" preserveAspectRatio="none" className="absolute inset-x-0 bottom-0 h-[290px] w-full" fill="#090b10">
        <path d="M0 236 C 160 226 260 262 420 278 S 760 292 900 288 S 1180 262 1300 246 S 1400 236 1440 234 L1440 320 L0 320Z" />
        <path d={FOREST} />
      </svg>
    </div>
  );
}
