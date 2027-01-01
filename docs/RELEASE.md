# Herdall Public Release Runbook

Step-by-step checklist for deploying Herdall's production infrastructure (`relay.herdall.dev`, `herdall.dev`) and publishing signed builds to macOS (Notarized DMG + Homebrew Cask), iOS App Store, and Google Play Store.

---

## 1. Deploy E2EE & Push Relay (`relay.herdall.dev`)

Prerequisites: Cloudflare Workers Paid plan (for SQLite Durable Objects + Rate Limit bindings) and `herdall.dev` zone on Cloudflare DNS.

1. Authenticate Wrangler:
   ```bash
   npx --prefix relay wrangler login
   ```
2. Add custom domain `relay.herdall.dev` (either via `routes` in `relay/wrangler.toml` or Cloudflare Dashboard → Workers & Pages → `herdall-relay` → Settings → Domains & Routes).
3. Configure Wrangler secrets (never commit these):
   ```bash
   # 32+ random bytes base64url for stateless HMAC push capability grants
   openssl rand -base64 36 | tr '+/' '-_' | tr -d '=' | \
     npx --prefix relay wrangler secret put RELAY_HMAC_KEY --config relay/wrangler.toml

   # Apple APNs Team ID, Key ID, and .p8 private key (escape newlines or paste verbatim)
   npx --prefix relay wrangler secret put APNS_TEAM_ID --config relay/wrangler.toml
   npx --prefix relay wrangler secret put APNS_KEY_ID --config relay/wrangler.toml
   npx --prefix relay wrangler secret put APNS_PRIVATE_KEY --config relay/wrangler.toml < AuthKey_XXXX.p8

   # Firebase Admin Service Account fields for E2EE Android FCM HTTP v1
   npx --prefix relay wrangler secret put FCM_PROJECT_ID --config relay/wrangler.toml
   npx --prefix relay wrangler secret put FCM_CLIENT_EMAIL --config relay/wrangler.toml
   npx --prefix relay wrangler secret put FCM_PRIVATE_KEY --config relay/wrangler.toml
   ```
4. Deploy Worker & verify health:
   ```bash
   npm --prefix relay test && npm --prefix relay run typecheck
   npx --prefix relay wrangler deploy --config relay/wrangler.toml
   curl -sSf https://relay.herdall.dev/health
   # Cloud boards (migration v2, class CloudBoard) are there when this prints 401, not 404 or 503
   curl -s -o /dev/null -w '%{http_code}\n' "https://relay.herdall.dev/v1/cloud/$(printf 'A%.0s' $(seq 43))/sessions"
   ```
   Deploy the relay before the apps and the daemon that need it. For the first release with cloud sessions, publish the Linux tarballs next: the setup script of a cloud environment installs the latest release.

---

## 2. Deploy Public Web & Compliance Site (`herdall.dev`)

The `site/` directory is a zero-dependency static site deployed on Cloudflare Workers Static Assets (`html_handling: "drop-trailing-slash"`, `not_found_handling: "404-page"`):
- `https://herdall.dev/` (Overview, interactive approval demo, install steps)
- `https://herdall.dev/agents` + `/agents/{claude-code,codex-cli,antigravity,gemini-cli,cursor,opencode,windsurf,cline}`
- `https://herdall.dev/compare`, `/features/baton-pass`, `/docs/linux-vps`, `/docs/cloud-sessions` (with the first release that has them), `/security`, `/changelog`
- `https://herdall.dev/privacy` (App Store & Play Store Privacy Policy URL)
- `https://herdall.dev/support` (App Store Support URL & FAQ)
- Crawl & GEO assets: `robots.txt`, `sitemap.xml`, `llms.txt`, `llms-full.txt`, `404.html`, `og-image.png`, `site.webmanifest`, and `site/_headers` (Strict CSP, HSTS, `Cache-Control`, `Referrer-Policy: strict-origin-when-cross-origin`)

