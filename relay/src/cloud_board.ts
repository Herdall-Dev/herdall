import { DurableObject } from "cloudflare:workers";
import {
  CLOSED_TTL_MS,
  CloudBoardCore,
  IP_PREFIX_HEADER,
  type BoardItem,
  type BoardResult,
  type BoardStore,
  type ItemKind,
  type Viewer,
} from "./cloud_board_core.js";
import type { Env } from "./types.js";

/** Storage and sockets of one cloud board. The worker has already checked who is asking. */
export class CloudBoard extends DurableObject<Env> {
  private readonly core: CloudBoardCore;
  private readonly store: SqlBoardStore;

  constructor(ctx: DurableObjectState, env: Env) {
    super(ctx, env);
    ctx.setWebSocketAutoResponse(new WebSocketRequestResponsePair("ping", "pong"));
    this.store = new SqlBoardStore(ctx.storage.sql);
    this.core = new CloudBoardCore(this.store, () =>
      ctx
        .getWebSockets()
        .filter((ws) => ws.readyState === 1)
        .map(asViewer),
    );
  }

  override async fetch(request: Request): Promise<Response> {
    const url = new URL(request.url);
    const [, kind, slot] = url.pathname.split("/");
    const after = Number(url.searchParams.get("after")) || 0;
    if (kind === "live") return this.openViewer(after);
    // Closing leaves a mark behind, so it can create a board as well.
    if (request.method === "PUT" || (request.method === "DELETE" && !kind)) {
      const ipPrefix = request.headers.get(IP_PREFIX_HEADER) ?? "unknown";
      const refused = await this.core.refuseNewBoard(this.env.CLOUD_NEW_BOARD_LIMITER, ipPrefix);
      if (refused) return respond(refused);
    }
    if (request.method === "DELETE" && !kind) {
      const closed = this.core.close();
      await this.ctx.storage.setAlarm(Date.now() + CLOSED_TTL_MS);
      return respond(closed);
    }
    const itemKind = kind as ItemKind;
    if (request.method === "GET") {
      return respond(slot ? this.core.holds(itemKind, slot) : this.core.list(itemKind, after));
    }
    if (request.method === "DELETE") return respond(this.core.remove(itemKind, slot));
    const result = this.core.put(itemKind, slot, (await request.json()) as Record<string, unknown>);
    if (result.status === 200) await this.scheduleExpiry();
    return respond(result);
  }

  override async alarm(): Promise<void> {
    if (!this.store.isClosed() && (await this.scheduleExpiry())) return;
    await this.ctx.storage.deleteAll();
    this.store.forgetSchema();
  }

  override async webSocketMessage(ws: WebSocket, message: string | ArrayBuffer): Promise<void> {
    // A viewer has nothing to say but "ping", which is answered without waking this object.
    if (message !== "ping") ws.close(4002, "read_only");
  }

  override async webSocketClose(ws: WebSocket): Promise<void> {
    try {
      ws.close();
    } catch {
      // Already closed.
    }
  }

  private openViewer(after: number): Response {
    const { 0: client, 1: server } = new WebSocketPair();
    if (this.core.isClosed()) {
      server.accept();
      server.close(4003, "closed");
      return new Response(null, { status: 101, webSocket: client });
    }
    this.ctx.acceptWebSocket(server);
    server.serializeAttachment({ openedAtMs: Date.now() });
    this.core.welcome(asViewer(server), after);
    return new Response(null, { status: 101, webSocket: client });
  }

  private async scheduleExpiry(): Promise<boolean> {
    const next = this.core.expire(Date.now());
    if (next === null) return false;
    // The alarm only ever moves earlier here; a late one finds nothing due and is set again.
    const current = await this.ctx.storage.getAlarm();
    if (current === null || next < current) await this.ctx.storage.setAlarm(next);
    return true;
  }
}

const viewerCache = new WeakMap<WebSocket, Viewer>();

