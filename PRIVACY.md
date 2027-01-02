# Herdall Privacy Policy

**Last updated:** 2027-01-02
**Published URL:** `https://herdall.dev/privacy`

Herdall is a **local-first, zero-account** mission control and companion app for coding agents running on your Mac. Its apps contain no analytics.

## 1. Zero Accounts, Zero Tracking, Zero Ads

- **No User Accounts:** Herdall requires no sign-up, email address, login, or cloud profile.
- **Zero Analytics or Advertising:** Herdall contains zero analytics SDKs, session recorders, or advertising identifiers, and never sells user data.
- **Crash Reports Only With Your Yes (iOS & Android):** If a phone app crashed, it asks at the next start whether it may send the report. See section 5.
- **Manual-Only Update Checks (macOS):** Herdall never checks for updates automatically in the background. Only when you explicitly click **Check for updates** in Settings does the macOS app query public GitHub Releases metadata.

## 2. Local-First Observation on Your Mac

All coding-agent observation happens locally inside the `herdall` daemon on your Mac:

1. Passive hooks for supported coding agents (**Antigravity**, **Claude Code / Desktop**, **Codex CLI**, **Gemini CLI**, **OpenCode**, **Windsurf**, **Cline**, **Cursor**) send redacted status metadata (session phase, tool category, repository and branch name, concise progress summary, context/quota counters) over a local Unix Domain Socket (`~/.herdall/herdall.sock`).
2. API keys, tokens and other recognizable secrets are redacted before anything is stored. File bodies, diffs and full conversation transcripts are not stored. Bounded short-lived history lives locally in `~/.herdall/` with owner-only file permissions (`0600` / `0700`).
3. **Your messages and the agent's last answers:** To write a Baton Pass handoff brief, the daemon keeps the messages you send to an agent and the agent's last answers in `~/.herdall/` for up to 7 days, with recognizable secrets redacted and long texts shortened. These full texts are used only for a brief. Messages that arrive in another session with a pasted brief are kept there for another 7 days. Shortened copies of your first and last message and of the last answer belong to the session itself and are shown in your apps. They are deleted 30 days after the session ended. A session whose agent never reported an end stays until you delete the Herdall data on your computer. A brief you open on your phone travels to it over the same encrypted connection as everything else. When you give a brief to another agent, that agent's provider receives it like any other prompt. Nothing of this is stored in a cloud database, unless you turn on cloud sessions: then the shortened copies are part of what the relay keeps sealed (section 3).
4. On local Wi-Fi (or your own Tailscale tailnet), updates stream **directly** from your Mac to your paired phone over certificate-pinned **TLS 1.3** authenticated with a revocable **256-bit device token**, without touching any external server.
5. **File preview (off by default):** When you turn it on and open a file or diff from a session on your phone, the daemon reads that file on your host, blocks sensitive paths, redacts secrets, limits it to 96 KB, and sends it only to your paired phone. Images (PNG, JPEG, GIF, WebP, up to 5 MB) are sent as they are, because Herdall cannot find secrets inside a picture. Opening files on a phone needs a second setting, on your own network as well as through the relay. Through the relay they are end-to-end encrypted.
6. **Remote approvals (off by default):** An approval request for an edit shows a short redacted excerpt of the proposed change on your paired phone. The excerpt is kept in `~/.herdall/` on your host until the request is resolved.
7. **Replies into open sessions (off by default):** When you turn this on, a message you type in Herdall after an agent has finished goes into the session that is still open on your computer. From your phone it travels over the same encrypted connection as everything else. The agent takes it as if you had typed it there, and the agent's provider receives it like any other prompt. Herdall passes it on as you wrote it and does not remove secrets from it. Phones need a second setting. To know whether a session is still open, Herdall keeps its process number, the time that process started and, for Codex, the path of its data folder in `~/.herdall/`. It keeps these even when replies are off, and deletes them together with the session.

## 3. Optional Remote E2EE Relay (`relay.herdall.dev`)

To monitor your Mac when off home Wi-Fi (for example on 5G), Herdall offers an optional **Remote E2EE Relay** powered by Cloudflare Workers & Durable Objects. You can disable it anytime in macOS Settings or via `herdall relay disable`, or configure a custom self-hosted relay URL (`herdall relay url <https://...>`).

