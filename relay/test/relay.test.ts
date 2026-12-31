import { describe, expect, it } from "vitest";
import {
  base64UrlDecode,
  base64UrlEncode,
  deriveRoomGateKey,
  deriveRoomId,
  mintClientTicket,
  mintPushGrant,
  sha256B64Url,
  utf8Bytes,
  verifyClientTicket,
  verifyPushGrant,
  verifyRoomHost,
} from "../src/crypto.js";
import { PushAuthCacheCore, type AuthTokenStore } from "../src/push_auth_core.js";
import {
  MAX_CLIENT_FRAME_BYTES,
  MAX_HOST_FRAME_BYTES,
  RelayRoomCore,
  type ManagedSocket,
  type RoomSocketHost,
  type RoomStore,
  type SocketAttachment,
} from "../src/relay_room_core.js";
import {
  buildApnsAlertPayload,
  buildApnsLiveActivityPayload,
  buildFcmDataPayload,
  handleWorkerRequest,
  IsolateAuthCache,
  normalizeIpPrefix,
} from "../src/router.js";
import type { CachedAuthToken, Env, RateLimiterBinding } from "../src/types.js";

// ---------------------------------------------------------------------------
// In-memory Mock DO Store & WebSocket Harness (with hibernation simulation!)
// ---------------------------------------------------------------------------

class MemoryRoomStore implements RoomStore {
  meta = new Map<string, string>();
  revoked = new Map<string, string>();

  getMeta(key: string): string | null {
    return this.meta.get(key) ?? null;
  }
  setMeta(key: string, value: string): void {
    this.meta.set(key, value);
  }
  deleteMeta(key: string): void {
    this.meta.delete(key);
  }
  getRevocationProof(deviceId: string): string | null {
    return this.revoked.get(deviceId) ?? null;
  }
  setRevocationProof(deviceId: string, proof: string): void {
    this.revoked.set(deviceId, proof);
  }
}

class MockSocket implements ManagedSocket {
  sent: string[] = [];
  closed = false;
  closeCode?: number;
  closeReason?: string;

  constructor(
    public attachment: SocketAttachment,
    private readonly onCloseCb: (sock: MockSocket) => void,
  ) {}

  send(data: string): void {
    if (this.closed) throw new Error("socket closed");
    this.sent.push(data);
  }

  close(code?: number, reason?: string): void {
    if (this.closed) return;
    this.closed = true;
    this.closeCode = code;
    this.closeReason = reason;
    this.onCloseCb(this);
  }

  getAttachment(): SocketAttachment | null {
    return this.attachment;
  }

  drainJson(): Array<Record<string, unknown>> {
    const out = this.sent.map((s) => JSON.parse(s) as Record<string, unknown>);
    this.sent = [];
    return out;
  }
}

class MockSocketHost implements RoomSocketHost {
  sockets: MockSocket[] = [];
  lastAccepted: MockSocket | null = null;
  lastRejectedClose: { code: number; reason: string } | null = null;

  getSockets(): ManagedSocket[] {
    return this.sockets.filter((s) => !s.closed);
  }

  acceptNewWebSocket(
    attachment: SocketAttachment,
    _tags: string[],
  ): { server: ManagedSocket; response: Response } {
    const sock = new MockSocket(attachment, (closedSock) => {
      this.sockets = this.sockets.filter((s) => s !== closedSock);
    });
    this.sockets.push(sock);
    this.lastAccepted = sock;
    return { server: sock, response: new Response(null, { status: 200 }) };
  }

  rejectWebSocketUpgradeWithClose(code: number, reason: string): Response {
    this.lastRejectedClose = { code, reason };
    return new Response(JSON.stringify({ closeCode: code, reason }), { status: 200 });
  }
}

class MemoryAuthStore implements AuthTokenStore {
  data = new Map<string, CachedAuthToken>();
  get(key: string): CachedAuthToken | null {
    return this.data.get(key) ?? null;
  }
  put(key: string, entry: CachedAuthToken): void {
    this.data.set(key, entry);
  }
}

async function generateTestPemPair(alg: "ES256" | "RS256"): Promise<{
  pkcs8Pem: string;
  publicKey: CryptoKey;
}> {
  const keyPair = (
    alg === "ES256"
      ? await crypto.subtle.generateKey(
          { name: "ECDSA", namedCurve: "P-256" },
          true,
          ["sign", "verify"],
        )
      : await crypto.subtle.generateKey(
          {
            name: "RSASSA-PKCS1-v1_5",
            modulusLength: 2048,
            publicExponent: new Uint8Array([1, 0, 1]),
            hash: "SHA-256",
          },
          true,
          ["sign", "verify"],
        )
  ) as CryptoKeyPair;
  const pkcs8 = new Uint8Array((await crypto.subtle.exportKey("pkcs8", keyPair.privateKey)) as ArrayBuffer);
  let bin = "";
  for (let i = 0; i < pkcs8.length; i++) bin += String.fromCharCode(pkcs8[i]);
  const b64 = btoa(bin);
  // Deliberately encode with literal `\n` escapes to verify Wrangler secret parsing!
  const pkcs8Pem = `-----BEGIN PRIVATE KEY-----\\n${b64}\\n-----END PRIVATE KEY-----`;
  return { pkcs8Pem, publicKey: keyPair.publicKey };
}

function makeFakeDoNamespace(handler: (name: string, req: Request) => Promise<Response>): DurableObjectNamespace {
  return {
    idFromName(name: string) {
      return { toString: () => name, equals: () => false } as unknown as DurableObjectId;
    },
    get(id: DurableObjectId) {
      return {
        fetch: (input: RequestInfo | URL, init?: RequestInit) => {
          const req = input instanceof Request ? input : new Request(String(input), init);
          return handler(id.toString(), req);
        },
      } as unknown as DurableObjectStub;
    },
  } as unknown as DurableObjectNamespace;
}

function makeLimiter(maxHits: number): RateLimiterBinding {
  const counts = new Map<string, number>();
  return {
    async limit({ key }: { key: string }) {
      const next = (counts.get(key) ?? 0) + 1;
      counts.set(key, next);
      return { success: next <= maxHits };
    },
  };
}

// ---------------------------------------------------------------------------
// 1. Crypto & Ticket Tests
// ---------------------------------------------------------------------------

