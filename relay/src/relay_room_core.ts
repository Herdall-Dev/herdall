import { base64UrlDecode, utf8Bytes, verifyClientTicket } from "./crypto.js";

export const MAX_CLIENT_FRAME_BYTES = 32 * 1024; // 32 KiB c2h cap
export const MAX_HOST_FRAME_BYTES = 512 * 1024; // 512 KiB h2c cap
export const MAX_PAIRED_CLIENTS = 5;
export const MAX_PAIRING_SOCKETS = 2;

export interface SocketAttachment {
  role: "host" | "client";
  connId: string;
  deviceId: string;
}

export interface ManagedSocket {
  send(data: string): void;
  close(code?: number, reason?: string): void;
  getAttachment(): SocketAttachment | null;
  /** Optional OPEN-state check (excludes CLOSING/CLOSED sockets even if still in getWebSockets()). */
  isOpen?(): boolean;
}

export interface RoomStore {
  getMeta(key: string): string | null;
  setMeta(key: string, value: string): void;
  deleteMeta(key: string): void;
  getRevocationProof(deviceId: string): string | null;
  setRevocationProof(deviceId: string, proof: string): void;
}

export interface RoomSocketHost {
  getSockets(): ManagedSocket[];
  acceptNewWebSocket(
    attachment: SocketAttachment,
    tags: string[],
  ): { server: ManagedSocket; response: Response };
  rejectWebSocketUpgradeWithClose(code: number, reason: string): Response;
}

export class RelayRoomCore {
  constructor(
    private readonly store: RoomStore,
    private readonly sockets: RoomSocketHost,
    private readonly nowSecFn: () => number = () => Math.floor(Date.now() / 1000),
  ) {}

  async fetch(request: Request): Promise<Response> {
    const url = new URL(request.url);
    if (request.method !== "GET") {
      return jsonResponse({ error: "method_not_allowed" }, 405);
    }

    if (url.pathname === "/host") {
      return this.handleHostConnect(request);
    }
    if (url.pathname === "/client") {
      return this.handleClientRequest(request);
    }
    if (url.pathname === "/verify-ticket") {
      return this.handleVerifyTicketRequest(request);
    }
    return jsonResponse({ error: "not_found" }, 404);
  }

  private handleHostConnect(request: Request): Response {
    if (!isWebSocketUpgrade(request)) {
      return jsonResponse({ error: "upgrade_required" }, 426);
    }
    const gateKeyB64 = request.headers.get("X-Herdall-Internal-Gate-Key")?.trim();
    if (!gateKeyB64) {
      return jsonResponse({ error: "missing_gate_key" }, 400);
    }
    const gateBytes = base64UrlDecode(gateKeyB64);
    if (!gateBytes || gateBytes.length !== 32) {
      return jsonResponse({ error: "invalid_gate_key" }, 400);
    }

    // Persist gate key & monotonic active_host_conn_id in SQLite so hibernation never loses them.
    this.store.setMeta("room_gate_key", gateKeyB64);
    const connId = this.allocateConnId();
    this.store.setMeta("active_host_conn_id", connId);

    const priorHosts = this.getSocketsByRole("host");
    const liveClients = this.getSocketsByRole("client");

    const { server, response } = this.sockets.acceptNewWebSocket(
      { role: "host", connId, deviceId: "host" },
      ["host", `conn:${connId}`],
    );

    // Close any prior host socket with 4001 "replaced".
    // Because active_host_conn_id is already updated, its webSocketClose will NOT flash offline!
    for (const oldHost of priorHosts) {
      safeClose(oldHost, 4001, "replaced");
    }

    // Notify all live clients that Host is online (triggers fresh 1-RTT hs_c on every paired client).
    const hostOnlineMsg = JSON.stringify({ t: "host_status", online: true });
    const wakeClients: Array<{ conn_id: string; device_id: string }> = [];
    for (const client of liveClients) {
      const att = client.getAttachment();
      if (!att) continue;
      safeSend(client, hostOnlineMsg);
      wakeClients.push({ conn_id: att.connId, device_id: att.deviceId });
    }

    // If clients were already waiting before Host connected, immediately wake Host!
    if (wakeClients.length > 0) {
      safeSend(server, JSON.stringify({ t: "wake", clients: wakeClients }));
    }

    return response;
  }

