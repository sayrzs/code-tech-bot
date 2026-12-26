// The standalone server does not include the browser assets; put them where it looks.
import { cpSync } from "node:fs";

cpSync(".next/static", ".next/standalone/.next/static", { recursive: true });
