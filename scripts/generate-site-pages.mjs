#!/usr/bin/env node
// Generates Tier-1 and Tier-2 static HTML pages and sitemap.xml for herdall.dev.
// Zero runtime dependencies; outputs pure static HTML into site/ for Cloudflare Workers Static Assets.

import { createHash } from 'node:crypto';
import fs from 'node:fs';
import path from 'node:path';
import { fileURLToPath } from 'node:url';

const __dirname = path.dirname(fileURLToPath(import.meta.url));
const SITE_DIR = path.resolve(__dirname, '..', 'site');
const ORIGIN = 'https://herdall.dev';
const LASTMOD = '2026-12-22';
const VERSION = '0.8.2';
const RELEASE_DATE = '22 December 2026';
const BREW_COMMAND = 'brew install --cask herdall-dev/tap/herdall';

// Browsers keep these files for a day, so the address changes whenever the content does.
function assetUrl(file) {
  const hash = createHash('sha256').update(fs.readFileSync(path.join(SITE_DIR, file))).digest('hex');
  return `/${file}?v=${hash.slice(0, 10)}`;
}
const STYLES_URL = assetUrl('styles.css');
const SCRIPT_URL = assetUrl('app.js');

function esc(str) {
  return String(str)
    .replaceAll('&', '&amp;')
    .replaceAll('<', '&lt;')
    .replaceAll('>', '&gt;')
    .replaceAll('"', '&quot;');
}

function renderCopyButton(targetId, what) {
  return `<button type="button" class="copy-button" command="--copy" commandfor="${targetId}" aria-label="Copy ${esc(what)}"><span data-copy-label>Copy</span></button><span class="visually-hidden" role="status"></span>`;
}

// The header and footer live here only. Hand-written pages get them through syncChrome().
function renderHeader(navActive) {
  const links = [
    ['agents', '/agents', 'Agents'],
    ['guides', '/guides', 'Guides'],
    ['security', '/security', 'Security'],
    ['changelog', '/changelog', 'Changelog'],
  ]
    .map(
      ([key, href, label]) =>
        `        <a class="nav-wide" href="${href}"${navActive === key ? ' aria-current="page"' : ''}>${label}</a>`,
    )
    .join('\n');
  return `<header class="site-header wrap">
      <a href="/" class="brand"><img src="/favicon.svg" alt="" width="32" height="32">Herdall</a>
      <nav class="site-nav" aria-label="Main">
${links}
        <a href="https://github.com/Herdall-Dev/herdall">GitHub</a>
        <a class="nav-install" href="/#install">Install</a>
      </nav>
    </header>`;
}

function renderFooter() {
  return `<footer class="site-footer wrap">
      <span>Herdall ${VERSION}, ${RELEASE_DATE}. MIT licensed.</span>
      <nav class="footer-nav" aria-label="Footer">
        <a href="/agents">Agents</a>
        <a href="/compare">Compare</a>
        <a href="/guides">Guides</a>
        <a href="/security">Security</a>
        <a href="/changelog">Changelog</a>
        <a href="/privacy">Privacy</a>
        <a href="/support">Support</a>
        <a href="https://github.com/Herdall-Dev/herdall">Source on GitHub</a>
      </nav>
    </footer>`;
}

function renderClosing() {
  return `<div class="closing">
    <section class="wrap closing-inner" aria-labelledby="closing-heading">
      <div class="closing-row">
        <h2 id="closing-heading" class="display">Try it on the agent you have open.</h2>
        <div class="cmd cmd-long">
          <code id="closing-brew">${BREW_COMMAND}</code>
          ${renderCopyButton('closing-brew', 'the Homebrew command')}
        </div>
      </div>
      <p class="closing-note">Apple Silicon, macOS 14 or later. <a class="tap" href="/docs/linux-vps">Install on Linux</a></p>
    </section>
    ${renderFooter()}
  </div>`;
}

function renderCodeBlock(id, caption, code) {
  return `<figure class="code-figure">
        <div class="code-figure-head">
          <figcaption id="${id}-caption">${esc(caption)}</figcaption>
          ${renderCopyButton(`${id}-code`, caption)}
        </div>
        <pre role="region" aria-labelledby="${id}-caption" tabindex="0"><code id="${id}-code">${esc(code)}</code></pre>
      </figure>`;
}

function renderFaqSection(faqs, heading = 'Frequently Asked Questions') {
  const items = faqs
    .map(
      (f) => `        <details>
          <summary>${esc(f.q)}</summary>
          <div class="faq-body">
            <p>${f.aHtml || esc(f.a)}</p>
          </div>
        </details>`,
    )
    .join('\n');
  return `<section class="accordion" aria-labelledby="page-faq-heading">
        <h2 id="page-faq-heading">${esc(heading)}</h2>
${items}
      </section>`;
}

function renderPage({
  route,
  title,
  description,
  h1,
  lead,
  metaNote,
  navActive,
  breadcrumbs,
  bodyHtml,
  faqs = [],
  schemaType = 'TechArticle',
  datePublished = '2026-12-18',
  howTo = null,
  wide = false,
  mainHtml = '',
  related = [],
}) {
  const canonical = `${ORIGIN}${route}`;
  const breadcrumbItems = [
    { name: 'Home', url: `${ORIGIN}/` },
    ...breadcrumbs.map((b) => ({ name: b.name, url: `${ORIGIN}${b.route}` })),
  ];

  const graph = [
    {
      '@type': 'BreadcrumbList',
      itemListElement: breadcrumbItems.map((b, idx) => ({
        '@type': 'ListItem',
        position: idx + 1,
        name: b.name,
        item: b.url,
      })),
    },
    {
      '@type': schemaType,
      '@id': `${canonical}#article`,
      headline: h1,
      name: title,
      description,
      url: canonical,
      datePublished,
      dateModified: LASTMOD,
      author: { '@id': `${ORIGIN}/#organization` },
      publisher: { '@id': `${ORIGIN}/#organization` },
      about: { '@id': `${ORIGIN}/#software` },
      isPartOf: { '@id': `${ORIGIN}/#website` },
    },
  ];

  if (howTo && Array.isArray(howTo.steps) && howTo.steps.length > 0) {
    graph.push({
      '@type': 'HowTo',
      name: howTo.name,
      ...(howTo.totalTime ? { totalTime: howTo.totalTime } : {}),
      step: howTo.steps.map((s, idx) => ({
        '@type': 'HowToStep',
        position: idx + 1,
        name: s.name,
        text: s.text,
      })),
    });
  }

  if (faqs.length > 0) {
    graph.push({
      '@type': 'FAQPage',
      mainEntity: faqs.map((f) => ({
        '@type': 'Question',
        name: f.q,
        acceptedAnswer: { '@type': 'Answer', text: f.a },
      })),
    });
  }

  const ldJson = JSON.stringify({ '@context': 'https://schema.org', '@graph': graph }, null, 2)
    .split('\n')
    .map((line) => `  ${line}`)
    .join('\n');

  const breadcrumbHtml = breadcrumbItems
    .map((b, idx) =>
      idx === breadcrumbItems.length - 1
        ? `          <li aria-current="page">${esc(b.name)}</li>`
        : `          <li><a href="${b.url.replace(ORIGIN, '') || '/'}">${esc(b.name)}</a></li>`,
    )
    .join('\n');

  const relatedHtml =
    related.length > 0
      ? `<section aria-labelledby="related-heading">
        <h2 id="related-heading">Related guides</h2>
        <ul class="related-links">
${related.map((r) => `          <li><a href="${r.href}">${esc(r.label)}</a></li>`).join('\n')}
        </ul>
      </section>`
      : '';

  const main =
    mainHtml ||
    `<article class="wrap page">
      <div class="prose${wide ? ' prose-wide' : ''}">
      <nav class="breadcrumbs" aria-label="Breadcrumb">
        <ol>
${breadcrumbHtml}
        </ol>
      </nav>

      <h1 id="main-content" tabindex="-1">${esc(h1)}</h1>
      ${lead ? `<p class="page-lead">${lead}</p>` : ''}
      ${metaNote ? `<p class="meta-note">${metaNote}</p>` : ''}

      ${bodyHtml}
      ${faqs.length > 0 ? renderFaqSection(faqs) : ''}
      ${relatedHtml}
      </div>
    </article>`;

  return `<!DOCTYPE html>
<html lang="en">
<head>
  <meta charset="utf-8">
  <meta name="viewport" content="width=device-width, initial-scale=1.0">
  <meta name="color-scheme" content="light">
  <meta name="theme-color" content="#e4eae7">
  <meta name="apple-itunes-app" content="app-id=6845359298">
  <title>${esc(title)}</title>
  <meta name="description" content="${esc(description)}">
  <link rel="canonical" href="${canonical}">
  <meta property="og:type" content="article">
  <meta property="og:site_name" content="Herdall">
  <meta property="og:title" content="${esc(title)}">
  <meta property="og:description" content="${esc(description)}">
  <meta property="og:url" content="${canonical}">
  <meta property="og:image" content="${ORIGIN}/og-image.png">
  <meta property="og:image:width" content="1200">
  <meta property="og:image:height" content="630">
  <meta name="twitter:card" content="summary_large_image">
  <meta name="twitter:title" content="${esc(title)}">
  <meta name="twitter:description" content="${esc(description)}">
  <meta name="twitter:image" content="${ORIGIN}/og-image.png">
  <link rel="icon" type="image/svg+xml" href="/favicon.svg">
  <link rel="icon" type="image/png" sizes="48x48" href="/favicon-48x48.png">
  <link rel="apple-touch-icon" sizes="180x180" href="/apple-touch-icon.png">
  <link rel="manifest" href="/site.webmanifest">
  <link rel="preload" as="font" type="font/woff2" href="/fonts/schibsted-grotesk.woff2" crossorigin>
  <link rel="stylesheet" href="${STYLES_URL}">
  <script src="${SCRIPT_URL}" defer></script>
  <script type="application/ld+json">
${ldJson}
  </script>
</head>
<body>
  <a href="#main-content" class="skip-link visually-hidden">Skip to main content</a>

    ${renderHeader(navActive)}

  <main>
    ${main}
  </main>

  ${renderClosing()}
</body>
</html>
`;
}

// ---------- PAGE DEFINITIONS ----------

