import {
  base64UrlEncode,
  CLOUD_PUSH_HANDLE_PREFIX,
  constantTimeEqualStr,
  deriveRoomGateKey,
  deriveRoomId,
  isValidRoomId,
  mintPushGrant,
  openCloudPushHandle,
  sealCloudPushHandle,
  sha256B64Url,
  utf8Bytes,
  verifyCloudBoardAccess,
  verifyPushGrant,
  verifyRoomHost,
  type PushEnv,
  type PushKind,
  type PushPlatform,
} from "./crypto.js";
import { IP_PREFIX_HEADER, isValidSlot, MAX_SEALED_CHARS } from "./cloud_board_core.js";
import { countPush } from "./health_counters.js";
import type { CachedAuthToken, Env, RateLimiterBinding } from "./types.js";

export const MAX_PUSH_BODY_BYTES = 6 * 1024; // 6 KiB hard cap
const GRANT_TTL_SEC = 30 * 24 * 60 * 60; // 30 days
const ISOLATE_CACHE_MARGIN_SEC = 30;

const ROOM_ROUTE_RE = /^\/v1\/rooms\/([A-Za-z0-9_-]{43})\/(host|client)$/;
const CLOUD_ROUTE_RE =
  /^\/v1\/cloud\/([A-Za-z0-9_-]{43})(?:\/(live|sessions|devices)(?:\/([A-Za-z0-9_-]+))?)?$/;
const IOS_HEX_TOKEN_RE = /^[0-9a-fA-F]{32,512}$/;
const ANDROID_FCM_TOKEN_RE = /^[\x21-\x7E]{64,4096}$/;
const B64URL_CIPHERTEXT_RE = /^[A-Za-z0-9_-]{20,3072}$/;

export interface RouterDeps {
  fetchFn?: typeof fetch;
  nowSecFn?: () => number;
}

export class IsolateAuthCache {
  private apns: CachedAuthToken | null = null;
  private fcm: CachedAuthToken | null = null;

  async getToken(
    env: Env,
    provider: "apns" | "fcm",
    nowSec: number,
    force = false,
  ): Promise<string> {
    const cached = provider === "apns" ? this.apns : this.fcm;
    if (!force && cached && cached.expires_at_sec > nowSec + ISOLATE_CACHE_MARGIN_SEC) {
      return cached.token;
    }

    const id = env.PUSH_AUTH_CACHE.idFromName("global");
    const stub = env.PUSH_AUTH_CACHE.get(id);
    const url = `https://auth-cache.internal/${provider}${force ? "?force=1" : ""}`;
    const resp = await stub.fetch(url, { method: "GET" });
    if (!resp.ok) {
      const errText = await resp.text().catch(() => "");
      throw new Error(`auth_cache_${provider}_failed_${resp.status}:${errText.slice(0, 64)}`);
    }
    const entry = (await resp.json()) as CachedAuthToken;
    if (provider === "apns") {
      this.apns = entry;
    } else {
      this.fcm = entry;
    }
    return entry.token;
  }
}

export function normalizeIpPrefix(ip: string | null): string {
  if (!ip) return "unknown";
  const trimmed = ip.trim();
  if (trimmed.includes(".")) {
    // IPv4 -> /24
    const parts = trimmed.split(".");
    if (parts.length === 4) {
      return `${parts[0]}.${parts[1]}.${parts[2]}.0/24`;
    }
  }
  if (trimmed.includes(":")) {
    // IPv6 -> /48 (first 3 hextets)
    const parts = trimmed.split(":");
    return `${parts.slice(0, 3).join(":")}::/48`;
  }
  return trimmed.slice(0, 64);
}

export interface BuiltApnsAlert {
  topic: string;
  priority: 5 | 10;
  collapseId?: string;
  body: Record<string, unknown>;
}

const VALID_ALERT_AGENTS = new Set([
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
]);
const VALID_ALERT_SURFACES = new Set(["cli", "desktop", "ide", "unknown"]);
const LOWER_HEX_32 = /^[0-9a-f]{32}$/;
const LOWER_HEX_64 = /^[0-9a-f]{64}$/;