Regenerate generated pages/sitemap (and icons/OG image if needed), then deploy:
Run the generator after every edit to `site/styles.css`, `site/app.js` or the page data. It writes the shared header and footer into all pages (hand-written ones too, between the `site-header` / `site-footer` comments) and puts a content hash in the CSS and JS addresses, so returning visitors never get new HTML with old styles. For a release, first update `VERSION`, `RELEASE_DATE` and `LASTMOD` in the script.

```bash
node scripts/generate-site-pages.mjs
npx --prefix relay wrangler deploy --config packaging/cloudflare/site-wrangler.jsonc
./scripts/ping-indexnow.sh
```
In Cloudflare Dashboard (`herdall.dev` zone):
- Ensure a **301 Single Redirect Rule** redirects `www.herdall.dev/*` → `https://herdall.dev/${1}` (prevents `www.` vs apex canonical split).
- Ensure **AI Crawl Control / Bots** allows `OAI-SearchBot`, `ChatGPT-User`, `PerplexityBot`, `Claude-SearchBot`, `Googlebot`, `Bingbot`, and `Applebot`, and enable **Crawler Hints**.

---

## 3. macOS (Apple Silicon) Signed & Notarized DMG + Homebrew Cask

1. Store Notary credentials once in your macOS Keychain:
   ```bash
   xcrun notarytool store-credentials "herdall-notary" \
     --apple-id "<APPLE_ID>" \
     --team-id "<TEAM_ID>" \
     --password "<APP_SPECIFIC_PASSWORD>"
   ```
2. Build, inside-out codesign (Hardened Runtime), notarize, and staple:
   ```bash
   UNIVERSAL=0 \
   HERDALL_VERSION=<version> \
   APPLE_DEVELOPER_ID="Developer ID Application: Your Name (<TEAM_ID>)" \
   APPLE_NOTARY_PROFILE="herdall-notary" \
   ./scripts/package-mac-dmg.sh
   ```
3. Verify Gatekeeper acceptance before upload:
   ```bash
   spctl --assess --type open --context context:primary-signature --verbose dist/Herdall-<version>.dmg
   ```
   The script also writes `dist/herdall-<version>-macos-aarch64.tar.gz` and its `.sha256`: the app's signed command, which `scripts/install-linux.sh` downloads on macOS machines in a cloud. Upload both to the same release.
4. Update `packaging/homebrew/herdall.rb` with the version and SHA-256 from `dist/Herdall-<version>.dmg.sha256` and publish to your Homebrew tap (`homebrew-tap/Casks/herdall.rb`).

---

## 4. iOS App Store / TestFlight (`dev.herdall.ios`)

1. Copy `mobile/iosApp/Config/Signing.xcconfig` to `mobile/iosApp/Config/LocalSigning.xcconfig` (gitignored) and set `DEVELOPMENT_TEAM = <TEAM_ID>`.
2. Confirm App Capabilities in Apple Developer Portal for `dev.herdall.ios`:
   - Push Notifications (Production APNs matches `APNS_KEY_ID` / `APNS_PRIVATE_KEY` on `relay.herdall.dev`)
   - Live Activities (`NSSupportsLiveActivities = YES`, `HerdallWidgetExtension`)
   - Local Network (`NSLocalNetworkUsageDescription`, Bonjour `_herdall._tcp`)
   - App Group `group.dev.herdall.ios` also for `dev.herdall.ios.notification-service` (it remembers limit alerts there)
3. Place the Firebase iOS config at `mobile/iosApp/Herdall/GoogleService-Info.plist` (gitignored). Without it the app is built without crash reports and shows no switch for them. Download it again at any time from the Firebase console (app `dev.herdall.ios`). The archive step uploads the app's dSYM to Firebase, because an iPhone crash without it does not show up: look for `Crash report symbols uploaded` in the build output.
4. Build Release archive & upload to App Store Connect:
   ```bash
   ./scripts/build-ios-archive.sh
   ```
   Open `dist/Herdall.xcarchive` in Xcode Organizer → **Distribute App → App Store Connect**.