describe("crypto & tickets", () => {
  it("derives self-certifying room_id and room_gate_key deterministically", async () => {
    const secret = "host_secret_0123456789abcdefghijklmnopqrstuvwxyz";
    const roomId = await deriveRoomId(secret);
    expect(roomId).toHaveLength(43);
    expect(await verifyRoomHost(roomId, secret)).toBe(true);
    expect(await verifyRoomHost(roomId, `${secret}X`)).toBe(false);

    const gate1 = await deriveRoomGateKey(secret);
    const gate2 = await deriveRoomGateKey(secret);
    expect(gate1).toHaveLength(32);
    expect(base64UrlEncode(gate1)).toBe(base64UrlEncode(gate2));

    // Cross-language vector locked against Rust `src/relay/crypto.rs`!
    const vecSecret = "vector_host_secret_0123456789abcdefghijklmnop";
    expect(await deriveRoomId(vecSecret)).toBe("WCkVgpux2Dv2ar9WVJ89h2yDIgkiFSu_5KOt19DCCN0");
    expect(base64UrlEncode(await deriveRoomGateKey(vecSecret))).toBe(
      "NwVoTuN1wJNLLQ3L67pr4lv28W0b0qHFDNhhH1_WSUQ",
    );
  });

  it("verifies paired & expiring pairing client tickets and rejects tampered/expired", async () => {
    const secret = "host_secret_for_tickets_0123456789abcdefghijklm";
    const roomId = await deriveRoomId(secret);
    const gateKey = await deriveRoomGateKey(secret);
    const now = 1_750_000_000;

    const pairedTicket = await mintClientTicket(gateKey, { v: 1, rid: roomId, did: "dev-1" });
    const okPaired = await verifyClientTicket(pairedTicket, roomId, gateKey, now);
    expect(okPaired?.did).toBe("dev-1");

    // Wrong room rejected
    expect(await verifyClientTicket(pairedTicket, "A".repeat(43), gateKey, now)).toBeNull();

    // Tampered signature rejected
    const tampered = pairedTicket.slice(0, -1) + (pairedTicket.endsWith("A") ? "B" : "A");
    expect(await verifyClientTicket(tampered, roomId, gateKey, now)).toBeNull();

    // Pair ticket requires unexpired exp
    const pairNoExp = await mintClientTicket(gateKey, { v: 1, rid: roomId, did: "pair" });
    expect(await verifyClientTicket(pairNoExp, roomId, gateKey, now)).toBeNull();

    const pairValid = await mintClientTicket(gateKey, {
      v: 1,
      rid: roomId,
      did: "pair",
      exp: now + 300,
    });
    expect((await verifyClientTicket(pairValid, roomId, gateKey, now))?.did).toBe("pair");
    expect(await verifyClientTicket(pairValid, roomId, gateKey, now + 301)).toBeNull();
  });

  it("mints and verifies push grants with expiration detection", async () => {
    const hmacKey = utf8Bytes("0123456789abcdef0123456789abcdef");
    const roomId = await deriveRoomId("host_secret_for_grants_0123456789abcdefghijkl");
    const th = await sha256B64Url("aa".repeat(32));
    const now = 1_750_000_000;

    const grant = await mintPushGrant(hmacKey, {
      v: 1,
      p: "ios",
      k: "alert",
      e: "prod",
      rid: roomId,
      th,
      exp: now + 100,
    });

    const ok = await verifyPushGrant(hmacKey, grant, now + 50);
    expect(ok.ok).toBe(true);
    const expired = await verifyPushGrant(hmacKey, grant, now + 101);
    expect(expired).toEqual({ ok: false, reason: "expired" });
    const badKey = await verifyPushGrant(utf8Bytes("x".repeat(32)), grant, now + 50);
    expect(badKey).toEqual({ ok: false, reason: "invalid" });
  });
});

// ---------------------------------------------------------------------------
// 2. RelayRoomCore & Hibernation Tests
// ---------------------------------------------------------------------------

