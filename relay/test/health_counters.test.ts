import { describe, expect, it } from "vitest";
import { countedRoute, countPush, countRequest } from "../src/health_counters.js";
import type { Env } from "../src/types.js";

const ROOM = "r".repeat(43);

function counting(): { env: Env; points: Array<{ blobs: string[]; doubles: number[]; indexes: string[] }> } {
  const points: Array<{ blobs: string[]; doubles: number[]; indexes: string[] }> = [];
  return { env: { HEALTH: { writeDataPoint: (p: (typeof points)[number]) => points.push(p) } } as unknown as Env, points };
}

describe("health counters", () => {
  it("counts by kind of route and leaves the ids out", () => {
    const { env, points } = counting();
    countRequest(env, `/v1/rooms/${ROOM}/host`, 101);
    countRequest(env, `/v1/rooms/${ROOM}/client`, 404);
    countRequest(env, `/v1/cloud/${ROOM}/sessions/slot-1`, 200);
    countRequest(env, `/${ROOM}`, 404);
    expect(points.map((p) => [p.blobs[1], p.doubles[1]])).toEqual([
      ["room_host", 101],
      ["room_client", 404],
      ["cloud", 200],
      ["other", 404],
    ]);
    expect(JSON.stringify(points)).not.toContain(ROOM);
  });

  it("does not count health checks", () => {
    expect(countedRoute("/health")).toBeNull();
  });

  it("never stores words that a caller made up", () => {
    const { env, points } = counting();
    countPush(env, "ios", "alert", 410);
    countPush(env, "my-secret", "project-name", 401);
    expect(points[0]).toEqual({ blobs: ["push", "push_send", "ios", "alert"], doubles: [1, 410], indexes: ["push"] });
    expect(points[1].blobs).toEqual(["push", "push_send", "unknown", "unknown"]);
  });

  it("does nothing without the binding and survives a failing one", () => {
    expect(() => countRequest({} as Env, "/v1/push/send", 200)).not.toThrow();
    const broken = { HEALTH: { writeDataPoint: () => { throw new Error("full"); } } } as unknown as Env;
    expect(() => countPush(broken, "ios", "alert", 200)).not.toThrow();
  });
});