export function buildApnsAlertPayload(
  rawAlert: unknown,
  bundleId: string,
  roomId?: string,
): { ok: true; value: BuiltApnsAlert } | { ok: false; error: string } {
  if (!rawAlert || typeof rawAlert !== "object" || Array.isArray(rawAlert)) {
    return { ok: false, error: "missing_alert_payload" };
  }
  const a = rawAlert as Record<string, unknown>;
  const title = nonEmptyString(a.title, 120);
  const body = nonEmptyString(a.body, 256);
  if (!title || !body) {
    return { ok: false, error: "invalid_alert_title_or_body" };
  }
  const subtitle = optionalString(a.subtitle, 64);
  if (subtitle === INVALID) return { ok: false, error: "invalid_alert_subtitle" };
  const sessionKey = optionalString(a.session_key, 128);
  if (sessionKey === INVALID) return { ok: false, error: "invalid_session_key" };
  const collapseId = optionalString(a.collapse_id, 64);
  if (collapseId === INVALID) return { ok: false, error: "invalid_collapse_id" };
  const hostName = optionalString(a.host_name, 64);
  if (hostName === INVALID) return { ok: false, error: "invalid_host_name" };
  const rawCategory = optionalString(a.category, 64);
  if (rawCategory === INVALID) return { ok: false, error: "invalid_category" };
  const category = rawCategory === "HERDALL_ATTENTION" ? rawCategory : undefined;
  const priority = a.priority === 5 ? 5 : a.priority === 10 ? 10 : null;
  if (priority === null) {
    return { ok: false, error: "invalid_priority" };
  }

  let agent: string | undefined;
  if (a.agent !== undefined && a.agent !== null) {
    if (typeof a.agent !== "string" || !VALID_ALERT_AGENTS.has(a.agent)) {
      return { ok: false, error: "invalid_agent" };
    }
    agent = a.agent;
  }

  let surface: string | undefined;
  if (a.surface !== undefined && a.surface !== null) {
    if (typeof a.surface !== "string" || !VALID_ALERT_SURFACES.has(a.surface)) {
      return { ok: false, error: "invalid_surface" };
    }
    surface = a.surface;
  }

  let harnessName: string | undefined;
  if (a.harness_name !== undefined && a.harness_name !== null) {
    const h = nonEmptyString(a.harness_name, 40);
    if (!h) {
      return { ok: false, error: "invalid_harness_name" };
    }
    harnessName = h;
  }

  if (a.mutable_content !== undefined && typeof a.mutable_content !== "boolean") {
    return { ok: false, error: "invalid_mutable_content" };
  }
  const mutableContent = a.mutable_content === true;

  let gateId: string | undefined;
  if (a.gate_id !== undefined && a.gate_id !== null) {
    if (typeof a.gate_id !== "string" || !LOWER_HEX_32.test(a.gate_id)) {
      return { ok: false, error: "invalid_gate_id" };
    }
    gateId = a.gate_id;
  }

  let payloadDigest: string | undefined;
  if (a.payload_digest !== undefined && a.payload_digest !== null) {
    if (typeof a.payload_digest !== "string" || !LOWER_HEX_64.test(a.payload_digest)) {
      return { ok: false, error: "invalid_payload_digest" };
    }
    payloadDigest = a.payload_digest;
  }

  const alertObj: Record<string, string> = { title, body };
  if (subtitle) {
    alertObj.subtitle = subtitle;
  }

  const apsObj: Record<string, unknown> = {
    alert: alertObj,
    sound: "default",
    "interruption-level": priority === 10 ? "time-sensitive" : "active",
  };
  if (category) {
    apsObj.category = category;
  }
  if (mutableContent) {
    apsObj["mutable-content"] = 1;
  }

  const payload: Record<string, unknown> = {
    aps: apsObj,
  };

  if (sessionKey) {
    payload.session_key = sessionKey;
    const ridSuffix = roomId ? `&rid=${encodeURIComponent(roomId)}` : "";
    payload.deep_link = `herdall://session?key=${encodeURIComponent(sessionKey)}${ridSuffix}`;
  }
  if (roomId) {
    payload.room_id = roomId;
  }
  if (hostName) {
    payload.host_name = hostName;
  }
  if (agent) {
    payload.agent = agent;
  }
  if (surface) {
    payload.surface = surface;
  }
  if (harnessName) {
    payload.harness_name = harnessName;
  }
  if (gateId) {
    payload.gate_id = gateId;
  }
  if (payloadDigest) {
    payload.payload_digest = payloadDigest;
  }

  return {
    ok: true,
    value: {
      topic: bundleId,
      priority,
      ...(collapseId ? { collapseId } : {}),
      body: payload,
    },
  };
}

export interface BuiltApnsLiveActivity {
  topic: string;
  priority: 5 | 10;
  body: Record<string, unknown>;
}