describe("RelayRoomCore", () => {
  const secret = "host_secret_room_core_0123456789abcdefghijklmno";
  const now = 1_750_000_000;

  async function setupRoom() {
    const roomId = await deriveRoomId(secret);
    const gateKey = await deriveRoomGateKey(secret);
    const gateKeyB64 = base64UrlEncode(gateKey);
    const store = new MemoryRoomStore();
    const socketHost = new MockSocketHost();
    const makeCore = () => new RelayRoomCore(store, socketHost, () => now);
    return { roomId, gateKey, gateKeyB64, store, socketHost, makeCore };
  }

  function hostReq(gateKeyB64: string): Request {
    return new Request("https://room.internal/host", {
      headers: {
        Upgrade: "websocket",
        "X-Herdall-Internal-Gate-Key": gateKeyB64,
      },
    });
  }

  function clientReq(roomId: string, ticket: string, upgrade = true): Request {
    const headers: Record<string, string> = {
      Authorization: `Bearer ${ticket}`,
      "X-Herdall-Room-Id": roomId,
    };
    if (upgrade) headers.Upgrade = "websocket";
    return new Request("https://room.internal/client", { headers });
  }

  it("returns 503 host_not_initialized before first host connect", async () => {
    const { roomId, gateKey, makeCore } = await setupRoom();
    const core = makeCore();
    const ticket = await mintClientTicket(gateKey, { v: 1, rid: roomId, did: "dev-1" });
    const resp = await core.fetch(clientReq(roomId, ticket, true));
    expect(resp.status).toBe(503);
    expect(await resp.json()).toEqual({ error: "host_not_initialized" });
  });

  it("handles wake/sleep across host-first AND client-first + hibernation", async () => {
    const { roomId, gateKey, gateKeyB64, socketHost, makeCore } = await setupRoom();
    let core = makeCore();

    // 1. Host connects first
    expect((await core.fetch(hostReq(gateKeyB64))).status).toBe(200);
    const host1 = socketHost.lastAccepted!;

    // Simulate DO hibernation (fresh RelayRoomCore instance backed by same SQLite + sockets)
    core = makeCore();

    // 2. Client 1 connects -> gets host_status online, Host gets wake
    const t1 = await mintClientTicket(gateKey, { v: 1, rid: roomId, did: "dev-1" });
    expect((await core.fetch(clientReq(roomId, t1))).status).toBe(200);
    const c1 = socketHost.lastAccepted!;
    expect(c1.drainJson()).toEqual([{ t: "host_status", online: true }]);
    expect(host1.drainJson()).toEqual([
      { t: "wake", clients: [{ conn_id: c1.attachment.connId, device_id: "dev-1" }] },
    ]);

    // 3. Client 2 connects -> gets initial host_status online, Host gets client_joined (not wake)
    const t2 = await mintClientTicket(gateKey, { v: 1, rid: roomId, did: "dev-2" });
    expect((await core.fetch(clientReq(roomId, t2))).status).toBe(200);
    const c2 = socketHost.lastAccepted!;
    expect(c2.drainJson()).toEqual([{ t: "host_status", online: true }]);
    expect(host1.drainJson()).toEqual([
      { t: "client_joined", conn_id: c2.attachment.connId, device_id: "dev-2" },
    ]);

    // 4. Host disconnects -> both clients get host_status offline
    core = makeCore(); // Hibernation again
    host1.close(1006, "dropped");
    core.onWebSocketClose(host1);
    expect(c1.drainJson()).toEqual([{ t: "host_status", online: false }]);
    expect(c2.drainJson()).toEqual([{ t: "host_status", online: false }]);

    // 5. Client-first wake: Host reconnects while c1 & c2 are waiting -> clients get online, Host gets immediate wake!
    core = makeCore();
    expect((await core.fetch(hostReq(gateKeyB64))).status).toBe(200);
    const host2 = socketHost.lastAccepted!;
    expect(c1.drainJson()).toEqual([{ t: "host_status", online: true }]);
    expect(c2.drainJson()).toEqual([{ t: "host_status", online: true }]);
    const wakeMsgs = host2.drainJson();
    expect(wakeMsgs).toHaveLength(1);
    expect(wakeMsgs[0].t).toBe("wake");
    expect((wakeMsgs[0].clients as unknown[]).length).toBe(2);

    // 6. Clients disconnect -> client_left then sleep on last client
    c1.close(1000);
    core.onWebSocketClose(c1);
    expect(host2.drainJson()).toEqual([{ t: "client_left", conn_id: c1.attachment.connId }]);
    c2.close(1000);
    core.onWebSocketClose(c2);
    expect(host2.drainJson()).toEqual([
      { t: "client_left", conn_id: c2.attachment.connId },
      { t: "sleep" },
    ]);
  });

  it("replaces stale host with 4001 WITHOUT flashing offline to clients (even across hibernation)", async () => {
    const { roomId, gateKey, gateKeyB64, socketHost, makeCore } = await setupRoom();
    let core = makeCore();

    await core.fetch(hostReq(gateKeyB64));
    const host1 = socketHost.lastAccepted!;
    const t1 = await mintClientTicket(gateKey, { v: 1, rid: roomId, did: "dev-1" });
    await core.fetch(clientReq(roomId, t1));
    const c1 = socketHost.lastAccepted!;
    c1.drainJson();
    host1.drainJson();

    // New host connects (replaces host1 with 4001)
    core = makeCore();
    await core.fetch(hostReq(gateKeyB64));
    const host2 = socketHost.lastAccepted!;
    expect(host1.closed).toBe(true);
    expect(host1.closeCode).toBe(4001);
    expect(c1.drainJson()).toEqual([{ t: "host_status", online: true }]);
    expect(host2.drainJson()[0].t).toBe("wake");

    // Delayed webSocketClose of old host1 MUST NOT broadcast offline!
    core = makeCore();
    core.onWebSocketClose(host1);
    expect(c1.sent).toHaveLength(0);
  });

  it("enforces device_id dedup, 5-paired cap (4029), and separate 2-pair cap", async () => {
    const { roomId, gateKey, gateKeyB64, socketHost, makeCore } = await setupRoom();
    const core = makeCore();
    await core.fetch(hostReq(gateKeyB64));

    const pairedSockets: MockSocket[] = [];
    for (let i = 1; i <= 5; i++) {
      const t = await mintClientTicket(gateKey, { v: 1, rid: roomId, did: `dev-${i}` });
      await core.fetch(clientReq(roomId, t));
      pairedSockets.push(socketHost.lastAccepted!);
    }

    // Same device_id deduplicates (replaces dev-1 with 4001)
    const t1Dup = await mintClientTicket(gateKey, { v: 1, rid: roomId, did: "dev-1" });
    await core.fetch(clientReq(roomId, t1Dup));
    expect(pairedSockets[0].closed).toBe(true);
    expect(pairedSockets[0].closeCode).toBe(4001);

    // 6th distinct device rejected with 4029
    const t6 = await mintClientTicket(gateKey, { v: 1, rid: roomId, did: "dev-6" });
    await core.fetch(clientReq(roomId, t6));
    expect(socketHost.lastRejectedClose).toEqual({ code: 4029, reason: "too_many_clients" });

    // Pairing sockets have separate cap of 2 and never evict paired sockets
    const pt = await mintClientTicket(gateKey, {
      v: 1,
      rid: roomId,
      did: "pair",
      exp: now + 300,
    });
    await core.fetch(clientReq(roomId, pt));
    const p1 = socketHost.lastAccepted!;
    await core.fetch(clientReq(roomId, pt));
    const p2 = socketHost.lastAccepted!;
    await core.fetch(clientReq(roomId, pt));
    const p3 = socketHost.lastAccepted!;
    expect(p1.closed).toBe(true);
    expect(p1.closeCode).toBe(4001);
    expect(p2.closed).toBe(false);
    expect(p3.closed).toBe(false);
  });

  it("enforces frame routing, role gating, split size caps, close_conn, and kick + HTTP revocation preflight", async () => {
    const { roomId, gateKey, gateKeyB64, socketHost, makeCore } = await setupRoom();
    const core = makeCore();
    await core.fetch(hostReq(gateKeyB64));
    const host = socketHost.lastAccepted!;

    const tPaired = await mintClientTicket(gateKey, { v: 1, rid: roomId, did: "dev-alpha" });
    const tPair = await mintClientTicket(gateKey, {
      v: 1,
      rid: roomId,
      did: "pair",
      exp: now + 300,
    });

    // HTTP revocation preflight before revocation -> 200 { revoked: false }
    const pre1 = await core.fetch(clientReq(roomId, tPaired, false));
    expect(pre1.status).toBe(200);
    expect(await pre1.json()).toEqual({ revoked: false });

    await core.fetch(clientReq(roomId, tPaired, true));
    const cPaired = socketHost.lastAccepted!;
    await core.fetch(clientReq(roomId, tPair, true));
    const cPair = socketHost.lastAccepted!;
    host.drainJson();
    cPaired.drainJson();
    cPair.drainJson();

    // Ping/pong fallback
    core.onWebSocketMessage(cPaired, "ping");
    expect(cPaired.sent).toEqual(["pong"]);
    cPaired.sent = [];

    // Paired client sends hs_c -> DO injects conn_id & device_id
    core.onWebSocketMessage(
      cPaired,
      JSON.stringify({ t: "hs_c", c_nonce: "n1", c_pub: "p1", mac: "m1" }),
    );
    expect(host.drainJson()).toEqual([
      {
        t: "hs_c",
        conn_id: cPaired.attachment.connId,
        device_id: "dev-alpha",
        c_nonce: "n1",
        c_pub: "p1",
        mac: "m1",
      },
    ]);

    // Host sends hs_h -> DO strips conn_id
    core.onWebSocketMessage(
      host,
      JSON.stringify({
        t: "hs_h",
        conn_id: cPaired.attachment.connId,
        h_nonce: "hn",
        h_pub: "hp",
        mac: "hm",
      }),
    );
    expect(cPaired.drainJson()).toEqual([
      { t: "hs_h", h_nonce: "hn", h_pub: "hp", mac: "hm" },
    ]);

    // Pair socket attempting hs_c is closed with 4002
    core.onWebSocketMessage(
      cPair,
      JSON.stringify({ t: "hs_c", c_nonce: "n1", c_pub: "p1", mac: "m1" }),
    );
    expect(cPair.closed).toBe(true);
    expect(cPair.closeCode).toBe(4002);

    // Oversized host frame (> 512 KiB) dropped without killing host
    core.onWebSocketMessage(
      host,
      JSON.stringify({ t: "h2c", conn_id: cPaired.attachment.connId, e: "A".repeat(MAX_HOST_FRAME_BYTES + 10) }),
    );
    expect(host.closed).toBe(false);
    expect(cPaired.sent).toHaveLength(0);

    // Oversized client frame (> 32 KiB) closes client with 1009
    const tBig = await mintClientTicket(gateKey, { v: 1, rid: roomId, did: "dev-big" });
    await core.fetch(clientReq(roomId, tBig, true));
    const cBig = socketHost.lastAccepted!;
    core.onWebSocketMessage(cBig, JSON.stringify({ t: "c2h", e: "B".repeat(MAX_CLIENT_FRAME_BYTES + 10) }));
    expect(cBig.closed).toBe(true);
    expect(cBig.closeCode).toBe(1009);

    // Host kick persists revocation_proof, closes active socket with 4003, blocks future WS AND HTTP preflight!
    const proof = "revocation_proof_hmac_value_43chars_abcdefg";
    core.onWebSocketMessage(host, JSON.stringify({ t: "kick", device_id: "dev-alpha", proof }));
    expect(cPaired.closed).toBe(true);
    expect(cPaired.closeCode).toBe(4003);
    expect(cPaired.closeReason).toBe(`revoked:${proof}`);

    // Subsequent WS upgrade -> 403 + JSON + Header
    const deniedWs = await core.fetch(clientReq(roomId, tPaired, true));
    expect(deniedWs.status).toBe(403);
    expect(deniedWs.headers.get("X-Herdall-Revocation-Proof")).toBe(proof);
    expect(await deniedWs.json()).toEqual({ revoked: true, proof });

    // Non-upgrade HTTP preflight -> identical 403 + JSON + Header
    const deniedHttp = await core.fetch(clientReq(roomId, tPaired, false));
    expect(deniedHttp.status).toBe(403);
    expect(deniedHttp.headers.get("X-Herdall-Revocation-Proof")).toBe(proof);
    expect(await deniedHttp.json()).toEqual({ revoked: true, proof });
  });
});

// ---------------------------------------------------------------------------
// 3. PushAuthCacheCore Tests
// ---------------------------------------------------------------------------

