#!/usr/bin/env python3
"""Safe, idempotent Task 0 spike hook installer, uninstaller, and zero-PII inspector."""

import datetime
import json
import os
import secrets
import shutil
import sys
from pathlib import Path

CAPTURE_SCRIPT = str(Path(__file__).resolve().parent / "capture-hook.sh")
BACKUP_DIR = Path("/tmp/herdall-spike-backups")
SPIKE_DIR = Path("/tmp/herdall-spike")

CLAUDE_MATCHER_EVENTS = [
    "PreToolUse",
    "PostToolUse",
    "PostToolUseFailure",
    "PermissionRequest",
    "Notification",
]
CLAUDE_PLAIN_EVENTS = [
    "SessionStart",
    "UserPromptSubmit",
    "SubagentStart",
    "SubagentStop",
    "Stop",
    "SessionEnd",
]
GROK_EVENTS = [
    "SessionStart",
    "SessionEnd",
    "UserPromptSubmit",
    "PreToolUse",
    "PostToolUse",
    "PostToolUseFailure",
    "PermissionDenied",
    "Notification",
    "SubagentStart",
    "SubagentStop",
    "Stop",
]
GROK_DESKTOP_EVENTS = [
    "sessionStart",
    "beforeSubmitPrompt",
    "preToolUse",
    "postToolUse",
    "postToolUseFailure",
    "subagentStart",
    "subagentStop",
    "stop",
    "sessionEnd",
]


def posix_single_quote(s: str) -> str:
    return "'" + s.replace("'", "'\\''") + "'"


def capture_cmd(agent: str, event: str) -> str:
    return f"{posix_single_quote(CAPTURE_SCRIPT)} --agent {agent} --event {event}"


def atomic_write_json(path: Path, data: dict) -> None:
    path.parent.mkdir(parents=True, exist_ok=True)
    rendered = json.dumps(data, indent=2, ensure_ascii=False) + "\n"
    tmp_name = f".{path.name}.tmp.{secrets.token_hex(6)}"
    tmp_path = path.parent / tmp_name
    try:
        with open(tmp_path, "w", encoding="utf-8") as f:
            f.write(rendered)
            f.flush()
            os.fsync(f.fileno())
        os.replace(tmp_path, path)
    except Exception:
        try:
            tmp_path.unlink(missing_ok=True)
        except Exception:
            pass
        raise


def backup_if_exists(path: Path, tag: str) -> str | None:
    if not path.exists():
        return None
    BACKUP_DIR.mkdir(mode=0o700, parents=True, exist_ok=True)
    os.chmod(BACKUP_DIR, 0o700)
    ts = datetime.datetime.now(datetime.timezone.utc).strftime("%Y%m%dT%H%M%S%fZ")
    dst = BACKUP_DIR / f"{tag}.{ts}.{secrets.token_hex(3)}.bak"
    fd = os.open(dst, os.O_WRONLY | os.O_CREAT | os.O_EXCL, 0o600)
    try:
        with os.fdopen(fd, "wb") as out_f, open(path, "rb") as in_f:
            shutil.copyfileobj(in_f, out_f)
    except Exception:
        dst.unlink(missing_ok=True)
        raise
    return str(dst)


def read_json_object_or_empty(path: Path) -> dict:
    if not path.exists():
        return {}
    raw = path.read_text(encoding="utf-8").strip()
    if not raw:
        return {}
    val = json.loads(raw)
    if not isinstance(val, dict):
        raise ValueError(f"Expected top-level JSON object in {path}")
    return val


def is_spike_handler(handler: object) -> bool:
    return (
        isinstance(handler, dict)
        and isinstance(handler.get("command"), str)
        and CAPTURE_SCRIPT in handler["command"]
    )


def strip_spike_from_claude_array(arr: list) -> list:
    cleaned = []
    for group in arr:
        if isinstance(group, dict) and isinstance(group.get("hooks"), list):
            remaining = [h for h in group["hooks"] if not is_spike_handler(h)]
            if remaining:
                new_group = dict(group)
                new_group["hooks"] = remaining
                cleaned.append(new_group)
        else:
            cleaned.append(group)
    return cleaned


