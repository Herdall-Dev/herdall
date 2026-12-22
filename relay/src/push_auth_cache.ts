import { DurableObject } from "cloudflare:workers";
import { PushAuthCacheCore, type AuthTokenStore } from "./push_auth_core.js";
import type { CachedAuthToken, Env } from "./types.js";

export class PushAuthCache extends DurableObject<Env> {
  private readonly core: PushAuthCacheCore;

  constructor(ctx: DurableObjectState, env: Env) {
    super(ctx, env);
    ctx.storage.sql.exec(`
      CREATE TABLE IF NOT EXISTS auth_tokens (
        k TEXT PRIMARY KEY,
        token TEXT NOT NULL,
        expires_at_sec INTEGER NOT NULL
      );
    `);

    const store: AuthTokenStore = {
      get: (key: string): CachedAuthToken | null => {
        const rows = ctx.storage.sql
          .exec<{ token: string; expires_at_sec: number }>(
            "SELECT token, expires_at_sec FROM auth_tokens WHERE k = ?",
            key,
          )
          .toArray();
        if (rows.length === 0) {
          return null;
        }
        return {
          token: String(rows[0].token),
          expires_at_sec: Number(rows[0].expires_at_sec),
        };
      },
      put: (key: string, entry: CachedAuthToken): void => {
        ctx.storage.sql.exec(
          "INSERT OR REPLACE INTO auth_tokens (k, token, expires_at_sec) VALUES (?, ?, ?)",
          key,
          entry.token,
          entry.expires_at_sec,
        );
      },
    };

    this.core = new PushAuthCacheCore(store, env);
  }

  override async fetch(request: Request): Promise<Response> {
    return this.core.handleRequest(request);
  }
}