- **Live Telemetry (End-to-End Encrypted):** Your Mac and paired phone establish a fresh 1-RTT **P-256 ECDH** handshake authenticated with a per-device 256-bit key minted during pairing. All A2UI status updates, detail logs, safe actions, opt-in permission approval decisions (disabled by default and individually authorized per device on your Mac), and push-token sync frames are encrypted with **AES-256-GCM**. `relay.herdall.dev` forwards opaque ciphertext in memory only and cannot decrypt, inspect, or log your session contents.
- **Minimal Routing State:** Each Mac derives an unlinkable cryptographic `room_id` hash. The room's Durable Object persists only its derived room verification gate key, monotonic connection counter, when it was last used and last counted, and cryptographic revocation proofs for revoked devices (so a revoked phone stays locked out even while your Mac is asleep). It is deleted after 30 days without use. No session titles, project names, or user identifiers are persisted or logged there.
- **Cloud Sessions (Off by Default):** If you turn this on, Herdall also runs on the cloud machines you set up for it, such as those of Claude Code on the web, of Cursor and Grok Build Cloud Agents or of Devin, and the relay keeps the last state of these sessions, because such a machine sleeps minutes after a turn. That state is what your apps show for a session, such as status, project and branch name, shortened copies of your first and last message and of the last answer, plan steps and file names, with recognizable secrets redacted, and the address of the session's page.
- **What the Relay Keeps for Cloud Sessions:** Each session is sealed with **AES-256-GCM** on the cloud machine before it is sent, and is deleted 7 days after its last change. At most 40 sessions are kept. A phone that reads the sessions itself also leaves up to two sealed entries there: where its alerts go, with the key for its Android alerts, and the list of sessions you muted. The first holds no push token, only a handle that the relay encrypted. It works only for this link, and only while the link is on and the phone's entry is there. A computer that has the link leaves one, with the sessions muted there and whether alerts hide their details. These entries are deleted 60 days after they were last renewed. Next to each item the relay sees when it was written, its size and number, and pseudonymous IDs. It cannot open the items: their key stays on your devices and in the variable of your cloud environment, and is never sent to the relay.
- **Who Can Read Cloud Sessions:** Your computer and every phone or person that has the phone link. The variable you put into the cloud environment is not enough: with it one can add sessions to your list and send alerts to your phones, but the relay refuses to hand out sessions for it. Everyone who uses that cloud environment can read the variable, unless you store it as a secret that only your own agents get.
- **Turning Cloud Sessions Off:** Turn them off on a computer (`herdall cloud off`), and the relay deletes all of this at once, for every device and machine. It keeps only a mark that the link is closed, and when, for 60 days. If you never turn cloud sessions on, none of this is created.
- **Anonymous Counters:** To see whether the relay works, it counts requests and alerts: the kind of request, the platform (iOS or Android), the kind of alert and the answer code. Once a day it also adds one for each computer that was connected, and one if a phone was connected to it. The counters hold no address, no room or device ID and no text, and are kept for three months.
- **Abuse Rate Limiting:** Coarse network prefixes (IPv4 `/24`, IPv6 `/48`) and opaque token hashes are used transiently in memory for rate limiting only.

## 4. Push Notifications & Live Activities

When you opt in to notifications so alerts arrive while your phone is locked or in the background:

- **Android (End-to-End Encrypted FCM):** Your Mac encrypts notification titles and bodies with your paired device's **AES-256-GCM** key before sending to `relay.herdall.dev` and Firebase Cloud Messaging (FCM). Neither Herdall's relay nor Google/FCM can read notification contents; the Android app decrypts them locally on-device.
- **iOS (APNs & Dynamic Island Live Activities):** Apple Push Notification service (APNs) requires structured alert and Live Activity fields to render on the Lock Screen and Dynamic Island. When using the Push Relay, `relay.herdall.dev` validates and forwards these fields directly to Apple APNs in memory without storing or logging them. Both can read them: the session title, status, host name, and a short summary, and for a low-limit alert the agent name, how much is left, and the reset time.
- **Hide Details in iPhone Alerts:** Turn on **Hide details in iPhone alerts** under **Settings → Alerts** on the Mac (or run `herdall relay privacy on`) to replace remote iOS alert titles and bodies with generic copy (*"An agent needs your attention"* / *"An agent session finished"* / *"An agent limit is running low"*) and pause Relay Live Activities, keeping project names and summaries off APNs entirely. Cloud machines that alert your phone themselves (section 3) follow it within a few minutes.
- **Alerts from Cloud Machines:** When your phone reads cloud sessions itself, the cloud machine sends the alerts, in the same way: encrypted for Android, readable by the relay and Apple on iPhone.
- **Direct Self-Hosted APNs:** Power users may supply their own Apple `.p8` key locally so the Mac delivers pushes directly to Apple APNs without using the Push Relay.

## 5. Crash Reports (iOS & Android, Off by Default)