5. **App Store Connect Metadata:**
   - **Privacy Policy URL:** `https://herdall.dev/privacy`
   - **Support URL:** `https://herdall.dev/support`
   - **App Review Demo Notes:** Tell Apple reviewers they can tap **Try it with sample data** on the first screen to explore all features (answering requests, results, handoff, limits) offline without pairing a computer.
   - **App Privacy Nutrition Label:** Data Not Linked to You → Device ID (anonymous random push token) for App Functionality only; Zero Tracking. From the first release with crash reports also Crash Data and Other Diagnostic Data, not linked, App Functionality (compare Firebase's current list for Crashlytics). A phone that shows cloud sessions itself also leaves this token, sealed, at the relay for up to 60 days. Check the label against `PRIVACY.md` before the first release with cloud sessions.

---

## 5. Android Google Play Store (`dev.herdall.android`)

1. Place your Firebase Android config at `mobile/androidApp/google-services.json` (gitignored; automatically picked up by `mobile/androidApp/build.gradle.kts` to activate E2EE FCM and crash reports). A release build with this file uploads its R8 mapping to Firebase, so build a release with the real one only.
2. Generate or reference your upload keystore and build signed R8-minified APK + Play Store AAB:
   ```bash
   export HERDALL_VERSION=<version>
   export HERDALL_ANDROID_VERSION_CODE=<next version code>
   export HERDALL_ANDROID_KEYSTORE_PATH=/path/to/herdall-release.jks
   export HERDALL_ANDROID_KEYSTORE_PASSWORD="..."
   export HERDALL_ANDROID_KEY_ALIAS="herdall"
   export HERDALL_ANDROID_KEY_PASSWORD="..."
   ./mobile/gradlew -p mobile :shared:testDebugUnitTest :androidApp:lintDebug :androidApp:assembleRelease :androidApp:bundleRelease
   ```
3. Real-device R8 QA checklist (before uploading `.aab` to Internal Testing):
   - Install signed `mobile/androidApp/build/outputs/apk/release/androidApp-release.apk` on a physical Android device
   - Verify QR scan, 2.5s LAN → 5G E2EE Relay failover, subagent folding, E2EE FCM background wake, and FCM Standby (no persistent FGS on 5G once FCM token synced)
4. **Signed APK for the site:** the home page and `/support` link to `Herdall-<ver>.apk` in the `Herdall-Dev/herdall-releases` release (the generator fills in `VERSION`). Upload it with its checksum **before** deploying the site, or the button leads to a 404:
   ```bash
   cp mobile/androidApp/build/outputs/apk/release/androidApp-release.apk dist/Herdall-<ver>.apk
   (cd dist && shasum -a 256 Herdall-<ver>.apk > Herdall-<ver>.apk.sha256)
   gh release upload v<ver> dist/Herdall-<ver>.apk dist/Herdall-<ver>.apk.sha256 -R Herdall-Dev/herdall-releases
   ```
   Check `versionName` with `aapt2 dump badging` first: a failed build leaves the previous APK in the output folder.
5. **Google Play Console Metadata:**
   - Upload `mobile/androidApp/build/outputs/bundle/release/androidApp-release.aab`
   - **Privacy Policy URL:** `https://herdall.dev/privacy`
   - **Data Safety Form:** Device or other IDs (FCM push token, App Functionality, encrypted in transit, not shared, user can delete via Unpair/Revoke). From the first release with crash reports also Crash logs and Diagnostics, optional, collected by Firebase Crashlytics. For cloud sessions the relay keeps the token sealed for up to 60 days; check the form against `PRIVACY.md` before the first release that has them.
   - **Background Alerts:** Delivered strictly via E2EE Firebase Cloud Messaging (`HerdallMessagingService`); zero foreground service permissions required.
