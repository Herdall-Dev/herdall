const encoder = new TextEncoder();
const decoder = new TextDecoder();

export function utf8Bytes(input: string): Uint8Array {
  return encoder.encode(input);
}

export function utf8String(bytes: Uint8Array): string {
  return decoder.decode(bytes);
}

export function base64UrlEncode(bytes: Uint8Array): string {
  let binary = "";
  for (let i = 0; i < bytes.length; i++) {
    binary += String.fromCharCode(bytes[i]);
  }
  return btoa(binary).replace(/\+/g, "-").replace(/\//g, "_").replace(/=+$/g, "");
}

const B64URL_RE = /^[A-Za-z0-9_-]+$/;

export function base64UrlDecode(input: string): Uint8Array | null {
  if (!input || !B64URL_RE.test(input)) {
    return null;
  }
  const rem = input.length % 4;
  if (rem === 1) {
    return null;
  }
  const padded = input + (rem === 0 ? "" : "=".repeat(4 - rem));
  const std = padded.replace(/-/g, "+").replace(/_/g, "/");
  try {
    const binary = atob(std);
    const out = new Uint8Array(binary.length);
    for (let i = 0; i < binary.length; i++) {
      out[i] = binary.charCodeAt(i);
    }
    return out;
  } catch {
    return null;
  }
}

export function constantTimeEqual(a: Uint8Array, b: Uint8Array): boolean {
  if (a.length !== b.length) {
    return false;
  }
  let diff = 0;
  for (let i = 0; i < a.length; i++) {
    diff |= a[i] ^ b[i];
  }
  return diff === 0;
}

export function constantTimeEqualStr(a: string, b: string): boolean {
  return constantTimeEqual(utf8Bytes(a), utf8Bytes(b));
}

export async function sha256(data: Uint8Array): Promise<Uint8Array> {
  const digest = await crypto.subtle.digest("SHA-256", toArrayBuffer(data));
  return new Uint8Array(digest);
}

export async function sha256B64Url(data: Uint8Array | string): Promise<string> {
  const bytes = typeof data === "string" ? utf8Bytes(data) : data;
  return base64UrlEncode(await sha256(bytes));
}

export async function hmacSha256(keyBytes: Uint8Array, data: Uint8Array): Promise<Uint8Array> {
  const key = await crypto.subtle.importKey(
    "raw",
    toArrayBuffer(keyBytes),
    { name: "HMAC", hash: "SHA-256" },
    false,
    ["sign"],
  );
  const sig = await crypto.subtle.sign("HMAC", key, toArrayBuffer(data));
  return new Uint8Array(sig);
}

export async function hmacSha256B64Url(
  keyBytes: Uint8Array,
  data: Uint8Array | string,
): Promise<string> {
  const bytes = typeof data === "string" ? utf8Bytes(data) : data;
  return base64UrlEncode(await hmacSha256(keyBytes, bytes));
}

export async function hkdfSha256(
  ikm: Uint8Array,
  salt: Uint8Array,
  info: Uint8Array,
  length: number,
): Promise<Uint8Array> {
  const baseKey = await crypto.subtle.importKey(
    "raw",
    toArrayBuffer(ikm),
    "HKDF",
    false,
    ["deriveBits"],
  );
  const bits = await crypto.subtle.deriveBits(
    {
      name: "HKDF",
      hash: "SHA-256",
      salt: toArrayBuffer(salt),
      info: toArrayBuffer(info),
    },
    baseKey,
    length * 8,
  );
  return new Uint8Array(bits);
}

export function isValidRoomId(roomId: string): boolean {
  return roomId.length === 43 && B64URL_RE.test(roomId);
}

export async function deriveRoomId(hostSecret: string): Promise<string> {
  return sha256B64Url(`herdall-room-v1|${hostSecret}`);
}

export async function deriveRoomGateKey(hostSecret: string): Promise<Uint8Array> {
  return hkdfSha256(
    utf8Bytes(hostSecret),
    new Uint8Array(0),
    utf8Bytes("herdall-relay-gate-v1"),
    32,
  );
}

export async function verifyRoomHost(roomId: string, hostSecret: string): Promise<boolean> {
  if (!isValidRoomId(roomId) || hostSecret.length < 32 || hostSecret.length > 256) {
    return false;
  }
  const derived = await deriveRoomId(hostSecret);
  return constantTimeEqualStr(derived, roomId);
}

/**
 * A cloud board has two secrets: machines hold the one to write, phones and computers the one to
 * read. The id commits to the hashes of both, so whoever shows one secret and the hash of the other
 * proves its role without the relay having to remember anything.
 */
export async function verifyCloudBoardAccess(
  boardId: string,
  role: "publish" | "view",
  secret: string,
  otherHash: string,
): Promise<boolean> {
  if (!isValidRoomId(boardId) || !isValidRoomId(otherHash)) return false;
  if (secret.length < 32 || secret.length > 256) return false;
  const ownHash = await sha256B64Url(secret);
  const [publishHash, viewHash] = role === "publish" ? [ownHash, otherHash] : [otherHash, ownHash];
  const derived = await sha256B64Url(`herdall-cloud-v1|${publishHash}|${viewHash}`);
  return constantTimeEqualStr(derived, boardId);
}

export interface ClientTicketPayload {
  v: 1;
  rid: string;
  did: string;
  exp?: number;
}

export async function mintClientTicket(
  gateKeyBytes: Uint8Array,
  payload: ClientTicketPayload,
): Promise<string> {
  const payloadB64 = base64UrlEncode(utf8Bytes(JSON.stringify(payload)));
  const sigB64 = await hmacSha256B64Url(gateKeyBytes, payloadB64);
  return `${payloadB64}.${sigB64}`;
}

export async function verifyClientTicket(
  ticket: string,
  expectedRoomId: string,
  gateKeyBytes: Uint8Array,
  nowSec: number,
): Promise<ClientTicketPayload | null> {
  const parts = ticket.split(".");
  if (parts.length !== 2) {
    return null;
  }
  const [payloadB64, sigB64] = parts;
  if (!payloadB64 || !sigB64 || payloadB64.length > 512 || sigB64.length !== 43) {
    return null;
  }
  const expectedSig = await hmacSha256B64Url(gateKeyBytes, payloadB64);
  if (!constantTimeEqualStr(expectedSig, sigB64)) {
    return null;
  }
  const raw = base64UrlDecode(payloadB64);
  if (!raw) {
    return null;
  }
  let parsed: unknown;
  try {
    parsed = JSON.parse(utf8String(raw));
  } catch {
    return null;
  }
  if (!parsed || typeof parsed !== "object") {
    return null;
  }
  const obj = parsed as Record<string, unknown>;
  if (obj.v !== 1 || obj.rid !== expectedRoomId) {
    return null;
  }
  if (typeof obj.did !== "string" || obj.did.length === 0 || obj.did.length > 128) {
    return null;
  }
  if (obj.did === "pair") {
    if (typeof obj.exp !== "number" || !Number.isFinite(obj.exp) || obj.exp <= nowSec) {
      return null;
    }
  } else if (obj.exp !== undefined) {
    if (typeof obj.exp !== "number" || !Number.isFinite(obj.exp) || obj.exp <= nowSec) {
      return null;
    }
  }
  return {
    v: 1,
    rid: obj.rid,
    did: obj.did,
    ...(typeof obj.exp === "number" ? { exp: obj.exp } : {}),
  };
}

export type PushPlatform = "ios" | "android";
export type PushKind = "alert" | "la" | "pts" | "fcm";
export type PushEnv = "prod" | "sbx";

export interface PushGrantPayload {
  v: 1;
  p: PushPlatform;
  k: PushKind;
  e: PushEnv;
  rid: string;
  th: string;
  exp: number;
}

export async function mintPushGrant(
  hmacKeyBytes: Uint8Array,
  payload: PushGrantPayload,
): Promise<string> {
  const payloadB64 = base64UrlEncode(utf8Bytes(JSON.stringify(payload)));
  const sigB64 = await hmacSha256B64Url(hmacKeyBytes, payloadB64);
  return `${payloadB64}.${sigB64}`;
}

export type VerifyGrantResult =
  | { ok: true; payload: PushGrantPayload }
  | { ok: false; reason: "invalid" | "expired" };

export async function verifyPushGrant(
  hmacKeyBytes: Uint8Array,
  grant: string,
  nowSec: number,
): Promise<VerifyGrantResult> {
  const parts = grant.split(".");
  if (parts.length !== 2) {
    return { ok: false, reason: "invalid" };
  }
  const [payloadB64, sigB64] = parts;
  if (!payloadB64 || !sigB64 || payloadB64.length > 512 || sigB64.length !== 43) {
    return { ok: false, reason: "invalid" };
  }
  const expectedSig = await hmacSha256B64Url(hmacKeyBytes, payloadB64);
  if (!constantTimeEqualStr(expectedSig, sigB64)) {
    return { ok: false, reason: "invalid" };
  }
  const raw = base64UrlDecode(payloadB64);
  if (!raw) {
    return { ok: false, reason: "invalid" };
  }
  let parsed: unknown;
  try {
    parsed = JSON.parse(utf8String(raw));
  } catch {
    return { ok: false, reason: "invalid" };
  }
  if (!parsed || typeof parsed !== "object") {
    return { ok: false, reason: "invalid" };
  }
  const obj = parsed as Record<string, unknown>;
  if (
    obj.v !== 1 ||
    (obj.p !== "ios" && obj.p !== "android") ||
    (obj.k !== "alert" && obj.k !== "la" && obj.k !== "pts" && obj.k !== "fcm") ||
    (obj.e !== "prod" && obj.e !== "sbx") ||
    typeof obj.rid !== "string" ||
    !isValidRoomId(obj.rid) ||
    typeof obj.th !== "string" ||
    obj.th.length !== 43 ||
    typeof obj.exp !== "number" ||
    !Number.isFinite(obj.exp)
  ) {
    return { ok: false, reason: "invalid" };
  }
  if (obj.exp <= nowSec) {
    return { ok: false, reason: "expired" };
  }
  return {
    ok: true,
    payload: {
      v: 1,
      p: obj.p,
      k: obj.k,
      e: obj.e,
      rid: obj.rid,
      th: obj.th,
      exp: obj.exp,
    },
  };
}

/**
 * What a phone leaves on a cloud board instead of its push token. Any cloud machine can read the
 * board and copy the handle, so only the relay can open it, and it names the board, the phone's
 * slot and the write token it works with.
 */
export interface CloudPushHandle {
  p: PushPlatform;
  e: PushEnv;
  /** The push token itself. */
  t: string;
  /** Board id. */
  b: string;
  /** The phone's device slot. */
  s: string;
  /** Hash of the write token. */
  ph: string;
}

export const CLOUD_PUSH_HANDLE_PREFIX = "hch1.";
const GCM_NONCE_BYTES = 12;

async function cloudPushKey(relayKey: Uint8Array): Promise<CryptoKey> {
  const raw = await hkdfSha256(
    relayKey,
    new Uint8Array(0),
    utf8Bytes("herdall-cloud-push-v1"),
    32,
  );
  return crypto.subtle.importKey("raw", toArrayBuffer(raw), "AES-GCM", false, [
    "encrypt",
    "decrypt",
  ]);
}

export async function sealCloudPushHandle(
  relayKey: Uint8Array,
  handle: CloudPushHandle,
): Promise<string> {
  const nonce = crypto.getRandomValues(new Uint8Array(GCM_NONCE_BYTES));
  const sealed = await crypto.subtle.encrypt(
    { name: "AES-GCM", iv: nonce },
    await cloudPushKey(relayKey),
    toArrayBuffer(utf8Bytes(JSON.stringify(handle))),
  );
  const out = new Uint8Array(nonce.length + sealed.byteLength);
  out.set(nonce);
  out.set(new Uint8Array(sealed), nonce.length);
  return CLOUD_PUSH_HANDLE_PREFIX + base64UrlEncode(out);
}

export async function openCloudPushHandle(
  relayKey: Uint8Array,
  handle: string,
): Promise<CloudPushHandle | null> {
  if (!handle.startsWith(CLOUD_PUSH_HANDLE_PREFIX)) return null;
  const raw = base64UrlDecode(handle.slice(CLOUD_PUSH_HANDLE_PREFIX.length));
  if (!raw || raw.length <= GCM_NONCE_BYTES) return null;
  try {
    const opened = await crypto.subtle.decrypt(
      { name: "AES-GCM", iv: toArrayBuffer(raw.subarray(0, GCM_NONCE_BYTES)) },
      await cloudPushKey(relayKey),
      toArrayBuffer(raw.subarray(GCM_NONCE_BYTES)),
    );
    // Only the relay can have sealed this, so its shape needs no second check.
    return JSON.parse(utf8String(new Uint8Array(opened))) as CloudPushHandle;
  } catch {
    return null;
  }
}

export function pemToPkcs8Bytes(pem: string): Uint8Array {
  const normalized = pem.replace(/\\n/g, "\n").trim();
  const b64 = normalized
    .replace(/-----BEGIN [A-Z0-9 ]+-----/g, "")
    .replace(/-----END [A-Z0-9 ]+-----/g, "")
    .replace(/\s+/g, "");
  const binary = atob(b64);
  const bytes = new Uint8Array(binary.length);
  for (let i = 0; i < binary.length; i++) {
    bytes[i] = binary.charCodeAt(i);
  }
  return bytes;
}

export async function signApnsEs256Jwt(
  teamId: string,
  keyId: string,
  pkcs8Pem: string,
  nowSec: number,
): Promise<string> {
  const headerB64 = base64UrlEncode(utf8Bytes(JSON.stringify({ alg: "ES256", kid: keyId })));
  const payloadB64 = base64UrlEncode(utf8Bytes(JSON.stringify({ iss: teamId, iat: nowSec })));
  const signingInput = `${headerB64}.${payloadB64}`;

  const keyData = pemToPkcs8Bytes(pkcs8Pem);
  const privateKey = await crypto.subtle.importKey(
    "pkcs8",
    toArrayBuffer(keyData),
    { name: "ECDSA", namedCurve: "P-256" },
    false,
    ["sign"],
  );
  // Web Crypto ECDSA produces IEEE P1363 raw (r || s) 64-byte signature, which JWS ES256 requires.
  const sigBuf = await crypto.subtle.sign(
    { name: "ECDSA", hash: "SHA-256" },
    privateKey,
    toArrayBuffer(utf8Bytes(signingInput)),
  );
  return `${signingInput}.${base64UrlEncode(new Uint8Array(sigBuf))}`;
}

export async function signGoogleOAuthRs256Jwt(
  clientEmail: string,
  pkcs8Pem: string,
  nowSec: number,
): Promise<string> {
  const headerB64 = base64UrlEncode(utf8Bytes(JSON.stringify({ alg: "RS256", typ: "JWT" })));
  const payloadB64 = base64UrlEncode(
    utf8Bytes(
      JSON.stringify({
        iss: clientEmail,
        scope: "https://www.googleapis.com/auth/firebase.messaging",
        aud: "https://oauth2.googleapis.com/token",
        iat: nowSec,
        exp: nowSec + 3600,
      }),
    ),
  );
  const signingInput = `${headerB64}.${payloadB64}`;

  const keyData = pemToPkcs8Bytes(pkcs8Pem);
  const privateKey = await crypto.subtle.importKey(
    "pkcs8",
    toArrayBuffer(keyData),
    { name: "RSASSA-PKCS1-v1_5", hash: "SHA-256" },
    false,
    ["sign"],
  );
  const sigBuf = await crypto.subtle.sign(
    "RSASSA-PKCS1-v1_5",
    privateKey,
    toArrayBuffer(utf8Bytes(signingInput)),
  );
  return `${signingInput}.${base64UrlEncode(new Uint8Array(sigBuf))}`;
}

function toArrayBuffer(view: Uint8Array): ArrayBuffer {
  return view.buffer.slice(view.byteOffset, view.byteOffset + view.byteLength) as ArrayBuffer;
}