export function buildApnsLiveActivityPayload(
  rawLa: unknown,
  kind: "la" | "pts",
  bundleId: string,
  roomId?: string,
): { ok: true; value: BuiltApnsLiveActivity } | { ok: false; error: string } {
  if (!rawLa || typeof rawLa !== "object" || Array.isArray(rawLa)) {
    return { ok: false, error: "missing_live_activity_payload" };
  }
  const la = rawLa as Record<string, unknown>;
  const event = la.event;
  if (event !== "start" && event !== "update" && event !== "end") {
    return { ok: false, error: "invalid_la_event" };
  }
  if (kind === "pts" && event !== "start") {
    return { ok: false, error: "pts_requires_start_event" };
  }
  if (kind === "la" && event === "start") {
    return { ok: false, error: "la_forbids_start_event" };
  }
  if (typeof la.timestamp !== "number" || !Number.isInteger(la.timestamp) || la.timestamp <= 0) {
    return { ok: false, error: "invalid_la_timestamp" };
  }
  let dismissalDate: number | undefined;
  if (la.dismissal_date !== undefined && la.dismissal_date !== null) {
    if (
      typeof la.dismissal_date !== "number" ||
      !Number.isInteger(la.dismissal_date) ||
      la.dismissal_date <= 0
    ) {
      return { ok: false, error: "invalid_dismissal_date" };
    }
    dismissalDate = la.dismissal_date;
  }
  const priority = la.priority === 5 ? 5 : la.priority === 10 ? 10 : null;
  if (priority === null) {
    return { ok: false, error: "invalid_priority" };
  }

  const hostName = optionalString(la.host_name, 64);
  if (hostName === INVALID) return { ok: false, error: "invalid_host_name" };
  if (event === "start" && !hostName) {
    return { ok: false, error: "start_requires_host_name" };
  }

  const csRaw = la.content_state;
  if (!csRaw || typeof csRaw !== "object" || Array.isArray(csRaw)) {
    return { ok: false, error: "missing_content_state" };
  }
  const cs = csRaw as Record<string, unknown>;
  const phase = nonEmptyString(cs.phase, 32);
  const sessionKey = nonEmptyString(cs.sessionKey, 128);
  const headlineAgent = nonEmptyString(cs.headlineAgent, 32);
  const harnessName = nonEmptyString(cs.harnessName, 64);
  const headlineProject = nonEmptyString(cs.headlineProject, 80);
  const headlineDetail = nonEmptyString(cs.headlineDetail, 160);
  const compactChipText = nonEmptyString(cs.compactChipText, 32);
  if (
    !phase ||
    !sessionKey ||
    !headlineAgent ||
    !harnessName ||
    !headlineProject ||
    !headlineDetail ||
    !compactChipText
  ) {
    return { ok: false, error: "invalid_content_state_strings" };
  }
  const heroMetric = optionalString(cs.heroMetric, 64);
  if (heroMetric === INVALID) {
    return { ok: false, error: "invalid_hero_metric" };
  }
  let progressFraction: number | undefined;
  if (cs.progressFraction !== undefined && cs.progressFraction !== null) {
    if (
      typeof cs.progressFraction !== "number" ||
      !Number.isFinite(cs.progressFraction) ||
      cs.progressFraction < 0 ||
      cs.progressFraction > 1
    ) {
      return { ok: false, error: "invalid_progress_fraction" };
    }
    progressFraction = cs.progressFraction;
  }
  if (
    !isBoundedInt(cs.runningCount, 0, 999) ||
    !isBoundedInt(cs.waitingCount, 0, 999) ||
    !isBoundedInt(cs.errorCount, 0, 999) ||
    !isBoundedInt(cs.startedAtMs, 0, 4_102_444_800_000) ||
    !isBoundedInt(cs.updatedAtMs, 0, 4_102_444_800_000) ||
    typeof cs.isAttention !== "boolean"
  ) {
    return { ok: false, error: "invalid_content_state_numbers" };
  }
  if (!Array.isArray(cs.steps) || cs.steps.length > 8) {
    return { ok: false, error: "invalid_content_state_steps" };
  }
  const steps: Array<{ label: string; state: string }> = [];
  for (const rawStep of cs.steps) {
    if (!rawStep || typeof rawStep !== "object" || Array.isArray(rawStep)) {
      return { ok: false, error: "invalid_step_item" };
    }
    const st = rawStep as Record<string, unknown>;
    const label = nonEmptyString(st.label, 32);
    const state = st.state;
    if (!label || (state !== "done" && state !== "active" && state !== "pending" && state !== "error")) {
      return { ok: false, error: "invalid_step_item" };
    }
    steps.push({ label, state });
  }

  const alertTitle = optionalString(la.alert_title, 120);
  const alertBody = optionalString(la.alert_body, 256);
  if (alertTitle === INVALID || alertBody === INVALID) {
    return { ok: false, error: "invalid_la_alert" };
  }

  let gateId: string | undefined;
  if (cs.gateId !== undefined && cs.gateId !== null) {
    if (typeof cs.gateId !== "string" || !LOWER_HEX_32.test(cs.gateId)) {
      return { ok: false, error: "invalid_gate_id" };
    }
    gateId = cs.gateId;
  }
  let payloadDigest: string | undefined;
  if (cs.payloadDigest !== undefined && cs.payloadDigest !== null) {
    if (typeof cs.payloadDigest !== "string" || !LOWER_HEX_64.test(cs.payloadDigest)) {
      return { ok: false, error: "invalid_payload_digest" };
    }
    payloadDigest = cs.payloadDigest;
  }

  // Exact camelCase HerdallActivityAttributes.ContentState with server-derived deepLinkUri.
  const ridSuffix = roomId ? `&rid=${encodeURIComponent(roomId)}` : "";
  const contentState: Record<string, unknown> = {
    phase,
    sessionKey,
    deepLinkUri: `herdall://session?key=${encodeURIComponent(sessionKey)}${ridSuffix}`,
    runningCount: cs.runningCount,
    waitingCount: cs.waitingCount,
    errorCount: cs.errorCount,
    headlineAgent,
    harnessName,
    headlineProject,
    headlineDetail,
    ...(heroMetric ? { heroMetric } : {}),
    compactChipText,
    ...(progressFraction !== undefined ? { progressFraction } : {}),
    steps,
    startedAtMs: cs.startedAtMs,
    isAttention: cs.isAttention,
    updatedAtMs: cs.updatedAtMs,
    ...(hostName ? { hostName } : {}),
    ...(roomId ? { hostId: roomId } : {}),
    ...(gateId ? { gateId } : {}),
    ...(payloadDigest ? { payloadDigest } : {}),
  };

  const aps: Record<string, unknown> = {
    timestamp: la.timestamp,
    event,
    "content-state": contentState,
  };
  if (dismissalDate !== undefined) {
    aps["dismissal-date"] = dismissalDate;
  }
  if (event === "start") {
    aps["attributes-type"] = "HerdallActivityAttributes";
    aps.attributes = { hostName };
    if (alertTitle && alertBody) {
      aps.alert = { title: alertTitle, body: alertBody };
    }
  }

  return {
    ok: true,
    value: {
      topic: `${bundleId}.push-type.liveactivity`,
      priority,
      body: { aps },
    },
  };
}

export function buildFcmDataPayload(
  rawFcm: unknown,
  deviceToken: string,
  roomId?: string,
): { ok: true; body: Record<string, unknown> } | { ok: false; error: string } {
  if (!rawFcm || typeof rawFcm !== "object" || Array.isArray(rawFcm)) {
    return { ok: false, error: "missing_fcm_payload" };
  }
  const f = rawFcm as Record<string, unknown>;
  const priority = f.priority === "high" ? "high" : f.priority === "normal" ? "normal" : null;
  if (!priority) {
    return { ok: false, error: "invalid_fcm_priority" };
  }
  const collapseKey = optionalString(f.collapse_key, 64);
  if (collapseKey === INVALID) {
    return { ok: false, error: "invalid_collapse_key" };
  }
  if (typeof f.e !== "string" || !B64URL_CIPHERTEXT_RE.test(f.e)) {
    return { ok: false, error: "invalid_fcm_ciphertext" };
  }

  const androidCfg: Record<string, unknown> = { priority };
  if (collapseKey) {
    androidCfg.collapse_key = collapseKey;
  }

  return {
    ok: true,
    body: {
      message: {
        token: deviceToken,
        android: androidCfg,
        data: {
          v: "1",
          e: f.e,
          ...(roomId ? { rid: roomId } : {}),
        },
      },
    },
  };
}

