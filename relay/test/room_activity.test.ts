import { describe, expect, it } from "vitest";
import type { RoomStore } from "../src/relay_room_core.js";
import { IDLE_ROOM_TTL_MS, nextAlarm, noteActivity } from "../src/room_activity.js";
import type { Env } from "../src/types.js";

const NOON = Date.parse("2027-01-02T12:00:00Z");
const DAY = 86_400_000;
const both = { computer: true, phone: true };
const computer = { computer: true, phone: false };
const nobody = { computer: false, phone: false };

function room(): { store: RoomStore; env: Env; points: unknown[]; counted: () => string[] } {
  const meta = new Map<string, string>([["room_gate_key", "secret-gate-key"]]);
  const points: Array<{ blobs: string[] }> = [];
  return {
    store: {
      getMeta: (k: string) => meta.get(k) ?? null,
      setMeta: (k: string, v: string) => void meta.set(k, v),
      deleteMeta: (k: string) => void meta.delete(k),
      getRevocationProof: () => null,
      setRevocationProof: () => undefined,
    },
    env: { HEALTH: { writeDataPoint: (p: { blobs: string[] }) => points.push(p) } } as unknown as Env,
    points,
    counted: () => points.map((p) => p.blobs[3]),
  };
}

describe("active rooms", () => {
  it("count once a day, however often they connect", () => {
    const r = room();
    noteActivity(r.store, r.env, computer, NOON);
    noteActivity(r.store, r.env, computer, NOON + 1000);
    noteActivity(r.store, r.env, both, NOON + 2000);
    expect(r.counted()).toEqual(["computer", "phone"]);
    noteActivity(r.store, r.env, both, NOON + DAY);
    expect(r.counted()).toEqual(["computer", "phone", "computer", "phone"]);
  });

  it("leave nothing in the counter that tells two rooms apart", () => {
    const r = room();
    noteActivity(r.store, r.env, computer, NOON);
    expect(r.points).toEqual([{ blobs: ["active", "", "", "computer"], doubles: [1, 0], indexes: ["active"] }]);
  });

  it("wake up on the next day while somebody is connected", () => {
    const r = room();
    const midnight = Date.parse("2027-01-03T00:00:00Z");
    expect(nextAlarm(r.store, computer, NOON, 0)).toBe(midnight);
    expect(nextAlarm(r.store, computer, NOON, 0.999)).toBeLessThan(midnight + 3_600_000);
  });

  it("are deleted 30 days after the last connection, also rooms from before the counting", () => {
    const r = room();
    expect(nextAlarm(r.store, nobody, NOON)).toBeNull();
    noteActivity(r.store, r.env, computer, NOON);
    noteActivity(r.store, r.env, nobody, NOON + DAY);
    expect(nextAlarm(r.store, nobody, NOON + DAY)).toBe(NOON + IDLE_ROOM_TTL_MS);
    expect(nextAlarm(r.store, nobody, NOON + IDLE_ROOM_TTL_MS)).toBeNull();
    expect(r.counted()).toEqual(["computer"]);
  });
});
