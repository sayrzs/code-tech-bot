import type { NextConfig } from "next";

export default {
  output: "standalone",
  outputFileTracingRoot: import.meta.dirname,
  poweredByHeader: false,
} satisfies NextConfig;