  private async handleVerifyTicketRequest(request: Request): Promise<Response> {
    const roomId = request.headers.get("X-Herdall-Room-Id")?.trim() ?? "";
    const gateKeyB64 = this.store.getMeta("room_gate_key");
    if (!gateKeyB64) {
      return jsonResponse({ ok: false, error: "host_not_initialized" }, 503);
    }
    const gateKeyBytes = base64UrlDecode(gateKeyB64);
    if (!gateKeyBytes || gateKeyBytes.length !== 32) {
      return jsonResponse({ ok: false, error: "host_not_initialized" }, 503);
    }

    const token = extractBearerToken(request);
    if (!token) {
      return jsonResponse({ ok: false, error: "missing_authorization" }, 401);
    }

    const ticket = await verifyClientTicket(token, roomId, gateKeyBytes, this.nowSecFn());
    if (!ticket) {
      return jsonResponse({ ok: false, error: "invalid_ticket" }, 401);
    }

    if (ticket.did !== "pair") {
      const proof = this.store.getRevocationProof(ticket.did);
      if (proof !== null) {
        return jsonResponse({ ok: false, error: "revoked", revoked: true, proof }, 403);
      }
    }

    return jsonResponse({ ok: true, did: ticket.did }, 200);
  }

  private async handleClientRequest(request: Request): Promise<Response> {
    const roomId = request.headers.get("X-Herdall-Room-Id")?.trim() ?? "";
    const gateKeyB64 = this.store.getMeta("room_gate_key");
    if (!gateKeyB64) {
      return jsonResponse({ error: "host_not_initialized" }, 503);
    }
    const gateKeyBytes = base64UrlDecode(gateKeyB64);
    if (!gateKeyBytes || gateKeyBytes.length !== 32) {
      return jsonResponse({ error: "host_not_initialized" }, 503);
    }

    const token = extractBearerToken(request);
    if (!token) {
      return jsonResponse({ error: "missing_authorization" }, 401);
    }

    const ticket = await verifyClientTicket(token, roomId, gateKeyBytes, this.nowSecFn());
    if (!ticket) {
      return jsonResponse({ error: "invalid_ticket" }, 401);
    }

    // Check revocation denylist BEFORE accepting any WebSocket upgrade!
    if (ticket.did !== "pair") {
      const proof = this.store.getRevocationProof(ticket.did);
      if (proof !== null) {
        return new Response(JSON.stringify({ revoked: true, proof }), {
          status: 403,
          headers: {
            "Content-Type": "application/json",
            "Cache-Control": "no-store",
            "X-Herdall-Revocation-Proof": proof,
          },
        });
      }
    }

    // Non-upgrade HTTP GET serves as revocation preflight for OkHttp & iOS Darwin clients!
    if (!isWebSocketUpgrade(request)) {
      return jsonResponse({ revoked: false }, 200);
    }

    const existingClients = this.getSocketsByRole("client");
    const evictedConnIds = new Set<string>();

    if (ticket.did === "pair") {
      // Pairing sockets are capped separately at 2 (evict oldest pair socket only).
      const pairSockets = existingClients.filter((ws) => ws.getAttachment()?.deviceId === "pair");
      pairSockets.sort((a, b) => compareConnId(a.getAttachment()?.connId, b.getAttachment()?.connId));
      while (pairSockets.length >= MAX_PAIRING_SOCKETS) {
        const oldest = pairSockets.shift();
        if (oldest) {
          const oldCid = oldest.getAttachment()?.connId;
          if (oldCid) evictedConnIds.add(oldCid);
          safeClose(oldest, 4001, "replaced");
        }
      }
    } else {
      // Paired clients: deduplicate strictly by device_id, cap at 5 distinct paired devices.
      const sameDevice: ManagedSocket[] = [];
      const otherPairedDeviceIds = new Set<string>();
      for (const ws of existingClients) {
        const att = ws.getAttachment();
        if (!att || att.deviceId === "pair") continue;
        if (att.deviceId === ticket.did) {
          sameDevice.push(ws);
        } else {
          otherPairedDeviceIds.add(att.deviceId);
        }
      }
      if (otherPairedDeviceIds.size >= MAX_PAIRED_CLIENTS) {
        return this.sockets.rejectWebSocketUpgradeWithClose(4029, "too_many_clients");
      }
      for (const old of sameDevice) {
        const oldCid = old.getAttachment()?.connId;
        if (oldCid) evictedConnIds.add(oldCid);
        safeClose(old, 4001, "replaced");
      }
    }

    const connId = this.allocateConnId();
    const survivingPriorClients = existingClients.filter((ws) => {
      const cid = ws.getAttachment()?.connId;
      return cid !== undefined && !evictedConnIds.has(cid);
    });
    const hadPriorClients = survivingPriorClients.length > 0;
    const { server, response } = this.sockets.acceptNewWebSocket(
      { role: "client", connId, deviceId: ticket.did },
      ["client", `conn:${connId}`, `dev:${ticket.did}`],
    );

    const activeHost = this.getActiveHostSocket();

    // Immediately inform the newly connected client whether Host is currently online.
    safeSend(server, JSON.stringify({ t: "host_status", online: activeHost !== null }));

    if (activeHost) {
      if (!hadPriorClients) {
        safeSend(
          activeHost,
          JSON.stringify({
            t: "wake",
            clients: [{ conn_id: connId, device_id: ticket.did }],
          }),
        );
      } else {
        safeSend(
          activeHost,
          JSON.stringify({
            t: "client_joined",
            conn_id: connId,
            device_id: ticket.did,
          }),
        );
      }
    }

    return response;
  }