const AGENT_DEFINITIONS = [
  {
    slug: 'claude-code',
    name: 'Claude Code & Desktop',
    shortName: 'Claude Code',
    title: 'Monitor & Remotely Approve Claude Code from iPhone Dynamic Island & Android | Herdall',
    description:
      'Track Claude Code 5h burst, 7d weekly & spend limits, PR chips, worktree groups, StopFailure/Interrupt alerts, and opt-in renewable PermissionRequest approvals on iPhone, Android, macOS & Linux.',
    h1: 'Claude Code Mission Control & Mobile Companion',
    lead: 'Herdall connects to Claude Code via version-gated passive hooks and statusLine telemetry — giving you live 5-hour burst, 7-day weekly, and spend runways, PR review chips, git worktree grouping, opt-in renewable remote approvals, and 1-tap Baton Pass handoffs to Codex CLI or Gemini CLI.',
    hookSummary: 'Version-gated Claude hooks (2.1.0 baseline + TaskCreated/TaskCompleted, StopFailure, Interrupt), statusLine projection, optional PermissionRequest / Elicitation gate, and herdall channel Post-It bridge.',
    highlights: [
      ['Renewable PermissionRequest Gate (Opt-In)', 'Off by default. Authorize a specific paired phone on your host to inspect diffs, extend leases up to 9 minutes (+60s per tap), guard High-Risk commands with 2-step confirmation, or answer on your terminal and watch the mobile gate auto-cancel.'],
      ['5h Burst, 7d Weekly & Spend Runways', 'See rolling 5-hour limits, 7-day weekly usage, and daily/weekly/monthly spend bars alongside quota_auto_resume notices before you hit a wall.'],
      ['PR Chips, Line Totals & Worktree Grouping', 'View open PR/MR numbers and review states (PR URLs stay strictly LAN-only), live +added / -removed line totals, agent session titles, and parallel worktrees folded under their main repository root.'],
      ['StopFailure & Interrupt Awareness', 'Cleanly distinguishes API failures (StopFailure) from manual Esc cancellations (Interrupt) so you never get false error alarms when you cancel a turn yourself.'],
      ['1-Tap Baton Pass v2 Handoff', 'At 90%+ burst usage, package your persistent session goal, multi-turn arc, active plan, milestones, and Git state locally and hand off straight into Codex CLI or Gemini CLI.'],
      ['Live Agent Post-It Steering', 'Send non-blocking redirect notes or Pause Turn signals from your phone via herdall channel and herdall mcp.'],
    ],
    setupCode: `brew install --cask herdall-dev/tap/herdall
herdall setup --pair

# Optional: enable Claude Code Channels bridge for live Post-It steering
herdall channel`,
    faqs: [
      {
        q: 'Does Herdall break older Claude Code settings.json files with unknown hooks?',
        a: 'No. Herdall probes your installed Claude Code version and persists it in ~/.herdall/claude_version. Version-gated events (StopFailure on 2.1.78+, TaskCreated/TaskCompleted on 2.1.84+, Interrupt on 2.1.335+) are only registered when your Claude Code version supports them, preventing older versions from disabling all hooks.',
      },
      {
        q: 'What happens if I answer a Claude Code permission prompt in my terminal instead of my phone?',
        a: 'Herdall automatically cancels the pending mobile gate as answered_on_host when the matching tool completion or turn boundary arrives, keeping your phone and terminal synchronized.',
      },
      {
        q: 'How long can a remote Claude Code approval wait before timing out?',
        a: 'On lease-capable Claude Code installs, Herdall starts a renewable gate lease and lets you tap More Time (+60 seconds per tap) up to 9 minutes (540 seconds) while keeping the terminal dialog live and fail-open.',
      },
    ],
  },
  {
    slug: 'codex-cli',
    name: 'Codex CLI',
    shortName: 'Codex CLI',
    title: 'Codex CLI Mission Control, Usage Runway & Mobile Companion | Herdall',
    description:
      'Monitor OpenAI Codex CLI sessions on macOS, Linux VPS, iPhone Dynamic Island, and Android. Track live phases, context windows, and receive 1-tap Baton Pass handoffs from Claude Code.',
    h1: 'Codex CLI Mission Control & Mobile Alerts',
    lead: 'Herdall passively observes local and remote Linux VPS Codex CLI sessions, streams live Read/Edit/Build/Done phases to your macOS Menu Bar and phone over end-to-end encryption, and makes Codex CLI a first-class 1-tap Baton Pass handoff target when Claude Code approaches its 5-hour cap.',
    hookSummary: 'Local fail-open (<50ms) Codex CLI lifecycle observer with persistent goal locking, file preview, Safety Radar diagnostics, and Read-Only Plan Mode handoff launcher.',
    highlights: [
      ['Primary Baton Pass v2 Destination', 'When Claude Code approaches its 5-hour burst limit, Herdall packages your goal, multi-turn arc, active plan, milestones, and Git state into a secret-redacted brief and opens Codex CLI in Read-Only Plan Mode or copies the handoff brief locally.'],
      ['iPhone Dynamic Island & Android Live Updates', 'Track elapsed run time, active repository/branch, touched files, and completion summaries without babysitting your terminal.'],
      ['Cross-Agent File Collision Radar', 'Running Codex CLI and Claude Code in the same repository? Herdall warns you immediately if two agents edit overlapping files (while isolating separate git worktrees cleanly).'],
      ['Headless Linux / VPS Support', 'Run Codex CLI on remote Ubuntu/Debian servers and monitor runs on 5G with zero open inbound ports via herdall setup --profile vps --pair.'],
    ],
    setupCode: `brew install --cask herdall-dev/tap/herdall
herdall setup --pair

# Hand off an active Claude Code session directly into Codex CLI
herdall handoff --copy`,
    faqs: [
      {
        q: 'Can I hand off a mid-refactor Claude Code session directly to Codex CLI?',
        a: 'Yes. Herdall Baton Pass v2 packages your locked session goal, up to 4 substantive prompts, active plan file, checklist progress, last outcome, Safety Radar diagnostics, and clean Git status locally so Codex CLI resumes with full context and zero leaked secrets.',
      },
      {
        q: 'Does Herdall modify Codex CLI prompts or upload my code?',
        a: 'No. Herdall hooks fail open under 50ms, strip API keys and tokens locally, and stream encrypted status metadata directly over LAN TLS 1.3 or an end-to-end encrypted (P-256 ECDH + AES-256-GCM) 5G relay.',
      },
    ],
  },
  {
    slug: 'antigravity',
    name: 'Google Antigravity',
    shortName: 'Antigravity',
    title: 'Google Antigravity Mission Control, Subagent Trees & Mobile Companion | Herdall',
    description:
      'Monitor Google Antigravity autonomous runs, folded subagent hierarchies, live plan_steps checklists, Dual-Anchor Markdown outcome cards, and passive PreToolUse waits on macOS, iPhone & Android.',
    h1: 'Google Antigravity Mission Control & Subagent Folding',
    lead: 'Herdall provides first-class passive telemetry for Google Antigravity — automatically folding child subagents beneath their delegating parent session, extracting Dual-Anchor Markdown outcomes with closing-question strips, and enriching native confirmation waits without ever overriding sandbox protections.',
    hookSummary: 'Strictly passive PreToolUse pass-through (never overrides native sandbox prompts), OS-ancestor (pid, start_time) subagent folding, live plan_steps checklist, and compact transcript outcome extraction.',
    highlights: [
      ['OS-Ancestor Subagent Folding', 'Automatically groups parallel Antigravity subagents and grandchildren under their parent mission card with zero extra process spawning — eliminating notification spam.'],
      ['Dual-Anchor Outcome Cards', 'Extracts the terminal response on clean Stop turns into a glanceable plain-text lead plus an optional non-blocking closing-question strip, while preserving full secret-redacted Markdown on expand.'],
      ['Unified Live Mission Checklist', 'Streams live plan_steps progress and active plan file paths directly to macOS, iPhone, and Android — tap any plan chip to preview the Markdown file or offline HTML prototype safely.'],
      ['Respects Native Antigravity Sandbox Controls', 'Herdall keeps Antigravity PreToolUse strictly neutral pass-through so native out-of-workspace and sandbox-escape prompts always remain enforced.'],
    ],
    setupCode: `brew install --cask herdall-dev/tap/herdall
herdall setup --pair`,
    faqs: [
      {
        q: 'Why does Herdall keep Antigravity PreToolUse strictly passive?',
        a: 'Antigravity enforces strict local sandbox-escape and out-of-workspace approval boundaries. Herdall installs a neutral pass-through PreToolUse observer to display the exact pending tool, command, or file path on your phone without ever bypassing Antigravity native security prompts.',
      },
      {
        q: 'How does Herdall show Antigravity subagents without flooding my phone?',
        a: 'Herdall traces OS ancestor process lineage to fold spawned child sessions atomically beneath their active parent mission, showing a clean subagent counter and expandable drawer.',
      },
    ],
  },
  {
    slug: 'gemini-cli',
    name: 'Gemini CLI',
    shortName: 'Gemini CLI',
    title: 'Gemini CLI Mission Control & Mobile Companion | Herdall',
    description:
      'Track Google Gemini CLI coding sessions on macOS, Linux VPS, iPhone Dynamic Island, and Android. Get completion alerts, file previews, and 1-tap Baton Pass handoffs.',
    h1: 'Gemini CLI Mission Control & Mobile Notifications',
    lead: 'Monitor long-running Google Gemini CLI refactors, test runs, and multi-file edits from your macOS Menu Bar, iPhone Dynamic Island, or Android phone — and use Gemini CLI as a fast backup agent via Baton Pass v2.',
    hookSummary: 'Fail-open (<50ms) local hooks capturing session phases, touched files, live checklists, and completion summaries across macOS and Linux hosts.',
    highlights: [
      ['Zero-Babysitting Long Runs', 'Step away from your desk while Gemini CLI runs workspace test suites or refactors; receive instant encrypted push alerts on completion, errors, or waiting states.'],
      ['Baton Pass v2 Backup Target', 'Switch smoothly from a quota-capped Claude Code or Codex CLI session into Gemini CLI with persistent session goal, active plan, and Git status intact.'],
      ['Hardened File & Diff Preview', 'Inspect touched files, Markdown plans, and diffs from your phone with O_NOFOLLOW containment, secret redaction, and 96 KiB safety caps.'],
    ],
    setupCode: `brew install --cask herdall-dev/tap/herdall
herdall setup --pair`,
    faqs: [
      {
        q: 'Can I monitor Gemini CLI running on both my MacBook and a Linux VPS?',
        a: 'Yes. Herdall supports multi-host mobile fleets, letting one iPhone or Android device switch cleanly between your Mac and headless Linux servers over E2EE Relay.',
      },
    ],
  },
  {
    slug: 'cursor',
    name: 'Cursor / Grok Build',
    shortName: 'Cursor / Grok Build',
    title: 'Cursor & Grok Build Mobile Monitor and Safety Radar | Herdall',
    description:
      'Monitor Cursor and Grok Build coding agent loops on macOS Menu Bar, iPhone Dynamic Island, and Android. Prevent file collisions across parallel agents and teleport straight back with Cmd+Shift+H.',
    h1: 'Cursor & Grok Build Mission Control',
    lead: 'Track autonomous Cursor and Grok Build agent loops alongside terminal CLIs like Claude Code and Codex CLI — with cross-agent File Collision Radar, live mobile notifications, and Cmd+Shift+H Deep Session Teleport right back into Cursor.',
    hookSummary: 'Passive hook observer + Deep Session Teleport (Cmd+Shift+H) straight to Cursor IDE windows + Cross-Agent Safety Radar.',
    highlights: [
      ['Deep Session Teleport (Cmd+Shift+H)', 'Press Cmd+Shift+H anywhere on macOS to jump straight back to the waiting Cursor window, tmux pane, Ghostty, WezTerm, Kitty, VS Code, or Zed session.'],
      ['Cross-Agent File Collision Radar', 'Running Cursor alongside Claude Code or Codex CLI in the same repo? Herdall alerts you when two harnesses touch the same file simultaneously.'],
      ['Mobile Diff & Offline HTML Previews', 'Review UI prototypes and diffs directly from your phone in a sandboxed offline WebView with JavaScript disabled by default.'],
    ],
    setupCode: `brew install --cask herdall-dev/tap/herdall
herdall setup --pair`,
    faqs: [
      {
        q: 'Does Herdall work when I run Cursor and terminal coding agents together?',
        a: 'Yes. Herdall normalizes all 9+ coding harnesses into one unified timeline grouped by repository root, flagging file collisions, fix loops, and context rot across tools.',
      },
    ],
  },
  {
    slug: 'opencode',
    name: 'OpenCode',
    shortName: 'OpenCode',
    title: 'OpenCode Mission Control & Mobile Companion | Herdall',
    description:
      'Pair open-source OpenCode terminal runs with Herdall for macOS Menu Bar status, iPhone Dynamic Island Live Activities, Android 16 Live Updates, and end-to-end encrypted 5G sync.',
    h1: 'OpenCode Mission Control & Mobile Companion',
    lead: 'Bring native macOS Menu Bar visibility, iPhone Dynamic Island Live Activities, and end-to-end encrypted Android push notifications to OpenCode — completely local-first and MIT open source.',
    hookSummary: 'Passive local event collector (<50ms fail-open) with repository grouping, file previews, and multi-host macOS + Linux VPS streaming.',
    highlights: [
      ['End-to-End Open-Source Stack', 'Pair OpenCode with Herdall’s MIT-licensed Rust daemon and self-hostable Cloudflare Workers E2EE relay for zero vendor lock-in.'],
      ['Linux VPS + Mac Multi-Host Fleet', 'Run OpenCode on remote Linux machines over SSH and track progress from your phone without opening inbound firewall ports.'],
      ['Safety Radar & Catch-Up Digests', 'Spot repetitive fix loops, tool stalls, and context rot early, and read concise While You Were Away digests when returning to your desk.'],
    ],
    setupCode: `brew install --cask herdall-dev/tap/herdall
herdall setup --pair`,
    faqs: [
      {
        q: 'Can I self-host the entire Herdall + OpenCode pipeline?',
        a: 'Yes. Both Herdall’s local daemon and its Cloudflare Workers Durable Objects E2EE relay are MIT open source. Point your host to your own relay with herdall relay url https://your-relay.example.',
      },
    ],
  },
  {
    slug: 'windsurf',
    name: 'Windsurf',
    shortName: 'Windsurf',
    title: 'Windsurf Coding Agent Monitor & Mobile Alerts | Herdall',
    description:
      'Monitor Windsurf Cascade agent runs from macOS Menu Bar, iPhone Dynamic Island, and Android with end-to-end encrypted sync, file collision alerts, and offline diff previews.',
    h1: 'Windsurf Mission Control & Mobile Alerts',
    lead: 'Keep an eye on long-running Windsurf coding sessions while away from your desk — with glanceable Read/Edit/Build/Done phases, file & plan previews, and encrypted push notifications.',
    hookSummary: 'Local-first passive telemetry hooks with secret redaction, automatic config backups, and unified multi-agent timeline.',
    highlights: [
      ['Unified Multi-Agent Dashboard', 'Monitor Windsurf right alongside Claude Code, Codex CLI, Antigravity, or Cline in one repository-grouped view.'],
      ['End-to-End Encrypted Mobile Streaming', 'Direct certificate-pinned TLS 1.3 on Wi-Fi/Tailscale with automatic 2.5s failover to AES-256-GCM E2EE on 5G.'],
      ['Instant Diff & Plan Inspection', 'Tap touched files or Markdown plans on iPhone or Android to verify agent progress before returning to your IDE.'],
    ],
    setupCode: `brew install --cask herdall-dev/tap/herdall
herdall setup --pair`,
    faqs: [
      {
        q: 'Does Herdall slow down Windsurf or send code to external servers?',
        a: 'No. Passive hooks execute under 50ms fail-open over a local Unix Domain Socket and never upload source code or secrets.',
      },
    ],
  },
  {
    slug: 'cline',
    name: 'Cline',
    shortName: 'Cline',
    title: 'Cline Autonomous Agent Monitor & Mobile Companion | Herdall',
    description:
      'Track Cline autonomous coding tasks on macOS, iPhone Dynamic Island, and Android. Get encrypted attention alerts, fix-loop warnings, and file previews with zero accounts.',
    h1: 'Cline Mission Control & Mobile Companion',
    lead: 'Follow multi-step Cline tasks from anywhere with real-time progress timers, phase strips, Fix-Loop & Context-Rot Safety Radar alerts, and push notifications.',
    hookSummary: 'Passive local hook collector capturing task milestones, touched files, and completion summaries without mutating prompts.',
    highlights: [
      ['Proactive Fix-Loop & Stall Alerts', 'Get notified immediately when an autonomous Cline loop stalls or repeats failing edits so you can intervene before burning tokens.'],
      ['While You Were Away Digests', 'Return to your Mac or pick up your phone to see concise, secret-redacted outcome cards and touched file lists.'],
      ['Zero Accounts, MIT Open Source', 'Pair in seconds with a single-use QR code; revoke access anytime from your host.'],
    ],
    setupCode: `brew install --cask herdall-dev/tap/herdall
herdall setup --pair`,
    faqs: [
      {
        q: 'Can I pair Cline sessions with Baton Pass handoffs to CLI agents?',
        a: 'Yes. Herdall tracks persistent session goals, active plans, and Git state uniformly across all 9+ agents so you can hand off cleanly whenever needed.',
      },
    ],
  },
];

// What each agent's hooks allow. `true` marks full support; keep in step with src/gate.rs, src/usage.rs and src/handoff.rs.
const AGENT_SUPPORT = [
  { name: 'Claude Code', slug: 'claude-code', files: ['~/.claude/settings.json'], cells: [['5-hour, weekly, spend', true], ['Yes', true], ['Brief, or launch read-only', true], ['Yes', true]] },
  { name: 'Codex CLI', slug: 'codex-cli', files: ['~/.codex/hooks.json'], cells: [['5-hour, weekly, spend', true], ['Yes', true], ['Brief, or launch read-only', true], ['Yes', true]] },
  { name: 'Antigravity', slug: 'antigravity', files: ['~/.gemini/config/hooks.json', '~/.gemini/antigravity-cli/settings.json'], cells: [['5-hour, weekly', true], ['Yes', true], ['Brief only', false], ['View only', false]] },
  { name: 'Gemini CLI', slug: 'gemini-cli', files: ['~/.gemini/settings.json'], cells: [['When it hits one', false], ['No', false], ['Brief, or launch read-only', true], ['Yes, may ask again', true]] },
  { name: 'OpenCode', slug: 'opencode', files: ['~/.config/opencode/plugins/herdall.js'], cells: [['When it hits one', false], ['Yes, or tokens only', false], ['Brief only', false], ['Yes, either place', true]] },
  { name: 'Cursor', slug: 'cursor', files: ['~/.cursor/hooks.json'], cells: [['Sometimes, at the end', false], ['No', false], ['Brief only', false], ['Yes, may ask again', true]] },
  { name: 'Grok Build', slug: 'cursor', files: ['~/.grok/hooks/herdall.json'], cells: [['When it hits one', false], ['No', false], ['Brief only', false], ['Yes, may ask again', true]] },
  { name: 'Cline', slug: 'cline', files: ['~/.cline/hooks', '~/Documents/Cline/Hooks'], cells: [['When it hits one, CLI only', false], ['No', false], ['Brief only', false], ['View only', false]] },
  { name: 'Windsurf', slug: 'windsurf', files: ['~/.codeium/windsurf/hooks.json'], cells: [['No', false], ['No', false], ['Brief only', false], ['View only', false]] },
];