/** One object per socket, so the core can tell a viewer from the others. */
function asViewer(ws: WebSocket): Viewer {
  const known = viewerCache.get(ws);
  if (known) return known;
  const attachment = ws.deserializeAttachment() as { openedAtMs?: number } | null;
  const viewer: Viewer = {
    openedAtMs: attachment?.openedAtMs ?? 0,
    send: (data) => ws.send(data),
    close: (code, reason) => ws.close(code, reason),
  };
  viewerCache.set(ws, viewer);
  return viewer;
}

function respond({ status, body }: BoardResult): Response {
  return new Response(JSON.stringify(body), {
    status,
    headers: {
      "Content-Type": "application/json",
      "Cache-Control": "no-store",
      ...(status === 429 ? { "Retry-After": "60" } : {}),
    },
  });
}

class SqlBoardStore implements BoardStore {
  private schemaReady = false;

  constructor(private readonly sql: SqlStorage) {}

  forgetSchema(): void {
    this.schemaReady = false;
  }

  isNew(): boolean {
    return !this.hasStorage();
  }

  isClosed(): boolean {
    return this.meta("closed") !== null;
  }

  close(nowMs: number): void {
    this.ensureSchema();
    this.sql.exec("DELETE FROM items");
    this.setMeta("closed", nowMs);
  }

  lastRev(): number {
    return this.meta("rev") ?? 0;
  }

  get(kind: ItemKind, slot: string): BoardItem | null {
    if (!this.hasStorage()) return null;
    const rows = this.sql
      .exec<Row>("SELECT * FROM items WHERE kind = ? AND slot = ?", kind, slot)
      .toArray();
    return rows.length > 0 ? toItem(rows[0]) : null;
  }

  list(kind: ItemKind): BoardItem[] {
    if (!this.hasStorage()) return [];
    return this.sql
      .exec<Row>("SELECT * FROM items WHERE kind = ? ORDER BY rev", kind)
      .toArray()
      .map(toItem);
  }

  put(item: BoardItem): void {
    this.ensureSchema();
    this.sql.exec(
      "INSERT OR REPLACE INTO items (kind, slot, seq, rev, at_ms, e) VALUES (?, ?, ?, ?, ?, ?)",
      item.kind,
      item.slot,
      item.seq,
      item.rev,
      item.at_ms,
      item.e,
    );
    this.setMeta("rev", item.rev);
  }

  remove(kind: ItemKind, slot: string): void {
    if (!this.hasStorage()) return;
    this.sql.exec("DELETE FROM items WHERE kind = ? AND slot = ?", kind, slot);
  }

  private meta(key: string): number | null {
    if (!this.hasStorage()) return null;
    const rows = this.sql.exec<{ v: number }>("SELECT v FROM meta WHERE k = ?", key).toArray();
    return rows.length > 0 ? Number(rows[0].v) : null;
  }

  private setMeta(key: string, value: number): void {
    this.sql.exec("INSERT OR REPLACE INTO meta (k, v) VALUES (?, ?)", key, value);
  }

  /** Reading must not create tables: an unknown board costs nothing until something is written. */
  private hasStorage(): boolean {
    if (this.schemaReady) return true;
    if (this.sql.databaseSize === 0) return false;
    // The runtime may keep something of its own in there, so only our table says it is a board.
    const tables = this.sql.exec("SELECT 1 FROM sqlite_master WHERE name = 'items'").toArray();
    if (tables.length === 0) return false;
    this.ensureSchema();
    return true;
  }

  private ensureSchema(): void {
    if (this.schemaReady) return;
    this.sql.exec(`
      CREATE TABLE IF NOT EXISTS meta (k TEXT PRIMARY KEY, v INTEGER NOT NULL);
      CREATE TABLE IF NOT EXISTS items (
        kind TEXT NOT NULL,
        slot TEXT NOT NULL,
        seq INTEGER NOT NULL,
        rev INTEGER NOT NULL,
        at_ms INTEGER NOT NULL,
        e TEXT NOT NULL,
        PRIMARY KEY (kind, slot)
      );
    `);
    this.schemaReady = true;
  }
}

type Row = { kind: string; slot: string; seq: number; rev: number; at_ms: number; e: string };

function toItem(row: Row): BoardItem {
  return { ...row, kind: row.kind as ItemKind };
}