If the app on your phone crashes, the report stays on the phone. At the next start the app asks what to do with it: send it, always send reports, or delete it. Nothing is sent before you answer. **Settings → Send crash reports** turns automatic sending on and off. The Mac app, the daemon and the `herdall` command have no crash reporting.

- **Where It Goes:** To Firebase Crashlytics, a service of Google. We use it without Google Analytics.
- **What It Contains:** The place in the code where the app stopped and what led there, the error with its message, the app version, the phone model, the system version, its language, the state of the phone such as free memory, storage and battery, and a random ID that Crashlytics makes for this installation. An error message comes from the system or a library and can contain the value that caused it. Herdall adds nothing of its own: no session, project or computer name, no pairing key, no push token, no log.
- **How Long It Is Kept:** Google keeps crash reports for 90 days and then starts to remove them.

## 6. App Store & Google Play Data Safety Summary

| Data Category | Purpose | Encrypted in Transit | Linked to Identity / Sold |
|---|---|---|---|
| Device Push Token (APNs / FCM) | Deliver agent alerts & Live Activities (App Functionality) | Yes (TLS 1.3 + E2EE on Android) | No — anonymous random device ID, never sold |
| Opaque E2EE Session Ciphertext | Forward real-time status off-LAN (App Functionality) | Yes (TLS 1.3 + AES-256-GCM) | No — unreadable by relay, not stored |
| Sealed Cloud Session State (Optional) | Show sessions that run on cloud machines (App Functionality) | Yes (TLS + AES-256-GCM) | No — kept up to 7 days, only if you turn cloud sessions on |
| Crash Reports with Crashlytics Installation ID (Optional) | Find and fix crashes (App Functionality) | Yes (TLS) | No — sent to Google Firebase only if you say yes, kept 90 days |
| Camera Frames (QR Scan) | Decode single-use pairing QR on-device | N/A — never leaves device | No — discarded immediately |
| Analytics, Ads, Contacts, Location | Not collected | N/A | None collected |

## 7. Device Permissions

- **Camera (iOS & Android):** Used strictly on-device to scan the pairing QR code displayed on your Mac. Never saved or transmitted.
- **Microphone & On-Device Speech Recognition (iOS & Android — Optional):** Requested only if you tap the microphone button to dictate a reason for denying, a note, a reply, or a screenshot caption. Recognition runs strictly **on-device** (`SFSpeechRecognizer.requiresOnDeviceRecognition = true` on iOS; `SpeechRecognizer.createOnDeviceSpeechRecognizer` on Android 12+); if offline speech models are unavailable, dictation fails closed and audio is never recorded, stored, or sent to any cloud server.
- **Local Network / Bonjour (`_herdall._tcp`):** Used strictly to discover and upgrade to direct local Wi-Fi streaming with your paired Mac.
- **Notifications:** Requested only after pairing to show attention, approval, error, completion, and low-limit alerts.
- **macOS Agent Configs:** Modified only when explicitly enabled; automatic backups are stored in `~/.herdall/backups`. If you turn on replies to open sessions, Herdall also adds a small plugin to Claude Code and Cline, and a part to its own OpenCode plugin. Claude Code installs its plugin with its own command, without a Herdall backup. All of that is removed when you turn replies off.

## 8. Sample Data

The iOS and Android apps offer **Try it with sample data**, backed entirely by static sample sessions bundled inside the app. Using it requires zero network access and collects no data.

## 9. Deleting Your Data & Revoking Access

- **Mobile:** Tap **Unpair this computer** in the settings of the iOS or Android app (or uninstall) to erase all pairing tokens and E2EE keys from Apple Keychain / Android Keystore immediately.
- **Revoke from Mac:** Open **Settings → Phones → Remove this phone** (or run `herdall devices revoke <id>`) to invalidate the device token, purge push tokens, and permanently block the device at the relay.
- **Cloud Sessions:** Run `herdall cloud off` on your computer to delete the sessions and phone entries at the relay and end the link everywhere. Removing the **Cloud** entry on a phone deletes only that phone's entries. If the phone is offline at that moment, it tries again whenever you open the app. If you delete the app instead, they stay until their 60 days are over.
- **Rotate Relay Room:** Click **Reset…** next to **New encryption key and room** in **Settings → Advanced** (or run `herdall relay rotate`) to generate a new room secret and orphan all prior remote credentials immediately.
- **Full Mac Removal:** Disable hooks via **Settings → Agents** (or `herdall uninstall-hooks`) and delete `~/.herdall`.

## 10. Contact

For privacy questions, deletion requests, or security disclosures, see `https://herdall.dev/support`, email `privacy@herdall.dev`, or open an issue at `https://github.com/Herdall-Dev/herdall-releases/issues`.