export async function handleWorkerRequest(
  request: Request,
  env: Env,
  authCache: IsolateAuthCache,
  deps: RouterDeps = {},
): Promise<Response> {
  const fetchFn = deps.fetchFn ?? fetch;
  const nowSecFn = deps.nowSecFn ?? (() => Math.floor(Date.now() / 1000));
  const url = new URL(request.url);

  if (request.method === "GET" && url.pathname === "/health") {
    return jsonResponse({ ok: true, version: "1.0" }, 200);
  }

  const roomMatch = ROOM_ROUTE_RE.exec(url.pathname);
  if (roomMatch) {
    if (request.method !== "GET") {
      return jsonResponse({ error: "method_not_allowed" }, 405);
    }
    const [, roomId, role] = roomMatch;
    if (role === "host") {
      return handleRoomHostRoute(request, env, roomId);
    }
    return handleRoomClientRoute(request, env, roomId);
  }

  const cloudMatch = CLOUD_ROUTE_RE.exec(url.pathname);
  if (cloudMatch) {
    const [, boardId, area, slot] = cloudMatch;
    return handleCloudRoute(request, env, boardId, area, slot, url.searchParams.get("after"));
  }

  if (request.method === "POST" && url.pathname === "/v1/push/capability") {
    return handlePushCapability(request, env, nowSecFn());
  }

  if (request.method === "POST" && url.pathname === "/v1/push/send") {
    return handlePushSend(request, env, authCache, fetchFn, nowSecFn());
  }

  return jsonResponse({ error: "not_found" }, 404);
}

async function checkRoomConnRateLimit(
  request: Request,
  env: Env,
  roomId: string,
): Promise<Response | null> {
  if (!env.ROOM_CONN_LIMITER) return null;
  const ipPrefix = normalizeIpPrefix(request.headers.get("CF-Connecting-IP"));
  const ipRl = await env.ROOM_CONN_LIMITER.limit({ key: ipPrefix });
  if (!ipRl.success) {
    return jsonResponse({ ok: false, error: "rate_limited", rate_limited: true }, 429, {
      "Retry-After": "60",
    });
  }
  const roomRl = await env.ROOM_CONN_LIMITER.limit({ key: `${ipPrefix}:${roomId}` });
  if (!roomRl.success) {
    return jsonResponse({ ok: false, error: "rate_limited", rate_limited: true }, 429, {
      "Retry-After": "60",
    });
  }
  return null;
}

async function handleRoomHostRoute(
  request: Request,
  env: Env,
  roomId: string,
): Promise<Response> {
  const limited = await checkRoomConnRateLimit(request, env, roomId);
  if (limited) return limited;

  if (request.headers.get("Upgrade")?.toLowerCase() !== "websocket") {
    return jsonResponse({ error: "upgrade_required" }, 426);
  }
  const hostSecret = extractBearerToken(request);
  if (!hostSecret) {
    return jsonResponse({ error: "missing_authorization" }, 401);
  }
  const validHost = await verifyRoomHost(roomId, hostSecret);
  if (!validHost) {
    return jsonResponse({ error: "invalid_room_host" }, 403);
  }

  const derivedGateKeyB64 = base64UrlEncode(await deriveRoomGateKey(hostSecret));
  const providedGateKey = request.headers.get("X-Herdall-Gate-Key")?.trim();
  if (providedGateKey && !constantTimeEqualStr(providedGateKey, derivedGateKeyB64)) {
    return jsonResponse({ error: "gate_key_mismatch" }, 400);
  }

  const stub = env.RELAY_ROOMS.get(env.RELAY_ROOMS.idFromName(roomId));
  const forwardHeaders = new Headers(request.headers);
  forwardHeaders.set("X-Herdall-Internal-Gate-Key", derivedGateKeyB64);
  forwardHeaders.set("X-Herdall-Room-Id", roomId);
  forwardHeaders.delete("Authorization");

  return stub.fetch(new Request("https://room.internal/host", { method: "GET", headers: forwardHeaders }));
}

async function handleRoomClientRoute(
  request: Request,
  env: Env,
  roomId: string,
): Promise<Response> {
  const limited = await checkRoomConnRateLimit(request, env, roomId);
  if (limited) return limited;

  const stub = env.RELAY_ROOMS.get(env.RELAY_ROOMS.idFromName(roomId));
  const forwardHeaders = new Headers(request.headers);
  forwardHeaders.set("X-Herdall-Room-Id", roomId);

  return stub.fetch(
    new Request("https://room.internal/client", { method: "GET", headers: forwardHeaders }),
  );
}

/** Who may do what on a cloud board. Anything that is not listed does not exist. */
function cloudRoleFor(method: string, area?: string, hasSlot = false): "publish" | "view" | null {
  switch (`${method} ${area ?? "board"}${hasSlot ? "/slot" : ""}`) {
    case "PUT sessions/slot":
    case "GET devices":
      return "publish";
    case "GET live":
    case "GET sessions":
    case "DELETE sessions/slot":
    case "PUT devices/slot":
    case "POST devices/slot":
    case "DELETE devices/slot":
    case "DELETE board":
      return "view";
    default:
      return null;
  }
}

async function handleCloudRoute(
  request: Request,
  env: Env,
  boardId: string,
  area: string | undefined,
  slot: string | undefined,
  after: string | null,
): Promise<Response> {
  const role = cloudRoleFor(request.method, area, slot !== undefined);
  if (!role || (slot !== undefined && !isValidSlot(slot))) {
    return jsonResponse({ ok: false, error: "not_found" }, 404);
  }
  if (!env.CLOUD_BOARDS) {
    return jsonResponse({ ok: false, error: "cloud_boards_not_configured" }, 503);
  }
  const ipPrefix = normalizeIpPrefix(request.headers.get("CF-Connecting-IP"));
  if (await isOverLimit(env.CLOUD_IP_LIMITER, ipPrefix)) return rateLimited();

  const secret = extractBearerToken(request);
  const otherHash = request.headers.get("X-Herdall-Cloud-Peer")?.trim();
  if (!secret || !otherHash) {
    return jsonResponse({ ok: false, error: "missing_authorization" }, 401);
  }
  if (!(await verifyCloudBoardAccess(boardId, role, secret, otherHash))) {
    return jsonResponse({ ok: false, error: "invalid_cloud_link" }, 403);
  }
  // Each role has its own budget: a machine must not keep the user from reading or closing a board.
  if (await isOverLimit(env.CLOUD_BOARD_LIMITER, `${boardId}:${role}`)) return rateLimited();
  if (request.method === "POST" && slot) {
    return handleCloudPushHandle(request, env, boardId, slot, otherHash);
  }

  // The board sees neither secret.
  const path = area === "live" ? "live" : area ? area.slice(0, -1) : "";
  const target = new URL(`https://board.internal/${path}${slot ? `/${slot}` : ""}`);
  if (after && /^\d{1,16}$/.test(after)) target.searchParams.set("after", after);
  const stub = env.CLOUD_BOARDS.get(env.CLOUD_BOARDS.idFromName(boardId));

  if (area === "live") {
    if (request.headers.get("Upgrade")?.toLowerCase() !== "websocket") {
      return jsonResponse({ ok: false, error: "upgrade_required" }, 426);
    }
    return stub.fetch(new Request(target, { headers: { Upgrade: "websocket" } }));
  }
  const headers = { [IP_PREFIX_HEADER]: ipPrefix };
  if (request.method !== "PUT") {
    return stub.fetch(new Request(target, { method: request.method, headers }));
  }
  const parsed = await readBoundedJson(request, MAX_SEALED_CHARS + 256);
  if (!parsed.ok) return jsonResponse({ ok: false, error: parsed.error }, parsed.status);
  const { seq, e } = parsed.data;
  return stub.fetch(
    new Request(target, { method: "PUT", headers, body: JSON.stringify({ seq, e }) }),
  );
}

