import { describe, expect, it } from "vitest";
import {
  CloudBoardCore,
  DEVICE_TTL_MS,
  IP_PREFIX_HEADER,
  MAX_SEALED_CHARS,
  MAX_SESSIONS,
  MAX_VIEWERS,
  SESSION_TTL_MS,
  type BoardItem,
  type BoardStore,
  type ItemKind,
  type Viewer,
} from "../src/cloud_board_core.js";
import {
  deriveRoomId,
  openCloudPushHandle,
  sha256B64Url,
  utf8Bytes,
  verifyCloudBoardAccess,
} from "../src/crypto.js";
import { handleWorkerRequest, IsolateAuthCache } from "../src/router.js";
import type { Env, RateLimiterBinding } from "../src/types.js";

const SEALED = "A".repeat(64);
const slotOf = (n: number) => String(n).padStart(43, "s");

/** Lets every key through `max` times and remembers what it was asked. */
function limiter(max: number): RateLimiterBinding & { keys: string[] } {
  const keys: string[] = [];
  return {
    keys,
    limit: async ({ key }) => {
      keys.push(key);
      return { success: keys.filter((k) => k === key).length <= max };
    },
  };
}

class MemoryStore implements BoardStore {
  items: BoardItem[] = [];
  rev = 0;
  closed = false;
  isNew = () => this.rev === 0 && !this.closed;
  isClosed = () => this.closed;
  close = () => {
    this.items = [];
    this.closed = true;
  };
  lastRev = () => this.rev;
  get = (kind: ItemKind, slot: string) =>
    this.items.find((i) => i.kind === kind && i.slot === slot) ?? null;
  list = (kind: ItemKind) =>
    this.items.filter((i) => i.kind === kind).sort((a, b) => a.rev - b.rev);
  put = (item: BoardItem) => {
    this.remove(item.kind, item.slot);
    this.items.push(item);
    this.rev = item.rev;
  };
  remove = (kind: ItemKind, slot: string) => {
    this.items = this.items.filter((i) => i.kind !== kind || i.slot !== slot);
  };
}

class FakeViewer implements Viewer {
  frames: Array<Record<string, unknown>> = [];
  closedWith: number | null = null;
  constructor(readonly openedAtMs = 0) {}
  send(data: string): void {
    this.frames.push(JSON.parse(data));
  }
  close(code: number): void {
    this.closedWith = code;
  }
}

function board() {
  const store = new MemoryStore();
  const viewers: FakeViewer[] = [];
  const clock = { now: 1_000_000 };
  const core = new CloudBoardCore(
    store,
    () => viewers.filter((v) => v.closedWith === null),
    () => clock.now,
  );
  return { store, viewers, clock, core };
}

describe("verifyCloudBoardAccess", () => {
  // The board, tokens and hashes of the shared vector in src/cloud/mod.rs.
  it("agrees with the daemon and the phones about who may use a board", async () => {
    const boardId = "S_88qZywH9AQitSBUHn3pwCKPiQY1507aRm5e5ZhTpA";
    const publishToken = "FBq1DzsFvp6EwCOYCcyo_5BNkKLx_jucJwvkcij6-c8";
    const viewHash = "YUWOdIjI3Ci8vxtCHr_jG_kuALZOCEfqeRSLjvcggLs";
    expect(await verifyCloudBoardAccess(boardId, "publish", publishToken, viewHash)).toBe(true);
    expect(await verifyCloudBoardAccess(boardId, "view", publishToken, viewHash)).toBe(false);
  });
});