describe("PushAuthCacheCore", () => {
  it("mints and caches APNs ES256 JWT across eviction and supports ?force=1", async () => {
    const { pkcs8Pem, publicKey } = await generateTestPemPair("ES256");
    const store = new MemoryAuthStore();
    let now = 1_750_000_000;

    const makeCache = () =>
      new PushAuthCacheCore(
        store,
        { APNS_TEAM_ID: "TEAM123456", APNS_KEY_ID: "KEY1234567", APNS_PRIVATE_KEY: pkcs8Pem },
        fetch,
        () => now,
      );

    const r1 = await makeCache().handleRequest(new Request("https://auth-cache.internal/apns"));
    expect(r1.status).toBe(200);
    const j1 = (await r1.json()) as CachedAuthToken;
    expect(j1.expires_at_sec).toBe(now + 45 * 60);

    // Verify ES256 JWT signature with public key
    const [hdr, pay, sig] = j1.token.split(".");
    const verified = await crypto.subtle.verify(
      { name: "ECDSA", hash: "SHA-256" },
      publicKey,
      base64UrlDecode(sig)!,
      utf8Bytes(`${hdr}.${pay}`),
    );
    expect(verified).toBe(true);

    // Re-instantiate PushAuthCacheCore (simulating DO eviction!) -> returns identical cached JWT
    now += 600;
    const r2 = await makeCache().handleRequest(new Request("https://auth-cache.internal/apns"));
    const j2 = (await r2.json()) as CachedAuthToken;
    expect(j2.token).toBe(j1.token);

    // ?force=1 mints fresh JWT
    now += 10;
    const r3 = await makeCache().handleRequest(
      new Request("https://auth-cache.internal/apns?force=1"),
    );
    const j3 = (await r3.json()) as CachedAuthToken;
    expect(j3.token).not.toBe(j1.token);
  });

  it("exchanges Google OAuth2 RS256 assertion and caches access token", async () => {
    const { pkcs8Pem } = await generateTestPemPair("RS256");
    const store = new MemoryAuthStore();
    let oauthCalls = 0;

    const mockFetch: typeof fetch = async (input) => {
      expect(String(input)).toBe("https://oauth2.googleapis.com/token");
      oauthCalls++;
      return new Response(JSON.stringify({ access_token: `ya29.tok-${oauthCalls}`, expires_in: 3600 }), {
        status: 200,
      });
    };

    const cache = new PushAuthCacheCore(
      store,
      { FCM_CLIENT_EMAIL: "push@herdall.iam.gserviceaccount.com", FCM_PRIVATE_KEY: pkcs8Pem },
      mockFetch,
      () => 1_750_000_000,
    );

    const t1 = await cache.getFcmToken(false);
    const t2 = await cache.getFcmToken(false);
    expect(t1.token).toBe("ya29.tok-1");
    expect(t2.token).toBe("ya29.tok-1");
    expect(oauthCalls).toBe(1);
  });
});

// ---------------------------------------------------------------------------
// 4. Router, Typed Push Builders & Anti-Spoofing Tests
// ---------------------------------------------------------------------------