  onWebSocketMessage(ws: ManagedSocket, message: string | ArrayBuffer): void {
    const att = ws.getAttachment();
    if (!att) {
      safeClose(ws, 1008, "missing_attachment");
      return;
    }

    if (typeof message !== "string") {
      if (att.role === "client") {
        safeClose(ws, 1003, "binary_unsupported");
      }
      return;
    }

    // Fallback keepalive handler (hibernation auto-response handles "ping" -> "pong" in prod).
    if (message === "ping") {
      safeSend(ws, "pong");
      return;
    }
    if (message === "pong") {
      return;
    }

    const byteLen = utf8Bytes(message).byteLength;
    const maxBytes = att.role === "host" ? MAX_HOST_FRAME_BYTES : MAX_CLIENT_FRAME_BYTES;
    if (byteLen > maxBytes) {
      if (att.role === "client") {
        safeClose(ws, 1009, "frame_too_large");
      }
      return;
    }

    let parsed: unknown;
    try {
      parsed = JSON.parse(message);
    } catch {
      if (att.role === "client") {
        safeClose(ws, 1007, "invalid_json");
      }
      return;
    }
    if (!parsed || typeof parsed !== "object" || Array.isArray(parsed)) {
      if (att.role === "client") {
        safeClose(ws, 1007, "invalid_frame");
      }
      return;
    }

    const frame = parsed as Record<string, unknown>;
    if (att.role === "client") {
      this.handleClientFrame(ws, att, frame);
    } else {
      this.handleHostFrame(att, frame);
    }
  }

  onWebSocketClose(ws: ManagedSocket): void {
    const att = ws.getAttachment();
    safeClose(ws);
    if (!att) return;

    if (att.role === "host") {
      const activeHostId = this.store.getMeta("active_host_conn_id");
      if (activeHostId === att.connId) {
        this.store.deleteMeta("active_host_conn_id");
        const offlineMsg = JSON.stringify({ t: "host_status", online: false });
        for (const client of this.getSocketsByRole("client")) {
          safeSend(client, offlineMsg);
        }
      }
      return;
    }

    // Client socket closed.
    const remainingClients = this.getSocketsByRole("client").filter(
      (s) => s !== ws && s.getAttachment()?.connId !== att.connId,
    );
    const activeHost = this.getActiveHostSocket();
    if (activeHost) {
      safeSend(activeHost, JSON.stringify({ t: "client_left", conn_id: att.connId }));
      if (remainingClients.length === 0) {
        safeSend(activeHost, JSON.stringify({ t: "sleep" }));
      }
    }
  }

