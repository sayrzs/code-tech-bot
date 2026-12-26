import type { NextConfig } from "next";

export default {
  output: "standalone",
  outputFileTracingRoot: import.meta.dirname,
  poweredByHeader: false,
  // Going back to a page just seen is instant; every save clears this.
  experimental: { staleTimes: { dynamic: 30 } },
} satisfies NextConfig;
