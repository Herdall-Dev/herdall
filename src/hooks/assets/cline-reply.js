// Managed by Herdall — a message typed in Herdall continues this finished Cline session
import { spawn } from "node:child_process";

const HERDALL_BIN = "@@HERDALL_BIN@@";
//@@REPLY_CHANNEL@@
// Cline runs one worker per session, so this file's state belongs to one session.
let current;

function open(ctx) {
  const sessionID = ctx.session?.sessionId;
  if (!sessionID || typeof ctx.emitEvent !== "function") return undefined;
  const channel = openReplyChannel("cline", async (m) => {
    awaited.add(sessionID, m);
    ctx.emitEvent("queue_message", { prompt: m.text }); // an idle session starts a turn at once
  });
  const awaited = awaitedStarts(channel, 8000);
  return {
    run(snapshot) {
      awaited.sawTurn(sessionID);
      // The user may press Enter in the same instant: only our own text proves our turn.
      const sent = awaited.get(sessionID)?.text;
      const last = JSON.stringify(snapshot?.messages?.at?.(-1)?.content ?? "");
      if (sent && last.includes(JSON.stringify(sent).slice(1, -1))) awaited.settle(sessionID, "started");
      // The task id is how Cline's file hooks, and so Herdall, name the session.
      channel.set(sessionID, "busy", snapshot?.conversationId);
    },
    end: () => channel.set(sessionID, "idle"),
    close: () => channel.close(),
  };
}

export default {
  name: "herdall",
  manifest: { capabilities: ["hooks"] },
  setup(_api, ctx) {
    current?.close();
    current = open(ctx);
    ctx.onDispose?.(() => current?.close());
  },
  // Subagents share the hooks: only the root agent's runs are turns.
  hooks: {
    beforeRun(c) { if (!c?.snapshot?.parentAgentId) current?.run(c?.snapshot); },
    afterRun(c) { if (!c?.snapshot?.parentAgentId) current?.end(); },
  },
};
