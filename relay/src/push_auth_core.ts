import { signApnsEs256Jwt, signGoogleOAuthRs256Jwt } from "./crypto.js";
import type { CachedAuthToken, Env } from "./types.js";

export interface AuthTokenStore {
  get(key: string): CachedAuthToken | null;
  put(key: string, entry: CachedAuthToken): void;
}

const APNS_CACHE_TTL_SEC = 45 * 60; // Apple expires JWTs at 60m; refresh every 45m.
const FCM_MAX_CACHE_TTL_SEC = 50 * 60;
const REFRESH_SAFETY_MARGIN_SEC = 60;

export class PushAuthCacheCore {
  private inFlightApns: Promise<CachedAuthToken> | null = null;
  private inFlightFcm: Promise<CachedAuthToken> | null = null;

  constructor(
    private readonly store: AuthTokenStore,
    private readonly env: Pick<
      Env,
      "APNS_TEAM_ID" | "APNS_KEY_ID" | "APNS_PRIVATE_KEY" | "FCM_CLIENT_EMAIL" | "FCM_PRIVATE_KEY"
    >,
    private readonly fetchFn: typeof fetch = fetch,
    private readonly nowSecFn: () => number = () => Math.floor(Date.now() / 1000),
  ) {}

  async handleRequest(request: Request): Promise<Response> {
    const url = new URL(request.url);
    const force = url.searchParams.get("force") === "1";

    if (request.method !== "GET") {
      return jsonResponse({ error: "method_not_allowed" }, 405);
    }

    try {
      if (url.pathname === "/apns") {
        const entry = await this.getApnsToken(force);
        return jsonResponse(entry, 200);
      }
      if (url.pathname === "/fcm") {
        const entry = await this.getFcmToken(force);
        return jsonResponse(entry, 200);
      }
      return jsonResponse({ error: "not_found" }, 404);
    } catch (err) {
      const msg = err instanceof Error ? err.message : "auth_cache_error";
      return jsonResponse({ error: msg }, 503);
    }
  }

  async getApnsToken(force = false): Promise<CachedAuthToken> {
    const now = this.nowSecFn();
    if (!force) {
      const cached = this.store.get("apns");
      if (cached && cached.expires_at_sec > now + REFRESH_SAFETY_MARGIN_SEC) {
        return cached;
      }
    }
    if (this.inFlightApns) {
      return this.inFlightApns;
    }

    const work = (async () => {
      const teamId = this.env.APNS_TEAM_ID?.trim();
      const keyId = this.env.APNS_KEY_ID?.trim();
      const pem = this.env.APNS_PRIVATE_KEY?.trim();
      if (!teamId || !keyId || !pem) {
        throw new Error("apns_not_configured");
      }
      const issuedAt = this.nowSecFn();
      const token = await signApnsEs256Jwt(teamId, keyId, pem, issuedAt);
      const entry: CachedAuthToken = {
        token,
        expires_at_sec: issuedAt + APNS_CACHE_TTL_SEC,
      };
      this.store.put("apns", entry);
      return entry;
    })();

    this.inFlightApns = work;
    try {
      return await work;
    } finally {
      if (this.inFlightApns === work) {
        this.inFlightApns = null;
      }
    }
  }

  async getFcmToken(force = false): Promise<CachedAuthToken> {
    const now = this.nowSecFn();
    if (!force) {
      const cached = this.store.get("fcm");
      if (cached && cached.expires_at_sec > now + REFRESH_SAFETY_MARGIN_SEC) {
        return cached;
      }
    }
    if (this.inFlightFcm) {
      return this.inFlightFcm;
    }

    const work = (async () => {
      const clientEmail = this.env.FCM_CLIENT_EMAIL?.trim();
      const pem = this.env.FCM_PRIVATE_KEY?.trim();
      if (!clientEmail || !pem) {
        throw new Error("fcm_not_configured");
      }
      const issuedAt = this.nowSecFn();
      const assertion = await signGoogleOAuthRs256Jwt(clientEmail, pem, issuedAt);
      const body = new URLSearchParams({
        grant_type: "urn:ietf:params:oauth:grant-type:jwt-bearer",
        assertion,
      });

      const resp = await this.fetchFn("https://oauth2.googleapis.com/token", {
        method: "POST",
        headers: { "Content-Type": "application/x-www-form-urlencoded" },
        body: body.toString(),
      });
      if (!resp.ok) {
        throw new Error(`fcm_oauth_http_${resp.status}`);
      }
      const data = (await resp.json()) as { access_token?: unknown; expires_in?: unknown };
      if (typeof data.access_token !== "string" || !data.access_token) {
        throw new Error("fcm_oauth_missing_access_token");
      }
      const expiresIn =
        typeof data.expires_in === "number" && Number.isFinite(data.expires_in)
          ? data.expires_in
          : 3600;
      const ttl = Math.max(60, Math.min(FCM_MAX_CACHE_TTL_SEC, Math.floor(expiresIn) - 120));
      const entry: CachedAuthToken = {
        token: data.access_token,
        expires_at_sec: this.nowSecFn() + ttl,
      };
      this.store.put("fcm", entry);
      return entry;
    })();

    this.inFlightFcm = work;
    try {
      return await work;
    } finally {
      if (this.inFlightFcm === work) {
        this.inFlightFcm = null;
      }
    }
  }
}

function jsonResponse(body: unknown, status: number): Response {
  return new Response(JSON.stringify(body), {
    status,
    headers: { "Content-Type": "application/json", "Cache-Control": "no-store" },
  });
}