const AGENT_NOTES = [
  ['Codex', 'Codex skips new hooks until you trust them. Type <code>/hooks</code> once and trust Herdall’s.'],
  ['Gemini CLI', 'If you allow something in Herdall, Gemini may still ask in the terminal. Deny blocks the tool. In a folder Gemini doesn’t trust, its hooks stay silent.'],
  ['Cursor and Grok Build', 'Allow means “not blocked”. They may still run their own check. Deny blocks the tool.'],
  ['Windsurf', 'Works with the older Cascade agent only.'],
  ['Your own scripts', 'Any loop can report progress: <code>herdall run start nightly --total 20</code>'],
];

function renderAgentsMain() {
  const rows = AGENT_SUPPORT.map(
    (a) => `            <tr>
              <th scope="row"><a href="/agents/${a.slug}">${a.name}</a>${a.files.map((f) => `<code>${f}</code>`).join('')}</th>
              ${a.cells.map(([text, full]) => `<td${full ? ' class="yes"' : ''}>${text}</td>`).join('')}
            </tr>`,
  ).join('\n');
  const notes = AGENT_NOTES.map(
    ([name, html]) => `        <div class="row">
          <h3 class="row-head">${name}</h3>
          <div class="row-body"><p>${html}</p></div>
        </div>`,
  ).join('\n');
  return `<div class="wrap agents-head split split-end">
      <h1 id="main-content" class="agents-title" tabindex="-1">What works with your agent.</h1>
      <p class="muted col-narrow">Herdall shows runs from all nine. The rest depends on what each agent lets a hook do, so here’s exactly what you get. The <a href="https://github.com/Herdall-Dev/herdall/tree/main/src/adapters">adapter for each agent</a> is on GitHub.</p>
    </div>
    <section class="wrap" aria-label="Support by agent">
      <div class="scroll-x" role="region" aria-label="Support table" tabindex="0">
        <table class="agents-table">
          <thead><tr><th scope="col">Agent</th><th scope="col">Live limits</th><th scope="col">Context use</th><th scope="col">Hand-off</th><th scope="col">Answer from Herdall</th></tr></thead>
          <tbody>
${rows}
          </tbody>
        </table>
      </div>
    </section>
    <section class="wrap section">
      <h2 class="display">Good to know before you start.</h2>
      <div class="rows">
${notes}
      </div>
    </section>`;
}