/** Asks a board whether it is open (410 if not) and still holds a phone's entry. */
function askForDevice(
  boards: DurableObjectNamespace,
  boardId: string,
  slot: string,
): Promise<Response> {
  const stub = boards.get(boards.idFromName(boardId));
  return stub.fetch(new Request(`https://board.internal/device/${slot}`));
}

/** Gives a phone something to leave on the board that can alert it, but is not its push token. */
async function handleCloudPushHandle(
  request: Request,
  env: Env,
  boardId: string,
  slot: string,
  publishHash: string,
): Promise<Response> {
  const relayKey = getRelayHmacKey(env);
  if (!relayKey) {
    return jsonResponse({ ok: false, error: "push_relay_not_configured" }, 503);
  }
  if (env.ALLOW_UNATTESTED_CAPABILITY !== "true") {
    return jsonResponse({ ok: false, error: "attestation_verification_not_implemented" }, 501);
  }
  const parsed = await readBoundedJson(request, MAX_PUSH_BODY_BYTES);
  if (!parsed.ok) return jsonResponse({ ok: false, error: parsed.error }, parsed.status);
  const { platform, apns_env: apnsEnv, token } = parsed.data;
  if (platform !== "ios" && platform !== "android") {
    return jsonResponse({ ok: false, error: "invalid_platform" }, 400);
  }
  const pushEnv = parsePushEnv(platform, apnsEnv);
  if (!pushEnv) return jsonResponse({ ok: false, error: "invalid_apns_env" }, 400);
  if (typeof token !== "string" || !validateTokenForPlatform(platform, alertKind(platform), token)) {
    return jsonResponse({ ok: false, error: "invalid_token_format" }, 400);
  }
  const board = await askForDevice(env.CLOUD_BOARDS!, boardId, slot);
  if (!board.ok) return board;
  const handle = await sealCloudPushHandle(relayKey, {
    p: platform,
    e: pushEnv,
    t: platform === "ios" ? token.toLowerCase() : token,
    b: boardId,
    s: slot,
    ph: publishHash,
  });
  return jsonResponse({ ok: true, handle }, 200);
}

async function isOverLimit(limiter: RateLimiterBinding | undefined, key: string): Promise<boolean> {
  return limiter !== undefined && !(await limiter.limit({ key })).success;
}

function rateLimited(): Response {
  return jsonResponse({ ok: false, error: "rate_limited", rate_limited: true }, 429, {
    "Retry-After": "60",
  });
}

async function handlePushCapability(
  request: Request,
  env: Env,
  nowSec: number,
): Promise<Response> {
  if (env.PUSH_CAP_LIMITER) {
    const ipPrefix = normalizeIpPrefix(request.headers.get("CF-Connecting-IP"));
    const rl = await env.PUSH_CAP_LIMITER.limit({ key: ipPrefix });
    if (!rl.success) {
      return jsonResponse({ ok: false, rate_limited: true }, 429, { "Retry-After": "60" });
    }
  }

  const hmacKey = getRelayHmacKey(env);
  if (!hmacKey) {
    return jsonResponse({ ok: false, error: "push_relay_not_configured" }, 503);
  }

  const parsed = await readBoundedJson(request, MAX_PUSH_BODY_BYTES);
  if (!parsed.ok) {
    return jsonResponse({ ok: false, error: parsed.error }, parsed.status);
  }

  const body = parsed.data;
  const allowUnattested = env.ALLOW_UNATTESTED_CAPABILITY === "true";
  if (!allowUnattested) {
    return jsonResponse({ ok: false, error: "attestation_verification_not_implemented" }, 501);
  }

  const platform = body.platform;
  if (platform !== "ios" && platform !== "android") {
    return jsonResponse({ ok: false, error: "invalid_platform" }, 400);
  }

  if (typeof body.room_id !== "string" || !isValidRoomId(body.room_id)) {
    return jsonResponse({ ok: false, error: "invalid_room_id" }, 400);
  }

  // Verify paired client ticket whenever provided (v0.4.2+ mobile clients) or when enforced via env.
  // Keeps older v0.4.1 clients working during rollout while immediately blocking invalid/revoked tickets.
  const providedAuth = request.headers.get("Authorization")?.trim();
  const requireTicket = env.REQUIRE_CAPABILITY_TICKET === "true";
  if (providedAuth || requireTicket) {
    if (!providedAuth) {
      return jsonResponse({ ok: false, error: "missing_authorization" }, 401);
    }
    const stub = env.RELAY_ROOMS.get(env.RELAY_ROOMS.idFromName(body.room_id));
    const verifyResp = await stub.fetch(
      new Request("https://room.internal/verify-ticket", {
        method: "GET",
        headers: {
          Authorization: providedAuth,
          "X-Herdall-Room-Id": body.room_id,
        },
      }),
    );
    if (!verifyResp.ok) {
      const errBody = await verifyResp.text();
      return new Response(errBody || JSON.stringify({ ok: false, error: "invalid_ticket" }), {
        status: verifyResp.status,
        headers: {
          "Content-Type": "application/json",
          "Cache-Control": "no-store",
        },
      });
    }
  }

  const pushEnv = parsePushEnv(platform, body.apns_env);
  if (!pushEnv) {
    return jsonResponse({ ok: false, error: "invalid_apns_env" }, 400);
  }

  if (!Array.isArray(body.tokens) || body.tokens.length === 0 || body.tokens.length > 3) {
    return jsonResponse({ ok: false, error: "invalid_tokens_array" }, 400);
  }

  const exp = nowSec + GRANT_TTL_SEC;
  const grants: Array<{
    kind: PushKind;
    token_hash: string;
    grant: string;
    expires_at_sec: number;
  }> = [];

  for (const item of body.tokens) {
    if (!item || typeof item !== "object" || Array.isArray(item)) {
      return jsonResponse({ ok: false, error: "invalid_token_entry" }, 400);
    }
    const rec = item as Record<string, unknown>;
    const kind = rec.kind;
    const token = rec.token;
    if (typeof kind !== "string" || typeof token !== "string") {
      return jsonResponse({ ok: false, error: "invalid_token_entry" }, 400);
    }
    if (!validateTokenForPlatform(platform, kind, token)) {
      return jsonResponse({ ok: false, error: "invalid_token_format" }, 400);
    }
    const normalizedToken = platform === "ios" ? token.toLowerCase() : token;
    const tokenHash = await sha256B64Url(normalizedToken);
    const grant = await mintPushGrant(hmacKey, {
      v: 1,
      p: platform,
      k: kind as PushKind,
      e: pushEnv,
      rid: body.room_id,
      th: tokenHash,
      exp,
    });
    grants.push({
      kind: kind as PushKind,
      token_hash: tokenHash,
      grant,
      expires_at_sec: exp,
    });
  }

  return jsonResponse({ ok: true, grants }, 200);
}

