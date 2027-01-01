import { countActive } from "./health_counters.js";
import type { RoomStore } from "./relay_room_core.js";
import type { Env } from "./types.js";

/**
 * How many computers use the relay on a day, without knowing which ones. The room itself remembers the
 * day it was last counted, so the counter gets a bare +1 and never anything that tells two rooms apart.
 * A connection can stay open for weeks, so the room also wakes up once a day to count itself.
 */
const DAY_MS = 24 * 60 * 60 * 1000;
export const IDLE_ROOM_TTL_MS = 30 * DAY_MS;

/** Who has an open connection to the room right now. */
export interface RoomPresence {
  computer: boolean;
  phone: boolean;
}

export function noteActivity(store: RoomStore, env: Env, present: RoomPresence, now: number): void {
  const today = new Date(now).toISOString().slice(0, 10);
  for (const who of ["computer", "phone"] as const) {
    const key = `counted_day_${who}`;
    if (!present[who] || store.getMeta(key) === today) continue;
    store.setMeta(key, today);
    countActive(env, who);
  }
  if (present.computer || present.phone) store.setMeta("last_seen_ms", String(now));
}

/** When the room has to wake up next, or null if nobody was there for 30 days and it can be deleted. */
export function nextAlarm(store: RoomStore, present: RoomPresence, now: number, random = Math.random()): number | null {
  // Spread over the first hour of the UTC day, so that not every room wakes up at midnight.
  if (present.computer || present.phone) return (Math.floor(now / DAY_MS) + 1) * DAY_MS + Math.floor(random * 60 * 60 * 1000);
  const deleteAt = Number(store.getMeta("last_seen_ms") ?? 0) + IDLE_ROOM_TTL_MS;
  return deleteAt > now ? deleteAt : null;
}