def install() -> None:
    home = Path.home()
    agy_path = home / ".gemini/config/hooks.json"
    claude_path = home / ".claude/settings.json"
    grok_path = home / ".grok/hooks/herdall-spike.json"
    grok_desktop_path = home / ".cursor/hooks.json"

    for label, parent in [
        ("antigravity", agy_path.parent),
        ("claude", claude_path.parent),
        ("grok-tui", grok_path.parent.parent),
        ("grok-desktop", grok_desktop_path.parent),
    ]:
        state = "existing" if parent.exists() else "created"
        print(f"[DIR]    {label:<12} {parent} ({state})")

    # 1. Antigravity (~/.gemini/config/hooks.json) — NO PreToolUse!
    agy_doc = read_json_object_or_empty(agy_path)
    agy_bak = backup_if_exists(agy_path, "antigravity-hooks.json")
    agy_doc["herdall-spike"] = {
        "enabled": True,
        "SessionStart": [
            {"type": "command", "command": capture_cmd("antigravity", "SessionStart"), "timeout": 5}
        ],
        "PreInvocation": [
            {"type": "command", "command": capture_cmd("antigravity", "PreInvocation"), "timeout": 5}
        ],
        "PostToolUse": [
            {
                "matcher": "*",
                "hooks": [
                    {
                        "type": "command",
                        "command": capture_cmd("antigravity", "PostToolUse"),
                        "timeout": 5,
                    }
                ],
            }
        ],
        "PostInvocation": [
            {"type": "command", "command": capture_cmd("antigravity", "PostInvocation"), "timeout": 5}
        ],
        "Stop": [
            {"type": "command", "command": capture_cmd("antigravity", "Stop"), "timeout": 5}
        ],
    }
    atomic_write_json(agy_path, agy_doc)
    print(f"[OK]     antigravity {agy_path} (backup={agy_bak or 'none'})")

    # 2. Claude Desktop (~/.claude/settings.json)
    claude_doc = read_json_object_or_empty(claude_path)
    claude_bak = backup_if_exists(claude_path, "claude-settings.json")
    hooks_obj = claude_doc.setdefault("hooks", {})
    if not isinstance(hooks_obj, dict):
        raise ValueError(f"Expected 'hooks' to be an object in {claude_path}")

    for ev in CLAUDE_MATCHER_EVENTS:
        arr = hooks_obj.get(ev, [])
        if not isinstance(arr, list):
            raise ValueError(f"Expected hooks.{ev} to be a list in {claude_path}")
        arr = strip_spike_from_claude_array(arr)
        arr.append(
            {
                "matcher": "",
                "hooks": [
                    {"type": "command", "command": capture_cmd("claude", ev), "timeout": 5}
                ],
            }
        )
        hooks_obj[ev] = arr

    for ev in CLAUDE_PLAIN_EVENTS:
        arr = hooks_obj.get(ev, [])
        if not isinstance(arr, list):
            raise ValueError(f"Expected hooks.{ev} to be a list in {claude_path}")
        arr = strip_spike_from_claude_array(arr)
        arr.append(
            {
                "hooks": [
                    {"type": "command", "command": capture_cmd("claude", ev), "timeout": 5}
                ]
            }
        )
        hooks_obj[ev] = arr

    atomic_write_json(claude_path, claude_doc)
    print(f"[OK]     claude      {claude_path} (backup={claude_bak or 'none'})")

    # 3. Grok Build (~/.grok/hooks/herdall-spike.json) — nested schema, NO top-level "name"
    grok_doc = {
        "hooks": {
            ev: [
                {
                    "hooks": [
                        {"type": "command", "command": capture_cmd("grok", ev), "timeout": 5}
                    ]
                }
            ]
            for ev in GROK_EVENTS
        }
    }
    atomic_write_json(grok_path, grok_doc)
    print(f"[OK]     grok-tui     {grok_path} (standalone drop-in)")

    # 4. Grok Build Desktop / Agents Window (~/.cursor/hooks.json) — version 1, camelCase
    cursor_doc = read_json_object_or_empty(grok_desktop_path)
    cursor_bak = backup_if_exists(grok_desktop_path, "cursor-hooks.json")
    cursor_doc.setdefault("version", 1)
    cursor_hooks = cursor_doc.setdefault("hooks", {})
    if not isinstance(cursor_hooks, dict):
        raise ValueError(f"Expected 'hooks' to be an object in {grok_desktop_path}")
    for ev in GROK_DESKTOP_EVENTS:
        arr = cursor_hooks.get(ev, [])
        if not isinstance(arr, list):
            raise ValueError(f"Expected hooks.{ev} to be a list in {grok_desktop_path}")
        arr = [h for h in arr if not is_spike_handler(h)]
        arr.append(
            {
                "command": capture_cmd("grok", ev),
                "timeout": 5,
                "failClosed": False,
            }
        )
        cursor_hooks[ev] = arr
    atomic_write_json(grok_desktop_path, cursor_doc)
    print(f"[OK]     grok-desktop {grok_desktop_path} (backup={cursor_bak or 'none'})")


