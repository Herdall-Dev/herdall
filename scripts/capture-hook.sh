#!/bin/sh
# Herdall Task 0 — Non-interfering empirical hook capture helper.
# Captures real stdin JSON + harmless env hints into /tmp/herdall-spike/<agent>.jsonl
# WARNING: /tmp/herdall-spike/ is strictly local and MUST NEVER be committed unredacted.

AGENT="unknown"
EVENT=""

while [ "$#" -gt 0 ]; do
  case "$1" in
    --agent)
      if [ "$#" -ge 2 ]; then
        AGENT="$2"
        shift 2
      else
        shift
      fi
      ;;
    --event)
      if [ "$#" -ge 2 ]; then
        EVENT="$2"
        shift 2
      else
        shift
      fi
      ;;
    *)
      shift
      ;;
  esac
done

# Allowlist AGENT to prevent path traversal into OUT_FILE
case "$AGENT" in
  antigravity|claude|grok) ;;
  *) AGENT="unknown" ;;
esac

OUT_DIR="/tmp/herdall-spike"
(
  umask 077
  mkdir -p "$OUT_DIR"
  OUT_FILE="$OUT_DIR/${AGENT}.jsonl"

  if command -v python3 >/dev/null 2>&1; then
    HERDALL_CAPTURE_AGENT="$AGENT" \
    HERDALL_CAPTURE_EVENT="$EVENT" \
    HERDALL_CAPTURE_FILE="$OUT_FILE" \
    python3 -c '
import datetime, json, os, select, time

chunks = []
total = 0
max_bytes = 1048576
deadline = time.monotonic() + 0.2

try:
    while total < max_bytes:
        rem = deadline - time.monotonic()
        if rem <= 0:
            break
        r, _, _ = select.select([0], [], [], rem)
        if not r:
            break
        data = os.read(0, min(65536, max_bytes - total))
        if not data:
            break
        chunks.append(data)
        total += len(data)
    raw = b"".join(chunks).decode("utf-8", errors="replace")
except Exception:
    raw = ""

try:
    payload = json.loads(raw) if raw.strip() else None
except Exception:
    payload = {"_raw_non_json": raw[:2048]}

record = {
    "captured_at": datetime.datetime.now(datetime.timezone.utc).isoformat(),
    "agent": os.environ.get("HERDALL_CAPTURE_AGENT", "unknown"),
    "event_arg": os.environ.get("HERDALL_CAPTURE_EVENT", ""),
    "env_hints": {
        "TERM_PROGRAM": os.environ.get("TERM_PROGRAM"),
        "CLAUDE_CODE_ENTRYPOINT": os.environ.get("CLAUDE_CODE_ENTRYPOINT"),
        "GROK_HOOK_EVENT": os.environ.get("GROK_HOOK_EVENT"),
        "CURSOR_VERSION": os.environ.get("CURSOR_VERSION"),
        "has_CURSOR_TRACE_ID": bool(os.environ.get("CURSOR_TRACE_ID")),
        "has_TMUX": bool(os.environ.get("TMUX")),
        "has_SSH_TTY": bool(os.environ.get("SSH_TTY")),
    },
    "payload": payload,
}
with open(os.environ["HERDALL_CAPTURE_FILE"], "a", encoding="utf-8") as f:
    f.write(json.dumps(record, ensure_ascii=False) + "\n")
' 2>/dev/null || true
  else
    # Fallback without python3: cap bytes safely for manual inspection
    printf '{"agent":"%s","event":"%s","raw_snippet":"%s"}\n' \
      "$AGENT" "$EVENT" "$(head -c 65536 | tr '\n"' '  ')" >> "$OUT_FILE" 2>/dev/null || true
  fi
) >/dev/null 2>&1 || true

# Emit exact passive stdout expected by each agent (never alter permissions or block stops)
case "$AGENT" in
  antigravity)
    case "$EVENT" in
      Stop|stop)
        printf '{"decision":"allow"}\n'
        ;;
      *)
        printf '{}\n'
        ;;
    esac
    ;;
  grok)
    # Cursor / Grok Build Desktop Agents Window requires valid empty JSON object `{}` on stdout
    printf '{}\n'
    ;;
  claude)
    # Empty stdout + exit 0 is completely passive
    ;;
esac

exit 0