describe("CloudBoardCore", () => {
  it("keeps the newest state of a session and ignores a late retry", () => {
    const { core, viewers } = board();
    viewers.push(new FakeViewer());
    expect(core.put("session", slotOf(1), { seq: 5, e: SEALED }).body.ok).toBe(true);
    const late = core.put("session", slotOf(1), { seq: 4, e: "B".repeat(64) });
    expect(late.body).toMatchObject({ ok: true, stale: true, seq: 5 });
    const listed = core.list("session", 0).body.items as BoardItem[];
    expect(listed.map((i) => i.e)).toEqual([SEALED]);
    expect(viewers[0].frames.map((f) => f.t)).toEqual(["item"]);
  });

  it("sends a returning viewer only what changed, and what is still there", () => {
    const { core } = board();
    core.put("session", slotOf(1), { seq: 1, e: SEALED });
    const seen = core.list("session", 0).body.rev as number;
    core.put("session", slotOf(2), { seq: 1, e: SEALED });
    const viewer = new FakeViewer();
    core.welcome(viewer, seen);
    expect(viewer.frames.map((f) => f.slot ?? f.slots)).toEqual([slotOf(2), [slotOf(1), slotOf(2)]]);
  });

  it("never tells viewers about phones, and never lists them as sessions", () => {
    const { core, viewers } = board();
    viewers.push(new FakeViewer());
    core.put("device", slotOf(1), { seq: 1, e: SEALED });
    expect(viewers[0].frames).toEqual([]);
    expect(core.list("session", 0).body.items).toEqual([]);
    expect(core.list("device", 0).body.items).toHaveLength(1);
  });

  it("forgets sessions after their time and says so", () => {
    const { core, viewers, clock } = board();
    viewers.push(new FakeViewer());
    core.put("session", slotOf(1), { seq: 1, e: SEALED });
    core.put("device", slotOf(9), { seq: 1, e: SEALED });
    const next = core.expire(clock.now);
    expect(next).toBe(clock.now + SESSION_TTL_MS);
    clock.now += SESSION_TTL_MS;
    expect(core.expire(clock.now)).toBe(1_000_000 + DEVICE_TTL_MS);
    expect(viewers[0].frames.at(-1)).toEqual({ t: "gone", slot: slotOf(1) });
    clock.now = 1_000_000 + DEVICE_TTL_MS;
    expect(core.expire(clock.now)).toBeNull();
  });

  it("drops the session that was quiet the longest when the board is full", () => {
    const { core } = board();
    for (let i = 0; i < MAX_SESSIONS; i++) core.put("session", slotOf(i), { seq: 1, e: SEALED });
    core.put("session", slotOf(0), { seq: 2, e: SEALED });
    core.put("session", slotOf(99), { seq: 1, e: SEALED });
    const slots = core.list("session", 0).body.slots as string[];
    expect(slots).toHaveLength(MAX_SESSIONS);
    expect(slots).toContain(slotOf(0));
    expect(slots).not.toContain(slotOf(1));
  });

  it("closes for good: viewers are told and machines are refused", () => {
    const { core, viewers } = board();
    viewers.push(new FakeViewer());
    core.put("session", slotOf(1), { seq: 1, e: SEALED });
    core.close();
    expect(viewers[0].closedWith).toBe(4003);
    expect(core.put("session", slotOf(1), { seq: 2, e: SEALED }).status).toBe(410);
    expect(core.list("session", 0).status).toBe(410);
  });

  it("makes room for a new viewer by closing the oldest", () => {
    const { core, viewers } = board();
    for (let i = 0; i <= MAX_VIEWERS; i++) viewers.push(new FakeViewer(i));
    core.welcome(viewers[MAX_VIEWERS], 0);
    expect(viewers.map((v) => v.closedWith).filter((c) => c !== null)).toEqual([4001]);
    expect(viewers[0].closedWith).toBe(4001);
  });

  it("limits the making of boards per address, but not writes to a board that exists", async () => {
    const newBoards = limiter(1);
    const first = board().core;
    expect(await first.refuseNewBoard(newBoards, "a")).toBeNull();
    first.put("session", slotOf(1), { seq: 1, e: SEALED });
    expect(await first.refuseNewBoard(newBoards, "a")).toBeNull();
    const second = board().core;
    expect((await second.refuseNewBoard(newBoards, "a"))?.status).toBe(429);
    expect(await second.refuseNewBoard(newBoards, "b")).toBeNull();
  });

  it("says whether a phone is still there, until its time is over or the board is closed", () => {
    const { core, clock } = board();
    expect(core.holds("device", slotOf(1)).body.held).toBe(false);
    core.put("device", slotOf(1), { seq: 1, e: SEALED });
    expect(core.holds("device", slotOf(1)).body).toEqual({ ok: true, held: true });
    expect(core.holds("session", slotOf(1)).body.held).toBe(false);
    clock.now += DEVICE_TTL_MS;
    expect(core.holds("device", slotOf(1)).body.held).toBe(false);
    core.close();
    expect(core.holds("device", slotOf(1)).status).toBe(410);
  });

  it("refuses items that are not sealed text or too large", () => {
    const { core } = board();
    expect(core.put("session", slotOf(1), { seq: 1, e: "not sealed!" }).status).toBe(400);
    expect(core.put("session", slotOf(1), { seq: -1, e: SEALED }).status).toBe(400);
    const big = "A".repeat(MAX_SEALED_CHARS + 1);
    expect(core.put("session", slotOf(1), { seq: 1, e: big }).status).toBe(413);
  });
});

