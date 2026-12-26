// ---- Replies from Herdall: a message typed in Herdall continues this finished session ----
// One long-lived `herdall reply-channel` child per plugin instance, JSON lines both ways. Out: the
// state of each session here, and what became of a message. In: { id, session_id, text, expires_at }.
// The child ends with its stdin, so a crashed agent never stays reachable.
function openReplyChannel(agent, deliver) {
  let child, retry, closed = false, failures = 0;
  const sessions = new Map(); // session id -> { status, last_turn_at, task_id }
  const write = (o) => { try { if (child?.stdin?.writable) child.stdin.write(JSON.stringify(o) + "\n"); } catch {} };
  const tell = (session_id) => write({ type: "state", session_id, ...sessions.get(session_id) });
  const result = (m, outcome, reason) => write({ type: "result", id: m.id, session_id: m.session_id, outcome, reason });
  const receive = async (m) => {
    if (m?.type !== "prompt" || !m.id || !m.session_id || typeof m.text !== "string" || !m.text) return;
    if (m.expires_at < Date.now()) return result(m, "refused", "expired");
    const status = sessions.get(m.session_id)?.status;
    if (status !== "idle") return result(m, "refused", status || "not here");
    // Closes the gap until the agent's own busy event: two quick messages must not both get in.
    api.set(m.session_id, "busy");
    try {
      await deliver(m);
    } catch (e) {
      api.set(m.session_id, "idle");
      result(m, "failed", String(e?.message || e).slice(0, 200));
    }
  };
  const start = () => {
    retry = undefined;
    if (closed || child) return;
    let buf = "", c;
    try { c = spawn(HERDALL_BIN, ["reply-channel", "--agent", agent], { stdio: ["pipe", "pipe", "ignore"] }); } catch { return; }
    child = c;
    c.stdin.on("error", () => {});
    c.stdout.setEncoding("utf8"); // never splits a letter across two chunks
    c.stdout.on("data", (chunk) => {
      failures = 0;
      buf += chunk;
      for (let i; (i = buf.indexOf("\n")) >= 0; ) {
        const line = buf.slice(0, i);
        buf = buf.slice(i + 1);
        try { void receive(JSON.parse(line)); } catch {}
      }
    });
    const gone = () => {
      if (child !== c) return;
      child = undefined;
      if (closed || ++failures > 20) return; // an older herdall without `reply-channel`
      retry = setTimeout(start, Math.min(30000, 1000 * 2 ** failures));
      retry.unref?.();
    };
    c.on("error", gone);
    c.on("exit", gone);
    c.unref?.(); c.stdin.unref?.(); c.stdout.unref?.(); // never keeps the agent alive
    for (const id of sessions.keys()) tell(id);
  };
  const api = {
    result,
    set(session_id, status, task_id) {
      if (!session_id || closed) return;
      const before = sessions.get(session_id);
      if (status === "gone") {
        if (!before) return;
        sessions.delete(session_id);
        return write({ type: "state", session_id, status });
      }
      task_id ??= before?.task_id;
      if (before?.status === status && before.task_id === task_id) return;
      const last_turn_at = status === "busy" ? Date.now() : before?.last_turn_at || 0;
      sessions.set(session_id, { status, last_turn_at, task_id });
      if (child) tell(session_id);
      else if (!retry) start();
    },
    close() {
      closed = true;
      clearTimeout(retry);
      try { child?.stdin.end(); child?.kill(); } catch {}
      child = undefined;
    },
  };
  return api;
}
// Messages whose turn has not begun yet. One that never begins must not block its session.
function awaitedStarts(channel, waitMs) {
  const awaited = new Map();
  return {
    add(key, m) {
      const timer = setTimeout(() => {
        if (awaited.get(key)?.m === m && !awaited.get(key).sawTurn) channel.set(m.session_id, "idle");
        awaited.delete(key);
      }, waitMs);
      timer.unref?.();
      awaited.set(key, { m, timer, sawTurn: false });
    },
    get: (key) => awaited.get(key)?.m,
    sawTurn(session_id) {
      for (const a of awaited.values()) if (a.m.session_id === session_id) a.sawTurn = true;
    },
    settle(key, outcome) {
      const a = awaited.get(key);
      if (!a) return;
      clearTimeout(a.timer);
      awaited.delete(key);
      // It failed before its turn began, so no idle event will follow.
      if (outcome === "failed" && !a.sawTurn) channel.set(a.m.session_id, "idle");
      if (outcome) channel.result(a.m, outcome);
    },
  };
}
