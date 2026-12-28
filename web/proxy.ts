import { NextResponse, type NextRequest } from "next/server";

const API = process.env.API_URL ?? "http://127.0.0.1:8080";
const FORWARDED = /^\/(api|auth|lang|logout|t)(\/|$)/;

export function proxy(request: NextRequest) {
  const { pathname, search } = request.nextUrl;
  // The Rust service owns sign-in, data and every change.
  if (FORWARDED.test(pathname)) return NextResponse.rewrite(new URL(pathname + search, API));

  // Pages are only ever read. Scanners probe them with made-up posts that would fill the log.
  if (request.method !== "GET" && request.method !== "HEAD") return new NextResponse(null, { status: 405 });

  const nonce = btoa(crypto.randomUUID());
  const policy = [
    "default-src 'self'",
    `script-src 'self' 'nonce-${nonce}' 'strict-dynamic'${process.env.NODE_ENV === "development" ? " 'unsafe-eval'" : ""}`,
    // Animation libraries write inline styles into the server-rendered markup.
    "style-src 'self' 'unsafe-inline'",
    "img-src 'self' https://cdn.discordapp.com data:",
    "object-src 'none'",
    "base-uri 'none'",
    "form-action 'self' https://discord.com",
    "frame-ancestors 'none'",
  ].join("; ");
  const headers = new Headers(request.headers);
  headers.set("content-security-policy", policy);
  headers.set("x-nonce", nonce);
  headers.set("x-path", pathname);
  const response = NextResponse.next({ request: { headers } });
  response.headers.set("content-security-policy", policy);
  response.headers.set("x-content-type-options", "nosniff");
  response.headers.set("referrer-policy", "same-origin");
  return response;
}

export const config = { matcher: ["/((?!_next/static|_next/image|icon.svg).*)"] };