describe("cloud board routes", () => {
  const publish = "p".repeat(43);
  const view = "v".repeat(43);

  async function setup(extra: Partial<Env> = {}) {
    const [publishHash, viewHash] = [await sha256B64Url(publish), await sha256B64Url(view)];
    const boardId = await sha256B64Url(`herdall-cloud-v1|${publishHash}|${viewHash}`);
    const forwarded: Request[] = [];
    const { core } = board();
    const env = {
      ...extra,
      CLOUD_BOARDS: {
        idFromName: (name: string) => name,
        get: () => ({
          fetch: async (req: Request) => {
            forwarded.push(req);
            const [, kind, slot] = new URL(req.url).pathname.split("/");
            if (req.method !== "GET" || kind !== "device" || !slot) return new Response("{}");
            const { status, body } = core.holds(kind, slot);
            return new Response(JSON.stringify(body), { status });
          },
        }),
      },
    } as unknown as Env;
    const call = (method: string, path: string, as: "publish" | "view", body?: unknown) =>
      handleWorkerRequest(
        new Request(`https://relay.test/v1/cloud/${boardId}${path}`, {
          method,
          headers: {
            Authorization: `Bearer ${as === "publish" ? publish : view}`,
            "X-Herdall-Cloud-Peer": as === "publish" ? viewHash : publishHash,
            "CF-Connecting-IP": "203.0.113.7",
          },
          body: body === undefined ? undefined : JSON.stringify(body),
        }),
        env,
        new IsolateAuthCache(),
      );
    return { boardId, publishHash, viewHash, forwarded, call, core, env };
  }

  it("lets a machine write sessions but never read them", async () => {
    const { call, forwarded } = await setup();
    const item = { seq: 1, e: SEALED };
    expect((await call("PUT", `/sessions/${slotOf(1)}`, "publish", item)).status).toBe(200);
    expect((await call("GET", "/devices", "publish")).status).toBe(200);
    expect(forwarded).toHaveLength(2);
    for (const [method, path] of [
      ["GET", "/sessions"],
      ["GET", "/live"],
      ["DELETE", ""],
      ["DELETE", `/sessions/${slotOf(1)}`],
    ]) {
      expect((await call(method, path, "publish")).status).toBe(403);
    }
    expect(forwarded).toHaveLength(2);
  });

  it("lets a viewer read and close but never write a session", async () => {
    const { call } = await setup();
    expect((await call("GET", "/sessions?after=12", "view")).status).toBe(200);
    expect((await call("DELETE", "", "view")).status).toBe(200);
    expect((await call("GET", "/live", "view")).status).toBe(426);
    const item = { seq: 1, e: SEALED };
    expect((await call("PUT", `/sessions/${slotOf(1)}`, "view", item)).status).toBe(403);
    expect((await call("GET", "/devices", "view")).status).toBe(403);
  });

  it("keeps both secrets away from the board", async () => {
    const { call, forwarded } = await setup();
    await call("PUT", `/sessions/${slotOf(1)}`, "publish", { seq: 1, e: SEALED, extra: "x" });
    expect(forwarded[0].headers.get("Authorization")).toBeNull();
    expect(await forwarded[0].json()).toEqual({ seq: 1, e: SEALED });
  });

  it("keeps a flood of a machine from blocking the user", async () => {
    const { call } = await setup({ CLOUD_BOARD_LIMITER: limiter(2) });
    const item = { seq: 1, e: SEALED };
    const write = () => call("PUT", `/sessions/${slotOf(1)}`, "publish", item);
    expect([(await write()).status, (await write()).status, (await write()).status]).toEqual([
      200, 200, 429,
    ]);
    expect((await call("GET", "/sessions", "view")).status).toBe(200);
    expect((await call("DELETE", "", "view")).status).toBe(200);
  });

  it("tells the board which address a write came from", async () => {
    const { call, forwarded } = await setup();
    await call("PUT", `/sessions/${slotOf(1)}`, "publish", { seq: 1, e: SEALED });
    await call("DELETE", "", "view");
    const prefixes = forwarded.map((req) => req.headers.get(IP_PREFIX_HEADER));
    expect(prefixes).toEqual(["203.0.113.0/24", "203.0.113.0/24"]);
  });

  it("does not know other paths or malformed slots", async () => {
    const { call } = await setup();
    expect((await call("PUT", "/sessions/short", "publish", {})).status).toBe(404);
    expect((await call("PUT", "/sessions", "publish", {})).status).toBe(404);
    expect((await call("POST", "", "view", {})).status).toBe(404);
  });

  it("checks the id against both secrets", async () => {
    const { boardId, viewHash, publishHash } = await setup();
    expect(await verifyCloudBoardAccess(boardId, "publish", publish, viewHash)).toBe(true);
    expect(await verifyCloudBoardAccess(boardId, "view", publish, viewHash)).toBe(false);
    expect(await verifyCloudBoardAccess(boardId, "view", "w".repeat(43), publishHash)).toBe(false);
  });

  describe("push handles", () => {
    const relayKey = "k".repeat(43);
    const slot = slotOf(1);
    const iosToken = "AB".repeat(32);
    const fcmToken = "fcm_token_".padEnd(140, "x");
    const alert = { title: "Done", body: "Tests pass", session_key: "claude:s1", priority: 5 };

    async function pushSetup(extra: Partial<Env> = {}) {
      const authCache = {
        idFromName: (name: string) => name,
        get: () => ({
          fetch: async () => new Response(JSON.stringify({ token: "t", expires_at_sec: 9e12 })),
        }),
      } as unknown as DurableObjectNamespace;
      const base = await setup({
        RELAY_HMAC_KEY: relayKey,
        ALLOW_UNATTESTED_CAPABILITY: "true",
        FCM_PROJECT_ID: "herdall-test",
        PUSH_AUTH_CACHE: authCache,
        ...extra,
      });
      const sent: Array<{ url: string; body: Record<string, any> }> = [];
      const handleFor = async (body: Record<string, unknown>) => {
        const answer = await base.call("POST", `/devices/${slot}`, "view", body);
        expect(answer.status).toBe(200);
        return ((await answer.json()) as { handle: string }).handle;
      };
      const send = async (body: Record<string, unknown>, bearer = publish) =>
        handleWorkerRequest(
          new Request("https://relay.test/v1/push/send", {
            method: "POST",
            headers: { Authorization: `Bearer ${bearer}` },
            body: JSON.stringify({ token: "0".repeat(64), ...body }),
          }),
          base.env,
          new IsolateAuthCache(),
          {
            fetchFn: async (url, init) => {
              sent.push({ url: String(url), body: JSON.parse(String(init?.body)) });
              return new Response(null, { status: 200 });
            },
          },
        );
      return { ...base, sent, handleFor, send };
    }

    it("alerts a phone without showing its token to the machine", async () => {
      const { core, handleFor, send, sent, boardId, publishHash } = await pushSetup();
      const ios = await handleFor({ platform: "ios", apns_env: "sandbox", token: iosToken });
      expect(ios).toMatch(/^hch1\.[A-Za-z0-9_-]+$/);
      expect(await openCloudPushHandle(utf8Bytes(relayKey), ios)).toEqual({
        p: "ios",
        e: "sbx",
        t: iosToken.toLowerCase(),
        b: boardId,
        s: slot,
        ph: publishHash,
      });
      core.put("device", slot, { seq: 1, e: SEALED });
      expect((await send({ platform: "ios", kind: "alert", grant: ios, alert })).status).toBe(200);
      expect(sent[0].url).toBe(
        `https://api.sandbox.push.apple.com/3/device/${iosToken.toLowerCase()}`,
      );
      expect(sent[0].body.room_id).toBe(await deriveRoomId(publish));

      const android = await handleFor({ platform: "android", token: fcmToken });
      const fcm = { priority: "high", e: SEALED };
      const answer = await send({ platform: "android", kind: "fcm", grant: android, fcm });
      expect(answer.status).toBe(200);
      expect(sent[1].body.message.token).toBe(fcmToken);
    });

    it("stops when the phone took its entry off or the board was closed", async () => {
      const { core, call, handleFor, send, sent } = await pushSetup();
      const grant = await handleFor({ platform: "ios", token: iosToken });
      const push = () => send({ platform: "ios", kind: "alert", grant, alert });
      core.put("device", slot, { seq: 1, e: SEALED });
      core.remove("device", slot);
      const gone = await push();
      expect(gone.status).toBe(410);
      expect(await gone.json()).toEqual({ ok: false, invalid_token: true });
      core.put("device", slot, { seq: 2, e: SEALED });
      core.close();
      expect((await push()).status).toBe(410);
      expect(sent).toEqual([]);
      const body = { platform: "ios", token: iosToken };
      expect((await call("POST", `/devices/${slot}`, "view", body)).status).toBe(410);
    });

    it("takes a handle only from the machines of its board, as it is and for alerts", async () => {
      const { core, handleFor, send, sent } = await pushSetup();
      const grant = await handleFor({ platform: "ios", token: iosToken });
      core.put("device", slot, { seq: 1, e: SEALED });
      const push = { platform: "ios", kind: "alert", grant, alert };
      expect((await send(push, "q".repeat(43))).status).toBe(403);
      expect((await send({ ...push, kind: "la" })).status).toBe(403);
      expect((await send({ ...push, platform: "android", kind: "fcm" })).status).toBe(403);
      const at = grant.length - 10;
      const changed = grant.slice(0, at) + (grant[at] === "A" ? "B" : "A") + grant.slice(at + 1);
      expect((await send({ ...push, grant: changed })).status).toBe(401);
      expect((await send({ ...push, grant: "hch1." })).status).toBe(401);
      expect(sent).toEqual([]);
    });

    it("never spends the alert budget of the user's computers, nor its own on a closed board", async () => {
      const alerts = limiter(1);
      const { core, handleFor, send } = await pushSetup({ PUSH_ALERT_LIMITER: alerts });
      const grant = await handleFor({ platform: "ios", token: iosToken });
      const push = () => send({ platform: "ios", kind: "alert", grant, alert });
      expect((await push()).status).toBe(410);
      expect(alerts.keys).toEqual([]);
      core.put("device", slot, { seq: 1, e: SEALED });
      expect((await push()).status).toBe(200);
      expect((await push()).status).toBe(429);
      const key = `cloud:${await sha256B64Url(iosToken.toLowerCase())}`;
      expect(alerts.keys).toEqual([key, key]);
    });

    it("gives handles only to viewers, for a real token and with the relay's key", async () => {
      const { call } = await pushSetup();
      const path = `/devices/${slot}`;
      const body = { platform: "ios", token: iosToken };
      expect((await call("POST", path, "publish", body)).status).toBe(403);
      for (const wrong of [
        { ...body, platform: "web" },
        { ...body, apns_env: "dev" },
        { ...body, token: "short" },
        { platform: "ios" },
      ]) {
        expect((await call("POST", path, "view", wrong)).status).toBe(400);
      }
      const bare = await setup();
      const answer = await bare.call("POST", path, "view", body);
      expect(answer.status).toBe(503);
      expect(await answer.json()).toMatchObject({ error: "push_relay_not_configured" });
    });
  });
});