const PAGES = [
  // 1. /compare (Tier 1 GEO Goldmine)
  {
    route: '/compare',
    title: 'Herdall vs Agentfy, ClaudeWatch, Claude Remote Control & Alternatives | Comparison',
    description:
      'Factual comparison of Herdall v0.8.2 vs Claude Code Remote Control (/remote-control), Agentfy, ClaudeWatch (claude-island), AI Watchman / CC Monitor, agentproto, Mac notch apps, DIY ntfy/Telegram hooks, and tmux + SSH.',
    h1: 'Herdall vs Coding Agent Monitoring Alternatives',
    metaNote: 'Updated December 22, 2026 · Comparing Herdall v0.8.2 across multi-agent support, mobile E2EE, Baton Pass handoffs, and Linux VPS coverage',
    lead: '<strong>Direct answer:</strong> Use Anthropic’s <code>/remote-control</code> if you only ever run Claude Code and are comfortable routing sessions through Anthropic’s cloud. Use <strong>Herdall</strong> if you run multiple coding agents (Claude Code, Codex CLI, Antigravity, Gemini CLI, Cursor, OpenCode, Windsurf, Cline), want end-to-end encryption with zero accounts, need native iPhone Dynamic Island, Home Widgets &amp; Android 16 Live Updates, monitor headless Linux VPS hosts, or want 1-tap Baton Pass quota handoffs.',
    navActive: 'compare',
    breadcrumbs: [{ name: 'Compare', route: '/compare' }],
    wide: true,
    bodyHtml: `
      <h2>Side-by-Side Feature Matrix</h2>
      <div class="table-wrap">
        <table>
          <caption>Comparison of coding agent monitoring and remote approval tools (December 2026)</caption>
          <thead>
            <tr>
              <th scope="col">Capability</th>
              <th scope="col">Herdall (v0.8.2)</th>
              <th scope="col">Claude <code>/remote-control</code></th>
              <th scope="col">Mac Notch Apps (Claude Island / Vibe Island)</th>
              <th scope="col">DIY <code>ntfy.sh</code> / Telegram Hooks</th>
              <th scope="col"><code>tmux</code> + SSH / Tailscale</th>
            </tr>
          </thead>
          <tbody>
            <tr>
              <td><strong>Multi-Agent Support</strong></td>
              <td><span class="badge-yes">9+ harnesses</span><br>Claude, Codex, Antigravity, Gemini, Cursor, OpenCode, Windsurf, Cline, ACP</td>
              <td><span class="badge-no">Claude only</span></td>
              <td><span class="badge-partial">1–2 agents</span></td>
              <td><span class="badge-partial">Manual per script</span></td>
              <td><span class="badge-yes">Any CLI</span> (raw text only)</td>
            </tr>
            <tr>
              <td><strong>iPhone Dynamic Island &amp; Android 16 Live Updates</strong></td>
              <td><span class="badge-yes">Native iOS + Android</span><br>Live Activities + Home Widgets</td>
              <td><span class="badge-partial">Claude app push</span></td>
              <td><span class="badge-no">macOS desktop only</span></td>
              <td><span class="badge-no">Basic chat alerts</span></td>
              <td><span class="badge-no">None</span></td>
            </tr>
            <tr>
              <td><strong>E2EE &amp; 0 Accounts</strong></td>
              <td><span class="badge-yes">P-256 ECDH + AES-256-GCM</span><br>0 accounts, LAN TLS 1.3 first</td>
              <td><span class="badge-no">Anthropic account &amp; cloud</span></td>
              <td><span class="badge-yes">Local Mac only</span></td>
              <td><span class="badge-no">Plaintext to 3rd-party broker</span></td>
              <td><span class="badge-yes">SSH encrypted</span></td>
            </tr>
            <tr>
              <td><strong>5h / 7d Quota Handoff (Baton Pass)</strong></td>
              <td><span class="badge-yes">1-Tap Baton Pass v2</span><br>Redacted brief + Plan Mode launch</td>
              <td><span class="badge-no">None</span></td>
              <td><span class="badge-no">Display only</span></td>
              <td><span class="badge-no">None</span></td>
              <td><span class="badge-no">Manual copy-paste</span></td>
            </tr>
            <tr>
              <td><strong>Opt-In Remote Tool Approvals</strong></td>
              <td><span class="badge-yes">Renewable up to 9m</span><br>Claude &amp; Codex leases, OpenCode cancel, diff guard</td>
              <td><span class="badge-yes">Native approve/deny</span></td>
              <td><span class="badge-partial">Mac desk only</span></td>
              <td><span class="badge-partial">Basic buttons, no diff guard</span></td>
              <td><span class="badge-partial">Typing in phone terminal</span></td>
            </tr>
            <tr>
              <td><strong>Headless Linux / VPS Fleet</strong></td>
              <td><span class="badge-yes">Zero open inbound ports</span><br><code>systemd --user</code> + E2EE Relay</td>
              <td><span class="badge-partial">Per-session CLI flag</span></td>
              <td><span class="badge-no">macOS only</span></td>
              <td><span class="badge-yes">Outbound curl</span></td>
              <td><span class="badge-partial">Needs SSH / VPN</span></td>
            </tr>
            <tr>
              <td><strong>Self-Hostable &amp; Open Source</strong></td>
              <td><span class="badge-yes">MIT + Open Cloudflare Relay</span></td>
              <td><span class="badge-no">Proprietary</span></td>
              <td><span class="badge-partial">Varies</span></td>
              <td><span class="badge-yes">DIY scripts</span></td>
              <td><span class="badge-yes">Open source</span></td>
            </tr>
          </tbody>
        </table>
      </div>

      <h2>Herdall vs Mobile Companion &amp; Handoff Tools</h2>
      <p>Developers searching for iPhone Dynamic Island coding-agent monitors or automated Claude-to-Codex handoffs often encounter several focused tools. Here is a factual comparison of how each approach differs:</p>
      <div class="table-wrap">
        <table>
          <caption>Comparison against mobile companion utilities and session handoff tools (December 2026)</caption>
          <thead>
            <tr>
              <th scope="col">Capability</th>
              <th scope="col">Herdall (v0.8.2)</th>
              <th scope="col">Agentfy</th>
              <th scope="col">ClaudeWatch (<code>claude-island</code>)</th>
              <th scope="col">AI Watchman / CC Monitor</th>
              <th scope="col"><code>agentproto</code> / DIY Scripts</th>
            </tr>
          </thead>
          <tbody>
            <tr>
              <td><strong>Multi-Agent Scope</strong></td>
              <td><span class="badge-yes">9+ harnesses</span><br>Claude, Codex, Antigravity, Gemini, Cursor, OpenCode, Windsurf, Cline, ACP</td>
              <td><span class="badge-partial">Focused CLI agents</span></td>
              <td><span class="badge-no">Claude Code focused</span></td>
              <td><span class="badge-partial">Claude / Codex focused</span></td>
              <td><span class="badge-partial">Protocol / script dependent</span></td>
            </tr>
            <tr>
              <td><strong>Transport &amp; Privacy</strong></td>
              <td><span class="badge-yes">Direct LAN TLS 1.3 + 5G E2EE</span><br>1-RTT P-256 ECDH / AES-256-GCM, 0 accounts</td>
              <td><span class="badge-partial">Hosted notification bridge</span></td>
              <td><span class="badge-partial">GitHub Gist polling</span><br>via local launchd</td>
              <td><span class="badge-partial">App / helper sync</span></td>
              <td><span class="badge-yes">Local CLI only</span></td>
            </tr>
            <tr>
              <td><strong>Mobile Platforms</strong></td>
              <td><span class="badge-yes">iOS + Android</span><br>Dynamic Island, Home Widgets, Android 16 Live Updates, EN/TR UI</td>
              <td><span class="badge-partial">Mobile alerts / iOS Live Activities</span></td>
              <td><span class="badge-no">iOS Dynamic Island only</span></td>
              <td><span class="badge-no">iOS focused</span></td>
              <td><span class="badge-no">CLI only</span></td>
            </tr>
            <tr>
              <td><strong>Remote Approvals &amp; Reply</strong></td>
              <td><span class="badge-yes">Opt-in renewable leases</span><br>Claude &amp; Codex, OpenCode cancel, Decision Inbox swipe-to-defer, zero-TCC idle CLI reply</td>
              <td><span class="badge-partial">Attention / prompt alerts</span></td>
              <td><span class="badge-no">Display / burn-rate ring</span></td>
              <td><span class="badge-no">Monitoring / stats focus</span></td>
              <td><span class="badge-no">None</span></td>
            </tr>
            <tr>
              <td><strong>Quota Handoff</strong></td>
              <td><span class="badge-yes">Baton Pass v2</span><br>Redacted brief + Read-Only Plan Mode launch</td>
              <td><span class="badge-no">Not core focus</span></td>
              <td><span class="badge-no">Display only</span></td>
              <td><span class="badge-no">Not core focus</span></td>
              <td><span class="badge-yes">CLI handoff / manual</span></td>
            </tr>
            <tr>
              <td><strong>Headless Linux / VPS</strong></td>
              <td><span class="badge-yes">Zero open inbound ports</span><br><code>systemd --user</code> + E2EE Relay</td>
              <td><span class="badge-partial">Varies by hook setup</span></td>
              <td><span class="badge-no">macOS launchd focused</span></td>
              <td><span class="badge-no">Mac helper focused</span></td>
              <td><span class="badge-yes">Runs on Linux CLI</span></td>
            </tr>
            <tr>
              <td><strong>Open Source / Self-Hostable</strong></td>
              <td><span class="badge-yes">MIT + Open Cloudflare Relay</span></td>
              <td><span class="badge-no">Commercial app</span></td>
              <td><span class="badge-yes">Open source (GitHub)</span></td>
              <td><span class="badge-no">App Store app</span></td>
              <td><span class="badge-yes">Open source / DIY</span></td>
            </tr>
          </tbody>
        </table>
      </div>

      <h2>When Should You Choose Each Option?</h2>
      <div class="card-grid-2">
        <article class="card">
          <h3>Choose Herdall when…</h3>
          <p>You juggle Claude Code, Codex CLI, Antigravity, Gemini CLI, or Cursor across a MacBook and Linux VPS, want glanceable lock-screen Live Activities and Home Widgets without babysitting terminals, refuse to send source telemetry through a cloud SaaS account, and want instant Baton Pass handoffs whenever a 5-hour cap approaches.</p>
        </article>
        <article class="card">
          <h3>Choose Claude <code>/remote-control</code> when…</h3>
          <p>You exclusively use Claude Code inside Anthropic’s ecosystem, already live inside the official Claude mobile app, and don’t need cross-agent quota handoffs, Dynamic Island Live Activities, or LAN/self-hosted transport.</p>
        </article>
        <article class="card">
          <h3>Mac Notch Utilities vs Herdall</h3>
          <p>Notch apps like Claude Island or Vibe Island only help while you’re sitting in front of your MacBook. Herdall gives you a native macOS Menu Bar HUD + detachable Floating Mini HUD + <code>⌘⇧H</code> Deep Session Teleport <em>and</em> continues streaming seamlessly to your iPhone or Android over 5G when you grab coffee.</p>
        </article>
        <article class="card">
          <h3>DIY <code>ntfy.sh</code> / Telegram vs Herdall</h3>
          <p>Piping Claude hooks to Telegram or ntfy leaks raw file paths, repo names, and commands in plaintext through third-party messaging servers. Herdall strips secrets locally, uses direct LAN TLS 1.3 at home, and encrypts off-network streams and Android FCM pushes end-to-end with AES-256-GCM.</p>
        </article>
      </div>
    `,
    faqs: [
      {
        q: 'Can I use Herdall alongside Claude Code Remote Control?',
        a: 'Yes. Herdall is strictly passive by default (<50ms fail-open hooks), so you can run it alongside Anthropic’s native tools for multi-agent runways, Baton Pass handoffs, Dynamic Island Live Activities, and Safety Radar without conflicts.',
      },
      {
        q: 'Why does Herdall use direct LAN TLS 1.3 first instead of always going through a relay?',
        a: 'When your phone and Mac share Wi-Fi or a Tailscale tailnet, direct certificate-pinned TLS 1.3 delivers instant sub-second updates with zero external server hops. Herdall only fails over to the 5G E2EE relay if LAN probes do not respond within 2.5 seconds.',
      },
      {
        q: 'How does Herdall compare to Agentfy, ClaudeWatch, and AI Watchman?',
        a: 'ClaudeWatch (claude-island) is a lightweight open-source GitHub Gist poller for Claude Code on iOS Dynamic Island; Agentfy focuses on mobile alerts and Live Activities for CLI agents; AI Watchman and CC Monitor focus on macOS-to-iOS session status. Herdall unifies 9+ harnesses (including Antigravity, Gemini CLI, Cursor, OpenCode, Windsurf, and Cline), ships both iOS (Dynamic Island + Home Widgets) and Android (Android 16 Promoted Live Updates), adds 1-RTT P-256 ECDH + AES-256-GCM E2EE with zero accounts, supports headless Linux/VPS hosts with zero open ports, and includes opt-in renewable approvals and 1-tap Baton Pass v2 handoffs.',
      },
      {
        q: 'How does Herdall Baton Pass v2 compare to manual HANDOFF.md files or agentproto?',
        a: 'Manual HANDOFF.md notes work well when you catch a limit early, and CLI scripts like agentproto help automate transcript handoffs from the terminal. Herdall Baton Pass v2 continuously captures your locked initial_goal, up to 4 substantive prompts, active plan path, live plan_steps checklist, Turn N-1 outcome (preserved even on sudden HTTP 429), Safety Radar diagnostics, and secret-redacted Git state — letting you copy a brief or launch Codex CLI or Gemini CLI in Read-Only Plan Mode in one tap from your Menu Bar, phone, or CLI.',
      },
    ],
    related: [
      { href: '/guides', label: 'All Step-by-Step Guides' },
      { href: '/guides/claude-code-5-hour-limit-handoff', label: '5-Hour Limit Handoff Guide' },
      { href: '/guides/monitor-claude-code-iphone-dynamic-island', label: 'iPhone Dynamic Island Guide' },
      { href: '/features/baton-pass', label: 'Baton Pass v2 Quota Handoff' },
      { href: '/agents/claude-code', label: 'Claude Code Guide' },
      { href: '/security', label: 'E2EE Architecture' },
    ],
  },

  // 2. /features/baton-pass (Tier 1 High-Pain-Point Landing Page)
  {
    route: '/features/baton-pass',
    title: 'Baton Pass v2 — Hand Off Claude Code 5-Hour Limits to Codex CLI or Gemini CLI | Herdall',
    description:
      'Hitting Claude Code’s 5-hour burst or 7-day weekly limit mid-refactor? Herdall Baton Pass v2 packages persistent session goal, multi-turn arc, active plan, milestones & Git state locally in one tap.',
    h1: 'Hit a 5-hour limit at 92%? Pass the baton in one tap.',
    metaNote: 'Updated December 18, 2026 · Local-only, secret-redacted session handoffs across Claude Code, Codex CLI, Gemini CLI & 9+ harnesses',
    lead: '<strong>Direct answer:</strong> Instead of manually summarizing your session into <code>AGENTS.md</code> when Claude Code hits its rolling 5-hour cap, Herdall’s <strong>Baton Pass v2</strong> automatically tracks your persistent goal, multi-turn prompt history, active plan file, completed milestones, last turn outcome, Safety Radar diagnostics, and Git state — and hands off a secret-redacted brief to Codex CLI or Gemini CLI in one tap.',
    navActive: 'features',
    breadcrumbs: [
      { name: 'Baton Pass v2', route: '/features/baton-pass' },
    ],
    bodyHtml: `
      <h2>Why Manual Coding-Agent Handoffs Break Mid-Task</h2>
      <p>Rolling 5-hour burst limits and weekly quota caps almost always trigger right in the middle of a multi-file refactor or test stabilization loop. Manually prompting a rate-limited agent to summarize itself often fails once the lockout hits, and copying raw terminal scrollback risks leaking <code>.env</code> secrets or drowning the backup agent in noise.</p>

      <h2>What Baton Pass v2 Packages Automatically (100% Local)</h2>
      <div class="table-wrap">
        <table>
          <caption>Structured context captured locally by Herdall Baton Pass v2</caption>
          <thead>
            <tr>
              <th scope="col">Handoff Section</th>
              <th scope="col">How Herdall Builds It</th>
              <th scope="col">Safety &amp; Accuracy Guard</th>
            </tr>
          </thead>
          <tbody>
            <tr>
              <td><strong>Persistent Session Goal</strong></td>
              <td>Priority chain: <code>run.title</code> &rarr; <code>agent_title</code> &rarr; locked <code>initial_goal</code> &rarr; active plan title.</td>
              <td>Meta/pause prompts (e.g. “looks good”, “proceed”, “wait”) never overwrite your real mission goal.</td>
            </tr>
            <tr>
              <td><strong>Multi-Turn Request Arc</strong></td>
              <td>Chronological summary of up to 4 substantive user prompts across the session.</td>
              <td>Secrets redacted and untrusted telemetry delimiters defanged before embedding.</td>
            </tr>
            <tr>
              <td><strong>Active Plan &amp; Checklist</strong></td>
              <td>Links the active Markdown plan path plus live <code>plan_steps</code> completion state.</td>
              <td>Rejects ephemeral <code>/scratch/</code> paths so only real implementation plans carry over.</td>
            </tr>
            <tr>
              <td><strong>Milestones &amp; Last Outcome</strong></td>
              <td>Deduplicated milestone log plus Turn N-1 outcome detail preserved even if Turn N hits HTTP 429.</td>
              <td>Never wiped on <code>TurnStarted</code>, so sudden rate-limit errors still retain full prior progress.</td>
            </tr>
            <tr>
              <td><strong>Active Diagnostics</strong></td>
              <td>Includes active <code>FixLoop</code>, <code>ToolStall</code>, or <code>ContextRot</code> Safety Radar warnings.</td>
              <td>Tells the incoming agent what already failed so it avoids repeating the same loop.</td>
            </tr>
            <tr>
              <td><strong>Read-Only Git State</strong></td>
              <td>Branch name, clean/dirty summary, and touched files collected with a strict 1.5s timeout.</td>
              <td>Sensitive filenames (<code>.env</code>, keys, credentials) are filtered out automatically.</td>
            </tr>
          </tbody>
        </table>
      </div>

      <h2>Two Ways to Pass the Baton</h2>
      <ol>
        <li><strong>Clipboard Brief (Passive):</strong> Click <strong>Copy Brief</strong> in the macOS Menu Bar or run <code>herdall handoff --copy</code> to place the redacted Markdown handoff directly on your clipboard and focus your backup CLI.</li>
        <li><strong>Read-Only Plan Mode Launch (Opt-In):</strong> Launch Codex CLI or Gemini CLI directly into a non-destructive Read-Only Plan Mode so the backup agent verifies the repository and proposes the next steps before editing a single file (capped at 2 concurrent launches with a 10-minute watchdog).</li>
      </ol>

      ${renderCodeBlock(
        'baton-cli',
        'Trigger Baton Pass from CLI',
        `# Copy secret-redacted Baton Pass v2 handoff brief for the active session
herdall handoff --copy

# Check live 5h burst, 7d weekly, and spend runways across all active runs
herdall status`,
      )}

      <h2>Proactive Handoff Signals</h2>
      <p>Herdall doesn't wait until you notice a stalled terminal. Its cross-agent engine raises proactive handoff banners across macOS, iOS, and Android for five concrete triggers: <code>QUOTA_EXHAUSTED</code>, <code>LOW_RUNWAY</code>, <code>FIX_LOOP</code>, <code>TOOL_STALL</code>, and <code>CONTEXT_ROT</code>.</p>
    `,
    faqs: [
      {
        q: 'Does Baton Pass v2 send my repository or handoff brief to Herdall servers?',
        a: 'Never. Baton Pass collects Git state and session metadata strictly locally on your Mac or Linux host, redacts API keys and tokens, and copies to your local clipboard or spawns your local backup CLI directly.',
      },
      {
        q: 'What if Turn N fails with HTTP 429 before Claude Code can summarize its work?',
        a: 'Herdall preserves Turn N-1’s last_outcome_detail and locked initial_goal across turn starts, so even an immediate HTTP 429 rate-limit lockout still produces a complete, accurate Baton Pass brief.',
      },
      {
        q: 'Which backup agents work with Baton Pass v2?',
        a: 'Herdall detects installed coding CLIs on your machine — including Codex CLI, Gemini CLI, Claude Code, and OpenCode — and works with any coding agent via the redacted Markdown clipboard brief.',
      },
    ],
    related: [
      { href: '/agents/claude-code', label: 'Claude Code Integration' },
      { href: '/agents/codex-cli', label: 'Codex CLI Integration' },
      { href: '/compare', label: 'Herdall vs Alternatives' },
    ],
  },

  // 3. /docs/linux-vps (Tier 1 High-Intent Infrastructure Guide)
  {
    route: '/docs/linux-vps',
    title: 'Monitor Headless Linux & VPS Coding Agents from iPhone & Android | Herdall',
    description:
      'Run Claude Code, Codex CLI, Gemini CLI, or OpenCode on remote Ubuntu/Debian x86_64 or ARM64 VPS servers and monitor them on iPhone Dynamic Island & Android with zero open inbound ports.',
    h1: 'Monitor Headless Linux & VPS Coding Agents (Zero Open Ports)',
    metaNote: 'Updated December 22, 2026 · Supports Linux x86_64 & aarch64 with systemd --user and E2EE Relay',
    lead: '<strong>Direct answer:</strong> Install Herdall on any headless Linux or cloud VPS (Ubuntu, Debian, Fedora, Arch on <code>x86_64</code> or <code>aarch64</code>) in a few commands. The daemon runs under <code>systemd --user</code>, establishes an outbound end-to-end encrypted WebSocket connection, requires <strong>zero open inbound firewall ports</strong>, and pairs with your iPhone or Android app alongside your MacBook.',
    navActive: 'guides',
    breadcrumbs: [
      { name: 'Docs', route: '/docs/linux-vps' },
      { name: 'Linux & VPS Daemon', route: '/docs/linux-vps' },
    ],
    bodyHtml: `
      <h2>60-Second Headless VPS Setup</h2>
      ${renderCodeBlock(
        'vps-install',
        'SHA-256 Verified Linux / VPS Installer (x86_64 & aarch64)',
        `# 1. Download, verify SHA-256 checksum, and install to ~/.herdall/bin/herdall (0700)
curl -fsSL https://raw.githubusercontent.com/Herdall-Dev/herdall-releases/main/scripts/install-linux.sh | sh

# 2. Add herdall to PATH for this and future shells (zsh: use ~/.zshrc)
echo 'export PATH="$HOME/.herdall/bin:$PATH"' >> ~/.bashrc
. ~/.bashrc

# 3. Keep your user daemon alive after you disconnect from SSH
loginctl enable-linger "$USER"

# 4. Guided headless setup: installs agent hooks, systemd --user service, E2EE Relay, and prints QR
herdall setup --profile vps --pair`,
      )}

      <p>Restart any agent session that is already open so it picks up the hooks. For Codex CLI, type <code>/hooks</code> once and trust Herdall. Pairing a server needs Herdall 0.5 or later on your phone; earlier versions reject the relay-only QR code. If no QR code appears, run <code>herdall doctor</code>, fix what it reports, then run <code>herdall pair</code>.</p>

      <h2>Why Herdall Is Built for Remote Dev Boxes &amp; VPS Servers</h2>
      <ul>
        <li><strong>Zero Inbound Ports Required:</strong> In <code>--profile vps</code> mode, Herdall generates a relay-only pairing QR (omitting private LAN IPs while preserving the 43-character ECDH fingerprint for end-to-end authentication). Your UFW/iptables firewall stays completely closed.</li>
        <li><strong>Container &amp; Virtual NIC Filtering:</strong> Herdall automatically ignores virtual interfaces (<code>docker*</code>, <code>br-*</code>, <code>veth*</code>, <code>virbr*</code>, <code>cni*</code>, <code>flannel*</code>, <code>cali*</code>, <code>cilium*</code>, <code>podman*</code>, <code>wg*</code>) so pairing never advertises unreachable container IPs.</li>
        <li><strong>Clean <code>systemd --user</code> Lifecycle:</strong> Uses <code>KillMode=process</code> and <code>After=network-online.target</code> so restarting the Herdall daemon never kills your running Claude Code or Codex CLI child processes.</li>
        <li><strong>Hardened Linux File Containment:</strong> Remote file previews verify <code>/proc/self/fd</code> canonical paths, reject <code>(deleted)</code> unlinked files, and confirm matching <code>(st_dev, st_ino)</code> inodes before returning redacted previews.</li>
        <li><strong>Multi-Host Mobile Fleet:</strong> Pair your MacBook Pro, home Linux workstation, and cloud VPS boxes to the same iPhone or Android app — switch active hosts with one tap while dormant hosts keep push tokens fresh and scoped per host ID.</li>
      </ul>

      <h2>Verification &amp; Service Management</h2>
      ${renderCodeBlock(
        'vps-diag',
        'Linux systemd & Diagnostics',
        `herdall doctor
systemctl --user status herdall
herdall relay status
herdall devices list`,
      )}
    `,
    faqs: [
      {
        q: 'Do I need to open any ports on my VPS firewall or configure Nginx?',
        a: 'No. The Herdall VPS daemon initiates an outbound TLS connection to relay.herdall.dev (or your self-hosted Cloudflare Worker relay) using 1-RTT P-256 ECDH + AES-256-GCM encryption. Zero inbound ports are needed.',
      },
      {
        q: 'Will restarting the Herdall systemd service kill my active coding agent?',
        a: 'No. Herdall’s systemd --user unit uses KillMode=process so upgrading or restarting the daemon leaves your active tmux/Claude/Codex processes completely untouched.',
      },
      {
        q: 'Can one iPhone monitor both my Mac and multiple Linux VPS servers?',
        a: 'Yes. Herdall’s multi-host fleet storage (paired_hosts_v2) lets you pair multiple hosts to one mobile device, scopes push notifications and Live Activities per host, and deep-links straight to the right host and session.',
      },
    ],
    related: [
      { href: '/security', label: 'E2EE & Self-Hosting' },
      { href: '/agents/claude-code', label: 'Claude Code Guide' },
      { href: '/agents/codex-cli', label: 'Codex CLI Guide' },
      { href: '/support', label: 'Troubleshooting & FAQ' },
    ],
  },

  // 4. /agents hub (Tier 2)
  {
    route: '/agents',
    title: 'Supported Coding Agents: What Works With Each | Herdall',
    description:
      'What Herdall can do with Claude Code, Codex CLI, Antigravity, Gemini CLI, OpenCode, Cursor, Grok Build, Cline and Windsurf: live limits, context use, hand-off and answering from your phone.',
    h1: 'What works with your agent.',
    navActive: 'agents',
    breadcrumbs: [{ name: 'Agents', route: '/agents' }],
    schemaType: 'CollectionPage',
    mainHtml: renderAgentsMain(),
  },

  // 5. /security (Tier 2 Authority Page)
  {
    route: '/security',
    title: 'E2EE Security Architecture & Self-Hosting | Herdall',
    description:
      'Deep dive into Herdall’s security model: 1-RTT P-256 ECDH + AES-256-GCM E2EE relay, certificate-pinned LAN TLS 1.3, local secret redaction, signed offline revocation, hardened file preview, and self-hosting.',
    h1: 'Security & Privacy by Design',
    metaNote: 'Updated December 18, 2026 · MIT Open Source · Verified bit-for-bit across Rust, Swift CryptoKit, Android javax.crypto & TypeScript',
    lead: '<strong>Direct answer:</strong> Herdall is architected so our relay cannot read your live sessions, approval decisions, or file previews. Hooks strip secrets locally, Wi-Fi streams directly over certificate-pinned TLS 1.3, and 5G remote traffic uses forward-secret 1-RTT P-256 ECDH + AES-256-GCM end-to-end encryption. The exception is iPhone lock-screen alerts and Live Activities: Apple requires readable text, so the session title, status, host name, and a short summary such as the current step, command, or question pass through the relay to Apple without being stored or logged. You can <a href="#push-privacy">turn that off</a>.',
    navActive: 'security',
    breadcrumbs: [{ name: 'Security Architecture', route: '/security' }],
    bodyHtml: `
      <h2>1. Cryptographic Transport Layers</h2>
      <ul>
        <li><strong>Local Unix Domain Socket:</strong> Agent hooks emit redacted metadata to <code>~/.herdall/herdall.sock</code> with owner-only permissions (<code>0600</code>/<code>0700</code>) and a <code>&lt;50ms</code> fail-open budget. Loopback admin routes (<code>/v1/admin/*</code>) bind exclusively to <code>127.0.0.1</code> and are never exposed to LAN or relay clients.</li>
        <li><strong>Direct LAN / Tailscale (Pinned TLS 1.3):</strong> Your host mints a local ECDSA P-256 certificate whose SHA-256 fingerprint is embedded directly in the single-use pairing QR code. Mobile clients verify that pin before streaming.</li>
        <li><strong>5G E2EE Relay (<code>relay.herdall.dev</code>):</strong> When off-LAN for 2.5 seconds, host and phone establish an ephemeral 1-RTT P-256 ECDH handshake authenticated by the per-device 256-bit pairing key, encrypting every frame with AES-256-GCM and monotonic counter-nonce replay protection. Pull request URLs are stripped at the relay egress choke point so links never leave your local network.</li>
      </ul>

      <h2>2. Signed Offline Device Revocation</h2>
      <p>If your phone is lost or stolen, running <code>herdall devices revoke &lt;id&gt;</code> (or clicking <strong>Revoke</strong> in macOS Settings) invalidates the local token, clears push registrations, and publishes a cryptographically signed HMAC revocation proof to your room’s Cloudflare Durable Object — keeping that device locked out even while your Mac is asleep. Idle relay rooms automatically delete all Durable Object storage after 30 days.</p>

      <h2>3. Hardened File, Diff &amp; Offline HTML Previewer</h2>
      <ul>
        <li>Opens files read-only with <code>O_RDONLY | O_NOFOLLOW | O_NONBLOCK | O_CLOEXEC</code> and verifies canonical containment (<code>F_GETPATH</code> on macOS; <code>/proc/self/fd</code> + <code>(st_dev, st_ino)</code> match rejecting <code>(deleted)</code> paths on Linux).</li>
        <li>Enforces a strict <code>96 KiB</code> cap, sensitive-path blocking, and secret redaction before any preview leaves your host.</li>
        <li>Uses a 60-second macOS TCC circuit breaker so the daemon never stalls or spams macOS privacy prompts in protected folders.</li>
        <li>Renders HTML prototypes inside an offline sandboxed WebView with <strong>JavaScript OFF by default</strong> and a strict CSP blocking all external network requests.</li>
      </ul>

      <h2 id="push-privacy">4. Push Privacy &amp; Strictly On-Device Voice</h2>
      <ul>
        <li><strong>Android E2EE FCM:</strong> Notification titles and bodies are encrypted with AES-256-GCM on your host before reaching Firebase Cloud Messaging; only your Android device can decrypt them.</li>
        <li><strong>iPhone Alerts &amp; Live Activities (Not End-to-End Encrypted):</strong> Apple needs readable fields to draw the Lock Screen and Dynamic Island. With the relay, the session title, status, host name, and a short summary such as the current step, command, or question pass through <code>relay.herdall.dev</code> in memory to Apple. The relay does not store or log them.</li>
        <li><strong>iOS Lock-Screen Privacy Mode:</strong> Run <code>herdall relay privacy on</code> to replace remote APNs alert copy with generic text (<em>“An agent needs your attention”</em>) and pause Relay Live Activities, or configure your own direct Apple <code>.p8</code> key via <code>herdall apns configure</code>.</li>
        <li><strong>Fail-Closed On-Device Voice:</strong> Deny &amp; Steer and screenshot markup voice dictation enforces <code>requiresOnDeviceRecognition = true</code> on iOS and API 31+ <code>createOnDeviceSpeechRecognizer</code> on Android — zero cloud audio uploads.</li>
      </ul>

      <h2>5. Self-Hosting the Cloudflare Workers Relay</h2>
      <p>The entire relay lives in <a href="https://github.com/Herdall-Dev/herdall/tree/main/relay"><code>relay/</code></a> with zero runtime npm dependencies. Deploy to your own Cloudflare account in minutes and point your hosts at it:</p>
      ${renderCodeBlock(
        'self-host-relay',
        'Self-host the E2EE Relay',
        `npm --prefix relay test && npm --prefix relay run typecheck
npx --prefix relay wrangler deploy --config relay/wrangler.toml
herdall relay url https://your-relay.example.com`,
      )}
    `,
    faqs: [
      {
        q: 'Can relay.herdall.dev read my prompts, file previews, or approval decisions?',
        a: 'Not in your live sessions. Live streams, file previews, Post-It steering notes, screenshot markups, and approval decisions are encrypted end-to-end with AES-256-GCM using keys derived exclusively on your host and paired phone. The exception is iPhone lock-screen alerts and Live Activities: their text (session title, status, host name, and a short summary such as the current step, command, or question) passes through the relay in memory so Apple can display it, and is not stored or logged. Run herdall relay privacy on to replace alert text with generic copy and pause relay Live Activities.',
      },
      {
        q: 'How do I report a security vulnerability?',
        a: 'Email security@herdall.dev for responsible disclosure. We review all security reports promptly and publish fixes transparently.',
      },
    ],
    related: [
      { href: '/privacy', label: 'Privacy Policy & Data Safety' },
      { href: '/docs/linux-vps', label: 'Linux / VPS Zero-Port Architecture' },
      { href: '/compare', label: 'Compare Security vs Alternatives' },
    ],
  },

  // 6. /changelog (Tier 2 Freshness Signal)
  {
    route: '/changelog',
    title: 'Changelog & Release Notes | Herdall',
    description:
      'Version history and release notes for Herdall (v0.8.2 through v0.2.0): Decision Inbox, Home Widgets, zero-TCC idle CLI reply, EN/TR localization, every-agent parity, renewable approval leases, Linux VPS daemon, and Baton Pass v2.',
    h1: 'Herdall Changelog',
    metaNote: 'Latest release: v0.8.2 (December 22, 2026) · Downloads on GitHub Releases & Homebrew Cask',
    lead: 'Track every release across the Rust daemon, Cloudflare Durable Objects E2EE relay, macOS Menu Bar app, iOS Dynamic Island companion, and Android app.',
    navActive: 'changelog',
    breadcrumbs: [{ name: 'Changelog', route: '/changelog' }],
    bodyHtml: `
      <section class="changelog-entry">
        <div class="changelog-head">
          <h2>v0.8.2 &mdash; Linux Packages &amp; Relay Access Through a Proxy</h2>
          <span class="pill">Dec 22, 2026</span>
        </div>
        <ul>
          <li><strong>Linux Packages:</strong> Static <code>x86_64</code> and <code>aarch64</code> builds that run on any distribution, with a one-line installer that verifies the SHA-256 checksum.</li>
          <li><strong>Relay Through an HTTP Proxy:</strong> The daemon can reach the relay from networks whose only way out is an HTTP <code>CONNECT</code> proxy. A proxy that decrypts the traffic is refused.</li>
          <li><strong>Proxy Variables Now Apply:</strong> The relay connection uses <code>HTTPS_PROXY</code>, <code>HTTP_PROXY</code> and <code>ALL_PROXY</code> when the daemon sees them. Set <code>NO_PROXY=relay.herdall.dev</code> to keep a direct connection.</li>
        </ul>
      </section>

      <section class="changelog-entry">
        <div class="changelog-head">
          <h2>v0.8.1 &mdash; Decision Inbox Host Switcher, Swipe-to-Defer &amp; Data-Only A2UI</h2>
          <span class="pill">Dec 22, 2026</span>
        </div>
        <ul>
          <li><strong>Decision Inbox Host Switcher &amp; Swipe-to-Defer:</strong> Switch across paired Macs and headless Linux VPS hosts directly inside the Inbox and defer non-urgent alerts cleanly with one swipe.</li>
          <li><strong>Data-Only A2UI &amp; EN/TR Glossary:</strong> Formalized A2UI as a typed RFC 6901 data model over RPC and finished consistent English/Turkish terminology across iOS and Android.</li>
          <li><strong>Mobile Card &amp; Workspace Polish:</strong> Unified rounded card geometry across banners, gates, and notices, and refined the Runway card, repository headers, and Now workspace layout.</li>
        </ul>
      </section>

      <section class="changelog-entry">
        <div class="changelog-head">
          <h2>v0.8.0 &mdash; Decision Inbox, Home Widgets, EN/TR i18n &amp; Zero-TCC Idle CLI Reply</h2>
          <span class="pill">Dec 21, 2026</span>
        </div>
        <ul>
          <li><strong>Zero-TCC Idle CLI Reply:</strong> Reply cleanly to idle CLI agent sessions straight from your phone or macOS without intrusive accessibility permissions.</li>
          <li><strong>iOS &amp; Android Home Screen Widgets:</strong> At-a-glance session status, runways, and waiting counts right on your mobile Home Screen alongside Dynamic Island and Android 16 Live Updates.</li>
          <li><strong>3-Tab Decision Inbox Shell &amp; Guided Handoff:</strong> Rebuilt mobile navigation around <em>Inbox / Sessions / Activity</em> with Waiting, Errors &amp; Handoff, and Unseen Outcomes tiers, plus unified Steer (Now / After step / Pause / Hand off) and 4-step Guided Handoff with shared on-device voice dictation.</li>
          <li><strong>Session Allow Rule Audit &amp; Revoke:</strong> Deep-link directly into waiting approval gates and audit or revoke 30-minute session allow rules on the fly.</li>
          <li><strong>Full English &amp; Turkish Localization:</strong> Native EN/TR strings across Kotlin Multiplatform shared core, iOS (<code>Localizable.xcstrings</code>), and Android (<code>strings.xml</code>).</li>
        </ul>
      </section>

      <section class="changelog-entry">
        <div class="changelog-head">
          <h2>v0.7.0 &mdash; Every Agent Catches Up: Codex, OpenCode, Gemini, Grok &amp; Cursor</h2>
          <span class="pill">Dec 21, 2026</span>
        </div>
        <ul>
          <li><strong>Phone Approvals That Work Everywhere:</strong> Fixed Codex <code>PermissionRequest</code> answers, Grok Build TUI Deny (it used to allow), OpenCode V1 replies, and the OpenCode V2 plugin. Codex approvals get the renewable lease with a &ldquo;Waiting for approval in Herdall&rdquo; status, and answering in OpenCode closes the card on your phone.</li>
          <li><strong>Turn Endings for Every Agent:</strong> API errors, usage limits and cancels now end the turn correctly for Codex (including Esc), Cursor, Grok Build, Gemini CLI and Cline.</li>
          <li><strong>Approval Mode, Titles, Line Totals &amp; Spend:</strong> Codex, Grok Build TUI and Antigravity show their approval mode; Antigravity and OpenCode show their own session titles (redacted); every agent shows <code>+added −removed</code> line totals; Codex shows its spend limit.</li>
          <li><strong><code>herdall doctor</code> per Agent:</strong> Versions, stale hook paths, known limits, and a check that Codex <code>/hooks</code> trust was renewed after upgrading. Cline is now passive-only and Windsurf is labeled legacy Cascade.</li>
        </ul>
      </section>

      <section class="changelog-entry">
        <div class="changelog-head">
          <h2>v0.6.0 &mdash; Claude Code Awareness, Renewable Approvals &amp; Dynamic Type</h2>
          <span class="pill">Dec 18, 2026</span>
        </div>
        <ul>
          <li><strong>Renewable Permission Gate Lease:</strong> Claude Code <code>PermissionRequest</code> / <code>Elicitation</code> gates now support renewable leases up to 9 minutes (tap <strong>More time</strong> for +60s) and automatically cancel as <code>answered_on_host</code> when answered in the terminal.</li>
          <li><strong>Claude Code Version-Gated Hooks:</strong> Added <code>StopFailure</code> (API error), <code>Interrupt</code> (user/system cancel), and <code>TaskCreated</code>/<code>TaskCompleted</code> gated cleanly by measured Claude Code minimum versions so older installs never break.</li>
          <li><strong>Session Titles, PR Chips, Spend Limits &amp; Worktree Grouping:</strong> Projected <code>statusLine</code> session names, PR/MR chips (URLs kept LAN-only), <code>+added −removed</code> line totals, daily/weekly/monthly spend windows, <code>quota_auto_resume</code> notices, and repository root grouping across git worktrees.</li>
          <li><strong>Full Dynamic Type &amp; AX5 Scaling:</strong> Scaled typography across iOS and Live Activities with adaptive wrapping for large accessibility text sizes.</li>
        </ul>
      </section>

      <section class="changelog-entry">
        <div class="changelog-head">
          <h2>v0.5.1 &mdash; Reliability &amp; Cross-Platform Polish</h2>
          <span class="pill">Dec 17, 2026</span>
        </div>
        <ul>
          <li>Hardened Antigravity passive <code>PreToolUse</code> enrichment, subagent ghost-folding gate resolution, and Dual-Anchor outcome card Markdown rendering across macOS, iOS, and Android.</li>
          <li>Improved non-navigable Markdown link stripping and offline HTML prototype WebView sandboxing.</li>
        </ul>
      </section>

      <section class="changelog-entry">
        <div class="changelog-head">
          <h2>v0.5.0 &mdash; Multi-Host Fleet, Linux VPS Daemon &amp; Baton Pass v2</h2>
          <span class="pill">Dec 16, 2026</span>
        </div>
        <ul>
          <li><strong>Headless Linux / VPS Daemon:</strong> Added SHA-256-verified <code>x86_64</code> and <code>aarch64</code> releases, <code>scripts/install-linux.sh</code>, <code>systemd --user</code> integration, container NIC filtering, and zero-port relay-only QR pairing.</li>
          <li><strong>Multi-Host Mobile Fleet:</strong> Pair multiple Macs and Linux VPS servers to one iPhone or Android device with per-host notification scoping and deep-link routing.</li>
          <li><strong>Baton Pass v2 &amp; Proactive Advisories:</strong> Added persistent session goal locking, multi-turn request arc, active plan + Git state packaging, Read-Only Plan Mode CLI launch, and proactive <code>QUOTA_EXHAUSTED</code> / <code>FIX_LOOP</code> / <code>TOOL_STALL</code> / <code>LOW_RUNWAY</code> / <code>CONTEXT_ROT</code> triggers.</li>
          <li><strong>Agent Post-It &amp; Screenshot Markup:</strong> Live steering over E2EE + MCP (<code>herdall mcp</code> / <code>herdall channel</code>) and fail-closed on-device voice dictation.</li>
        </ul>
      </section>

      <section class="changelog-entry">
        <div class="changelog-head">
          <h2>v0.4.0 &ndash; v0.4.1 &mdash; Opt-In Permission Gate &amp; Instrument UI</h2>
          <span class="pill">Dec 15, 2026</span>
        </div>
        <ul>
          <li>Launched opt-in Risk-Tiered Permission Approval Gate with diff/plan previews and 2-step High-Risk guard.</li>
          <li>Shipped Instrument Hero Stage, Unified Live Mission Checklists (<code>plan_steps</code>), and hardened file preview RPC.</li>
        </ul>
      </section>

      <section class="changelog-entry">
        <div class="changelog-head">
          <h2>v0.2.0 &ndash; v0.3.0 &mdash; E2EE Relay &amp; Mobile Companions</h2>
          <span class="pill">Dec 12, 2026</span>
        </div>
        <ul>
          <li>Initial public release of the Rust daemon, macOS SwiftUI Menu Bar app, Cloudflare Workers Durable Objects E2EE relay, iPhone Dynamic Island Live Activities, and Android E2EE FCM companion.</li>
        </ul>
      </section>
    `,
    related: [
      { href: '/agents/claude-code', label: 'Explore Claude Code features' },
      { href: '/docs/linux-vps', label: 'Headless Linux / VPS Guide' },
      { href: '/features/baton-pass', label: 'Baton Pass v2' },
    ],
  },

  // 7..14. Individual Agent Pages
  ...AGENT_DEFINITIONS.map((agent) => ({
    route: `/agents/${agent.slug}`,
    title: agent.title,
    description: agent.description,
    h1: agent.h1,
    metaNote: `Updated December 22, 2026 · Herdall v0.8.2 · Works on macOS 14+, Linux VPS, iOS & Android`,
    lead: agent.lead,
    navActive: 'agents',
    breadcrumbs: [
      { name: 'Agents', route: '/agents' },
      { name: agent.shortName, route: `/agents/${agent.slug}` },
    ],
    bodyHtml: `
      <div class="callout">
        <p><strong>Integration model:</strong> ${esc(agent.hookSummary)}</p>
      </div>

      <h2>Key Capabilities for ${esc(agent.name)}</h2>
      <div class="card-grid-2">
        ${agent.highlights
          .map(
            ([heading, copy]) => `<article class="card">
          <h3>${esc(heading)}</h3>
          <p>${esc(copy)}</p>
        </article>`,
          )
          .join('\n        ')}
      </div>

      <h2>60-Second Setup</h2>
      ${renderCodeBlock(`setup-${agent.slug}`, `Install Herdall for ${agent.shortName}`, agent.setupCode)}
    `,
    faqs: agent.faqs,
    related: [
      { href: '/agents', label: 'What works with each agent' },
      { href: '/features/baton-pass', label: 'Baton Pass v2 Quota Handoff' },
      { href: '/compare', label: 'Herdall vs Alternatives' },
      { href: '/docs/linux-vps', label: 'Linux / VPS Setup' },
    ],
  })),

  // 15. /guides hub (Problem-first GEO tutorials)
  {
    route: '/guides',
    title: 'Coding Agent Guides & Tutorials | Herdall',
    description:
      'Practical, step-by-step guides for handling Claude Code 5-hour limits, monitoring coding agents on iPhone Dynamic Island, approving tool calls safely from mobile, and monitoring headless Linux VPS agents without opening ports.',
    h1: 'Coding Agent Guides & Tutorials',
    metaNote: 'Updated December 22, 2026 · Step-by-step workflows for Claude Code, Codex CLI, Antigravity, Gemini CLI, OpenCode & Linux VPS',
    lead: '<strong>Answer-first technical guides</strong> written for developers running long-lived autonomous coding loops — covering manual methods alongside automated local-first workflows with Herdall v0.8.2.',
    navActive: 'guides',
    datePublished: '2026-12-22',
    breadcrumbs: [{ name: 'Guides', route: '/guides' }],
    wide: true,
    schemaType: 'CollectionPage',
    bodyHtml: `
      <div class="agent-grid">
        <article class="card">
          <h2><a href="/guides/claude-code-5-hour-limit-handoff">How to Hand Off Claude Code to Codex CLI at the 5-Hour Limit</a></h2>
          <p>Manual <code>HANDOFF.md</code> + Git checkpoint steps versus automated secret-redacted 1-tap handoffs with Baton Pass v2 — even after a sudden HTTP 429.</p>
          <a href="/guides/claude-code-5-hour-limit-handoff" class="card-link">Read handoff guide &rarr;</a>
        </article>
        <article class="card">
          <h2><a href="/guides/monitor-claude-code-iphone-dynamic-island">How to Monitor Claude Code &amp; Codex on iPhone Dynamic Island</a></h2>
          <p>Compare native <code>/remote-control</code>, GitHub-Gist polling tools, and real-time direct TLS 1.3 LAN + 5G E2EE Live Activities &amp; Home Widgets.</p>
          <a href="/guides/monitor-claude-code-iphone-dynamic-island" class="card-link">Read Dynamic Island guide &rarr;</a>
        </article>
        <article class="card">
          <h2><a href="/guides/remote-approve-claude-code-from-phone">How to Safely Approve Claude Code Tool Calls from Your Phone</a></h2>
          <p>Why plaintext webhook bots leak secrets — and how opt-in renewable leases, diff previews, 2-step High-Risk guards, and terminal auto-cancel work without cloud accounts.</p>
          <a href="/guides/remote-approve-claude-code-from-phone" class="card-link">Read approval guide &rarr;</a>
        </article>
        <article class="card">
          <h2><a href="/guides/monitor-vps-coding-agents-zero-open-ports">How to Monitor Remote Linux VPS Coding Agents (Zero Open Ports)</a></h2>
          <p>Set up SHA-256-verified <code>systemd --user</code> monitoring on Ubuntu/Debian/ARM64 VPS boxes with zero open firewall ports and multi-host mobile fleet switching.</p>
          <a href="/guides/monitor-vps-coding-agents-zero-open-ports" class="card-link">Read VPS guide &rarr;</a>
        </article>
      </div>

      <h2>Reference Documentation</h2>
      <div class="card-grid-2">
        <article class="card">
          <h3><a href="/compare">Herdall vs Alternatives</a></h3>
          <p>Side-by-side matrix comparing Herdall against Claude <code>/remote-control</code>, Agentfy, ClaudeWatch, AI Watchman, <code>agentproto</code>, Mac notch apps, and DIY hooks.</p>
        </article>
        <article class="card">
          <h3><a href="/security">E2EE &amp; Self-Hosting</a></h3>
          <p>Deep dive into 1-RTT P-256 ECDH + AES-256-GCM framing, local secret redaction, signed offline revocation, and Cloudflare Worker relay self-hosting.</p>
        </article>
      </div>
    `,
    related: [
      { href: '/agents', label: 'What works with each agent' },
      { href: '/features/baton-pass', label: 'Baton Pass v2 Overview' },
      { href: '/docs/linux-vps', label: 'Linux / VPS Reference' },
      { href: '/changelog', label: 'v0.8.2 Changelog' },
    ],
  },

  // 16. /guides/claude-code-5-hour-limit-handoff
  {
    route: '/guides/claude-code-5-hour-limit-handoff',
    title: 'How to Hand Off Claude Code to Codex CLI at the 5-Hour Limit (Manual vs Automated) | Herdall',
    description:
      'Step-by-step guide to handing off a Claude Code session to Codex CLI or Gemini CLI when hitting the rolling 5-hour limit: manual HANDOFF.md + Git checkpoint vs automated secret-redacted Baton Pass v2.',
    h1: 'How to Hand Off Claude Code to Codex CLI at the 5-Hour Limit',
    metaNote: 'Published December 22, 2026 · Works standalone with manual HANDOFF.md or automated locally with Herdall v0.8.2 Baton Pass v2',
    lead: '<strong>Direct answer:</strong> Because both Claude Code and Codex CLI operate directly inside your local Git repository, you can continue mid-refactor without losing work by writing a structured state checkpoint (manual <code>HANDOFF.md</code> + WIP commit) before the rolling 5-hour cap locks out — or by letting <strong>Herdall Baton Pass v2</strong> continuously capture your goal, prompt arc, active plan, Turn N-1 outcome, and secret-redacted Git state locally for a 1-tap handoff even after a sudden HTTP 429.',
    navActive: 'guides',
    datePublished: '2026-12-22',
    breadcrumbs: [
      { name: 'Guides', route: '/guides' },
      { name: 'Claude Code 5-Hour Limit Handoff', route: '/guides/claude-code-5-hour-limit-handoff' },
    ],
    howTo: {
      name: 'How to hand off a Claude Code session to Codex CLI at the 5-hour limit',
      totalTime: 'PT2M',
      steps: [
        {
          name: 'Watch the rolling 5-hour burst window',
          text: 'Check Claude Code usage before starting a heavy refactor. Once usage passes 85–90%, prepare a handoff before a sudden HTTP 429 stops turn generation.',
        },
        {
          name: 'Create a checkpoint (manual HANDOFF.md or automated Baton Pass v2)',
          text: 'Either ask Claude Code to write HANDOFF.md and create a local WIP git commit, or run herdall handoff --copy to generate a secret-redacted brief automatically from local telemetry.',
        },
        {
          name: 'Resume inside Codex CLI or Gemini CLI',
          text: 'Open Codex CLI (or Gemini CLI) in the same repository directory, feed the handoff brief (or launch in Read-Only Plan Mode via Herdall), and verify tests before continuing edits.',
        },
      ],
    },
    bodyHtml: `
      <h2>How Claude Code’s Rolling 5-Hour Window Works</h2>
      <p>Claude Code rate limits run on a <strong>rolling 5-hour session window</strong> anchored to the first message of the burst — not a fixed midnight reset — alongside a 7-day weekly ceiling. Multi-file refactors and repeated test-fix loops can exhaust that window abruptly, leaving uncommitted changes and undocumented design decisions stranded inside a locked session.</p>

      <h2>Method A: Manual <code>HANDOFF.md</code> + Git Checkpoint (Zero Extra Tools)</h2>
      <p>If you catch your usage before hitting 100%, a manual checkpoint works cleanly with any two coding CLIs sharing the same local repository:</p>
      <ol>
        <li><strong>Ask Claude Code for a concise handoff snapshot</strong> before it gets locked out:</li>
      </ol>
      ${renderCodeBlock(
        'handoff-prompt',
        'Prompt to generate HANDOFF.md before hitting the cap',
        `Write a concise HANDOFF.md (under 80 lines) covering:
1. Original goal and key architectural decisions made.
2. Modified files and uncommitted changes (do NOT include secrets or .env values).
3. Tests/builds run and their exact pass/fail status.
4. The exact next step to execute so another coding agent can resume immediately.`,
      )}
      <ol start="2">
        <li><strong>Checkpoint your working tree in Git</strong> so the next agent starts from a reversible snapshot:</li>
      </ol>
      ${renderCodeBlock(
        'handoff-git',
        'Save a reversible WIP commit and resume in Codex CLI',
        `git status
git add -p
git commit -m "wip: checkpoint before Claude 5h limit handoff"

# Launch Codex CLI in the same repository
codex "Read HANDOFF.md and git status. Verify current tests first, then continue the next step."`,
      )}
      <p><em>Tip:</em> If you switch between Claude Code and Codex CLI frequently, keep shared repository conventions in a single <code>AGENTS.md</code> file and reference it from <code>CLAUDE.md</code> so both agents follow identical rules and test commands.</p>

      <h2>Method B: Automated 1-Tap Handoff with Herdall Baton Pass v2</h2>
      <p>Manual <code>HANDOFF.md</code> notes fail in three common situations: (1) you hit an unexpected <strong>HTTP 429</strong> before asking for a summary, (2) raw terminal scrollback contains <strong>API keys or tokens</strong> you shouldn’t paste into another model, or (3) you’re away from your desk when the burst hits 92%.</p>
      <p><strong>Herdall Baton Pass v2</strong> solves all three <strong>100% locally</strong> with zero cloud uploads:</p>
      <ul>
        <li>Continuously tracks <strong>5-hour burst, 7-day weekly, and spend limits</strong> on your macOS Menu Bar, iPhone Dynamic Island, Home Screen Widgets, and Android phone.</li>
        <li>Locks your <strong>original mission goal</strong> on the first substantive prompt (ignoring meta phrases like “looks good” or “wait”), records up to <strong>4 substantive turns</strong>, links the active plan file and live checklist, and <strong>preserves Turn N-1’s outcome</strong> even when Turn N hits HTTP 429.</li>
        <li>Redacts secrets and strips sensitive filenames (<code>.env</code>, keys, credentials) automatically when collecting read-only Git status.</li>
        <li>Copies a clean brief via <code>herdall handoff --copy</code> (or 1 tap in the Menu Bar / mobile Guided Handoff), or launches <strong>Codex CLI / Gemini CLI in opt-in Read-Only Plan Mode</strong> so the incoming agent verifies the repo before writing code.</li>
      </ul>
      ${renderCodeBlock(
        'handoff-herdall',
        'Install Herdall & trigger automated Baton Pass v2',
        `brew install --cask herdall-dev/tap/herdall
herdall setup           # Install passive hooks and start the daemon
herdall status          # Check live 5h burst, 7d weekly & spend runways
herdall handoff --copy  # Copy secret-redacted Baton Pass v2 brief locally`,
      )}

      <h2>Manual vs Shared <code>AGENTS.md</code> vs Herdall Baton Pass v2</h2>
      <div class="table-wrap">
        <table>
          <caption>Comparison of Claude Code to Codex CLI handoff workflows</caption>
          <thead>
            <tr>
              <th scope="col">Criteria</th>
              <th scope="col">Manual <code>HANDOFF.md</code></th>
              <th scope="col">Shared <code>AGENTS.md</code> Only</th>
              <th scope="col">Herdall Baton Pass v2</th>
            </tr>
          </thead>
          <tbody>
            <tr>
              <td><strong>Works after sudden HTTP 429?</strong></td>
              <td><span class="badge-no">No (agent is locked)</span></td>
              <td><span class="badge-partial">Rules only, no run state</span></td>
              <td><span class="badge-yes">Yes (Turn N-1 preserved)</span></td>
            </tr>
            <tr>
              <td><strong>Automatic secret &amp; <code>.env</code> redaction</strong></td>
              <td><span class="badge-partial">Manual review</span></td>
              <td><span class="badge-yes">Static doc</span></td>
              <td><span class="badge-yes">Automatic local redaction</span></td>
            </tr>
            <tr>
              <td><strong>Includes active Safety Radar warnings</strong></td>
              <td><span class="badge-no">No</span></td>
              <td><span class="badge-no">No</span></td>
              <td><span class="badge-yes">FixLoop, ToolStall, ContextRot</span></td>
            </tr>
            <tr>
              <td><strong>Read-Only Plan Mode launch</strong></td>
              <td><span class="badge-no">Manual CLI flags</span></td>
              <td><span class="badge-no">No</span></td>
              <td><span class="badge-yes">1-tap opt-in launch</span></td>
            </tr>
            <tr>
              <td><strong>Cloud uploads / accounts</strong></td>
              <td><span class="badge-yes">0 (local file)</span></td>
              <td><span class="badge-yes">0 (local file)</span></td>
              <td><span class="badge-yes">0 (local-first, MIT)</span></td>
            </tr>
          </tbody>
        </table>
      </div>
    `,
    faqs: [
      {
        q: 'Does switching from Claude Code to Codex CLI lose my repository changes?',
        a: 'No. Both agents edit files in your local Git working tree. As long as you checkpoint uncommitted work (git status / WIP commit) and pass a concise summary of decisions and failing tests, Codex CLI can pick up immediately.',
      },
      {
        q: 'What should I do if Claude Code already hit HTTP 429 before I wrote HANDOFF.md?',
        a: 'With manual workflows, inspect git diff and your last terminal output to brief Codex manually. With Herdall running passively in the background, Baton Pass v2 retains your locked initial_goal, active plan, checklist progress, and Turn N-1 outcome even after a sudden HTTP 429 lockout.',
      },
      {
        q: 'Can I also hand off from Claude Code to Gemini CLI or OpenCode?',
        a: 'Yes. Herdall Baton Pass v2 outputs a clean agent-agnostic Markdown brief to your clipboard (herdall handoff --copy) and offers 1-tap Read-Only Plan Mode launchers for installed backup CLIs like Codex CLI and Gemini CLI.',
      },
    ],
    related: [
      { href: '/features/baton-pass', label: 'Baton Pass v2 Technical Overview' },
      { href: '/agents/claude-code', label: 'Claude Code Integration' },
      { href: '/agents/codex-cli', label: 'Codex CLI Integration' },
      { href: '/compare', label: 'Herdall vs agentproto & Alternatives' },
    ],
  },

  // 17. /guides/monitor-claude-code-iphone-dynamic-island
  {
    route: '/guides/monitor-claude-code-iphone-dynamic-island',
    title: 'How to Monitor Claude Code & Codex on iPhone Dynamic Island (Wi-Fi + 5G E2EE) | Herdall',
    description:
      'Step-by-step guide to tracking Claude Code, Codex CLI, Antigravity & 9+ coding agents on iPhone Dynamic Island Live Activities, Home Widgets, and Android 16 Live Updates, with end-to-end encrypted sync.',
    h1: 'How to Monitor Claude Code & Codex on iPhone Dynamic Island',
    metaNote: 'Published December 22, 2026 · Native iOS Live Activities, Home Screen Widgets & Android 16 Promoted Live Updates',
    lead: '<strong>Direct answer:</strong> To track live Claude Code, Codex CLI, and Antigravity runs on your iPhone’s <strong>Dynamic Island</strong> and Lock Screen without routing source metadata through a cloud account or GitHub Gist, install the MIT open-source <strong>Herdall</strong> daemon on macOS or Linux, run <code>herdall pair</code>, and scan the single-use QR code in the Herdall iOS app (<a href="https://apps.apple.com/us/app/herdall/id6845359298" target="_blank" rel="noopener noreferrer">App Store</a>). Updates stream over pinned TLS 1.3 on Wi-Fi and fail over to end-to-end encrypted 5G in 2.5 seconds.',
    navActive: 'guides',
    datePublished: '2026-12-22',
    breadcrumbs: [
      { name: 'Guides', route: '/guides' },
      { name: 'iPhone Dynamic Island Guide', route: '/guides/monitor-claude-code-iphone-dynamic-island' },
    ],
    howTo: {
      name: 'How to monitor Claude Code and Codex on iPhone Dynamic Island with Herdall',
      totalTime: 'PT2M',
      steps: [
        {
          name: 'Install Herdall on macOS or Linux',
          text: 'Run brew install --cask herdall-dev/tap/herdall (or download the notarized macOS DMG, or use install-linux.sh on a VPS).',
        },
        {
          name: 'Set up passive agent hooks',
          text: 'Run herdall setup (or complete the 3-step macOS Setup Wizard) to install fail-open (<50ms) hooks for Claude Code, Codex CLI, Antigravity, Gemini CLI, and other installed agents.',
        },
        {
          name: 'Pair your iPhone via single-use QR',
          text: 'Install Herdall from the iOS App Store, run herdall pair on your host, and scan the QR code to enable direct LAN TLS 1.3, 5G E2EE Relay, Dynamic Island Live Activities, and Home Screen Widgets.',
        },
      ],
    },
    bodyHtml: `
      <h2>Three Approaches to Monitoring Coding Agents on iPhone</h2>
      <div class="table-wrap">
        <table>
          <caption>Ways to track Claude Code and Codex from an iPhone (December 2026)</caption>
          <thead>
            <tr>
              <th scope="col">Option</th>
              <th scope="col">Live Dynamic Island</th>
              <th scope="col">Transport / Privacy</th>
              <th scope="col">Agents Supported</th>
              <th scope="col">Android Support</th>
            </tr>
          </thead>
          <tbody>
            <tr>
              <td><strong>Herdall (v0.8.2)</strong></td>
              <td><span class="badge-yes">Yes + Home Widgets</span></td>
              <td><span class="badge-yes">LAN TLS 1.3 &rarr; 5G E2EE</span> (0 accounts)</td>
              <td><span class="badge-yes">9+ harnesses</span></td>
              <td><span class="badge-yes">Android 16 Live Updates</span></td>
            </tr>
            <tr>
              <td><strong>Claude <code>/remote-control</code></strong></td>
              <td><span class="badge-no">No (app + push)</span></td>
              <td><span class="badge-no">Anthropic cloud account</span></td>
              <td><span class="badge-no">Claude Code only</span></td>
              <td><span class="badge-partial">Claude app</span></td>
            </tr>
            <tr>
              <td><strong>ClaudeWatch (<code>claude-island</code>)</strong></td>
              <td><span class="badge-yes">Yes (Gist sync)</span></td>
              <td><span class="badge-partial">Private GitHub Gist polling</span></td>
              <td><span class="badge-no">Claude Code only</span></td>
              <td><span class="badge-no">iOS only</span></td>
            </tr>
            <tr>
              <td><strong>Mac Notch Apps (Claude Island / Vibe Island)</strong></td>
              <td><span class="badge-no">MacBook notch only</span></td>
              <td><span class="badge-yes">Local Mac only</span></td>
              <td><span class="badge-partial">1–2 agents</span></td>
              <td><span class="badge-no">No</span></td>
            </tr>
          </tbody>
        </table>
      </div>

      <h2>Step-by-Step Setup (Under 2 Minutes)</h2>
      ${renderCodeBlock(
        'di-setup',
        'Install, set up hooks, and pair iPhone Dynamic Island',
        `# 1. Install Herdall on macOS (or use install-linux.sh on Linux/VPS)
brew install --cask herdall-dev/tap/herdall

# 2. Install passive hooks (<50ms fail-open), start the daemon, and print a
#    single-use QR code (embeds SHA-256 TLS pin + E2EE key)
herdall setup --pair

# Optional: hide project names & prompts from iOS Lock-Screen APNs alerts
herdall relay privacy on`,
      )}
      <p>Once paired, Herdall automatically starts a <strong>Live Activity</strong> in your Dynamic Island whenever an agent enters an active run — showing elapsed tabular time, active repository/branch, phase progress (<code>Read · Edit · Build · Done</code>), folded subagent counts, and 5h/7d quota status. Tap the Dynamic Island to jump straight into the <strong>Decision Inbox</strong>, live mission checklist, touched-file preview, or waiting approval gate.</p>

      <h2>What About Privacy on Apple’s Push Network (APNs)?</h2>
      <p>Apple requires readable alert and Live Activity fields to render on the Lock Screen, so the session title, status, host name, and a short summary such as the current step, command, or question pass through the relay to Apple. The relay does not store or log them. Herdall gives you two strict privacy escapes: run <code>herdall relay privacy on</code> (<strong>Hide Details on Lock Screen</strong>) so remote iOS alerts show only generic copy (<em>“An agent needs your attention”</em>) and pause Relay Live Activities, or configure your own Apple Developer <code>.p8</code> key directly with <code>herdall apns configure</code>. On Android, notifications are always AES-256-GCM end-to-end encrypted before reaching FCM.</p>
    `,
    faqs: [
      {
        q: 'Does Dynamic Island keep updating when I leave Wi-Fi and switch to 5G?',
        a: 'Yes. Herdall probes direct LAN/Tailscale addresses for up to 2.5 seconds and automatically fails over to the P-256 ECDH + AES-256-GCM E2EE relay (relay.herdall.dev) on 5G, then upgrades back to direct LAN when you return home.',
      },
      {
        q: 'Can I monitor multiple Macs and a Linux VPS in the same Dynamic Island workflow?',
        a: 'Yes. Pair multiple hosts to the same iPhone — push notifications and Live Activities are scoped per host, and the v0.8.1 Decision Inbox includes a quick host switcher.',
      },
      {
        q: 'Does Herdall work on Android with equivalent live lock-screen tracking?',
        a: 'Yes. Android uses Android 16 Promoted Ongoing Live Updates, Home Screen Widgets, and end-to-end encrypted Firebase Cloud Messaging so Google/FCM cannot read your alert text.',
      },
    ],
    related: [
      { href: '/compare', label: 'Herdall vs ClaudeWatch & Agentfy' },
      { href: '/guides/remote-approve-claude-code-from-phone', label: 'Safe Remote Approvals Guide' },
      { href: '/agents/claude-code', label: 'Claude Code Integration' },
      { href: '/agents/codex-cli', label: 'Codex CLI Integration' },
    ],
  },

  // 18. /guides/remote-approve-claude-code-from-phone
  {
    route: '/guides/remote-approve-claude-code-from-phone',
    title: 'How to Safely Approve Claude Code Tool Calls from Your Phone Without Cloud Accounts | Herdall',
    description:
      'Compare cloud remote control, DIY ntfy/Telegram webhooks, and Herdall’s opt-in Risk-Tiered Permission Approval Gate with renewable leases, diff previews, 2-step High-Risk guards, and zero cloud accounts.',
    h1: 'How to Safely Approve Claude Code Tool Calls from Your Phone',
    metaNote: 'Published December 22, 2026 · Opt-in only (OFF by default) · Works on Claude Code, Codex CLI & OpenCode',
    lead: '<strong>Direct answer:</strong> Avoid wiring raw Claude Code hooks to plaintext Telegram or <code>ntfy.sh</code> bots that expose commands and file paths to third-party brokers with no diff preview. Use <strong>Herdall’s opt-in Permission Approval Gate</strong> — OFF by default, individually authorized per paired phone, end-to-end encrypted (LAN TLS 1.3 or P-256 ECDH + AES-256-GCM), with full diff previews, 2-step High-Risk confirmation, renewable 9-minute leases, and automatic cancellation if you answer in your terminal.',
    navActive: 'guides',
    datePublished: '2026-12-22',
    breadcrumbs: [
      { name: 'Guides', route: '/guides' },
      { name: 'Remote Tool Approvals Guide', route: '/guides/remote-approve-claude-code-from-phone' },
    ],
    howTo: {
      name: 'How to enable safe opt-in remote tool approvals for Claude Code with Herdall',
      totalTime: 'PT2M',
      steps: [
        {
          name: 'Pair your phone and verify E2EE transport',
          text: 'Run herdall pair and scan the single-use QR code so your phone shares a pinned TLS 1.3 fingerprint and per-device 256-bit E2EE authentication key.',
        },
        {
          name: 'Opt in to the agent PermissionRequest hook',
          text: 'Open Herdall Settings -> Agents on your Mac and enable the approval gate for Claude Code (or Codex CLI / OpenCode). Herdall remains strictly passive unless you explicitly opt in.',
        },
        {
          name: 'Authorize that specific device for approvals',
          text: 'Open Herdall Settings -> Devices and explicitly authorize your paired phone. Lost phones can be revoked in one click with a signed offline relay revocation proof.',
        },
      ],
    },
    bodyHtml: `
      <h2>Why DIY Telegram / <code>ntfy.sh</code> Approval Bots Are Risky</h2>
      <ul>
        <li><strong>Plaintext Leakage:</strong> Raw shell commands, file paths, repository names, and arguments traverse third-party notification brokers in readable JSON.</li>
        <li><strong>No High-Risk Friction:</strong> A pocket tap or rushed notification click can approve destructive commands (<code>rm -rf</code>, <code>git push --force</code>, migrations) without seeing a diff or risk tier.</li>
        <li><strong>Stale Orphaned Prompts:</strong> If you answer in your terminal at your desk, webhook buttons stay live on your phone and silently fail or misfire later.</li>
      </ul>

      <h2>Security Layers Inside Herdall’s Approval Gate</h2>
      <div class="table-wrap">
        <table>
          <caption>Defense-in-depth safeguards in Herdall v0.8.2 remote approvals</caption>
          <thead>
            <tr>
              <th scope="col">Safeguard</th>
              <th scope="col">Behavior</th>
            </tr>
          </thead>
          <tbody>
            <tr>
              <td><strong>Passive &amp; OFF by Default</strong></td>
              <td>Requires <em>two</em> explicit opt-ins: enabling the agent hook AND authorizing the specific paired device on your host.</td>
            </tr>
            <tr>
              <td><strong>Never 1-Tap Allow on Lock Screen</strong></td>
              <td>Lock-screen actions expose safe triage (<code>On Mac</code> / <code>Mute</code>) only; approving always requires unlocking into the app and reading the exact command/diff.</td>
            </tr>
            <tr>
              <td><strong>Risk Classifier &amp; 2-Step High-Risk Guard</strong></td>
              <td>Classifies calls as Low, Medium, or High risk and requires deliberate 2-step confirmation for destructive operations.</td>
            </tr>
            <tr>
              <td><strong>Renewable 9-Minute Lease</strong></td>
              <td>On Claude Code and Codex CLI, tap <strong>More time</strong> (+60s per tap, up to 540s) while keeping fail-open behavior intact.</td>
            </tr>
            <tr>
              <td><strong>Terminal Auto-Cancellation</strong></td>
              <td>Answering in Claude Code or OpenCode automatically dismisses the waiting mobile card as <code>answered_on_host</code>.</td>
            </tr>
            <tr>
              <td><strong>30-Minute Session Rule Audit &amp; Revoke</strong></td>
              <td>Inspect or revoke any temporary session allow rule right from the mobile app (added in v0.8.0).</td>
            </tr>
            <tr>
              <td><strong>Deny &amp; Steer + Zero-TCC Idle Reply</strong></td>
              <td>Deny a tool call and redirect using strictly on-device voice dictation (zero cloud audio), or reply directly to idle CLI sessions.</td>
            </tr>
          </tbody>
        </table>
      </div>

      <h2>Per-Agent Approval Realities (Verified Behavior)</h2>
      <p>Different coding agents handle hooks differently, so Herdall surfaces verified behavior rather than pretending every harness is identical:</p>
      <ul>
        <li><strong>Claude Code:</strong> Terminal prompt remains live alongside the hook; supports renewable 9-minute lease and terminal auto-cancellation.</li>
        <li><strong>Codex CLI:</strong> Waits behind the hook (shows “Waiting for approval in Herdall”); supports renewable 9-minute lease; Esc cancels cleanly.</li>
        <li><strong>OpenCode:</strong> Prompt stays live alongside the plugin gate; replies in either place cancel the waiting card by <code>requestID</code>.</li>
        <li><strong>Antigravity &amp; Cline:</strong> Strictly passive-only so native sandbox-escape and out-of-workspace prompts are never bypassed.</li>
      </ul>
    `,
    faqs: [
      {
        q: 'What happens if my phone is offline or loses 5G during a permission prompt?',
        a: 'Herdall’s gate hook fails open safely: if the daemon disconnects, errors, or the lease expires without a reply, control returns immediately to your terminal prompt instead of hanging your coding agent.',
      },
      {
        q: 'Can I revoke a lost phone so it can never send an approval again?',
        a: 'Yes. Run herdall devices revoke <id> (or click Revoke in Settings -> Devices). Herdall deletes local authorization and publishes a cryptographically signed HMAC revocation proof to the relay so the device stays blocked even while your Mac sleeps.',
      },
      {
        q: 'Does Deny & Steer voice dictation send audio to a cloud server?',
        a: 'No. Herdall enforces strictly on-device speech recognition (requiresOnDeviceRecognition on iOS; API 31+ createOnDeviceSpeechRecognizer on Android) and fails closed if offline recognition is unavailable.',
      },
    ],
    related: [
      { href: '/security', label: 'Security Model' },
      { href: '/agents/claude-code', label: 'Claude Code Integration' },
      { href: '/compare', label: 'Herdall vs DIY ntfy / Telegram' },
      { href: '/guides/monitor-claude-code-iphone-dynamic-island', label: 'Dynamic Island Guide' },
    ],
  },

  // 19. /guides/monitor-vps-coding-agents-zero-open-ports
  {
    route: '/guides/monitor-vps-coding-agents-zero-open-ports',
    title: 'How to Monitor Remote Linux VPS Coding Agents from iPhone & Android (Zero Open Ports) | Herdall',
    description:
      'Step-by-step tutorial to monitor Claude Code, Codex CLI, Gemini CLI, or OpenCode running in tmux on a remote Ubuntu/Debian/ARM64 VPS from your phone with zero open inbound firewall ports.',
    h1: 'How to Monitor Remote Linux VPS Coding Agents Without Opening Ports',
    metaNote: 'Published December 22, 2026 · Ubuntu, Debian, Fedora, Arch (x86_64 & aarch64) · Multi-host Decision Inbox',
    lead: '<strong>Direct answer:</strong> Instead of exposing a dashboard port behind Nginx or squinting at <code>tmux</code> over mobile SSH, install Herdall’s SHA-256-verified Linux daemon (<code>install-linux.sh</code>), run <code>herdall setup --profile vps --pair</code>, and enable <code>loginctl enable-linger "$USER"</code>. Your VPS initiates an outbound end-to-end encrypted connection with <strong>zero open inbound ports</strong> and shows up inside your iPhone or Android Decision Inbox right next to your MacBook.',
    navActive: 'guides',
    datePublished: '2026-12-22',
    breadcrumbs: [
      { name: 'Guides', route: '/guides' },
      { name: 'Monitor VPS Coding Agents', route: '/guides/monitor-vps-coding-agents-zero-open-ports' },
    ],
    howTo: {
      name: 'How to monitor remote Linux VPS coding agents with zero open inbound ports',
      totalTime: 'PT3M',
      steps: [
        {
          name: 'Install the SHA-256-verified Herdall Linux binary',
          text: 'Run install-linux.sh on your x86_64 or aarch64 VPS to verify checksums and install the binary to ~/.herdall/bin/herdall with 0700 permissions, then add ~/.herdall/bin to PATH in ~/.bashrc (or ~/.zshrc).',
        },
        {
          name: 'Run guided VPS setup and scan the relay-only QR',
          text: 'Run herdall setup --profile vps --pair to configure passive hooks, systemd --user, and outbound-only E2EE Relay pairing without advertising private container IPs.',
        },
        {
          name: 'Persist the daemon across SSH logouts',
          text: 'Run loginctl enable-linger "$USER" so systemd --user keeps streaming after you disconnect from SSH, while KillMode=process ensures daemon restarts never kill active tmux agent sessions.',
        },
      ],
    },
    bodyHtml: `
      <h2>Why SSH + <code>tmux</code> Falls Short on Mobile</h2>
      <p>Running long Claude Code or Codex CLI jobs inside <code>tmux</code> on a Hetzner, DigitalOcean, or AWS EC2 box is great for uptime — until you step away from your laptop. You don’t get push alerts when a task blocks or hits a 5-hour limit, you can’t glance at a progress ring on your Dynamic Island, and typing approvals into a tiny phone SSH client is error-prone.</p>

      <h2>Complete Zero-Port VPS Setup</h2>
      ${renderCodeBlock(
        'guide-vps-setup',
        'Run on your Ubuntu, Debian, Fedora, or Arch VPS (x86_64 / aarch64)',
        `# 1. Install SHA-256-verified binary into ~/.herdall/bin/herdall (0700)
curl -fsSL https://raw.githubusercontent.com/Herdall-Dev/herdall-releases/main/scripts/install-linux.sh | sh

# 2. Add herdall to PATH for this and future shells (zsh: use ~/.zshrc)
echo 'export PATH="$HOME/.herdall/bin:$PATH"' >> ~/.bashrc
. ~/.bashrc

# 3. Keep your daemon alive after closing SSH
loginctl enable-linger "$USER"

# 4. Configure hooks, systemd --user, outbound E2EE Relay, and print QR
herdall setup --profile vps --pair

# 5. Verify health
herdall doctor
systemctl --user status herdall`,
      )}

      <p>Restart any agent session that is already open so it picks up the hooks. For Codex CLI, type <code>/hooks</code> once and trust Herdall. Pairing a server needs Herdall 0.5 or later on your phone; earlier versions reject the relay-only QR code. If no QR code appears, run <code>herdall doctor</code>, fix what it reports, then run <code>herdall pair</code>.</p>

      <h2>Hardening Details Built for Cloud Servers</h2>
      <ul>
        <li><strong>Firewall Stays Completely Closed:</strong> In <code>--profile vps</code> mode, pairing uses a relay-only QR that omits LAN IPs while keeping the 43-character ECDH fingerprint intact. Your UFW / security group needs zero inbound rules for Herdall.</li>
        <li><strong>Automatic Virtual NIC Filtering:</strong> Ignores <code>docker*</code>, <code>br-*</code>, <code>veth*</code>, <code>virbr*</code>, <code>cni*</code>, <code>flannel*</code>, <code>cali*</code>, <code>cilium*</code>, <code>podman*</code>, and <code>wg*</code> interfaces automatically.</li>
        <li><strong><code>KillMode=process</code> Safety:</strong> Upgrading or restarting the Herdall daemon never sends SIGTERM to your active Claude Code, Codex CLI, or <code>tmux</code> child processes.</li>
        <li><strong>Inode-Verified File Previews:</strong> Linux previews check <code>/proc/self/fd</code> canonical paths and <code>(st_dev, st_ino)</code> identity (rejecting unlinked <code>(deleted)</code> paths), redact secrets, and cap reads at 96 KiB.</li>
        <li><strong>Optional Self-Hosted Relay:</strong> Prefer your own infrastructure? Deploy <a href="https://github.com/Herdall-Dev/herdall/tree/main/relay"><code>relay/</code></a> to your own Cloudflare account and run <code>herdall relay url https://your-relay.example.com</code>.</li>
      </ul>

      <h2>Managing a Mac + VPS Fleet from One Phone</h2>
      <p>With Herdall v0.8.2, one iPhone or Android device pairs with multiple hosts (<code>paired_hosts_v2</code>). Use the <strong>Decision Inbox host switcher</strong> to jump straight from your MacBook Pro to your production build VPS whenever an agent finishes or waits for input.</p>
    `,
    faqs: [
      {
        q: 'What CPU architectures and Linux distros are supported?',
        a: 'Herdall ships prebuilt SHA-256-verified binaries for both x86_64 and aarch64 (ARM64) Linux hosts using systemd --user (Ubuntu, Debian, Fedora, Arch, and similar distributions).',
      },
      {
        q: 'Can I monitor my VPS while keeping UFW/iptables set to deny all inbound traffic (except SSH)?',
        a: 'Yes. The daemon initiates an outbound TLS WebSocket to relay.herdall.dev (or your self-hosted relay) encrypted end-to-end with P-256 ECDH + AES-256-GCM.',
      },
      {
        q: 'Does herdall-relay store any code or logs from my VPS?',
        a: 'No. The relay stores no code, session titles, or logs, and deletes idle rooms after 30 days. Live sessions and file previews are end-to-end encrypted. iPhone lock-screen alerts and Live Activities pass through it as readable text (session title, status, host name, and a short summary such as the current step, command, or question) on the way to Apple; run herdall relay privacy on to send generic text only.',
      },
    ],
    related: [
      { href: '/docs/linux-vps', label: 'Linux / VPS Technical Reference' },
      { href: '/security', label: 'Self-Hosting the E2EE Relay' },
      { href: '/guides/claude-code-5-hour-limit-handoff', label: '5-Hour Limit Handoff Guide' },
      { href: '/guides/monitor-claude-code-iphone-dynamic-island', label: 'iPhone Dynamic Island Guide' },
    ],
  },
];

// Write all generated HTML pages
let generatedCount = 0;
for (const page of PAGES) {
  const relDir = page.route.replace(/^\/+/, '');
  const outDir = path.join(SITE_DIR, relDir);
  fs.mkdirSync(outDir, { recursive: true });
  const outPath = path.join(outDir, 'index.html');
  fs.writeFileSync(outPath, renderPage(page), 'utf8');
  generatedCount += 1;
}

// Hand-written pages keep their own content but share the header and footer above.
function syncChrome(file) {
  const target = path.join(SITE_DIR, file);
  let html = fs.readFileSync(target, 'utf8');
  for (const [name, content] of [
    ['site-header', renderHeader()],
    ['site-footer', renderFooter()],
  ]) {
    const pattern = new RegExp(`(<!-- ${name} -->)[\\s\\S]*?(<!-- /${name} -->)`);
    if (!pattern.test(html)) throw new Error(`${file}: missing <!-- ${name} --> markers`);
    html = html.replace(pattern, (_, open, close) => `${open}\n    ${content}\n    ${close}`);
  }
  html = html
    .replace(/href="\/styles\.css[^"]*"/, `href="${STYLES_URL}"`)
    .replace(/src="\/app\.js[^"]*"/, `src="${SCRIPT_URL}"`);
  fs.writeFileSync(target, html, 'utf8');
}

for (const file of ['index.html', '404.html', 'privacy/index.html', 'support/index.html']) syncChrome(file);

// Generate canonical sitemap.xml covering hand-authored + generated routes (all 200 OK, zero trailing slashes except /)
const SITEMAP_ENTRIES = [
  { loc: `${ORIGIN}/`, priority: '1.0', changefreq: 'weekly' },
  { loc: `${ORIGIN}/guides`, priority: '0.9', changefreq: 'weekly' },
  { loc: `${ORIGIN}/guides/claude-code-5-hour-limit-handoff`, priority: '0.9', changefreq: 'weekly' },
  { loc: `${ORIGIN}/guides/monitor-claude-code-iphone-dynamic-island`, priority: '0.9', changefreq: 'weekly' },
  { loc: `${ORIGIN}/guides/remote-approve-claude-code-from-phone`, priority: '0.9', changefreq: 'weekly' },
  { loc: `${ORIGIN}/guides/monitor-vps-coding-agents-zero-open-ports`, priority: '0.9', changefreq: 'weekly' },
  { loc: `${ORIGIN}/agents`, priority: '0.9', changefreq: 'weekly' },
  { loc: `${ORIGIN}/compare`, priority: '0.9', changefreq: 'weekly' },
  { loc: `${ORIGIN}/features/baton-pass`, priority: '0.9', changefreq: 'weekly' },
  { loc: `${ORIGIN}/docs/linux-vps`, priority: '0.9', changefreq: 'weekly' },
  ...AGENT_DEFINITIONS.map((a) => ({
    loc: `${ORIGIN}/agents/${a.slug}`,
    priority: ['claude-code', 'codex-cli', 'antigravity'].includes(a.slug) ? '0.9' : '0.8',
    changefreq: 'weekly',
  })),
  { loc: `${ORIGIN}/security`, priority: '0.8', changefreq: 'monthly' },
  { loc: `${ORIGIN}/changelog`, priority: '0.8', changefreq: 'weekly' },
  { loc: `${ORIGIN}/support`, priority: '0.7', changefreq: 'monthly' },
  { loc: `${ORIGIN}/privacy`, priority: '0.5', changefreq: 'monthly' },
];

const sitemapXml = `<?xml version="1.0" encoding="UTF-8"?>
<urlset xmlns="http://www.sitemaps.org/schemas/sitemap/0.9">
${SITEMAP_ENTRIES.map(
  (u) => `  <url>
    <loc>${u.loc}</loc>
    <lastmod>${LASTMOD}</lastmod>
    <changefreq>${u.changefreq}</changefreq>
    <priority>${u.priority}</priority>
  </url>`,
).join('\n')}
</urlset>
`;

fs.writeFileSync(path.join(SITE_DIR, 'sitemap.xml'), sitemapXml, 'utf8');
console.log(`Generated ${generatedCount} static pages and sitemap.xml (${SITEMAP_ENTRIES.length} canonical URLs).`);
