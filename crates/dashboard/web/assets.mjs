// Copies the fonts and builds an icon sprite holding only the icons the pages use.
import { copyFileSync, mkdirSync, readFileSync, writeFileSync } from "node:fs";

const root = new URL("../", import.meta.url).pathname;
const modules = `${root}node_modules/`;
const source = readFileSync(`${root}src/views.rs`, "utf8") + readFileSync(`${root}src/pages.rs`, "utf8");

const names = new Set([
  ...[...source.matchAll(/icon\("([a-z0-9-]+)"\)/g)].map((m) => m[1]),
  ...[...source.matchAll(/\("[a-z/]*", "([a-z0-9-]+)", "[A-Z]/g)].map((m) => m[1]),
  ...[...source.matchAll(/\(\s*"([a-z0-9-]+)",\s*t\("/g)].map((m) => m[1]),
]);
const symbols = [...names].sort().map((name) => {
  const svg = readFileSync(`${modules}lucide-static/icons/${name}.svg`, "utf8");
  const inner = svg.slice(svg.indexOf(">", svg.indexOf("<svg")) + 1, svg.lastIndexOf("</svg>"));
  return `<symbol id="${name}" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round">${inner.trim()}</symbol>`;
});
writeFileSync(`${root}static/icons.svg`, `<svg xmlns="http://www.w3.org/2000/svg">${symbols.join("")}</svg>\n`);

mkdirSync(`${root}static/fonts`, { recursive: true });
for (const weight of [400, 600]) {
  copyFileSync(`${modules}@fontsource/ibm-plex-sans/files/ibm-plex-sans-latin-${weight}-normal.woff2`, `${root}static/fonts/plex-${weight}.woff2`);
  copyFileSync(`${modules}@fontsource/ibm-plex-sans-arabic/files/ibm-plex-sans-arabic-arabic-${weight}-normal.woff2`, `${root}static/fonts/plex-arabic-${weight}.woff2`);
}