async function handlePushSend(
  request: Request,
  env: Env,
  authCache: IsolateAuthCache,
  fetchFn: typeof fetch,
  nowSec: number,
): Promise<Response> {
  const hmacKey = getRelayHmacKey(env);
  if (!hmacKey) {
    return jsonResponse({ ok: false, error: "push_relay_not_configured" }, 503);
  }

  const hostSecret = extractBearerToken(request);
  if (!hostSecret || hostSecret.length < 32 || hostSecret.length > 256) {
    return jsonResponse({ ok: false, error: "missing_authorization" }, 401);
  }

  const parsed = await readBoundedJson(request, MAX_PUSH_BODY_BYTES);
  if (!parsed.ok) {
    return jsonResponse({ ok: false, error: parsed.error }, parsed.status);
  }
  const body = parsed.data;

  const platform = body.platform;
  const kind = body.kind;
  const token = body.token;
  const grantStr = body.grant;
  if (
    (platform !== "ios" && platform !== "android") ||
    typeof kind !== "string" ||
    typeof token !== "string" ||
    typeof grantStr !== "string"
  ) {
    return jsonResponse({ ok: false, error: "invalid_push_request" }, 400);
  }

  const response = await sendPush(env, authCache, fetchFn, nowSec, hmacKey, hostSecret, body, platform, kind, token, grantStr);
  countPush(env, platform, kind, response.status);
  return response;
}

async function sendPush(
  env: Env,
  authCache: IsolateAuthCache,
  fetchFn: typeof fetch,
  nowSec: number,
  hmacKey: Uint8Array,
  hostSecret: string,
  body: Record<string, unknown>,
  platform: PushPlatform,
  kind: string,
  token: string,
  grantStr: string,
): Promise<Response> {
  const callerRoomId = await deriveRoomId(hostSecret);
  const target = grantStr.startsWith(CLOUD_PUSH_HANDLE_PREFIX)
    ? await cloudPushTarget(env, hmacKey, hostSecret, grantStr, platform, kind)
    : await grantPushTarget(env, hmacKey, callerRoomId, grantStr, platform, kind, token, nowSec);
  if (target instanceof Response) return target;

  if (platform === "ios") {
    const bundleId = env.APNS_BUNDLE_ID?.trim() || "dev.herdall.ios";
    if (kind === "alert") {
      const built = buildApnsAlertPayload(body.alert, bundleId, callerRoomId);
      if (!built.ok) {
        return jsonResponse({ ok: false, error: built.error }, 400);
      }
      return forwardToApns(
        env,
        authCache,
        fetchFn,
        nowSec,
        target.env,
        target.token,
        "alert",
        built.value.topic,
        built.value.priority,
        built.value.collapseId,
        built.value.body,
      );
    }
    const built = buildApnsLiveActivityPayload(
      body.live_activity,
      kind as "la" | "pts",
      bundleId,
      callerRoomId,
    );
    if (!built.ok) {
      return jsonResponse({ ok: false, error: built.error }, 400);
    }
    return forwardToApns(
      env,
      authCache,
      fetchFn,
      nowSec,
      target.env,
      target.token,
      "liveactivity",
      built.value.topic,
      built.value.priority,
      undefined,
      built.value.body,
    );
  }

  // Android E2EE FCM
  const fcmProjectId = env.FCM_PROJECT_ID?.trim();
  if (!fcmProjectId) {
    return jsonResponse({ ok: false, error: "fcm_not_configured" }, 503);
  }
  const builtFcm = buildFcmDataPayload(body.fcm, target.token, callerRoomId);
  if (!builtFcm.ok) {
    return jsonResponse({ ok: false, error: builtFcm.error }, 400);
  }
  return forwardToFcm(env, authCache, fetchFn, nowSec, fcmProjectId, builtFcm.body);
}

interface PushTarget {
  token: string;
  env: PushEnv;
}

