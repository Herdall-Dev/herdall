# Herdall

**Passive Mission Control, Baton Pass Handoffs & Mobile Companion for Long-Running Coding Agents**

Herdall observes your local coding agents passively on macOS and streams glanceable mission status to your **macOS Menu Bar**, **iPhone (with Dynamic Island Live Activities)**, and **Android (with Android 16 Promoted Ongoing Live Updates)** — directly over certificate-pinned **TLS 1.3 on Wi-Fi/Tailscale**, with automatic **end-to-end encrypted failover over 5G (`relay.herdall.dev`)**.

- **9+ coding harnesses supported:** **Antigravity**, **Claude Code & Desktop**, **Codex CLI**, **Gemini CLI**, **Grok Build / Cursor**, **OpenCode**, **Windsurf**, **Cline**, and **ACP** harnesses — plus custom autonomous loops and webhooks.
- **Baton Pass v2 & Dual-Rail Quota Runways:** Track live 5-hour burst, 7-day weekly quotas, and 7-day flight logs. Nearing a limit? Hand the task to another agent, or to a new session of the same one, with a secret-redacted brief: your own messages, the last answers, the checks that ran, the plan, and the Git state. On a Mac, start Claude or Antigravity with it in a terminal, in plan mode. Or start a backup CLI agent in opt-in Read-Only Plan Mode.
- **One list, ordered by whose move it is:** Every session sits under Needs you, Failed, Done, Working or Earlier, the same way on macOS, iOS, and Android. Opening one shows only what its state needs: the request with its diff or command, the question, the final message with changed files, or the current steps. Warnings about two sessions on one file, repeated failures, a stalled tool, or a full context appear in the session they concern. A finished session stays while its window is open; closed ones of the last 30 days are in the history.
- **Opt-In Safe Remote Control (OFF by default):** Per-device authorized **Permission Approval Gate** (unified Diff & Plan previews, Low/Medium/High Risk Classifier, 2-step High-Risk guard, 30-minute session rules, interactive Questions / MCP Elicitation, Deny with a reason, strictly on-device voice dictation, and lock-screen actions that can only hand a request back to the computer or mute it), **live notes** & Safe Brake (`herdall mcp` / `herdall channel`), **replies that continue the session you left open**, and **screenshots with drawing** sent to an agent over E2EE.
- **Hardened File, Markdown, Diff, Image & Offline HTML Previewer:** Inspect touched files, plans, diffs, images (PNG, JPEG, GIF, WebP), and sandboxed offline HTML prototypes (JS off by default, strict CSP) directly from your phone with `O_NOFOLLOW`/`F_GETPATH` containment, TCC circuit breakers, and secret redaction.
- **Cloud sessions (OFF by default):** Sessions of Claude Code on the web, of Cursor / Grok Build Cloud Agents and of Devin appear in the same list, on your computer, on your phone while the computer is off, or on both. They can be watched, not answered. See [Cloud Sessions](#cloud-sessions).
- **Zero-TCC macOS Power Ergonomics:** Native SwiftUI Menu Bar app (`Herdall.app`) with a panel, a full window, and a setup window, **Deep Session Teleport** (`⌘⇧H` global hotkey to `tmux`, Kitty, WezTerm, Ghostty, Warp, VS Code, Cursor, Zed, and opt-in iTerm2/Terminal tabs), an optional **floating panel**, **Smart Awake Guard**, and catch-up digests.
- **Private by design:** Strictly passive hooks (<50ms fail-open, zero prompt mutation), no user accounts, zero analytics, phone crash reports only with your yes, 1-RTT P-256 ECDH + AES-256-GCM encryption for live sessions over the relay, E2EE Android FCM push, and strictly on-device voice dictation (fail-closed, zero cloud audio). iPhone alerts and Live Activities are not end-to-end encrypted; `herdall relay privacy on` hides their details (see [Security Model](#security-model)). See [PRIVACY.md](PRIVACY.md).

---

## Architecture

| Component | Path | Stack |
|---|---|---|
| **Local Collector, TLS Bridge & E2EE Relay Client** | `src/` | Rust (`axum`, `rustls` TLS 1.3, `ring` P-256 ECDH / AES-256-GCM, `rusqlite` WAL v4, UDS, Bonjour `_herdall._tcp`, A2UI v1.0 SSE & WS, dual APNs/FCM push engine) |
| **E2EE & Push Relay** | `relay/` | Cloudflare Worker + SQLite Durable Objects (`RelayRoom` Hibernation WS + global `PushAuthCache` + opt-in `CloudBoard` for sealed cloud sessions, typed APNs/Live Activity & E2EE FCM pass-through, zero runtime npm deps) |
| **macOS Menu Bar App** | `mac/HerdallMac/` | Native SwiftUI (`MenuBarExtra` panel, main window, floating panel, setup window, Settings with one access level per phone, lock-race-safe `DaemonLifecycleCoordinator`, embedded `Contents/Helpers/herdall`) |
| **Shared Mobile Core** | `mobile/shared/` | Kotlin Multiplatform (`A2uiStore`, `HerdallController`, cross-platform P-256/AES-GCM crypto, 2.5s parallel LAN probe → E2EE Relay failover, probe-before-switch LAN upgrade, 15d push capability cache, Demo Mode) |
| **iOS Companion** | `mobile/iosApp/` | SwiftUI + CryptoKit + AVFoundation QR + Bonjour + Dynamic Island Live Activity (`HerdallWidgetExtension`) + plain wording for remote alerts (`HerdallNotificationService`) |
| **Android Companion** | `mobile/androidApp/` | Jetpack Compose + CameraX/ML Kit QR + NSD + E2EE `HerdallMessagingService` + FCM Standby + Android 16 Promoted Ongoing Live Updates + R8/AAB release config |
| **Public Web & Store Compliance Site** | `site/` | Lightweight zero-dependency static site for `herdall.dev` (`/`, `/privacy`, `/support`, Cloudflare Workers Static Assets, `_headers`) |

---

## Quick Start

### Option 1: macOS App (Recommended — Zero Terminal)
1. Download `Herdall-<version>.dmg` from GitHub Releases and drag **Herdall.app** to `/Applications`.
2. Launch **Herdall** — the setup window detects installed coding agents, installs passive hooks with automatic backups (`~/.herdall/backups`), enables local TLS 1.3 + Remote E2EE Relay, and shows a single-use QR code.
3. Open **Herdall** on iOS or Android (or tap **Try it with sample data** first), scan the QR code, and monitor your agents on Wi-Fi or 5G.

### Option 2: Homebrew Cask
```bash
brew install --cask herdall-dev/tap/herdall
```

### Option 3: CLI Setup
```bash
cargo build --release
./target/release/herdall setup --pair
```

Useful CLI commands:
```bash
herdall doctor               # Full health check (UDS, HTTP, TLS bridge, E2EE Relay, hooks, LaunchAgent)
herdall status               # Compact terminal snapshot of active agent sessions and runways
herdall watch                # Live streaming TUI watch of active runs
herdall pair                 # Print fresh single-use pairing QR & URI (LAN + 5G E2EE Relay)
herdall handoff --copy       # Generate secret-redacted Baton Pass v2 brief for backup agents
herdall mcp                  # Expose Herdall MCP tools (notes, fleet status, review pings)
herdall channel              # Claude Code Channels bridge for live notes to an agent
herdall service status       # Inspect or manage the background LaunchAgent service
herdall install-hooks        # Install or refresh passive coding-agent hooks
herdall relay status         # Inspect Remote E2EE Relay connection, room ID, and privacy mode
herdall relay enable         # Enable off-network E2EE Relay
herdall relay privacy on     # Enable iOS Lock-Screen Privacy Mode (generic alert text)
herdall relay rotate         # Rotate relay room secret & invalidate all prior remote credentials
herdall cloud                # Show whether cloud sessions are on and where they appear
herdall devices list         # List paired mobile devices
herdall devices revoke <id>  # Revoke a device immediately (local + signed relay kick proof)
```

### Cloud Sessions

Sessions of Claude Code on the web, of Cursor / Grok Build Cloud Agents, of Devin, and of agents on your own servers and codespaces can appear in Herdall next to your local ones. Off by default.

1. Turn it on and choose where the sessions appear:
   ```bash
   herdall cloud on                # On this computer and the phones paired with it, while it is on
   herdall cloud on --show phone   # On the phone itself, also while this computer is off
   herdall cloud on --show both
   ```
2. The command prints a variable and a script. Put them where your agents run:
   - **Claude Code on the web** (claude.ai/code, your environment): network access **Limited** with the domain `relay.herdall.dev`, the variable under **Environment variables**, the script under **Setup script**. Leave **Allow package managers** on, because the script downloads Herdall from GitHub. New sessions there then appear by themselves.
   - **Cursor and Grok Build** (grok.com/dashboard/cloud-agents, your environment): platform **Ubuntu** or **macOS**, because Herdall does not run on Windows. Add the script to the **Install script**. If you limit network access, choose **Default + allowlist** and add `relay.herdall.dev`. On the Secrets page (grok.com/dashboard/cloud-agents/secrets), not in the environment, add a user secret of the type **Runtime Secret** named `HERDALL_CLOUD_LINK` with what follows the `=` sign. If you cannot edit the environment, `.cursor/environment.json` in your repository sets it up: add the script to `install` there. Agents that you start after the next successful Build then appear by themselves.
   - **Devin** (app.devin.ai) needs a plugin instead of the script. On app.devin.ai/secrets, add a secret (type **Key-value**, scope **Only me**, leave **Require approval** off) named `HERDALL_CLOUD_LINK` with what follows the `=` sign. Under **Customize**, **Myself**, **Plugins**, gear, **Edit manifest**, add the entry that the command prints between the brackets of `requiredPlugins`. If a security profile limits the network, an admin has to allow `relay.herdall.dev`, `github.com`, `raw.githubusercontent.com` and `release-assets.githubusercontent.com` in it. New cloud sessions then appear by themselves.
   - **A server or codespace of your own:** set the variable for your agents and run the script once.
3. With `phone` or `both` it also prints a QR code. Scan it with Herdall on the phone, which then has an entry named **Cloud**. Keep the code to yourself: whoever has it can read your cloud sessions.

```bash
herdall cloud show both      # Change where they appear (computer, phone, both)
herdall cloud on             # Print the values, and the phone's QR code, again
herdall cloud add            # Use the same phone link on another computer (asks for it)
herdall cloud off            # End the link everywhere and delete the sessions at the relay
```

- **Watch only.** To answer or write, open the session in its agent. You can pin, mute and remove it in Herdall.
- The cloud machine sleeps minutes after a turn. Its session stays in the list as done, for 24 hours or as long as it is pinned.
- In the first turn, Cursor and Grok Build do not pass on your message and the answer. Both appear from the second turn on. On macOS a session has the name of its project.
- Devin does not pass on your first message and its title. A session has the name of its repository, or Devin.
- If Devin asks something in the first seconds, before its machine is up, Herdall does not learn of it and sends no alert. After a few minutes the session shows that there is no news. Later questions appear.
- With `phone` or `both`, alerts come from the cloud machine and only to phones that scanned the code. There is no Live Activity for sessions the phone reads itself.
- `herdall cloud show computer` does not take the link from a phone that has it. Remove the **Cloud** entry there too.
- A new version of Herdall reaches Claude Code within about two days, because it keeps a copy of the set-up environment (change the setup script to get it at once), Cursor and Grok Build with the next Build (**Trigger build** in the Builds tab starts one; without new commits there may be none), and Devin in new sessions. On your own server, run the script again.
- After `herdall cloud off`, also delete the variable (or secret) and the script (or plugin) from the cloud environment.

---

## Security Model

- **Strictly passive hooks:** Emitters fail open under 50ms, strip source code bodies and secrets, and never block your coding agent.
- **Loopback-only admin APIs:** `/v1/admin/*` routes (`setup-status`, `hooks/sync`, `bridge/config`, `relay`, `pair/status`) bind exclusively to `127.0.0.1` and are never exposed on the LAN/TLS listener or relay.
- **Direct pinned TLS 1.3 on LAN/Tailscale:** Owner-only (`0600`) ECDSA P-256 cert pinned by SHA-256 fingerprint in the QR code.
- **End-to-end encrypted sessions over 5G (`relay.herdall.dev`):** Forward-secret 1-RTT P-256 ECDH + AES-256-GCM session framing with counter-nonce replay protection, verified bit-for-bit across TypeScript, Rust `ring`, Android `javax.crypto`, and Apple `CryptoKit`. The relay cannot read live sessions, approval decisions, or file previews.
- **iPhone alerts and Live Activities are not end-to-end encrypted:** Apple needs readable fields to draw the Lock Screen and Dynamic Island, so the session title, status, host name, and a short summary such as the current step, command, or question pass through the relay to Apple as text both can read. Low-limit alerts carry the agent name, how much is left, and the reset time the same way. The relay does not store or log them. `herdall relay privacy on` replaces alert text with generic copy and stops pushed Live Activities; `herdall apns configure` sends pushes straight to Apple with your own `.p8` key, bypassing the relay.
- **Cloud sessions are kept at the relay, sealed, and only if you turn them on:** the last state of up to 40 sessions for up to 7 days, and for each phone that reads them its alert handle (never the push token) and mutes for up to 60 days. The variable in the cloud environment can add sessions but not read them; the phone link can. `herdall cloud off` deletes everything at once. Details, also on what the relay sees, are in [PRIVACY.md](PRIVACY.md).
- **Signed offline revocation:** Revoking a lost device publishes an HMAC revocation proof to `RelayRoom` so the device stays locked out even while your Mac is asleep.

---

## Building & Testing from Source

### Prerequisites
- Rust stable toolchain (`cargo`)
- macOS 14+ & Xcode 16+ (for `Herdall.app` and iOS)
- JDK 17 (`JAVA_HOME=/opt/homebrew/opt/openjdk@17`) & Android SDK 36 (for Android)
- Node.js 22+ (for Cloudflare Worker `relay/` tests & deploy)

### Run All Verification Suites
```bash
# Rust daemon & relay integration tests
cargo test

# Cloudflare Worker unit tests & TypeScript typecheck
npm --prefix relay test && npm --prefix relay run typecheck

# macOS HerdallMacCore Swift tests (A2UI, DaemonLifecycle, CryptoKit vectors)
swift test --package-path mac/HerdallMac

# KMP shared tests, Android lint, and R8 minified release build
./mobile/gradlew -p mobile :shared:testDebugUnitTest :androidApp:lintDebug :androidApp:assembleRelease

# iOS Simulator build (Herdall + HerdallWidgetExtension)
xcodebuild -project mobile/iosApp/Herdall.xcodeproj -scheme Herdall \
  -destination 'generic/platform=iOS Simulator' CODE_SIGNING_ALLOWED=NO build
```

### Packaging & Store Distribution
See [docs/RELEASE.md](docs/RELEASE.md) for the complete end-to-end production release runbook covering:
- Deploying `relay.herdall.dev` (Cloudflare Worker + Durable Objects + Wrangler secrets)
- Deploying `herdall.dev` (`/`, `/privacy`, `/support` on Cloudflare Workers Static Assets from `site/`)
- Building & notarizing the Apple Silicon (`aarch64-apple-darwin`, `UNIVERSAL=0`) macOS DMG + Homebrew Cask
- Archiving & submitting iOS (`Herdall`, `HerdallWidgetExtension`, `HerdallNotificationService`) to TestFlight / App Store Connect
- Signing & publishing the Android R8 Play Store AAB with Firebase E2EE FCM

---

## Releases

Releases are tested, built and signed on the maintainer's machine; the steps are in [AGENTS.md](AGENTS.md) section 6. [`.github/workflows/release.yml`](.github/workflows/release.yml) runs the same checks and builds on GitHub, but only when started by hand.

Optional repository secrets for signed/notarized CI releases:
- **macOS:** `APPLE_CERT_BASE64`, `APPLE_CERT_PASSWORD`, `APPLE_DEVELOPER_ID`, `APPLE_ID`, `APPLE_TEAM_ID`, `APPLE_APP_SPECIFIC_PASSWORD`
- **Android:** `ANDROID_KEYSTORE_BASE64`, `ANDROID_KEYSTORE_PASSWORD`, `ANDROID_KEY_ALIAS`, `ANDROID_KEY_PASSWORD`, `GOOGLE_SERVICES_JSON_BASE64`

---

## License

MIT — see [LICENSE](LICENSE).