def uninstall() -> None:
    home = Path.home()
    agy_path = home / ".gemini/config/hooks.json"
    claude_path = home / ".claude/settings.json"
    grok_path = home / ".grok/hooks/herdall-spike.json"
    grok_desktop_path = home / ".cursor/hooks.json"

    if agy_path.exists():
        agy_doc = read_json_object_or_empty(agy_path)
        if "herdall-spike" in agy_doc:
            backup_if_exists(agy_path, "antigravity-hooks.uninstall.json")
            del agy_doc["herdall-spike"]
            atomic_write_json(agy_path, agy_doc)
            print(f"[OK]     antigravity removed herdall-spike from {agy_path}")
        else:
            print(f"[SKIP]   antigravity no herdall-spike key in {agy_path}")

    if claude_path.exists():
        claude_doc = read_json_object_or_empty(claude_path)
        hooks_obj = claude_doc.get("hooks")
        changed = False
        if isinstance(hooks_obj, dict):
            for ev in list(hooks_obj.keys()):
                if isinstance(hooks_obj[ev], list):
                    before = json.dumps(hooks_obj[ev], sort_keys=True)
                    cleaned = strip_spike_from_claude_array(hooks_obj[ev])
                    if json.dumps(cleaned, sort_keys=True) != before:
                        changed = True
                    if cleaned:
                        hooks_obj[ev] = cleaned
                    else:
                        del hooks_obj[ev]
            if not hooks_obj:
                del claude_doc["hooks"]
        if changed:
            backup_if_exists(claude_path, "claude-settings.uninstall.json")
            atomic_write_json(claude_path, claude_doc)
            print(f"[OK]     claude      removed spike hooks from {claude_path}")
        else:
            print(f"[SKIP]   claude      no spike hooks in {claude_path}")

    if grok_path.exists():
        grok_path.unlink()
        print(f"[OK]     grok-tui     deleted {grok_path}")
    else:
        print(f"[SKIP]   grok-tui     {grok_path} not present")

    if grok_desktop_path.exists():
        cursor_doc = read_json_object_or_empty(grok_desktop_path)
        cursor_hooks = cursor_doc.get("hooks")
        changed = False
        if isinstance(cursor_hooks, dict):
            for ev in list(cursor_hooks.keys()):
                if isinstance(cursor_hooks[ev], list):
                    before_len = len(cursor_hooks[ev])
                    cleaned = [h for h in cursor_hooks[ev] if not is_spike_handler(h)]
                    if len(cleaned) != before_len:
                        changed = True
                    if cleaned:
                        cursor_hooks[ev] = cleaned
                    else:
                        del cursor_hooks[ev]
        if changed:
            backup_if_exists(grok_desktop_path, "cursor-hooks.uninstall.json")
            atomic_write_json(grok_desktop_path, cursor_doc)
            print(f"[OK]     grok-desktop removed spike hooks from {grok_desktop_path}")
        else:
            print(f"[SKIP]   grok-desktop no spike hooks in {grok_desktop_path}")


def extract_shape(payload: object) -> list[str]:
    keys: set[str] = set()
    if isinstance(payload, dict):
        for k, v in payload.items():
            keys.add(str(k))
            if isinstance(v, dict):
                for ck in v.keys():
                    keys.add(f"{k}.{ck}")
    return sorted(keys)[:24]


def inspect_captures() -> None:
    if not SPIKE_DIR.exists():
        print(f"No captures yet ({SPIKE_DIR} does not exist).")
        return
    files = sorted(SPIKE_DIR.glob("*.jsonl"))
    if not files:
        print(f"No .jsonl capture files found in {SPIKE_DIR}.")
        return
    for fpath in files:
        lines = [l for l in fpath.read_text(encoding="utf-8").splitlines() if l.strip()]
        events: set[str] = set()
        env_samples: list[dict] = []
        shapes_by_event: dict[str, set[str]] = {}
        for line in lines:
            try:
                rec = json.loads(line)
            except Exception:
                continue
            payload = rec.get("payload")
            ev_name = rec.get("event_arg") or ""
            if isinstance(payload, dict):
                ev_name = payload.get("hookEventName") or payload.get("hook_event_name") or ev_name
            events.add(str(ev_name))
            hints = rec.get("env_hints")
            if isinstance(hints, dict) and hints not in env_samples:
                env_samples.append(hints)
            shapes_by_event.setdefault(str(ev_name), set()).update(extract_shape(payload))

        print(f"\n=== {fpath.name} ({len(lines)} records) ===")
        print(f"  events: {sorted(events)}")
        print(f"  env_hints: {env_samples[:4]}")
        for ev, keys in sorted(shapes_by_event.items()):
            print(f"  shape[{ev}]: {sorted(keys)}")


def main() -> int:
    if len(sys.argv) != 2 or sys.argv[1] not in ("install", "uninstall", "inspect"):
        print("Usage: task0-spike.py <install|uninstall|inspect>", file=sys.stderr)
        return 2
    cmd = sys.argv[1]
    if cmd == "install":
        install()
    elif cmd == "uninstall":
        uninstall()
    else:
        inspect_captures()
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
