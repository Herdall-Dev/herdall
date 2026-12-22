// Loads Herdall's generated `herdall.js` the way the OpenCode plugin hosts do and drives it with
// a recorded V2 event stream (tests/fixtures/opencode_v2_event_stream.json), or with recorded V1
// bus events (tests/fixtures/opencode_v1_gate_events.json) in the v1-gate modes, or with V1 tool
// hook calls (tests/fixtures/opencode_v1_tool_edit.json) in the v1-tools mode. Used by
// `tests/hooks_test.rs`; HERDALL_BIN in the plugin points at a recorder script.
//
// usage: node opencode_plugin_harness.mjs <herdall.js> <fixture.json>
//          <v2|v1-then-setup|v1-embedded-ctx|v1-gate-sdk|v1-gate-ns|v1-tools>
import { readFileSync } from "node:fs";
import { pathToFileURL } from "node:url";

const [pluginPath, fixturePath, mode] = process.argv.slice(2);
const fx = JSON.parse(readFileSync(fixturePath, "utf8"));
const mod = await import(pathToFileURL(pluginPath).href);
const def = mod.default;
const out = {
  shape: {
    id: def?.id,
    server: typeof def?.server,
    setup: typeof def?.setup,
    named: typeof mod.HerdallPlugin,
  },
  subscribed: false,
  hooks: [],
  replies: [],
};
const sleep = (ms) => new Promise((r) => setTimeout(r, ms));

if (mode === "v1-gate-sdk" || mode === "v1-gate-ns") {
  // OpenCode 1.19.6 hands server() the v1 SDK `OpencodeClient`: no `permission`/`question`
  // namespace, a generated `postSessionIdPermissionsPermissionId` and the raw hey-api client
  // in `_client` (packages/sdk/js/src/gen/sdk.gen.ts). The ns mode models a client that does
  // have the namespaces (the v2 SDK shape), which the plugin prefers.
  const calls = [];
  const record = (method) => async (args) => {
    calls.push({ method, args });
    return { data: true };
  };
  const client =
    mode === "v1-gate-sdk"
      ? { postSessionIdPermissionsPermissionId: record("postSessionIdPermissionsPermissionId"), _client: { post: record("_client.post") } }
      : {
          permission: { reply: record("permission.reply") },
          question: { reply: record("question.reply"), reject: record("question.reject") },
          postSessionIdPermissionsPermissionId: record("postSessionIdPermissionsPermissionId"),
          _client: { post: record("_client.post") },
        };
  const v1 = await def.server({ client, directory: fx.location.directory, worktree: fx.location.directory });
  for (const event of fx.events) await v1.event({ event });
  await sleep(1500);
  out.calls = calls;
  console.log(JSON.stringify(out));
  process.exit(0);
}

if (mode === "v1-tools") {
  // OpenCode 1.19.6 tool hooks: `before` gets `{ args }` as its output, `after` gets the args
  // again on its input (tests/fixtures/opencode_v1_tool_edit.json).
  const v1 = await def.server({ client: {}, directory: fx.location.directory, worktree: fx.location.directory });
  for (const call of fx.tool_calls) {
    await v1["tool.execute.before"](call.input, { args: call.args });
    await v1["tool.execute.after"]({ ...call.input, args: call.args }, call.output);
  }
  await sleep(1500);
  console.log(JSON.stringify(out));
  process.exit(0);
}

if (mode === "v1-then-setup") {
  // OpenCode V1 calls server() and then its embedded core host calls setup().
  const v1 = await def.server({ client: {}, directory: fx.location.directory, worktree: fx.location.directory });
  out.v1_hooks = Object.keys(v1 || {}).sort();
}

const hooks = {};
const fullCtx = {
  location: fx.location,
  event: {
    subscribe: ({ signal }) => {
      out.subscribed = true;
      out.signal = signal instanceof AbortSignal;
      return (async function* () {
        for (const e of fx.events) {
          if (signal?.aborted) return;
          yield e;
          await sleep(5);
        }
      })();
    },
  },
  tool: {
    hook: async (name, fn) => {
      hooks[name] = fn;
      out.hooks.push(name);
    },
  },
  permission: {
    reply: async (args) => {
      out.replies.push(args);
    },
  },
};
// OpenCode 1.19.6's embedded core host: no event stream, no permission API.
const embeddedCtx = { agent: {}, aisdk: {}, catalog: {}, command: {}, integration: {}, options: {}, plugin: {}, reference: {}, skill: {} };

const cleanup = await def.setup(mode === "v1-embedded-ctx" ? embeddedCtx : fullCtx);
out.cleanup = typeof cleanup;
if (hooks["execute.before"]) {
  await hooks["execute.before"](fx.tool_before);
  await hooks["execute.after"](fx.tool_after);
  await hooks["execute.after"](fx.tool_after_error);
}
await sleep(fx.events.length * 5 + 2500);
if (typeof cleanup === "function") cleanup();
console.log(JSON.stringify(out));