describe("worker router & push relay", () => {
  it("normalizes IPv4 /24 and IPv6 /48 prefixes", () => {
    expect(normalizeIpPrefix("203.0.113.42")).toBe("203.0.113.0/24");
    expect(normalizeIpPrefix("2001:db8:abcd:0012::1")).toBe("2001:db8:abcd::/48");
  });

  it("constructs strict typed APNs alert & Live Activity payloads (anti-deep-link-injection)", () => {
    const alert = buildApnsAlertPayload(
      {
        title: "Claude needs input",
        subtitle: "herdall",
        body: "Permission requested",
        session_key: "claude:abc/123",
        deep_link: "herdall://pair?v=1&evil=true", // caller attempt MUST be ignored!
        category: "HERDALL_ATTENTION",
        priority: 10,
      },
      "dev.herdall.ios",
    );
    expect(alert.ok).toBe(true);
    if (alert.ok) {
      expect(alert.value.topic).toBe("dev.herdall.ios");
      expect(alert.value.body.session_key).toBe("claude:abc/123");
      expect(alert.value.body.deep_link).toBe("herdall://session?key=claude%3Aabc%2F123");
      expect((alert.value.body.aps as Record<string, unknown>).category).toBe("HERDALL_ATTENTION");
    }
    const alertBadCat = buildApnsAlertPayload(
      {
        title: "Claude needs input",
        body: "Permission requested",
        category: "EVIL_ALLOW_CATEGORY",
        priority: 10,
      },
      "dev.herdall.ios",
    );
    expect(alertBadCat.ok).toBe(true);
    if (alertBadCat.ok) {
      expect((alertBadCat.value.body.aps as Record<string, unknown>).category).toBeUndefined();
    }

    const la = buildApnsLiveActivityPayload(
      {
        event: "start",
        timestamp: 1_750_000_000,
        host_name: "Alex's MacBook Pro",
        priority: 10,
        alert_title: "Agent active",
        alert_body: "Working on relay",
        content_state: {
          phase: "running",
          sessionKey: "claude:s1",
          deepLinkUri: "herdall://pair?evil=1", // ignored; overwritten server-side!
          runningCount: 1,
          waitingCount: 0,
          errorCount: 0,
          headlineAgent: "claude",
          harnessName: "Claude Code",
          headlineProject: "herdall",
          headlineDetail: "Implementing relay",
          heroMetric: "2 files",
          compactChipText: "1 RUN",
          progressFraction: 0.5,
          steps: [
            { label: "Read", state: "done" },
            { label: "Edit", state: "active" },
          ],
          startedAtMs: 1_749_999_900_000,
          isAttention: false,
          updatedAtMs: 1_750_000_000_000,
        },
      },
      "pts",
      "dev.herdall.ios",
    );
    expect(la.ok).toBe(true);
    if (la.ok) {
      expect(la.value.topic).toBe("dev.herdall.ios.push-type.liveactivity");
      const aps = la.value.body.aps as Record<string, unknown>;
      expect(aps["attributes-type"]).toBe("HerdallActivityAttributes");
      expect(aps.attributes).toEqual({ hostName: "Alex's MacBook Pro" });
      const cs = aps["content-state"] as Record<string, unknown>;
      expect(cs.deepLinkUri).toBe("herdall://session?key=claude%3As1");
    }

    const fcm = buildFcmDataPayload(
      { priority: "high", collapse_key: "attn-1", e: "A".repeat(80) },
      "fcm_tok_".padEnd(100, "x"),
    );
    expect(fcm.ok).toBe(true);
    if (fcm.ok) {
      const msg = fcm.body.message as Record<string, unknown>;
      expect(msg.notification).toBeUndefined();
      expect(msg.data).toEqual({ v: "1", e: "A".repeat(80) });
    }
  });

  it("validates and emits agent, surface, harness_name, mutable_content, gate_id, payload_digest, and interruption-level on APNs alerts", () => {
    const validAgents = [
      "antigravity",
      "claude",
      "grok",
      "codex",
      "gemini",
      "opencode",
      "windsurf",
      "cline",
      "devin",
      "custom",
    ] as const;
    for (const agent of validAgents) {
      const res = buildApnsAlertPayload(
        { title: "Done", body: "Finished", priority: 5, agent },
        "dev.herdall.ios",
      );
      expect(res.ok).toBe(true);
      if (res.ok) {
        expect(res.value.body.agent).toBe(agent);
        expect(res.value.priority).toBe(5);
        expect((res.value.body.aps as Record<string, unknown>)["interruption-level"]).toBe("active");
      }
    }

    for (const badAgent of ["cursor", "evil", "", "CLAUDE", 123]) {
      const res = buildApnsAlertPayload(
        { title: "Done", body: "Finished", priority: 10, agent: badAgent },
        "dev.herdall.ios",
      );
      expect(res).toEqual({ ok: false, error: "invalid_agent" });
    }

    const validSurfaces = ["cli", "desktop", "ide", "unknown"] as const;
    for (const surface of validSurfaces) {
      const res = buildApnsAlertPayload(
        { title: "Approve", body: "Check Mac", priority: 10, surface },
        "dev.herdall.ios",
      );
      expect(res.ok).toBe(true);
      if (res.ok) {
        expect(res.value.body.surface).toBe(surface);
        expect(res.value.priority).toBe(10);
        expect((res.value.body.aps as Record<string, unknown>)["interruption-level"]).toBe(
          "time-sensitive",
        );
      }
    }

    for (const badSurface of ["web", "mobile", "", "CLI", 42]) {
      const res = buildApnsAlertPayload(
        { title: "Approve", body: "Check Mac", priority: 10, surface: badSurface },
        "dev.herdall.ios",
      );
      expect(res).toEqual({ ok: false, error: "invalid_surface" });
    }

    const okHarness = buildApnsAlertPayload(
      { title: "Approve", body: "Check Mac", priority: 10, harness_name: `  ${"a".repeat(40)}  ` },
      "dev.herdall.ios",
    );
    expect(okHarness.ok).toBe(true);
    if (okHarness.ok) {
      expect(okHarness.value.body.harness_name).toBe("a".repeat(40));
    }

    for (const badHarness of ["", "   ", "a".repeat(41), 99]) {
      const res = buildApnsAlertPayload(
        { title: "Approve", body: "Check Mac", priority: 10, harness_name: badHarness },
        "dev.herdall.ios",
      );
      expect(res).toEqual({ ok: false, error: "invalid_harness_name" });
    }

    const mcTrue = buildApnsAlertPayload(
      { title: "Approve", body: "Check Mac", priority: 10, mutable_content: true },
      "dev.herdall.ios",
    );
    expect(mcTrue.ok).toBe(true);
    if (mcTrue.ok) {
      expect((mcTrue.value.body.aps as Record<string, unknown>)["mutable-content"]).toBe(1);
    }

    const mcFalse = buildApnsAlertPayload(
      { title: "Approve", body: "Check Mac", priority: 10, mutable_content: false },
      "dev.herdall.ios",
    );
    expect(mcFalse.ok).toBe(true);
    if (mcFalse.ok) {
      expect((mcFalse.value.body.aps as Record<string, unknown>)["mutable-content"]).toBeUndefined();
    }

    for (const badMc of [1, "true", null, {}]) {
      const res = buildApnsAlertPayload(
        { title: "Approve", body: "Check Mac", priority: 10, mutable_content: badMc },
        "dev.herdall.ios",
      );
      expect(res).toEqual({ ok: false, error: "invalid_mutable_content" });
    }

    const validGateId = "0123456789abcdef0123456789abcdef";
    const validDigest = "0123456789abcdef".repeat(4);
    const withGate = buildApnsAlertPayload(
      {
        title: "Approve",
        body: "Check Mac",
        priority: 10,
        agent: "claude",
        surface: "cli",
        harness_name: "Claude",
        mutable_content: true,
        gate_id: validGateId,
        payload_digest: validDigest,
      },
      "dev.herdall.ios",
    );
    expect(withGate.ok).toBe(true);
    if (withGate.ok) {
      expect(withGate.value.body.gate_id).toBe(validGateId);
      expect(withGate.value.body.payload_digest).toBe(validDigest);
      expect(withGate.value.body.agent).toBe("claude");
      expect(withGate.value.body.surface).toBe("cli");
      expect(withGate.value.body.harness_name).toBe("Claude");
      expect((withGate.value.body.aps as Record<string, unknown>)["mutable-content"]).toBe(1);
    }

    for (const badGateId of [
      validGateId.toUpperCase(),
      "0123456789abcdef",
      `${validGateId}a`,
      "g".repeat(32),
      123,
    ]) {
      const res = buildApnsAlertPayload(
        { title: "Approve", body: "Check Mac", priority: 10, gate_id: badGateId },
        "dev.herdall.ios",
      );
      expect(res).toEqual({ ok: false, error: "invalid_gate_id" });
    }

    for (const badDigest of [
      validDigest.toUpperCase(),
      "0123456789abcdef".repeat(3),
      `${validDigest}0`,
      "z".repeat(64),
      456,
    ]) {
      const res = buildApnsAlertPayload(
        { title: "Approve", body: "Check Mac", priority: 10, payload_digest: badDigest },
        "dev.herdall.ios",
      );
      expect(res).toEqual({ ok: false, error: "invalid_payload_digest" });
    }
  });

  it("enforces self-certifying /host, capability grants, anti-cross-room send, 410 invalid_token, and 403 JWT retry", async () => {
    const hmacSecret = "relay_hmac_secret_0123456789abcdefghijklmnopqrstuvwxyz";
    const hostSecretA = "host_secret_A_0123456789abcdefghijklmnopqrstuvwxyz";
    const hostSecretB = "host_secret_B_0123456789abcdefghijklmnopqrstuvwxyz";
    const roomIdA = await deriveRoomId(hostSecretA);
    const now = 1_750_000_000;

    let authRefreshCalls = 0;
    let apnsCalls = 0;
    const upstreamMock: typeof fetch = async (input, init) => {
      const url = String(input);
      if (url.startsWith("https://api.push.apple.com/3/device/")) {
        apnsCalls++;
        if (apnsCalls === 1) {
          return new Response(JSON.stringify({ reason: "ExpiredProviderToken" }), { status: 403 });
        }
        if (apnsCalls === 2) {
          expect((init?.headers as Record<string, string>)["apns-topic"]).toBe("dev.herdall.ios");
          return new Response("", { status: 200 });
        }
        return new Response(JSON.stringify({ reason: "Unregistered" }), { status: 410 });
      }
      if (url.includes("fcm.googleapis.com")) {
        return new Response(JSON.stringify({ error: { status: "NOT_FOUND", message: "UNREGISTERED" } }), {
          status: 404,
        });
      }
      return new Response("unexpected", { status: 500 });
    };

    const env: Env = {
      RELAY_HMAC_KEY: hmacSecret,
      APNS_BUNDLE_ID: "dev.herdall.ios",
      FCM_PROJECT_ID: "herdall-prod",
      ALLOW_UNATTESTED_CAPABILITY: "true",
      PUSH_CAP_LIMITER: makeLimiter(5),
      PUSH_SEND_LIMITER: makeLimiter(2),
      RELAY_ROOMS: makeFakeDoNamespace(async () => new Response("ok", { status: 200 })),
      PUSH_AUTH_CACHE: makeFakeDoNamespace(async (_name, req) => {
        authRefreshCalls++;
        return new Response(
          JSON.stringify({ token: `cached-jwt-${authRefreshCalls}-${req.url}`, expires_at_sec: now + 2700 }),
          { status: 200 },
        );
      }),
    };

    const cache = new IsolateAuthCache();

    // 1. /health
    const health = await handleWorkerRequest(new Request("https://relay.herdall.dev/health"), env, cache);
    expect(health.status).toBe(200);

    // 2. Host route rejects wrong host_secret (zero TOFU squatting)
    const badHost = await handleWorkerRequest(
      new Request(`https://relay.herdall.dev/v1/rooms/${roomIdA}/host`, {
        headers: { Upgrade: "websocket", Authorization: `Bearer ${hostSecretB}` },
      }),
      env,
      cache,
    );
    expect(badHost.status).toBe(403);

    // 3. Mint iOS & Android capabilities
    const iosToken = "a1b2c3d4".repeat(8);
    const capIosResp = await handleWorkerRequest(
      new Request("https://relay.herdall.dev/v1/push/capability", {
        method: "POST",
        headers: { "Content-Type": "application/json", "CF-Connecting-IP": "198.51.100.5" },
        body: JSON.stringify({
          platform: "ios",
          room_id: roomIdA,
          apns_env: "production",
          tokens: [{ kind: "alert", token: iosToken }],
        }),
      }),
      env,
      cache,
      { nowSecFn: () => now },
    );
    expect(capIosResp.status).toBe(200);
    const iosGrant = ((await capIosResp.json()) as { grants: Array<{ grant: string }> }).grants[0].grant;

    // 4. Cross-room hostSecretB cannot spend roomIdA's grant -> 403
    const crossRoom = await handleWorkerRequest(
      new Request("https://relay.herdall.dev/v1/push/send", {
        method: "POST",
        headers: { "Content-Type": "application/json", Authorization: `Bearer ${hostSecretB}` },
        body: JSON.stringify({
          platform: "ios",
          kind: "alert",
          token: iosToken,
          grant: iosGrant,
          alert: { title: "Hi", body: "Body", priority: 10 },
        }),
      }),
      env,
      cache,
      { fetchFn: upstreamMock, nowSecFn: () => now },
    );
    expect(crossRoom.status).toBe(403);

    // 5. Valid hostSecretA send -> APNs 403 ExpiredProviderToken triggers 1 ?force=1 retry -> 200!
    const send1 = await handleWorkerRequest(
      new Request("https://relay.herdall.dev/v1/push/send", {
        method: "POST",
        headers: { "Content-Type": "application/json", Authorization: `Bearer ${hostSecretA}` },
        body: JSON.stringify({
          platform: "ios",
          kind: "alert",
          token: iosToken,
          grant: iosGrant,
          alert: { title: "Needs approval", body: "Check Mac", session_key: "claude:1", priority: 10 },
        }),
      }),
      env,
      cache,
      { fetchFn: upstreamMock, nowSecFn: () => now },
    );
    expect(send1.status).toBe(200);
    expect(authRefreshCalls).toBe(2);

    // 6. Second send gets APNs 410 Unregistered -> mapped to 410 invalid_token:true
    const send2 = await handleWorkerRequest(
      new Request("https://relay.herdall.dev/v1/push/send", {
        method: "POST",
        headers: { "Content-Type": "application/json", Authorization: `Bearer ${hostSecretA}` },
        body: JSON.stringify({
          platform: "ios",
          kind: "alert",
          token: iosToken,
          grant: iosGrant,
          alert: { title: "Needs approval", body: "Check Mac", priority: 10 },
        }),
      }),
      env,
      cache,
      { fetchFn: upstreamMock, nowSecFn: () => now },
    );
    expect(send2.status).toBe(410);
    expect(await send2.json()).toEqual({ ok: false, invalid_token: true, status: 410 });

    // 7. Third send hits PUSH_SEND_LIMITER (limit=2) -> 429
    const send3 = await handleWorkerRequest(
      new Request("https://relay.herdall.dev/v1/push/send", {
        method: "POST",
        headers: { "Content-Type": "application/json", Authorization: `Bearer ${hostSecretA}` },
        body: JSON.stringify({
          platform: "ios",
          kind: "alert",
          token: iosToken,
          grant: iosGrant,
          alert: { title: "Rate limited", body: "Check Mac", priority: 10 },
        }),
      }),
      env,
      cache,
      { fetchFn: upstreamMock, nowSecFn: () => now },
    );
    expect(send3.status).toBe(429);

    // 8. Android E2EE FCM send -> 404 UNREGISTERED maps to 410 invalid_token:true
    const fcmToken = "fcm_device_token_".padEnd(100, "z");
    const capFcmResp = await handleWorkerRequest(
      new Request("https://relay.herdall.dev/v1/push/capability", {
        method: "POST",
        headers: { "Content-Type": "application/json" },
        body: JSON.stringify({
          platform: "android",
          room_id: roomIdA,
          tokens: [{ kind: "fcm", token: fcmToken }],
        }),
      }),
      env,
      cache,
      { nowSecFn: () => now },
    );
    expect(capFcmResp.status).toBe(200);
    const fcmGrant = ((await capFcmResp.json()) as { grants: Array<{ grant: string }> }).grants[0].grant;

    const sendFcm = await handleWorkerRequest(
      new Request("https://relay.herdall.dev/v1/push/send", {
        method: "POST",
        headers: { "Content-Type": "application/json", Authorization: `Bearer ${hostSecretA}` },
        body: JSON.stringify({
          platform: "android",
          kind: "fcm",
          token: fcmToken,
          grant: fcmGrant,
          fcm: { priority: "high", collapse_key: "attn-1", e: "B".repeat(64) },
        }),
      }),
      env,
      cache,
      { fetchFn: upstreamMock, nowSecFn: () => now },
    );
    expect(sendFcm.status).toBe(410);
    expect(await sendFcm.json()).toEqual({ ok: false, invalid_token: true, status: 410 });
  });

  it("fails closed with 501 when ALLOW_UNATTESTED_CAPABILITY is false, rejects la start, and normalizes APNs hex casing", async () => {
    const now = 1_750_000_000;
    const hmacKey = "push_relay_hmac_secret_test_value_0123456789";
    const hostSecret = "host_secret_case_norm_0123456789abcdefghijk";
    const roomId = await deriveRoomId(hostSecret);
    const cache = new IsolateAuthCache();

    // 1. ALLOW_UNATTESTED_CAPABILITY="false" MUST fail closed even with { attestation: {} }!
    const strictEnv: Env = {
      RELAY_ROOMS: makeFakeDoNamespace(async () => new Response("ok")),
      PUSH_AUTH_CACHE: makeFakeDoNamespace(async () =>
        new Response(JSON.stringify({ token: "tok", expiresAt: now + 3000 })),
      ),
      RELAY_HMAC_KEY: hmacKey,
      ALLOW_UNATTESTED_CAPABILITY: "false",
    };
    const deniedCap = await handleWorkerRequest(
      new Request("https://relay.herdall.dev/v1/push/capability", {
        method: "POST",
        headers: { "Content-Type": "application/json" },
        body: JSON.stringify({
          platform: "ios",
          room_id: roomId,
          attestation: {},
          tokens: [{ kind: "alert", token: "a".repeat(64) }],
        }),
      }),
      strictEnv,
      cache,
      { nowSecFn: () => now },
    );
    expect(deniedCap.status).toBe(501);
    expect(await deniedCap.json()).toEqual({
      ok: false,
      error: "attestation_verification_not_implemented",
    });

    // 2. kind === "la" MUST reject event === "start"
    const badLa = buildApnsLiveActivityPayload(
      {
        event: "start",
        timestamp: now,
        host_name: "Mac",
        priority: 10,
        content_state: {
          phase: "running",
          sessionKey: "s1",
          runningCount: 1,
          waitingCount: 0,
          errorCount: 0,
          headlineAgent: "AG",
          harnessName: "Antigravity",
          headlineProject: "herdall",
          headlineDetail: "Working",
          compactChipText: "LIVE",
          steps: [{ label: "Build", state: "active" }],
          startedAtMs: now * 1000,
          isAttention: false,
          updatedAtMs: now * 1000,
        },
      },
      "la",
      "dev.herdall.ios",
    );
    expect(badLa.ok).toBe(false);
    if (!badLa.ok) expect(badLa.error).toBe("la_forbids_start_event");

    // 3. Uppercase iOS token in /v1/push/capability matches lowercase token in /v1/push/send
    const openEnv: Env = { ...strictEnv, ALLOW_UNATTESTED_CAPABILITY: "true" };
    const upperTok = "AB".repeat(32);
    const lowerTok = upperTok.toLowerCase();
    const capRes = await handleWorkerRequest(
      new Request("https://relay.herdall.dev/v1/push/capability", {
        method: "POST",
        headers: { "Content-Type": "application/json" },
        body: JSON.stringify({
          platform: "ios",
          room_id: roomId,
          tokens: [{ kind: "alert", token: upperTok }],
        }),
      }),
      openEnv,
      cache,
      { nowSecFn: () => now },
    );
    expect(capRes.status).toBe(200);
    const grant = ((await capRes.json()) as { grants: Array<{ grant: string }> }).grants[0].grant;

    let capturedUrl = "";
    const sendRes = await handleWorkerRequest(
      new Request("https://relay.herdall.dev/v1/push/send", {
        method: "POST",
        headers: { "Content-Type": "application/json", Authorization: `Bearer ${hostSecret}` },
        body: JSON.stringify({
          platform: "ios",
          kind: "alert",
          token: lowerTok,
          grant,
          alert: { title: "Hi", body: "Ready", priority: 10 },
        }),
      }),
      openEnv,
      cache,
      {
        fetchFn: async (input) => {
          capturedUrl = String(input);
          return new Response(null, { status: 200 });
        },
        nowSecFn: () => now,
      },
    );
    expect(sendRes.status).toBe(200);
    expect(capturedUrl).toContain(`/3/device/${lowerTok}`);
  });

  it("excludes lingering CLOSING sockets so sleep fires immediately after 4001 replacement", async () => {
    const store = new MemoryRoomStore();
    const allSockets: Array<MockSocket & { lingerClosing?: boolean; isOpen: () => boolean }> = [];
    let lastAccepted: (MockSocket & { isOpen: () => boolean }) | null = null;
    const lingeringHost: RoomSocketHost = {
      // Simulates Cloudflare ctx.getWebSockets() still returning CLOSING sockets until close completes.
      getSockets: () => allSockets,
      acceptNewWebSocket: (attachment) => {
        const base = new MockSocket(attachment, () => {
          // Deliberately keep socket in allSockets (simulating readyState === 2 CLOSING).
        });
        const sock = Object.assign(base, {
          isOpen(): boolean {
            return !base.closed;
          },
        });
        allSockets.push(sock);
        lastAccepted = sock;
        return { server: sock, response: new Response(null, { status: 200 }) };
      },
      rejectWebSocketUpgradeWithClose: (code, reason) =>
        new Response(JSON.stringify({ code, reason }), { status: 200 }),
    };

    const hostSecret = "host_secret_closing_test_0123456789abcdefgh";
    const roomId = await deriveRoomId(hostSecret);
    const gateKey = await deriveRoomGateKey(hostSecret);
    const gateKeyB64 = base64UrlEncode(gateKey);
    const core = new RelayRoomCore(store, lingeringHost, () => 1_750_000_000);

    await core.fetch(
      new Request("https://do/host", {
        headers: { Upgrade: "websocket", "X-Herdall-Internal-Gate-Key": gateKeyB64 },
      }),
    );
    const host = lastAccepted!;

    const ticket = await mintClientTicket(gateKey, { v: 1, rid: roomId, did: "dev-1" });
    const makeClientReq = () =>
      new Request("https://do/client", {
        headers: {
          Upgrade: "websocket",
          Authorization: `Bearer ${ticket}`,
          "X-Herdall-Room-Id": roomId,
        },
      });

    // Connect c1, then replace with c2 (c1 stays in allSockets as closed/CLOSING)
    await core.fetch(makeClientReq());
    const c1 = lastAccepted!;
    host.drainJson();

    await core.fetch(makeClientReq());
    const c2 = lastAccepted!;
    expect(c1.closed).toBe(true);
    expect(c1.closeCode).toBe(4001);
    host.drainJson();

    // Now c2 closes cleanly BEFORE c1's webSocketClose arrives -> Host MUST receive sleep immediately!
    c2.close(1000);
    core.onWebSocketClose(c2);
    expect(host.drainJson()).toEqual([
      { t: "client_left", conn_id: c2.attachment.connId },
      { t: "sleep" },
    ]);
  });

  it("rate-limits /v1/rooms connections and verifies client_ticket on /v1/push/capability without initializing empty rooms", async () => {
    const now = 1_750_000_000;
    const hostSecret = "host_secret_v042_hardening_0123456789abcdef";
    const roomId = await deriveRoomId(hostSecret);
    const gateKey = await deriveRoomGateKey(hostSecret);
    const gateKeyB64 = base64UrlEncode(gateKey);
    const hmacKey = base64UrlEncode(new Uint8Array(32).fill(0x5a));

    const store = new MemoryRoomStore();
    const setMetaSpy = { writes: 0 };
    const trackedStore: RoomStore = {
      getMeta: (k) => store.getMeta(k),
      setMeta: (k, v) => {
        setMetaSpy.writes += 1;
        store.setMeta(k, v);
      },
      deleteMeta: (k) => store.deleteMeta(k),
      getRevocationProof: (d) => store.getRevocationProof(d),
      setRevocationProof: (d, p) => store.setRevocationProof(d, p),
    };
    const host = new MockSocketHost();
    const core = new RelayRoomCore(trackedStore, host, () => now);
    const cache = new IsolateAuthCache();

    // 1. Unauthenticated /client probe against empty room returns 503 with ZERO writes
    const uninitProbe = await core.fetch(
      new Request("https://room.internal/client", {
        headers: { "X-Herdall-Room-Id": roomId },
      }),
    );
    expect(uninitProbe.status).toBe(503);
    expect(setMetaSpy.writes).toBe(0);

    // 2. ROOM_CONN_LIMITER rejects abusive room probes with 429
    let rlCalls = 0;
    const rlEnv: Env = {
      RELAY_ROOMS: makeFakeDoNamespace((_name, req) => core.fetch(req)),
      PUSH_AUTH_CACHE: makeFakeDoNamespace(async () => new Response("ok")),
      RELAY_HMAC_KEY: hmacKey,
      ALLOW_UNATTESTED_CAPABILITY: "true",
      ROOM_CONN_LIMITER: {
        limit: async () => {
          rlCalls += 1;
          return { success: rlCalls <= 2 };
        },
      },
    };
    const probe1 = await handleWorkerRequest(
      new Request(`https://relay.herdall.dev/v1/rooms/${roomId}/client`, {
        headers: { "CF-Connecting-IP": "198.51.100.10" },
      }),
      rlEnv,
      cache,
      { nowSecFn: () => now },
    );
    expect(probe1.status).toBe(503);
    const probe2 = await handleWorkerRequest(
      new Request(`https://relay.herdall.dev/v1/rooms/${roomId}/client`, {
        headers: { "CF-Connecting-IP": "198.51.100.10" },
      }),
      rlEnv,
      cache,
      { nowSecFn: () => now },
    );
    expect(probe2.status).toBe(429);

    // 3. Initialize room via /host, then test /v1/push/capability with valid, invalid, revoked, and enforced tickets
    const hostResp = await core.fetch(
      new Request("https://room.internal/host", {
        headers: { Upgrade: "websocket", "X-Herdall-Internal-Gate-Key": gateKeyB64 },
      }),
    );
    expect(hostResp.status).toBe(200);
    expect(setMetaSpy.writes).toBeGreaterThan(0);

    const capEnv: Env = {
      RELAY_ROOMS: makeFakeDoNamespace((_name, req) => core.fetch(req)),
      PUSH_AUTH_CACHE: makeFakeDoNamespace(async () => new Response("ok")),
      RELAY_HMAC_KEY: hmacKey,
      ALLOW_UNATTESTED_CAPABILITY: "true",
    };

    const validTicket = await mintClientTicket(gateKey, { v: 1, rid: roomId, did: "dev-ok" });
    const goodCap = await handleWorkerRequest(
      new Request("https://relay.herdall.dev/v1/push/capability", {
        method: "POST",
        headers: {
          "Content-Type": "application/json",
          Authorization: `Bearer ${validTicket}`,
        },
        body: JSON.stringify({
          platform: "ios",
          room_id: roomId,
          tokens: [{ kind: "alert", token: "a".repeat(64) }],
        }),
      }),
      capEnv,
      cache,
      { nowSecFn: () => now },
    );
    expect(goodCap.status).toBe(200);

    // Invalid ticket is rejected immediately even when REQUIRE_CAPABILITY_TICKET is not set
    const badCap = await handleWorkerRequest(
      new Request("https://relay.herdall.dev/v1/push/capability", {
        method: "POST",
        headers: {
          "Content-Type": "application/json",
          Authorization: "Bearer not-a-valid-ticket",
        },
        body: JSON.stringify({
          platform: "ios",
          room_id: roomId,
          tokens: [{ kind: "alert", token: "a".repeat(64) }],
        }),
      }),
      capEnv,
      cache,
      { nowSecFn: () => now },
    );
    expect(badCap.status).toBe(401);

    // Revoked device ticket is rejected with 403
    store.setRevocationProof("dev-revoked", "proof-xyz");
    const revokedTicket = await mintClientTicket(gateKey, { v: 1, rid: roomId, did: "dev-revoked" });
    const revCap = await handleWorkerRequest(
      new Request("https://relay.herdall.dev/v1/push/capability", {
        method: "POST",
        headers: {
          "Content-Type": "application/json",
          Authorization: `Bearer ${revokedTicket}`,
        },
        body: JSON.stringify({
          platform: "ios",
          room_id: roomId,
          tokens: [{ kind: "alert", token: "a".repeat(64) }],
        }),
      }),
      capEnv,
      cache,
      { nowSecFn: () => now },
    );
    expect(revCap.status).toBe(403);

    // REQUIRE_CAPABILITY_TICKET="true" rejects ticketless requests with 401
    const strictCap = await handleWorkerRequest(
      new Request("https://relay.herdall.dev/v1/push/capability", {
        method: "POST",
        headers: { "Content-Type": "application/json" },
        body: JSON.stringify({
          platform: "ios",
          room_id: roomId,
          tokens: [{ kind: "alert", token: "a".repeat(64) }],
        }),
      }),
      { ...capEnv, REQUIRE_CAPABILITY_TICKET: "true" },
      cache,
      { nowSecFn: () => now },
    );
    expect(strictCap.status).toBe(401);
  });

  it("isolates LA vs alert rate limits across hosts and stamps verified room_id on APNs/LA/FCM", async () => {
    const now = 1_750_000_000;
    const hostSecretA = "host_secret_vps_alpha_0123456789abcdefghijk";
    const hostSecretB = "host_secret_mac_beta_0123456789abcdefghijkl";
    const roomA = await deriveRoomId(hostSecretA);
    const roomB = await deriveRoomId(hostSecretB);
    const hmacKey = base64UrlEncode(new Uint8Array(32).fill(0x7c));

    const alertTok = "ab".repeat(32);
    const laTok = "cd".repeat(32);
    const fcmTok = "fcm_multihost_token_".padEnd(100, "q");

    const env: Env = {
      RELAY_ROOMS: makeFakeDoNamespace(async () => new Response("ok")),
      PUSH_AUTH_CACHE: makeFakeDoNamespace(async () =>
        new Response(JSON.stringify({ token: "tok", expiresAt: now + 3000 })),
      ),
      RELAY_HMAC_KEY: hmacKey,
      FCM_PROJECT_ID: "herdall-test",
      ALLOW_UNATTESTED_CAPABILITY: "true",
      // Tight LA cap (1 per host), separate alert cap (5)
      PUSH_SEND_LIMITER: makeLimiter(1),
      PUSH_ALERT_LIMITER: makeLimiter(5),
    };
    const cache = new IsolateAuthCache();

    const mint = async (roomId: string, platform: "ios" | "android", kind: "alert" | "la" | "fcm", token: string) => {
      const r = await handleWorkerRequest(
        new Request("https://relay.herdall.dev/v1/push/capability", {
          method: "POST",
          headers: { "Content-Type": "application/json" },
          body: JSON.stringify({ platform, room_id: roomId, tokens: [{ kind, token }] }),
        }),
        env,
        cache,
        { nowSecFn: () => now },
      );
      expect(r.status).toBe(200);
      return ((await r.json()) as { grants: Array<{ grant: string }> }).grants[0].grant;
    };

    const laGrantA = await mint(roomA, "ios", "la", laTok);
    const alertGrantB = await mint(roomB, "ios", "alert", alertTok);
    const fcmGrantA = await mint(roomA, "android", "fcm", fcmTok);

    const captured: Array<{ url: string; body: Record<string, unknown> }> = [];
    const upstreamMock: typeof fetch = async (input, init) => {
      captured.push({
        url: String(input),
        body: JSON.parse(String(init?.body ?? "{}")) as Record<string, unknown>,
      });
      return new Response(null, { status: 200 });
    };

    const makeLaReq = () =>
      new Request("https://relay.herdall.dev/v1/push/send", {
        method: "POST",
        headers: { "Content-Type": "application/json", Authorization: `Bearer ${hostSecretA}` },
        body: JSON.stringify({
          platform: "ios",
          kind: "la",
          token: laTok,
          grant: laGrantA,
          live_activity: {
            event: "update",
            timestamp: now,
            priority: 5,
            host_name: "vps-eu",
            content_state: {
              phase: "running",
              sessionKey: "claude:s1",
              runningCount: 1,
              waitingCount: 0,
              errorCount: 0,
              headlineAgent: "CC",
              harnessName: "Claude Code",
              headlineProject: "api",
              headlineDetail: "Running tests",
              compactChipText: "1/2",
              steps: [{ label: "Build", state: "active" }],
              startedAtMs: now * 1000,
              isAttention: false,
              updatedAtMs: now * 1000,
            },
          },
        }),
      });

    // Host A LA #1 succeeds, #2 hits 429
    expect((await handleWorkerRequest(makeLaReq(), env, cache, { fetchFn: upstreamMock, nowSecFn: () => now })).status).toBe(200);
    expect((await handleWorkerRequest(makeLaReq(), env, cache, { fetchFn: upstreamMock, nowSecFn: () => now })).status).toBe(429);

    // Host B high-priority alert MUST NOT be starved by Host A's LA 429!
    const alertRes = await handleWorkerRequest(
      new Request("https://relay.herdall.dev/v1/push/send", {
        method: "POST",
        headers: { "Content-Type": "application/json", Authorization: `Bearer ${hostSecretB}` },
        body: JSON.stringify({
          platform: "ios",
          kind: "alert",
          token: alertTok,
          grant: alertGrantB,
          alert: {
            title: "Approve",
            body: "cargo test",
            session_key: "claude:s1",
            host_name: "MacBook Pro",
            priority: 10,
          },
        }),
      }),
      env,
      cache,
      { fetchFn: upstreamMock, nowSecFn: () => now },
    );
    expect(alertRes.status).toBe(200);

    // Host A E2EE FCM carries verified `rid`
    const fcmRes = await handleWorkerRequest(
      new Request("https://relay.herdall.dev/v1/push/send", {
        method: "POST",
        headers: { "Content-Type": "application/json", Authorization: `Bearer ${hostSecretA}` },
        body: JSON.stringify({
          platform: "android",
          kind: "fcm",
          token: fcmTok,
          grant: fcmGrantA,
          fcm: { priority: "high", e: "QUJDREVGR0hJSktMTU5PUFFSU1RVVldYWVo" },
        }),
      }),
      env,
      cache,
      { fetchFn: upstreamMock, nowSecFn: () => now },
    );
    expect(fcmRes.status).toBe(200);

    // Verify stamped room_id / hostId / rid across all 3 outbound payloads
    const laAps = captured[0].body.aps as Record<string, unknown>;
    const laCs = laAps["content-state"] as Record<string, unknown>;
    expect(laCs.hostId).toBe(roomA);
    expect(laCs.hostName).toBe("vps-eu");
    expect(laCs.deepLinkUri).toBe(`herdall://session?key=claude%3As1&rid=${encodeURIComponent(roomA)}`);

    expect(captured[1].body.room_id).toBe(roomB);
    expect(captured[1].body.host_name).toBe("MacBook Pro");
    expect(captured[1].body.deep_link).toBe(`herdall://session?key=claude%3As1&rid=${encodeURIComponent(roomB)}`);

    const fcmMsg = captured[2].body.message as Record<string, unknown>;
    const fcmData = fcmMsg.data as Record<string, unknown>;
    expect(fcmData.rid).toBe(roomA);

    // Live Activity gateId & payloadDigest validation (32/64 lower-hex pass-through; malformed rejected)
    const validGateId = "a".repeat(32);
    const validDigest = "b".repeat(64);
    const builtOk = buildApnsLiveActivityPayload(
      {
        event: "update",
        timestamp: now,
        priority: 10,
        host_name: "vps-eu",
        content_state: {
          phase: "waiting",
          sessionKey: "claude:s1",
          runningCount: 0,
          waitingCount: 1,
          errorCount: 0,
          headlineAgent: "CL",
          harnessName: "Claude",
          headlineProject: "herdall",
          headlineDetail: "Approve cargo test",
          compactChipText: "WAIT",
          steps: [],
          startedAtMs: now * 1000,
          isAttention: true,
          updatedAtMs: now * 1000,
          gateId: validGateId,
          payloadDigest: validDigest,
        },
      },
      "la",
      "dev.herdall.ios",
      roomA,
    );
    expect(builtOk.ok).toBe(true);
    if (builtOk.ok) {
      const cs = (builtOk.value.body.aps as Record<string, unknown>)["content-state"] as Record<string, unknown>;
      expect(cs.gateId).toBe(validGateId);
      expect(cs.payloadDigest).toBe(validDigest);
    }

    const builtBad = buildApnsLiveActivityPayload(
      {
        event: "update",
        timestamp: now,
        priority: 10,
        host_name: "vps-eu",
        content_state: {
          phase: "waiting",
          sessionKey: "claude:s1",
          runningCount: 0,
          waitingCount: 1,
          errorCount: 0,
          headlineAgent: "CL",
          harnessName: "Claude",
          headlineProject: "herdall",
          headlineDetail: "Approve cargo test",
          compactChipText: "WAIT",
          steps: [],
          startedAtMs: now * 1000,
          isAttention: true,
          updatedAtMs: now * 1000,
          gateId: "NOT-HEX",
          payloadDigest: validDigest,
        },
      },
      "la",
      "dev.herdall.ios",
      roomA,
    );
    expect(builtBad.ok).toBe(false);
    if (!builtBad.ok) {
      expect(builtBad.error).toBe("invalid_gate_id");
    }
  });
});