  onWebSocketError(ws: ManagedSocket): void {
    this.onWebSocketClose(ws);
  }

  private handleClientFrame(
    ws: ManagedSocket,
    att: SocketAttachment,
    frame: Record<string, unknown>,
  ): void {
    const t = frame.t;
    const isPairSocket = att.deviceId === "pair";

    if (isPairSocket) {
      if (t !== "pair_c") {
        safeClose(ws, 4002, "forbidden_for_pair");
        return;
      }
      if (
        typeof frame.c_pub !== "string" ||
        typeof frame.nonce !== "string" ||
        typeof frame.ct !== "string"
      ) {
        safeClose(ws, 1007, "invalid_pair_c");
        return;
      }
      const host = this.getActiveHostSocket();
      if (!host) {
        safeSend(ws, JSON.stringify({ t: "host_status", online: false }));
        return;
      }
      safeSend(
        host,
        JSON.stringify({
          t: "pair_c",
          conn_id: att.connId,
          c_pub: frame.c_pub,
          nonce: frame.nonce,
          ct: frame.ct,
        }),
      );
      return;
    }

    // Paired client socket: reject pair_c; allow hs_c and c2h only.
    if (t === "pair_c") {
      safeClose(ws, 4002, "forbidden_for_paired");
      return;
    }
    const host = this.getActiveHostSocket();
    if (!host) {
      safeSend(ws, JSON.stringify({ t: "host_status", online: false }));
      return;
    }

    if (t === "hs_c") {
      if (
        typeof frame.c_nonce !== "string" ||
        typeof frame.c_pub !== "string" ||
        typeof frame.mac !== "string"
      ) {
        safeClose(ws, 1007, "invalid_hs_c");
        return;
      }
      safeSend(
        host,
        JSON.stringify({
          t: "hs_c",
          conn_id: att.connId,
          device_id: att.deviceId,
          c_nonce: frame.c_nonce,
          c_pub: frame.c_pub,
          mac: frame.mac,
        }),
      );
      return;
    }

    if (t === "c2h") {
      if (typeof frame.e !== "string" || frame.e.length === 0) {
        safeClose(ws, 1007, "invalid_c2h");
        return;
      }
      safeSend(
        host,
        JSON.stringify({
          t: "c2h",
          conn_id: att.connId,
          device_id: att.deviceId,
          e: frame.e,
        }),
      );
      return;
    }

    safeClose(ws, 4002, "unsupported_frame_type");
  }