/** Checks a push of a paired computer: it names the token and shows a grant for it. */
async function grantPushTarget(
  env: Env,
  hmacKey: Uint8Array,
  callerRoomId: string,
  grantStr: string,
  platform: PushPlatform,
  kind: string,
  token: string,
  nowSec: number,
): Promise<PushTarget | Response> {
  if (!validateTokenForPlatform(platform, kind, token)) {
    return jsonResponse({ ok: false, error: "invalid_token_format" }, 400);
  }
  const normalizedToken = platform === "ios" ? token.toLowerCase() : token;

  const verifiedGrant = await verifyPushGrant(hmacKey, grantStr, nowSec);
  if (!verifiedGrant.ok) {
    if (verifiedGrant.reason === "expired") {
      return jsonResponse({ ok: false, grant_expired: true }, 401);
    }
    return jsonResponse({ ok: false, error: "invalid_grant" }, 401);
  }

  const tokenHash = await sha256B64Url(normalizedToken);
  const g = verifiedGrant.payload;

  if (
    !constantTimeEqualStr(g.rid, callerRoomId) ||
    g.p !== platform ||
    g.k !== kind ||
    !constantTimeEqualStr(g.th, tokenHash)
  ) {
    return jsonResponse({ ok: false, error: "grant_mismatch" }, 403);
  }

  const isHighPriorityPush = kind === "alert" || kind === "fcm";
  if (isHighPriorityPush) {
    const limiter = env.PUSH_ALERT_LIMITER ?? env.PUSH_SEND_LIMITER;
    if (limiter) {
      const rl = await limiter.limit({ key: g.th });
      if (!rl.success) {
        return jsonResponse({ ok: false, rate_limited: true }, 429, { "Retry-After": "60" });
      }
    }
  } else if (env.PUSH_SEND_LIMITER) {
    const rl = await env.PUSH_SEND_LIMITER.limit({ key: `${g.th}:${g.rid}` });
    if (!rl.success) {
      return jsonResponse({ ok: false, rate_limited: true }, 429, { "Retry-After": "60" });
    }
  }

  return { token: normalizedToken, env: g.e };
}

/** Checks a push of a cloud machine: it holds only the phone's handle and never sees the token. */
async function cloudPushTarget(
  env: Env,
  relayKey: Uint8Array,
  writeToken: string,
  handleStr: string,
  platform: PushPlatform,
  kind: string,
): Promise<PushTarget | Response> {
  if (!env.CLOUD_BOARDS) {
    return jsonResponse({ ok: false, error: "cloud_boards_not_configured" }, 503);
  }
  const handle = await openCloudPushHandle(relayKey, handleStr);
  if (!handle) return jsonResponse({ ok: false, error: "invalid_grant" }, 401);
  if (
    !constantTimeEqualStr(await sha256B64Url(writeToken), handle.ph) ||
    handle.p !== platform ||
    kind !== alertKind(platform)
  ) {
    return jsonResponse({ ok: false, error: "grant_mismatch" }, 403);
  }

  // The question below wakes the board, so it counts like every other request of a machine.
  if (await isOverLimit(env.CLOUD_BOARD_LIMITER, `${handle.b}:publish`)) return rateLimited();
  const board = await askForDevice(env.CLOUD_BOARDS, handle.b, handle.s);
  const held = board.ok && ((await board.json()) as { held?: boolean }).held === true;
  if (!held) return jsonResponse({ ok: false, invalid_token: true }, 410);

  // Counted after the board has agreed, so a machine of a closed link cannot use up the budget of
  // the next one, and apart from the alerts of the user's own computers.
  const limiter = env.PUSH_ALERT_LIMITER ?? env.PUSH_SEND_LIMITER;
  if (await isOverLimit(limiter, `cloud:${await sha256B64Url(handle.t)}`)) return rateLimited();
  return { token: handle.t, env: handle.e };
}

async function forwardToApns(
  env: Env,
  authCache: IsolateAuthCache,
  fetchFn: typeof fetch,
  nowSec: number,
  pushEnv: PushEnv,
  deviceToken: string,
  pushType: "alert" | "liveactivity",
  topic: string,
  priority: 5 | 10,
  collapseId: string | undefined,
  payloadBody: Record<string, unknown>,
): Promise<Response> {
  const host =
    pushEnv === "sbx" ? "https://api.sandbox.push.apple.com" : "https://api.push.apple.com";
  const url = `${host}/3/device/${deviceToken}`;
  const bodyJson = JSON.stringify(payloadBody);

  const attempt = async (forceRefresh: boolean): Promise<Response> => {
    const jwt = await authCache.getToken(env, "apns", nowSec, forceRefresh);
    const headers: Record<string, string> = {
      Authorization: `bearer ${jwt}`,
      "apns-topic": topic,
      "apns-push-type": pushType,
      "apns-priority": String(priority),
      "Content-Type": "application/json",
    };
    if (collapseId) {
      headers["apns-collapse-id"] = collapseId;
    }
    return fetchFn(url, { method: "POST", headers, body: bodyJson });
  };

  let upstream: Response;
  try {
    upstream = await attempt(false);
  } catch (err) {
    const msg = err instanceof Error ? err.message : "apns_upstream_error";
    return jsonResponse({ ok: false, error: msg }, 503);
  }

  if (upstream.status === 200) {
    return jsonResponse({ ok: true }, 200);
  }

  let errBody = await upstream.text().catch(() => "");
  if (
    upstream.status === 403 &&
    (errBody.includes("ExpiredProviderToken") || errBody.includes("InvalidProviderToken"))
  ) {
    try {
      upstream = await attempt(true);
      if (upstream.status === 200) {
        return jsonResponse({ ok: true }, 200);
      }
      errBody = await upstream.text().catch(() => "");
    } catch {
      return jsonResponse({ ok: false, error: "apns_retry_failed" }, 503);
    }
  }

  if (
    upstream.status === 410 ||
    (upstream.status === 400 &&
      (errBody.includes("BadDeviceToken") ||
        errBody.includes("DeviceTokenNotForTopic") ||
        errBody.includes("Unregistered")))
  ) {
    return jsonResponse({ ok: false, invalid_token: true, status: 410 }, 410);
  }

  if (upstream.status === 429) {
    const retryAfter = upstream.headers.get("Retry-After") || "60";
    return jsonResponse({ ok: false, rate_limited: true }, 429, { "Retry-After": retryAfter });
  }

  return jsonResponse({ ok: false, upstream_status: upstream.status }, 502);
}

