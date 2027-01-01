import { DurableObject } from "cloudflare:workers";
import {
  RelayRoomCore,
  type ManagedSocket,
  type RoomSocketHost,
  type RoomStore,
  type SocketAttachment,
} from "./relay_room_core.js";
import { nextAlarm, noteActivity, type RoomPresence } from "./room_activity.js";
import type { Env } from "./types.js";

function wrapCloudflareWebSocket(ws: WebSocket): ManagedSocket {
  return {
    send(data: string): void {
      ws.send(data);
    },
    close(code?: number, reason?: string): void {
      if (code !== undefined) {
        ws.close(code, reason);
      } else {
        ws.close();
      }
    },
    getAttachment(): SocketAttachment | null {
      const att = ws.deserializeAttachment() as SocketAttachment | null;
      if (
        !att ||
        (att.role !== "host" && att.role !== "client") ||
        typeof att.connId !== "string" ||
        typeof att.deviceId !== "string"
      ) {
        return null;
      }
      return att;
    },
    isOpen(): boolean {
      return ws.readyState === 1;
    },
  };
}

export class RelayRoom extends DurableObject<Env> {
  private readonly core: RelayRoomCore;
  private readonly store: RoomStore;
  private schemaReady = false;

  constructor(ctx: DurableObjectState, env: Env) {
    super(ctx, env);

    // Handle keepalives without waking the Durable Object from hibernation ($0 cost).
    ctx.setWebSocketAutoResponse(new WebSocketRequestResponsePair("ping", "pong"));

    const ensureSchema = (): void => {
      if (this.schemaReady) return;
      ctx.storage.sql.exec(`
        CREATE TABLE IF NOT EXISTS meta (
          k TEXT PRIMARY KEY,
          v TEXT NOT NULL
        );
        CREATE TABLE IF NOT EXISTS revoked_devices (
          device_id TEXT PRIMARY KEY,
          proof TEXT NOT NULL
        );
      `);
      this.schemaReady = true;
    };

    const hasStorage = (): boolean => {
      if (this.schemaReady) return true;
      return ctx.storage.sql.databaseSize > 0;
    };

    const store: RoomStore = {
      getMeta: (key: string): string | null => {
        if (!hasStorage()) return null;
        try {
          const rows = ctx.storage.sql
            .exec<{ v: string }>("SELECT v FROM meta WHERE k = ?", key)
            .toArray();
          this.schemaReady = true;
          return rows.length > 0 ? String(rows[0].v) : null;
        } catch {
          return null;
        }
      },
      setMeta: (key: string, value: string): void => {
        ensureSchema();
        ctx.storage.sql.exec("INSERT OR REPLACE INTO meta (k, v) VALUES (?, ?)", key, value);
      },
      deleteMeta: (key: string): void => {
        if (!hasStorage()) return;
        try {
          ctx.storage.sql.exec("DELETE FROM meta WHERE k = ?", key);
        } catch {
          // Schema not initialized yet; nothing to delete.
        }
      },
      getRevocationProof: (deviceId: string): string | null => {
        if (!hasStorage()) return null;
        try {
          const rows = ctx.storage.sql
            .exec<{ proof: string }>("SELECT proof FROM revoked_devices WHERE device_id = ?", deviceId)
            .toArray();
          this.schemaReady = true;
          return rows.length > 0 ? String(rows[0].proof) : null;
        } catch {
          return null;
        }
      },
      setRevocationProof: (deviceId: string, proof: string): void => {
        ensureSchema();
        ctx.storage.sql.exec(
          "INSERT OR REPLACE INTO revoked_devices (device_id, proof) VALUES (?, ?)",
          deviceId,
          proof,
        );
      },
    };

    const socketHost: RoomSocketHost = {
      getSockets: (): ManagedSocket[] =>
        ctx
          .getWebSockets()
          .filter((ws) => ws.readyState === 1)
          .map(wrapCloudflareWebSocket),
      acceptNewWebSocket: (attachment: SocketAttachment, tags: string[]) => {
        const pair = new WebSocketPair();
        const client = pair[0];
        const server = pair[1];
        ctx.acceptWebSocket(server, tags);
        server.serializeAttachment(attachment);
        return {
          server: wrapCloudflareWebSocket(server),
          response: new Response(null, { status: 101, webSocket: client }),
        };
      },
      rejectWebSocketUpgradeWithClose: (code: number, reason: string): Response => {
        const pair = new WebSocketPair();
        const client = pair[0];
        const server = pair[1];
        server.accept();
        server.close(code, reason);
        return new Response(null, { status: 101, webSocket: client });
      },
    };

    this.store = store;
    this.core = new RelayRoomCore(store, socketHost);
  }

  override async fetch(request: Request): Promise<Response> {
    const response = await this.core.fetch(request);
    if (response.status === 101) {
      const present = this.presence();
      noteActivity(this.store, this.env, present, Date.now());
      if (new URL(request.url).pathname === "/host") await this.scheduleAlarm(present);
    }
    return response;
  }

  override async alarm(): Promise<void> {
    const present = this.presence();
    noteActivity(this.store, this.env, present, Date.now());
    if (await this.scheduleAlarm(present)) return;
    await this.ctx.storage.deleteAll();
    await this.ctx.storage.deleteAlarm();
    this.schemaReady = false;
  }

  private presence(): RoomPresence {
    const roles = this.ctx
      .getWebSockets()
      .filter((ws) => ws.readyState === 1)
      .map((ws) => wrapCloudflareWebSocket(ws).getAttachment()?.role);
    return { computer: roles.includes("host"), phone: roles.includes("client") };
  }

  /** False if the room is idle for good. */
  private async scheduleAlarm(present: RoomPresence): Promise<boolean> {
    const at = nextAlarm(this.store, present, Date.now());
    if (at !== null) await this.ctx.storage.setAlarm(at);
    return at !== null;
  }

  override async webSocketMessage(ws: WebSocket, message: string | ArrayBuffer): Promise<void> {
    this.core.onWebSocketMessage(wrapCloudflareWebSocket(ws), message);
  }

  override async webSocketClose(ws: WebSocket): Promise<void> {
    this.core.onWebSocketClose(wrapCloudflareWebSocket(ws));
  }

  override async webSocketError(ws: WebSocket): Promise<void> {
    this.core.onWebSocketError(wrapCloudflareWebSocket(ws));
  }
}
