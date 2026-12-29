/**
 * Cloud board: the last state of agent sessions that run on cloud machines, sealed end to end.
 *
 * A cloud machine is gone minutes after its agent stops, so nobody would answer a phone that asks
 * later. The board keeps one sealed item per session for that reason, for a limited time. Machines
 * may only write items and viewers may only read them; the relay can do neither to the content.
 */

import type { RateLimiterBinding } from "./types.js";

export const MAX_SEALED_CHARS = 96 * 1024;
export const MAX_SESSIONS = 40;
/** Two per phone (where to send alerts, what is muted there) and one per computer. */
export const MAX_DEVICES = 16;
export const MAX_VIEWERS = 8;
export const SESSION_TTL_MS = 7 * 24 * 60 * 60 * 1000;
export const DEVICE_TTL_MS = 60 * 24 * 60 * 60 * 1000;
export const CLOSED_TTL_MS = 60 * 24 * 60 * 60 * 1000;

/** Tells the board which address a write came from, so it can limit the making of new boards. */
export const IP_PREFIX_HEADER = "X-Herdall-Ip-Prefix";

export type ItemKind = "session" | "device";

export interface BoardItem {
  kind: ItemKind;
  slot: string;
  seq: number;
  rev: number;
  at_ms: number;
  e: string;
}

export interface BoardStore {
  /** Nothing was ever written, or all of it is gone: the next write takes up storage. */
  isNew(): boolean;
  isClosed(): boolean;
  /** Drops every item and remembers only that the board was closed. */
  close(nowMs: number): void;
  lastRev(): number;
  get(kind: ItemKind, slot: string): BoardItem | null;
  /** Every item of a kind, oldest `rev` first. */
  list(kind: ItemKind): BoardItem[];
  put(item: BoardItem): void;
  remove(kind: ItemKind, slot: string): void;
}

export interface Viewer {
  readonly openedAtMs: number;
  send(data: string): void;
  close(code: number, reason: string): void;
}

export interface BoardResult {
  status: number;
  body: Record<string, unknown>;
}

const SLOT_RE = /^[A-Za-z0-9_-]{43}$/;
const SEALED_RE = /^[A-Za-z0-9_-]{40,}$/;

export function isValidSlot(slot: string): boolean {
  return SLOT_RE.test(slot);
}

export class CloudBoardCore {
  constructor(
    private readonly store: BoardStore,
    private readonly viewers: () => Viewer[],
    private readonly nowMs: () => number = Date.now,
  ) {}

  /** Only the first write is limited: many machines share an address and write to known boards. */
  async refuseNewBoard(
    limiter: RateLimiterBinding | undefined,
    ipPrefix: string,
  ): Promise<BoardResult | null> {
    if (!limiter || !this.store.isNew()) return null;
    return (await limiter.limit({ key: ipPrefix })).success ? null : RATE_LIMITED;
  }

  put(kind: ItemKind, slot: string, body: Record<string, unknown>): BoardResult {
    if (this.store.isClosed()) return CLOSED;
    const { seq, e } = body;
    if (typeof seq !== "number" || !Number.isSafeInteger(seq) || seq < 0) {
      return { status: 400, body: { ok: false, error: "invalid_seq" } };
    }
    if (typeof e !== "string" || !SEALED_RE.test(e)) {
      return { status: 400, body: { ok: false, error: "invalid_item" } };
    }
    if (e.length > MAX_SEALED_CHARS) {
      return { status: 413, body: { ok: false, error: "payload_too_large" } };
    }
    const now = this.nowMs();
    this.expire(now);
    const known = this.store.get(kind, slot);
    // A late retry must never put an older state over a newer one. The stored `seq` lets a writer
    // whose clock was set back go on from there.
    if (known && known.seq >= seq) {
      return { status: 200, body: { ok: true, stale: true, rev: known.rev, seq: known.seq } };
    }
    if (!known) this.makeRoom(kind);
    // Starting at the clock keeps `rev` growing even after an empty board was deleted.
    const rev = Math.max(this.store.lastRev() + 1, now);
    const item: BoardItem = { kind, slot, seq, rev, at_ms: now, e };
    this.store.put(item);
    if (kind === "session") this.tellViewers(itemFrame(item));
    return { status: 200, body: { ok: true, rev } };
  }

