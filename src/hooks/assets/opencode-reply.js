// OpenCode V1. Without `agent` it runs the default agent (Plan silently becomes Build), so a prompt
// repeats the agent, model and variant of the session's last user message.
async function promptV1(client, sessionID, text) {
  let last;
  try {
    const r = await client.session.messages({ path: { id: sessionID }, query: { limit: 50 } });
    last = (r?.data || []).map((x) => x.info).filter((x) => x?.role === "user").pop();
  } catch {}
  const body = { parts: [{ type: "text", text }] };
  if (last?.agent) body.agent = last.agent;
  if (last?.model?.providerID && last.model.modelID) {
    body.model = { providerID: last.model.providerID, modelID: last.model.modelID };
    if (last.model.variant) body.variant = last.model.variant;
  }
  const res = await client.session.promptAsync({ path: { id: sessionID }, body });
  if (res?.error) throw new Error("promptAsync rejected");
}

function replyHooksV1(client) {
  const children = new Set();
  const channel = openReplyChannel("opencode", async (m) => {
    awaited.add(m.session_id, m);
    try {
      await promptV1(client, m.session_id, m.text);
    } catch (e) {
      awaited.settle(m.session_id);
      throw e;
    }
  });
  const awaited = awaitedStarts(channel, 15000);
  return {
    onEvent(event) {
      const p = event.properties || {};
      if (event.type === "session.created" || event.type === "session.updated") {
        if (p.info?.parentID) children.add(p.info.id);
        return;
      }
      const sid = p.sessionID || p.part?.sessionID || p.info?.sessionID || (event.type === "session.deleted" ? p.info?.id : undefined);
      if (!sid || children.has(sid)) return;
      switch (event.type) {
        // The user may press Enter in the same instant: only our own text proves our turn.
        case "message.part.updated":
          if (p.part?.type === "text" && awaited.get(sid)?.text === p.part.text) awaited.settle(sid, "started");
          return;
        case "session.status":
          if (p.status?.type !== "idle") awaited.sawTurn(sid);
          return channel.set(sid, p.status?.type === "idle" ? "idle" : "busy");
        case "permission.asked":
        case "question.asked":
          return channel.set(sid, "waiting");
        case "permission.replied":
        case "question.replied":
        case "question.rejected":
          return channel.set(sid, "busy");
        case "session.error":
          return awaited.settle(sid, "failed");
        case "session.deleted":
          return channel.set(sid, "gone");
      }
    },
    dispose: () => channel.close(),
  };
}

// OpenCode V2. One background server hosts every folder, and `ctx.event` gives each plugin instance
// the events of all of them. An instance speaks only for the sessions of its own folder.
function v2Folder(ctx) {
  const here = ctx.location?.directory || "";
  const known = new Map(); // session id -> Promise<{ isHere, isRoot } | undefined>
  return {
    here,
    note(s) {
      const info = { isHere: s.location?.directory === here, isRoot: !s.parentID };
      known.set(s.id, Promise.resolve(info));
      return info;
    },
    of(sid) {
      if (typeof ctx.session?.get !== "function") return Promise.resolve(undefined);
      if (!known.has(sid)) {
        known.set(sid, ctx.session.get({ sessionID: sid }).then(
          (s) => ({ isHere: s.location?.directory === here, isRoot: !s.parentID }),
          () => { known.delete(sid); return undefined; },
        ));
      }
      return known.get(sid);
    },
    forget: (sid) => known.delete(sid),
  };
}

function replyHooksV2(ctx, folder) {
  if (typeof ctx.session?.prompt !== "function") return { onEvent() {}, dispose() {} };
  const channel = openReplyChannel("opencode", async (m) => {
    const id = "msg_herdall" + String(m.id).replace(/[^A-Za-z0-9]/g, "");
    awaited.add(id, m);
    try {
      await ctx.session.prompt({ sessionID: m.session_id, id, text: m.text, delivery: "queue", metadata: { source: "herdall" } });
    } catch (e) {
      awaited.settle(id);
      throw e;
    }
  });
  const awaited = awaitedStarts(channel, 15000);
  // After a hot reload or a server restart there were no events yet: take the idle sessions from the list.
  const seed = async () => {
    const r = await ctx.session.list({ directory: folder.here, parentID: null, limit: 50, order: "desc" });
    for (const s of r?.data || []) {
      const { isHere, isRoot } = folder.note(s);
      if (isHere && isRoot && s.time?.idle && s.time.idle >= (s.time.busy || 0)) channel.set(s.id, "idle");
    }
  };
  if (typeof ctx.session.list === "function") void seed().catch(() => {});
  const STATES = {
    "session.execution.started": "busy",
    "session.execution.succeeded": "idle",
    "session.execution.failed": "idle",
    "session.execution.interrupted": "idle",
    "permission.asked": "waiting",
    "permission.replied": "busy",
    "form.created": "waiting",
    "form.replied": "busy",
    "form.cancelled": "busy",
    "session.deleted": "gone",
  };
  return {
    onEvent(ev, info) {
      const d = ev?.data || {};
      const sid = d.sessionID || d.form?.sessionID;
      if (!sid || sid === "global") return;
      if (ev.type === "session.inbox.delivered") return awaited.settle(d.inboxID, "started");
      if (ev.type === "session.execution.started") awaited.sawTurn(sid);
      const status = ev.type === "session.moved" && !info?.isHere ? "gone" : STATES[ev.type];
      if (status) channel.set(sid, info?.isHere && info.isRoot ? status : "gone");
    },
    dispose: () => channel.close(),
  };
}
