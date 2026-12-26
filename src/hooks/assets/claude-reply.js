// Herdall writes this file. It hands a message that you wrote in Herdall to
// this session when the session is idle, and tells Herdall what became of it.
//
// It holds one child process open: `herdall reply-channel --agent claude`.
// Both directions are one JSON object per line.
//   to Herdall:   state { session_id, status, ... }, result { id, outcome, reason }
//   from Herdall: prompt { id, session_id, text, expires_at }

const HERDALL_BIN = "@@HERDALL_BIN@@"
const PROTOCOL = 1
const START_TIMEOUT_MS = 5000
const MAX_BACKOFF_MS = 60000

const channel = { token: null, isStopped: false }
const seen = new Map()
let state = { status: 'idle' }
// True until a turn's end is seen: a load in the middle of a turn counts as busy.
let isMainTurn = true
let isStopped = false
// The same conversation can be open in two windows: Herdall picks the one used last.
let lastTurnAt = 0
let isDelivering = false
let announced = ''

export function register(on) {
  on('session.start', async ($, e, next) => {
    const started = await next(e)
    // `claude -p` and SDK runs have nobody at the prompt and end by themselves.
    // The desktop app and VS Code are SDK hosts with a person: attended is '1'.
    const env = await $.process.hookEnv().catch(() => ({}))
    if (e.isInteractive || env.CLAUDE_CODE_SESSION_ATTENDED === '1') {
      const info = await $.session.info().catch(() => ({}))
      if (info.state) state = info.state
      void keepChannel($, env)
    }
    return started
  })

  on('session.state', async ($, e, next) => {
    state = { status: e.status, waitingFor: e.waitingFor }
    if (e.status === 'idle') isMainTurn = false
    void announce($)
    return next(e)
  })

  // `busy` also covers a background agent. The person can type then, so only a
  // turn of the main conversation counts as busy here.
  on('turn.start', async ($, e, next) => {
    if (!e.agentId) {
      isMainTurn = true
      isStopped = false
      lastTurnAt = await $.clock.now()
      void announce($)
    }
    return next(e)
  })
  on('turn.complete', async ($, e, next) => {
    const completed = await next(e)
    if (!e.agentId) {
      isMainTurn = false
      void announce($)
    }
    return completed
  })

  // After Esc, Claude Code takes nothing from a plugin until the person types.
  on('session.stop', async ($, e, next) => {
    isStopped = true
    void announce($)
    return next(e)
  })

  // The conversation of this process changes: /resume, /branch, /rewind, /clear.
  on('session.load', async ($, e, next) => {
    const loaded = await next(e)
    isStopped = false
    void announce($)
    return loaded
  })

  on('session.end', async ($, e, next) => {
    if (e.reason === 'clear' || e.reason === 'resume') {
      $.clock.after(50, () => announce($))
    } else {
      channel.isStopped = true
      if (channel.token) void $.process.close({ token: channel.token }).catch(() => {})
    }
    return next(e)
  })
}

async function keepChannel($, env) {
  let backoff = 1000
  while (!channel.isStopped) {
    const openedAt = await $.clock.now()
    try {
      const { token } = await $.process.open({
        argv: [HERDALL_BIN, 'reply-channel', '--agent', 'claude'],
        env,
      })
      channel.token = token
      announced = ''
      await announce($)
      await readChannel($, token)
    } catch (error) {
      $.ui.log(`channel failed: ${message(error)}`, { to: 'debug' })
    }
    channel.token = null
    if (channel.isStopped) return
    if ((await $.clock.now()) - openedAt > MAX_BACKOFF_MS) backoff = 1000
    await $.clock.sleep(backoff)
    backoff = Math.min(backoff * 2, MAX_BACKOFF_MS)
  }
}

async function readChannel($, token) {
  let rest = ''
  for (;;) {
    const piece = await $.process.read({ token })
    if ('exit' in piece) return
    if (piece.stream !== 'stdout') continue
    rest += piece.text
    const lines = rest.split('\n')
    rest = lines.pop()
    for (const line of lines) {
      let frame
      try {
        frame = JSON.parse(line)
      } catch {
        continue
      }
      // Not awaited: the channel keeps reading while a prompt starts.
      if (frame && frame.type === 'prompt') void deliver($, frame)
    }
  }
}

function currentStatus() {
  if (state.status === 'busy' && !isMainTurn) return 'idle'
  return state.status
}

async function announce($) {
  const sessionId = await $.session.id()
  const { version } = await $.session.version()
  const line = JSON.stringify({
    type: 'state',
    protocol: PROTOCOL,
    session_id: sessionId,
    agent_version: version,
    status: currentStatus(),
    waiting_for: state.waitingFor,
    stopped: isStopped || undefined,
    last_turn_at: lastTurnAt,
  })
  if (line === announced) return
  announced = line
  await send($, line)
}

async function deliver($, frame) {
  const { id, session_id: target, text } = frame
  if (typeof id !== 'string' || typeof text !== 'string' || !text.trim()) return
  if (seen.has(id)) {
    const known = seen.get(id)
    if (known) await send($, known)
    return
  }
  seen.set(id, null)
  const report = async (outcome, reason) => {
    const line = JSON.stringify({ type: 'result', id, session_id: target, outcome, reason })
    seen.set(id, line)
    await send($, line)
  }
  // The computer slept in between: the user has long been told that nobody confirmed it.
  if (typeof frame.expires_at === 'number' && (await $.clock.now()) > frame.expires_at) {
    return report('refused', 'expired')
  }
  // Claude Code refuses a plugin's prompt that starts with a slash.
  if (text.trimStart().startsWith('/')) return report('refused', 'slash_command')
  if (target !== (await $.session.id())) return report('refused', 'session_changed')
  const status = currentStatus()
  if (status !== 'idle') return report('refused', status === 'waiting' ? state.waitingFor : status)
  if (isDelivering) return report('refused', 'busy')

  isDelivering = true
  let isSettled = false
  // submit resolves as the turn starts. When that takes long, say so: the
  // prompt then waits in Claude Code's own queue, where the user sees it.
  $.clock.after(START_TIMEOUT_MS, () => {
    if (!isSettled) void send($, JSON.stringify({ type: 'result', id, session_id: target, outcome: 'queued' }))
  })
  try {
    const result = await $.prompt.submit({ text, asUser: true })
    if (result.drop !== undefined) return report('refused', result.drop)
    return report('started')
  } catch (error) {
    return report('failed', message(error))
  } finally {
    isSettled = true
    isDelivering = false
  }
}

async function send($, line) {
  const token = channel.token
  if (!token) return
  try {
    await $.process.send({ token, text: line + '\n' })
  } catch (error) {
    $.ui.log(`send failed: ${message(error)}`, { to: 'debug' })
  }
}

function message(error) {
  return String((error && error.message) || error)
}
