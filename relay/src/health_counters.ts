import type { Env } from "./types.js";

/**
 * Anonymous counters of the relay's traffic. A data point holds only words from
 * the fixed lists below and an HTTP status: never a room, board, device, token, address or text, and
 * not even a hash of one. Keep it that way, PRIVACY.md promises it.
 */
export type CountedRoute = "room_host" | "room_client" | "cloud" | "push_capability" | "push_send" | "other";

const PLATFORMS = ["ios", "android"];
const KINDS = ["alert", "la", "pts", "fcm"];

export function countedRoute(pathname: string): CountedRoute | null {
  if (pathname === "/health") return null;
  if (pathname === "/v1/push/capability") return "push_capability";
  if (pathname === "/v1/push/send") return "push_send";
  if (/^\/v1\/rooms\/[^/]+\/host$/.test(pathname)) return "room_host";
  if (/^\/v1\/rooms\/[^/]+\/client$/.test(pathname)) return "room_client";
  if (pathname.startsWith("/v1/cloud/")) return "cloud";
  return "other";
}

export function countRequest(env: Env, pathname: string, status: number): void {
  const route = countedRoute(pathname);
  if (route) write(env, ["request", route, "", ""], status);
}

/** What Apple or Google said to one push. The caller's words are checked against the lists first. */
export function countPush(env: Env, platform: unknown, kind: unknown, status: number): void {
  write(env, ["push", "push_send", oneOf(PLATFORMS, platform), oneOf(KINDS, kind)], status);
}

/** One computer, or one computer's phones, used the relay today. `room_activity.ts` sees to once a day. */
export function countActive(env: Env, who: "computer" | "phone"): void {
  write(env, ["active", "", "", who], 0);
}

function oneOf(allowed: string[], value: unknown): string {
  return typeof value === "string" && allowed.includes(value) ? value : "unknown";
}

/** blobs: event, route, platform, kind. doubles: 1, HTTP status or 0. Counting must never fail a request. */
function write(env: Env, blobs: string[], status: number): void {
  try {
    env.HEALTH?.writeDataPoint({ blobs, doubles: [1, status], indexes: [blobs[0] ?? ""] });
  } catch {
    // A lost count is fine.
  }
}
