// Drives the reply part of Herdall's generated OpenCode and Cline plugins with a fake
// `herdall reply-channel` (tests/open_reply_test.rs sets it up).
//
// usage: node reply_plugin_harness.mjs <plugin.js> <v1|v2|cline> <dir>
//   <dir>/out: lines the plugin wrote; <dir>/in: lines the fake daemon hands to it
import { appendFileSync, existsSync, readFileSync } from "node:fs";
import { pathToFileURL } from "node:url";

const [pluginPath, mode, dir] = process.argv.slice(2);
const def = (await import(pathToFileURL(pluginPath).href)).default;
const sleep = (ms) => new Promise((r) => setTimeout(r, ms));
const calls = [];
const lines = () =>
  existsSync(`${dir}/out`) ? readFileSync(`${dir}/out`, "utf8").split("\n").filter(Boolean).map((l) => JSON.parse(l)) : [];
const until = async (what) => {
  for (let i = 0; i < 200; i++) {
    const found = lines().find(what);
    if (found) return found;
    await sleep(25);
  }
  throw new Error("did not happen: " + what + "\n" + JSON.stringify(lines()));
};
const isState = (id, status) => (l) => l.type === "state" && l.session_id === id && l.status === status;
const isResult = (id, outcome) => (l) => l.type === "result" && l.id === id && l.outcome === outcome;
const say = (id, session_id, text, more) =>
  appendFileSync(`${dir}/in`, JSON.stringify({ type: "prompt", id, session_id, text, expires_at: Date.now() + 9000, ...more }) + "\n");

if (mode === "v1") {
  const client = {
    session: {
      messages: async () => ({ data: [{ info: { role: "user", agent: "plan", model: { providerID: "p", modelID: "m" } } }] }),
      promptAsync: async (args) => { calls.push(args); return {}; },
    },
  };
  const v1 = await def.server({ client, directory: "/w", worktree: "/w" });
  const event = (type, properties) => v1.event({ event: { type, properties } });
  await event("session.created", { info: { id: "child", parentID: "s" } });
  await event("session.status", { sessionID: "child", status: { type: "idle" } });
  await event("session.status", { sessionID: "s", status: { type: "idle" } });
  await until(isState("s", "idle"));
  say("late", "s", "too late", { expires_at: 1 });
  await until(isResult("late", "refused"));
  say("m1", "s", "Onaylıyorum");
  await until(isState("s", "busy"));
  say("m2", "s", "second");
  await until(isResult("m2", "refused"));
  // The user's own Enter in the same instant is not our start.
  await event("message.part.updated", { sessionID: "s", part: { type: "text", sessionID: "s", text: "typed by hand" } });
  await sleep(100);
  if (lines().some(isResult("m1", "started"))) throw new Error("started too early");
  await event("message.part.updated", { sessionID: "s", part: { type: "text", sessionID: "s", text: "Onaylıyorum" } });
  await until(isResult("m1", "started"));
  // OpenCode took the call but could not begin the turn: only this event follows.
  await event("session.status", { sessionID: "s", status: { type: "idle" } });
  say("m3", "s", "fails");
  await until(isResult("m2", "refused"));
  for (let i = 0; i < 200 && calls.length < 2; i++) await sleep(25);
  await event("session.error", { sessionID: "s", error: { name: "UnknownError" } });
  await until(isResult("m3", "failed"));
  await sleep(50);
  const last = lines().filter((l) => l.type === "state" && l.session_id === "s").pop();
  if (last.status !== "idle") throw new Error("blocked after a failed start: " + JSON.stringify(last));
  calls.length = 1;
  await v1.dispose();
}

if (mode === "v2") {
  const events = [];
  let wake = () => {};
  const push = (type, data) => { events.push({ type, data }); wake(); };
  const folders = { here: "/w", foreign: "/other" };
  const ctx = {
    location: { directory: "/w" },
    event: {
      subscribe: ({ signal }) => (async function* () {
        while (!signal.aborted) {
          while (events.length) yield events.shift();
          await new Promise((r) => (wake = r));
        }
      })(),
    },
    permission: { reply: async () => {} },
    session: {
      get: async ({ sessionID }) => ({ id: sessionID, location: { directory: folders[sessionID] } }),
      list: async () => ({ data: [] }),
      prompt: async (args) => { calls.push(args); },
    },
  };
  const cleanup = await def.setup(ctx);
  push("session.execution.succeeded", { sessionID: "foreign" });
  push("session.execution.succeeded", { sessionID: "here" });
  await until(isState("here", "idle"));
  say("m1", "here", "Onaylıyorum");
  await until(isState("here", "busy"));
  push("session.inbox.delivered", { sessionID: "here", inboxID: "msg_herdallm1" });
  await until(isResult("m1", "started"));
  if (lines().some((l) => l.session_id === "foreign")) throw new Error("spoke for another folder");
  await cleanup();
}

if (mode === "cline") {
  def.setup({}, { session: { sessionId: "root" }, emitEvent: (name, data) => calls.push({ name, ...data }), onDispose() {} });
  const run = (text) => ({
    snapshot: { conversationId: "conv_1", messages: [{ content: [{ type: "text", text: `<user_input mode="act">${text}</user_input>` }] }] },
  });
  def.hooks.beforeRun(run("first"));
  def.hooks.afterRun(run("first"));
  const idle = await until(isState("root", "idle"));
  if (idle.task_id !== "conv_1") throw new Error("no task id: " + JSON.stringify(idle));
  say("m1", "root", 'Onaylıyorum\n"tırnak"');
  for (let i = 0; i < 200 && !calls.length; i++) await sleep(25);
  def.hooks.beforeRun({ snapshot: { parentAgentId: "a", messages: [] } });
  def.hooks.beforeRun(run('Onaylıyorum\n"tırnak"'));
  await until(isResult("m1", "started"));
}

console.log(JSON.stringify(calls));
process.exit(0);