  list(kind: ItemKind, afterRev: number): BoardResult {
    if (this.store.isClosed()) return CLOSED;
    this.expire(this.nowMs());
    const items = this.store.list(kind);
    return {
      status: 200,
      body: {
        ok: true,
        rev: this.store.lastRev(),
        slots: items.map((i) => i.slot),
        items: items.filter((i) => i.rev > afterRev).map(({ kind: _, ...rest }) => rest),
      },
    };
  }

  /** Whether a slot is still taken, without its content. */
  holds(kind: ItemKind, slot: string): BoardResult {
    if (this.store.isClosed()) return CLOSED;
    this.expire(this.nowMs());
    return { status: 200, body: { ok: true, held: this.store.get(kind, slot) !== null } };
  }

  remove(kind: ItemKind, slot: string): BoardResult {
    if (this.store.isClosed()) return CLOSED;
    this.drop(kind, slot);
    return { status: 200, body: { ok: true } };
  }

  close(): BoardResult {
    this.store.close(this.nowMs());
    for (const viewer of this.viewers()) safely(() => viewer.close(4003, "closed"));
    return { status: 200, body: { ok: true } };
  }

  isClosed(): boolean {
    return this.store.isClosed();
  }

  /** Brings a new viewer up to date. `slots` names everything still there, so it can forget the rest. */
  welcome(viewer: Viewer, afterRev: number): void {
    this.expire(this.nowMs());
    const others = this.viewers()
      .filter((v) => v !== viewer)
      .sort((a, b) => a.openedAtMs - b.openedAtMs);
    for (const old of others.slice(0, Math.max(0, others.length + 1 - MAX_VIEWERS))) {
      safely(() => old.close(4001, "replaced"));
    }
    const items = this.store.list("session");
    for (const item of items) {
      if (item.rev > afterRev) safely(() => viewer.send(itemFrame(item)));
    }
    const synced = { t: "synced", rev: this.store.lastRev(), slots: items.map((i) => i.slot) };
    safely(() => viewer.send(JSON.stringify(synced)));
  }

  /** Forgets what is too old. Returns when to look again, or null when nothing is left. */
  expire(nowMs: number): number | null {
    let next: number | null = null;
    for (const [kind, ttl] of TTLS) {
      for (const item of this.store.list(kind)) {
        const endsAt = item.at_ms + ttl;
        if (endsAt <= nowMs) this.drop(kind, item.slot);
        else next = next === null ? endsAt : Math.min(next, endsAt);
      }
    }
    return next;
  }

  private makeRoom(kind: ItemKind): void {
    const cap = kind === "session" ? MAX_SESSIONS : MAX_DEVICES;
    const items = this.store.list(kind);
    for (const old of items.slice(0, Math.max(0, items.length + 1 - cap))) {
      this.drop(kind, old.slot);
    }
  }

  private drop(kind: ItemKind, slot: string): void {
    this.store.remove(kind, slot);
    if (kind === "session") this.tellViewers(JSON.stringify({ t: "gone", slot }));
  }

  private tellViewers(frame: string): void {
    for (const viewer of this.viewers()) safely(() => viewer.send(frame));
  }
}

const CLOSED: BoardResult = { status: 410, body: { ok: false, error: "board_closed" } };
const RATE_LIMITED: BoardResult = {
  status: 429,
  body: { ok: false, error: "rate_limited", rate_limited: true },
};
const TTLS: Array<[ItemKind, number]> = [
  ["session", SESSION_TTL_MS],
  ["device", DEVICE_TTL_MS],
];

function itemFrame({ slot, seq, rev, at_ms, e }: BoardItem): string {
  return JSON.stringify({ t: "item", slot, seq, rev, at_ms, e });
}

function safely(send: () => void): void {
  try {
    send();
  } catch {
    // The viewer closed meanwhile.
  }
}