  private handleHostFrame(att: SocketAttachment, frame: Record<string, unknown>): void {
    const activeHostId = this.store.getMeta("active_host_conn_id");
    if (activeHostId !== att.connId) {
      return;
    }

    const t = frame.t;

    if (t === "hs_h") {
      if (
        typeof frame.conn_id !== "string" ||
        typeof frame.h_nonce !== "string" ||
        typeof frame.h_pub !== "string" ||
        typeof frame.mac !== "string"
      ) {
        return;
      }
      const target = this.findClientByConnId(frame.conn_id);
      if (target) {
        safeSend(
          target,
          JSON.stringify({
            t: "hs_h",
            h_nonce: frame.h_nonce,
            h_pub: frame.h_pub,
            mac: frame.mac,
          }),
        );
      }
      return;
    }

    if (t === "pair_h") {
      if (
        typeof frame.conn_id !== "string" ||
        typeof frame.h_pub !== "string" ||
        typeof frame.nonce !== "string" ||
        typeof frame.ct !== "string"
      ) {
        return;
      }
      const target = this.findClientByConnId(frame.conn_id);
      if (target) {
        safeSend(
          target,
          JSON.stringify({
            t: "pair_h",
            h_pub: frame.h_pub,
            nonce: frame.nonce,
            ct: frame.ct,
          }),
        );
      }
      return;
    }

    if (t === "h2c") {
      if (typeof frame.conn_id !== "string" || typeof frame.e !== "string") {
        return;
      }
      const target = this.findClientByConnId(frame.conn_id);
      if (target) {
        safeSend(target, JSON.stringify({ t: "h2c", e: frame.e }));
      }
      return;
    }

    if (t === "close_conn") {
      if (typeof frame.conn_id !== "string") {
        return;
      }
      const target = this.findClientByConnId(frame.conn_id);
      if (target) {
        const rawCode = typeof frame.code === "number" ? Math.trunc(frame.code) : 4002;
        const code = rawCode >= 4000 && rawCode <= 4999 ? rawCode : 4002;
        safeClose(target, code, "closed_by_host");
      }
      return;
    }

    if (t === "kick") {
      if (
        typeof frame.device_id !== "string" ||
        frame.device_id.length === 0 ||
        frame.device_id.length > 128 ||
        frame.device_id === "pair" ||
        typeof frame.proof !== "string" ||
        !/^[A-Za-z0-9_-]{1,100}$/.test(frame.proof)
      ) {
        return;
      }
      this.store.setRevocationProof(frame.device_id, frame.proof);
      const reason = `revoked:${frame.proof}`;
      for (const client of this.getSocketsByRole("client")) {
        if (client.getAttachment()?.deviceId === frame.device_id) {
          safeClose(client, 4003, reason);
        }
      }
    }
  }

  private allocateConnId(): string {
    const raw = this.store.getMeta("next_conn_id");
    const next = (raw ? Number.parseInt(raw, 10) : 0) + 1;
    const safeNext = Number.isFinite(next) && next > 0 ? next : 1;
    this.store.setMeta("next_conn_id", String(safeNext));
    return String(safeNext);
  }

  private getSocketsByRole(role: "host" | "client"): ManagedSocket[] {
    return this.sockets
      .getSockets()
      .filter((ws) => (ws.isOpen ? ws.isOpen() : true) && ws.getAttachment()?.role === role);
  }

  private getActiveHostSocket(): ManagedSocket | null {
    const activeId = this.store.getMeta("active_host_conn_id");
    if (!activeId) return null;
    for (const ws of this.getSocketsByRole("host")) {
      if (ws.getAttachment()?.connId === activeId) {
        return ws;
      }
    }
    return null;
  }

  private findClientByConnId(connId: string): ManagedSocket | null {
    for (const ws of this.getSocketsByRole("client")) {
      if (ws.getAttachment()?.connId === connId) {
        return ws;
      }
    }
    return null;
  }
}

function compareConnId(a?: string, b?: string): number {
  const na = a ? Number.parseInt(a, 10) : 0;
  const nb = b ? Number.parseInt(b, 10) : 0;
  return na - nb;
}

function extractBearerToken(request: Request): string | null {
  const auth = request.headers.get("Authorization");
  if (!auth) return null;
  const match = /^Bearer\s+(\S+)$/i.exec(auth.trim());
  return match ? match[1] : null;
}

function isWebSocketUpgrade(request: Request): boolean {
  return request.headers.get("Upgrade")?.toLowerCase() === "websocket";
}

function safeSend(ws: ManagedSocket, data: string): void {
  try {
    ws.send(data);
  } catch {
    // Peer closed mid-send; ignore.
  }
}

function safeClose(ws: ManagedSocket, code?: number, reason?: string): void {
  try {
    if (code !== undefined) {
      ws.close(code, reason);
    } else {
      ws.close();
    }
  } catch {
    // Already closed; ignore.
  }
}

function jsonResponse(body: unknown, status: number): Response {
  return new Response(JSON.stringify(body), {
    status,
    headers: { "Content-Type": "application/json", "Cache-Control": "no-store" },
  });
}