async function forwardToFcm(
  env: Env,
  authCache: IsolateAuthCache,
  fetchFn: typeof fetch,
  nowSec: number,
  projectId: string,
  payloadBody: Record<string, unknown>,
): Promise<Response> {
  const url = `https://fcm.googleapis.com/v1/projects/${encodeURIComponent(projectId)}/messages:send`;
  const bodyJson = JSON.stringify(payloadBody);

  const attempt = async (forceRefresh: boolean): Promise<Response> => {
    const accessToken = await authCache.getToken(env, "fcm", nowSec, forceRefresh);
    return fetchFn(url, {
      method: "POST",
      headers: {
        Authorization: `Bearer ${accessToken}`,
        "Content-Type": "application/json",
      },
      body: bodyJson,
    });
  };

  let upstream: Response;
  try {
    upstream = await attempt(false);
  } catch (err) {
    const msg = err instanceof Error ? err.message : "fcm_upstream_error";
    return jsonResponse({ ok: false, error: msg }, 503);
  }

  if (upstream.ok) {
    return jsonResponse({ ok: true }, 200);
  }

  let errBody = await upstream.text().catch(() => "");
  if (upstream.status === 401) {
    try {
      upstream = await attempt(true);
      if (upstream.ok) {
        return jsonResponse({ ok: true }, 200);
      }
      errBody = await upstream.text().catch(() => "");
    } catch {
      return jsonResponse({ ok: false, error: "fcm_retry_failed" }, 503);
    }
  }

  if (upstream.status === 404 || errBody.includes("UNREGISTERED")) {
    return jsonResponse({ ok: false, invalid_token: true, status: 410 }, 410);
  }

  if (upstream.status === 429) {
    const retryAfter = upstream.headers.get("Retry-After") || "60";
    return jsonResponse({ ok: false, rate_limited: true }, 429, { "Retry-After": retryAfter });
  }

  return jsonResponse({ ok: false, upstream_status: upstream.status }, 502);
}

function alertKind(platform: PushPlatform): PushKind {
  return platform === "ios" ? "alert" : "fcm";
}

function parsePushEnv(platform: PushPlatform, apnsEnv: unknown): PushEnv | null {
  if (platform !== "ios" || apnsEnv === undefined || apnsEnv === "production") return "prod";
  return apnsEnv === "sandbox" ? "sbx" : null;
}

function validateTokenForPlatform(platform: PushPlatform, kind: string, token: string): boolean {
  if (platform === "ios") {
    if (kind !== "alert" && kind !== "la" && kind !== "pts") return false;
    return token.length % 2 === 0 && IOS_HEX_TOKEN_RE.test(token);
  }
  return kind === "fcm" && ANDROID_FCM_TOKEN_RE.test(token);
}

function getRelayHmacKey(env: Env): Uint8Array | null {
  const raw = env.RELAY_HMAC_KEY?.trim();
  if (!raw || raw.length < 32) {
    return null;
  }
  return utf8Bytes(raw);
}

async function readBoundedJson(
  request: Request,
  maxBytes: number,
): Promise<
  | { ok: true; data: Record<string, unknown> }
  | { ok: false; status: number; error: string }
> {
  const clHeader = request.headers.get("Content-Length");
  if (clHeader) {
    const parsedLen = Number.parseInt(clHeader, 10);
    if (Number.isFinite(parsedLen) && parsedLen > maxBytes) {
      return { ok: false, status: 413, error: "payload_too_large" };
    }
  }
  let text: string;
  if (request.body) {
    const reader = request.body.getReader();
    const chunks: Uint8Array[] = [];
    let totalBytes = 0;
    try {
      for (;;) {
        const { done, value } = await reader.read();
        if (done) break;
        if (!value || value.byteLength === 0) continue;
        totalBytes += value.byteLength;
        if (totalBytes > maxBytes) {
          await reader.cancel().catch(() => {});
          return { ok: false, status: 413, error: "payload_too_large" };
        }
        chunks.push(value);
      }
    } finally {
      reader.releaseLock();
    }
    const merged = new Uint8Array(totalBytes);
    let offset = 0;
    for (const chunk of chunks) {
      merged.set(chunk, offset);
      offset += chunk.byteLength;
    }
    text = new TextDecoder().decode(merged);
  } else {
    text = await request.text();
    if (utf8Bytes(text).byteLength > maxBytes) {
      return { ok: false, status: 413, error: "payload_too_large" };
    }
  }
  let parsed: unknown;
  try {
    parsed = JSON.parse(text);
  } catch {
    return { ok: false, status: 400, error: "invalid_json" };
  }
  if (!parsed || typeof parsed !== "object" || Array.isArray(parsed)) {
    return { ok: false, status: 400, error: "invalid_json_object" };
  }
  return { ok: true, data: parsed as Record<string, unknown> };
}

function extractBearerToken(request: Request): string | null {
  const auth = request.headers.get("Authorization");
  if (!auth) return null;
  const match = /^Bearer\s+(\S+)$/i.exec(auth.trim());
  return match ? match[1] : null;
}

const INVALID = Symbol("invalid");

function nonEmptyString(val: unknown, maxLen: number): string | null {
  if (typeof val !== "string") return null;
  const trimmed = val.trim();
  if (trimmed.length === 0 || trimmed.length > maxLen) return null;
  return trimmed;
}

function optionalString(val: unknown, maxLen: number): string | undefined | typeof INVALID {
  if (val === undefined || val === null) return undefined;
  if (typeof val !== "string") return INVALID;
  const trimmed = val.trim();
  if (trimmed.length === 0) return undefined;
  if (trimmed.length > maxLen) return INVALID;
  return trimmed;
}

function isBoundedInt(val: unknown, min: number, max: number): boolean {
  return typeof val === "number" && Number.isInteger(val) && val >= min && val <= max;
}

function jsonResponse(
  body: unknown,
  status: number,
  extraHeaders: Record<string, string> = {},
): Response {
  return new Response(JSON.stringify(body), {
    status,
    headers: {
      "Content-Type": "application/json",
      "Cache-Control": "no-store",
      ...extraHeaders,
    },
  });
}
