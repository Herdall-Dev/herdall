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
const LASTMOD = '2027-01-02';
const VERSION = '1.7.0';
const RELEASE_DATE = '2 January 2027';
// The command prints the same entry.
const DEVIN_PLUGIN = fs
  .readFileSync(path.resolve(__dirname, '..', 'src/cli/cloud.rs'), 'utf8')
  .match(/fn devin_plugin\(\)[^]*?r#"([^]*?)"#/)[1];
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

function renderFaqSection(faqs, heading = 'Questions') {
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
        <h2 id="related-heading">Read next</h2>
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
    name: 'Claude Code',
    shortName: 'Claude Code',
    title: 'Claude Code monitor for iPhone, Android and Mac | Herdall',
    description:
      'See when Claude Code needs approval, finishes or nears its 5-hour limit, from your menu bar or phone. You can also answer its permission prompts there.',
    h1: 'Know when Claude Code needs you',
    lead: 'Claude Code stops to ask something while you’re in another window or another room. Herdall shows you in the menu bar and on your phone, along with what’s left of your 5-hour and weekly limits.',
    hookSummary: 'Hooks in ~/.claude/settings.json, plus the status line, which is where your limits come from. Your own status line keeps running.',
    highlights: [
      ['Answer permission prompts', 'Off until you turn it on, one phone at a time. You see the command or the diff first. The prompt stays open in your terminal, so you can answer in either place.'],
      ['See your limits before you hit them', '5-hour, weekly and, if you have one, your spend limit. At 25% left, Herdall suggests another agent. If the limit is gone but resets within a day, it tells you when.'],
      ['Hand the task to another agent', 'Herdall writes a brief from your own messages, Claude’s last answers, the plan and the state of the repo. Paste it into any agent, start Codex or Gemini CLI read-only, or start Antigravity with it in a terminal on your Mac.'],
      ['Tell sessions apart', 'Each shows its title, project and what it’s doing. Open one to see its pull request and lines changed. In the Mac window you can group them by project.'],
      ['Errors look different from Esc', 'A turn that dies on an API error sends an alert. Pressing Esc doesn’t.'],
      ['Send a note or pause a turn', 'Also off by default. A note reaches Claude after its current tool call or at the end of the turn.'],
      ['Reply when it’s done', 'Your next message goes into the session you left open, as if you typed it there. Off until you turn it on in the Mac app, with a second switch for phones. Needs Claude Code 2.1.336 or later.'],
    ],
    setupCode: `brew install --cask herdall-dev/tap/herdall
herdall setup --pair`,
    faqs: [
      {
        q: 'Can Herdall break an older Claude Code?',
        a: 'It’s built not to. Up to version 2.1.83, one unknown hook name turns off every hook in the file, yours included. So Herdall checks your version and only adds hooks it supports.',
      },
      {
        q: 'How long does Claude Code wait for my answer?',
        a: 'One minute by default. You can add a minute at a time, up to nine in total. After that, answer in your terminal. If you answer there first, the request disappears from your phone.',
      },
    ],
  },
  {
    slug: 'codex-cli',
    name: 'Codex CLI',
    shortName: 'Codex CLI',
    title: 'Codex CLI monitor for Mac, Linux and your phone | Herdall',
    description:
      'See what Codex CLI is doing, when it needs approval and how much of your limit is left, from your Mac menu bar, a Linux terminal or your phone.',
    h1: 'Keep an eye on Codex CLI',
    lead: 'See what each Codex session is working on, whether it’s waiting for you, and what’s left of your 5-hour and weekly limits. It’s also a good place to send a task when Claude Code runs out.',
    hookSummary: 'Hooks in ~/.codex/hooks.json. Codex skips new hooks until you trust them, so type /hooks once and trust Herdall’s.',
    highlights: [
      ['Limits and context', '5-hour, weekly and, if you have one, your spend limit. Also how full the context window is.'],
      ['Answer approval requests', 'Off until you turn it on in the Mac app. Codex asks Herdall first and waits. If you don’t answer, it shows its own prompt. Pressing Esc in the terminal cancels the turn.'],
      ['Pick up where another agent stopped', 'Herdall copies the handoff brief and opens the Codex app, or starts Codex in a read-only sandbox so it only proposes a plan.'],
      ['Two agents, one file', 'If Codex and another agent both edit the same file within five minutes, Herdall flags it and alerts your phone. Separate git worktrees don’t count.'],
    ],
    setupCode: `brew install --cask herdall-dev/tap/herdall
herdall setup --pair

# Then, inside Codex, trust Herdall's hooks:
# /hooks`,
    faqs: [
      {
        q: 'I installed Herdall but Codex doesn’t show up. Why?',
        a: 'Most likely the hooks aren’t trusted yet. Type /hooks in Codex and trust Herdall’s. You need to do this again when an update changes them. herdall doctor tells you if Codex is still skipping any.',
      },
      {
        q: 'Can I move a half-finished Claude Code task to Codex?',
        a: 'Yes. Run herdall handoff --to codex --copy and paste the result into Codex. It’s a brief, not a transcript, so Codex is told to compare it with the repo and report back before it changes anything.',
      },
    ],
  },
  {
    slug: 'antigravity',
    name: 'Google Antigravity',
    shortName: 'Antigravity',
    title: 'Google Antigravity monitor for Mac and phone | Herdall',
    description:
      'See what Google Antigravity and its subagents are doing, what it’s asking to run, and how much of your limit is left. You approve in Antigravity itself.',
    h1: 'Follow Google Antigravity and its subagents',
    lead: 'Herdall shows what Antigravity is doing and tells you when it needs you. You can’t approve from Herdall here. You do that in Antigravity.',
    hookSummary: 'Hooks in ~/.gemini/config/hooks.json, plus the Antigravity CLI status line, which is where limits and context use come from. Your own status line keeps running.',
    highlights: [
      ['Subagents stay with their parent', 'You see one session with a count of running subagents, not a separate entry for each.'],
      ['See what it’s asking for', 'When Antigravity waits for confirmation, Herdall shows the tool and the command or file. You answer in Antigravity.'],
      ['Read the result', 'You get Antigravity’s closing message. If it ends with a question, that’s shown separately.'],
      ['Limits, context and plan', 'The 5-hour and weekly limits, context use, and the plan’s steps as they’re ticked off.'],
    ],
    setupCode: `brew install --cask herdall-dev/tap/herdall
herdall setup --pair`,
    faqs: [
      {
        q: 'Why can’t I approve Antigravity from my phone?',
        a: 'Antigravity has no hook for answering its permission prompts, and it doesn’t let hooks skip its sandbox checks. So Herdall only shows you what it’s waiting for.',
      },
      {
        q: 'Can I hand an Antigravity task to another agent?',
        a: 'Yes. Herdall writes a brief you paste into the next agent. It works the other way too. On a Mac, Herdall can start Antigravity with the brief in a terminal, in plan mode, if you have its agy command.',
      },
    ],
  },
  {
    slug: 'gemini-cli',
    name: 'Gemini CLI',
    shortName: 'Gemini CLI',
    title: 'Gemini CLI monitor and alerts for Mac and phone | Herdall',
    description:
      'Get an alert on your phone when Gemini CLI finishes, fails or needs an answer. Works on Mac and Linux. Herdall can’t show how much of your Gemini limit is left.',
    h1: 'Get told when Gemini CLI is done',
    lead: 'Start a long run and go do something else. Your phone tells you when it finishes, fails or asks a question. Herdall can’t show how much of your limit or context is left, because Gemini CLI doesn’t tell its hooks. Google no longer lets personal accounts sign in to it, so you need a paid API key.',
    hookSummary: 'Hooks in ~/.gemini/settings.json. In a folder Gemini doesn’t trust, they stay silent.',
    highlights: [
      ['Alerts worth getting', 'Your phone and your Mac alert you to questions, errors and turns that took a minute or more. You choose which ones.'],
      ['Deny is final, allow isn’t', 'With approvals on, you can answer for shell commands and file edits. Deny blocks the tool. After Allow, Gemini may still ask in the terminal.'],
      ['A backup if you have an API key', 'Paste the handoff brief into Gemini CLI, or start it in plan mode so it only proposes next steps. Herdall lists it after the agents that still have some of their limit left.'],
      ['Limits, after the fact', 'No live number. Once Gemini stops on a limit, Herdall says so and offers a handoff.'],
    ],
    setupCode: `brew install --cask herdall-dev/tap/herdall
herdall setup --pair`,
    faqs: [
      {
        q: 'Gemini CLI sends me to Antigravity. What now?',
        a: 'Google no longer lets personal accounts sign in to Gemini CLI. It still runs with a paid API key. With a personal account, use Antigravity CLI. Herdall works with that too, and also shows how much of its limit is left.',
      },
      {
        q: 'Gemini CLI doesn’t show up. What should I check?',
        a: 'Restart Gemini if it was already open, and make sure it trusts the folder. Then run herdall doctor, which tells you if hooks are turned off or your version is too old.',
      },
    ],
  },
  {
    slug: 'cursor',
    name: 'Cursor and Grok Build',
    shortName: 'Cursor and Grok Build',
    title: 'Cursor and Grok Build monitor for Mac and phone | Herdall',
    description:
      'See Cursor and Grok Build runs next to your terminal agents, get told when two agents edit the same file, and jump back to the right window.',
    h1: 'Watch Cursor and Grok Build with your other agents',
    lead: 'Herdall puts them in one list with Claude Code, Codex and the rest, with whoever needs you on top. You don’t get live limits or context use, because neither one reports them.',
    hookSummary: 'Hooks in ~/.cursor/hooks.json for Cursor and ~/.grok/hooks/herdall.json for Grok Build.',
    highlights: [
      ['Two agents, one file', 'If two running agents edit the same file within five minutes, Herdall flags it and alerts your phone. Separate git worktrees don’t count.'],
      ['Jump back to the window', 'On a Mac, Cmd+Shift+H takes you to the next agent waiting for you. For Cursor, it opens the project’s window.'],
      ['Deny works, allow means “not blocked”', 'With approvals on, you can answer for shell commands and MCP calls, and in Grok Build for file edits too. Deny blocks the tool. After Allow, they may still run their own check. With approvals off, Herdall can’t tell when Cursor is waiting for you.'],
      ['Limits only once you hit them', 'Grok Build tells Herdall when it stops on a limit. Cursor sometimes does, when the session ends.'],
    ],
    setupCode: `brew install --cask herdall-dev/tap/herdall
herdall setup --pair`,
    faqs: [
      {
        q: 'Can I hand a Cursor task to another agent?',
        a: 'Yes. Herdall writes a brief you paste into the next agent. To hand a task to Cursor or Grok Build, you paste it there yourself.',
      },
    ],
  },
  {
    slug: 'opencode',
    name: 'OpenCode',
    shortName: 'OpenCode',
    title: 'OpenCode monitor for Mac, Linux and your phone | Herdall',
    description:
      'See when OpenCode is working, waiting or done, and answer its permission prompts from your menu bar or phone. Open source, no account.',
    h1: 'See what OpenCode is up to',
    lead: 'See your OpenCode sessions in the menu bar and on your phone, whether they run on a Mac or a Linux server. If they’re on a Mac, you can answer permission prompts from there too.',
    hookSummary: 'One plugin file, ~/.config/opencode/plugins/herdall.js. It works with OpenCode 1.x and 2.x.',
    highlights: [
      ['Answer in either place', 'Off until you turn it on in the Mac app. OpenCode’s own prompt stays open, and the first answer counts.'],
      ['Context use', 'A percentage when Herdall knows the model’s context size, otherwise a token count.'],
      ['Spot a stuck run', 'Herdall marks a session when the same step fails three times in a row, or when a tool has been silent for five minutes.'],
      ['Limits only once you hit them', 'OpenCode doesn’t report how much is left. When it hits a limit, Herdall shows it and offers a handoff brief.'],
    ],
    setupCode: `brew install --cask herdall-dev/tap/herdall
herdall setup --pair`,
    faqs: [
      {
        q: 'Can I run everything myself?',
        a: 'Yes. Herdall and its relay are both MIT licensed. Deploy the relay to your own Cloudflare account and run herdall relay url https://your-relay.example. The catch: iPhone alerts then stop when the app is closed.',
      },
      {
        q: 'What doesn’t work in OpenCode 2.x?',
        a: 'Permission prompts work. Questions show up in Herdall, but you answer them in OpenCode. Notes and pauses from Herdall don’t reach 2.x. A reply does once OpenCode has finished, if you turn on replies in the Mac app or with “herdall replies enable”.',
      },
    ],
  },
  {
    slug: 'windsurf',
    name: 'Windsurf',
    shortName: 'Windsurf',
    title: 'Windsurf Cascade monitor for Mac and phone | Herdall',
    description:
      'Follow Windsurf’s older Cascade agent from your Mac menu bar or phone. View only: no limits, context use or approvals. Here’s what you do get.',
    h1: 'Follow Windsurf’s Cascade agent',
    lead: 'This works with the older Cascade agent only. Devin Desktop, as Windsurf is now called, dropped Cascade in 3.9.19, and Herdall doesn’t see newer versions. On Cascade, you can follow runs but not answer them.',
    hookSummary: 'Hooks in ~/.codeium/windsurf/hooks.json. Only Cascade runs them.',
    highlights: [
      ['What it’s doing now', 'You see the prompt, the files it reads and edits, and the commands it runs.'],
      ['Told when it’s done', 'Your phone alerts you when a turn longer than a minute ends. Cascade doesn’t say how it ended, so a failed or canceled turn also shows as done.'],
      ['Next to your other agents', 'Everything sits in one list. If two agents edit the same file, Herdall warns you.'],
      ['What you don’t get', 'No limits, no context use, and no sign that Cascade is waiting for your approval. Its hooks don’t report any of that.'],
    ],
    setupCode: `brew install --cask herdall-dev/tap/herdall
herdall setup --pair`,
    faqs: [
      {
        q: 'Does Herdall slow Windsurf down?',
        a: 'Not noticeably. Each hook gets 50 milliseconds. If Herdall is slow or not running, the hook gives up and Windsurf carries on.',
      },
    ],
  },
  {
    slug: 'cline',
    name: 'Cline',
    shortName: 'Cline',
    title: 'Cline monitor and alerts for Mac and phone | Herdall',
    description:
      'See what Cline is doing in VS Code or the CLI, get told when it asks a question or finishes, and spot runs that keep failing. You answer in Cline.',
    h1: 'Know when Cline has a question',
    lead: 'Herdall follows Cline in VS Code and in the CLI, and tells you when it asks something or finishes. You answer its questions in Cline, because its hooks don’t wait long enough for an answer from your phone. Once the Cline CLI has finished, you can send it the next message from Herdall, if you turn that on.',
    hookSummary: 'Small scripts in ~/Documents/Cline/Hooks, or in ~/.cline/hooks if you don’t have a Documents/Cline folder.',
    highlights: [
      ['Questions and results', 'You see Cline’s question, the files it touched and a short summary when it’s done.'],
      ['Spot a stuck run', 'Herdall marks a task when the same step fails three times in a row, or when a tool has been silent for five minutes. It only alerts your phone about that if you asked to be told when the session is done.'],
      ['Failed tasks: CLI only', 'The Cline CLI reports errors, including rate limits. The VS Code extension sends nothing when a task fails, so it can look busy for 10 to 20 minutes.'],
      ['What you don’t get', 'No live limits, no context use, and no approving from Herdall.'],
    ],
    setupCode: `brew install --cask herdall-dev/tap/herdall
herdall setup --pair`,
    faqs: [
      {
        q: 'Can I hand a Cline task to Claude Code or Codex?',
        a: 'Yes. Herdall writes a brief with your messages, the files it edited and the state of your repository. Paste it in, or start either one read-only so it proposes a plan first.',
      },
    ],
  },
];
// What each agent's hooks allow. `true` marks full support; keep in step with src/gate.rs, src/usage.rs and src/handoff.rs.
const AGENT_SUPPORT = [
  { name: 'Claude Code', slug: 'claude-code', files: ['~/.claude/settings.json'], cells: [['5-hour, weekly, spend', true], ['Yes', true], ['Brief, or launch read-only', true], ['Yes', true], ['Yes, from 2.1.336', true]] },
  { name: 'Codex CLI', slug: 'codex-cli', files: ['~/.codex/hooks.json'], cells: [['5-hour, weekly, spend', true], ['Yes', true], ['Brief, or launch read-only', true], ['Yes', true], ['Yes, from 0.149', true]] },
  { name: 'Antigravity', slug: 'antigravity', files: ['~/.gemini/config/hooks.json', '~/.gemini/antigravity-cli/settings.json'], cells: [['5-hour, weekly', true], ['Yes', true], ['Brief, or start in plan mode on a Mac', true], ['No', false], ['CLI in tmux or Rex', false]] },
  { name: 'Gemini CLI', slug: 'gemini-cli', files: ['~/.gemini/settings.json'], cells: [['When it hits one', false], ['No', false], ['Brief, or launch read-only', true], ['Yes, may ask again', true], ['From 0.39, in tmux or Rex', false]] },
  { name: 'OpenCode', slug: 'opencode', files: ['~/.config/opencode/plugins/herdall.js'], cells: [['When it hits one', false], ['Yes, or tokens only', false], ['Brief only', false], ['Yes, either place', true], ['Yes', true]] },
  { name: 'Cursor', slug: 'cursor', files: ['~/.cursor/hooks.json'], cells: [['Sometimes, at the end', false], ['No', false], ['Brief only', false], ['Yes, may ask again', true], ['No', false]] },
  { name: 'Grok Build', slug: 'cursor', files: ['~/.grok/hooks/herdall.json'], cells: [['When it hits one', false], ['No', false], ['Brief only', false], ['Yes, may ask again', true], ['In tmux or Rex, or with --leader', false]] },
  { name: 'Cline', slug: 'cline', files: ['~/.cline/hooks', '~/Documents/Cline/Hooks'], cells: [['When it hits one, CLI only', false], ['No', false], ['Brief only', false], ['No', false], ['CLI only', false]] },
  { name: 'Windsurf', slug: 'windsurf', files: ['~/.codeium/windsurf/hooks.json'], cells: [['No', false], ['No', false], ['Brief only', false], ['No', false], ['No', false]] },
];

const AGENT_NOTES = [
  ['Replies', 'When an agent has finished, your reply can go into the session you left open. It’s off until you turn it on in the Mac app’s Settings, under Advanced, or with <code>herdall replies enable</code> on Linux. Claude Code, OpenCode and Cline get a small plugin for it. Open OpenCode and Cline sessions again once, so they load it.'],
  ['Finished sessions', 'A finished session stays in the list while it’s still open on your computer, then moves to the history. Herdall can tell for Claude Code, Codex, Gemini CLI, OpenCode, and for Antigravity, Grok Build and Cline in a terminal. In Cursor, Windsurf and the other editors and apps it can’t, so sessions there leave the list after a while. Claude Desktop sessions stay until you archive them, for up to 7 days.'],
  ['Codex', 'Codex skips new hooks until you trust them. Type <code>/hooks</code> once and trust Herdall’s.'],
  ['Gemini CLI', 'Google no longer lets personal accounts sign in to Gemini CLI. It still runs with a paid API key. With a personal account, use <a href="/agents/antigravity">Antigravity CLI</a>. If you allow something in Herdall, Gemini may still ask in the terminal. Deny blocks the tool. In a folder Gemini doesn’t trust, its hooks stay silent.'],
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
          <thead><tr><th scope="col">Agent</th><th scope="col">Live limits</th><th scope="col">Context use</th><th scope="col">Hand-off</th><th scope="col">Answer requests</th><th scope="col">Reply when it’s done</th></tr></thead>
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
  // 1. /compare
  {
    route: '/compare',
    title: 'Herdall vs Claude Code Remote Control and others | Herdall',
    description:
      'How Herdall compares with Claude Code Remote Control, Mac notch apps, ntfy or Telegram hooks, and tmux over SSH, and when one of those is the better pick.',
    h1: 'Herdall and the alternatives',
    metaNote: 'Updated January 2, 2027 · Herdall 1.7.0',
    lead: 'If you only use Claude Code and you’re happy going through Anthropic’s cloud, start with its own <code>/remote-control</code>. Herdall is for when you run several agents, keep some of them on a server, or need to move a task to another agent when a limit hits.',
    navActive: 'compare',
    breadcrumbs: [{ name: 'Compare', route: '/compare' }],
    wide: true,
    bodyHtml: `
      <h2>Side by side</h2>
      <div class="table-wrap">
        <table>
          <caption>Ways to keep an eye on coding agents, December 2026</caption>
          <thead>
            <tr>
              <th scope="col">What you need</th>
              <th scope="col">Herdall</th>
              <th scope="col">Claude <code>/remote-control</code></th>
              <th scope="col">Mac notch apps (Claude Island, Vibe Island)</th>
              <th scope="col">Your own <code>ntfy</code> or Telegram hook</th>
              <th scope="col"><code>tmux</code> over SSH</th>
            </tr>
          </thead>
          <tbody>
            <tr>
              <td><strong>Agents</strong></td>
              <td><span class="badge-yes">Nine</span><br><a href="/agents">Support varies by agent</a></td>
              <td><span class="badge-no">Claude Code only</span></td>
              <td><span class="badge-partial">Depends on the app</span></td>
              <td><span class="badge-partial">Any you write a hook for</span></td>
              <td><span class="badge-yes">Anything in a terminal</span></td>
            </tr>
            <tr>
              <td><strong>On your phone</strong></td>
              <td><span class="badge-yes">iPhone app</span><br>Lock Screen and Dynamic Island. Android is in closed beta</td>
              <td><span class="badge-yes">The Claude app</span></td>
              <td><span class="badge-no">No, Mac only</span></td>
              <td><span class="badge-partial">Plain messages</span></td>
              <td><span class="badge-partial">A terminal app</span></td>
            </tr>
            <tr>
              <td><strong>Who carries your data</strong></td>
              <td><span class="badge-partial">Mostly encrypted</span><br>The relay can’t open sessions. It and Apple can read iPhone alerts, unless you hide the details</td>
              <td><span class="badge-partial">Anthropic</span><br>Uses your Claude account</td>
              <td><span class="badge-yes">Usually stays on the Mac</span></td>
              <td><span class="badge-partial">The message service</span><br>It can read what your hook sends, unless you encrypt it or host it</td>
              <td><span class="badge-yes">Your own SSH connection</span></td>
            </tr>
            <tr>
              <td><strong>Answering a permission prompt</strong></td>
              <td><span class="badge-partial">Six of the nine agents</span><br>Off until you turn it on. Gemini CLI, Cursor and Grok Build may ask again</td>
              <td><span class="badge-yes">Built in</span></td>
              <td><span class="badge-partial">Only at the Mac</span></td>
              <td><span class="badge-partial">If you build it</span></td>
              <td><span class="badge-yes">Type it in the terminal</span></td>
            </tr>
            <tr>
              <td><strong>Moving a task to another agent</strong></td>
              <td><span class="badge-yes">Writes a brief</span><br>Can also start Claude Code, Codex, Gemini CLI or Antigravity in plan or read-only mode</td>
              <td><span class="badge-no">No</span></td>
              <td><span class="badge-no">Not what they’re for</span></td>
              <td><span class="badge-no">No</span></td>
              <td><span class="badge-partial">Copy and paste</span></td>
            </tr>
            <tr>
              <td><strong>Agents on a Linux server</strong></td>
              <td><span class="badge-yes">Yes</span><br>No open port</td>
              <td><span class="badge-partial">Claude Code sessions</span></td>
              <td><span class="badge-no">No</span></td>
              <td><span class="badge-yes">Yes</span></td>
              <td><span class="badge-yes">Yes</span><br>If you can reach it by SSH or VPN</td>
            </tr>
            <tr>
              <td><strong>Source code</strong></td>
              <td><span class="badge-yes">MIT, relay included</span></td>
              <td><span class="badge-no">Closed</span></td>
              <td><span class="badge-partial">Varies</span></td>
              <td><span class="badge-yes">You wrote it</span></td>
              <td><span class="badge-yes">Open</span></td>
            </tr>
          </tbody>
        </table>
      </div>

      <h2>Which one to pick</h2>
      <div class="card-grid-2">
        <article class="card">
          <h3>Claude <code>/remote-control</code></h3>
          <p>You only use Claude Code and you already have the Claude app. It’s made by the people who make the agent, so there’s no third party involved.</p>
        </article>
        <article class="card">
          <h3>A notch app</h3>
          <p>You work at one Mac and just want to see the agent’s status without switching windows. You don’t need your phone or a server.</p>
        </article>
        <article class="card">
          <h3>Your own hook</h3>
          <p>One “it’s done” message is enough. A few lines of shell will do that. Watch what you put in it: file paths and commands can end up on someone else’s server.</p>
        </article>
        <article class="card">
          <h3><code>tmux</code> over SSH</h3>
          <p>You want the real terminal, with all its output, and you don’t mind typing on a phone keyboard. Herdall doesn’t replace this. Plenty of people will want both.</p>
        </article>
        <article class="card">
          <h3>Herdall</h3>
          <p>You switch between agents or machines and want one list of who’s waiting. You hit limits mid-task. You’d rather not make another account.</p>
        </article>
        <article class="card">
          <h3>None of these</h3>
          <p>You run one agent in one window and never hit a limit. You can already see it.</p>
        </article>
      </div>

      <h2>What Herdall doesn’t do</h2>
      <ul>
        <li>It doesn’t run your agents or show their full terminal output. You get the status, the plan steps, what it’s asking for and its last message.</li>
        <li>It can’t answer permission prompts or questions from Antigravity, Windsurf or Cline. You answer those where they run.</li>
        <li>On Linux, you can only turn on answering for Claude Code. The other agents need the Mac app.</li>
        <li>It doesn’t run on Windows or Intel Macs. You need Apple Silicon or Linux.</li>
      </ul>
    `,
    faqs: [
      {
        q: 'Can I use Herdall and Claude Code Remote Control together?',
        a: 'Yes. By default Herdall only listens to Claude Code’s hooks, and each hook gives up after 50 milliseconds if Herdall doesn’t respond. If you turn on answering in Herdall, Claude Code’s own prompt stays open too, and you can answer in either place.',
      },
      {
        q: 'Does my phone always go through your relay?',
        a: 'No. The app tries your Mac directly first, over Wi-Fi or Tailscale. If it gets no answer within 2.5 seconds, it uses the encrypted relay. A server set up with the vps profile always uses the relay. iPhone alerts and Live Activities normally go through the relay and Apple.',
      },
      {
        q: 'Is a handoff brief better than my own HANDOFF.md?',
        a: 'Not always. If you write good notes before the limit hits, they’ll say why you made a decision, and Herdall can’t know that. The brief helps when you didn’t get the chance: it’s built from what Herdall already saw, so the stopped agent doesn’t have to write anything.',
      },
    ],
    related: [
      { href: '/agents', label: 'What works with each agent' },
      { href: '/features/baton-pass', label: 'How the handoff works' },
      { href: '/guides/claude-code-5-hour-limit-handoff', label: 'What to do when Claude Code hits its 5-hour limit' },
      { href: '/guides/monitor-claude-code-iphone-dynamic-island', label: 'Claude Code in the Dynamic Island' },
      { href: '/security', label: 'What’s encrypted and what isn’t' },
      { href: '/guides', label: 'All guides' },
    ],
  },

  // 2. /features/baton-pass
  {
    route: '/features/baton-pass',
    title: 'Claude Code 5-hour limit? Hand off to Codex or Antigravity | Herdall',
    description:
      'When Claude Code hits its 5-hour or weekly limit mid-task, Herdall writes a brief with your own messages, the plan and the git state, so another agent can pick it up.',
    h1: 'Claude hit its limit. Hand it off.',
    metaNote: 'Updated January 2, 2027 · Herdall 1.7.0',
    lead: 'Herdall writes a handoff brief from its records: your own messages, the agent’s last answers, the plan, the checks it ran and the state of the repo. The agent that ran out doesn’t have to write anything. You give the brief to Codex, Antigravity or whatever you have left. We call it Baton Pass. In the apps it’s <strong>Hand off</strong>.',
    navActive: 'features',
    breadcrumbs: [
      { name: 'Baton Pass', route: '/features/baton-pass' },
    ],
    bodyHtml: `
      <h2>What’s in the brief</h2>
      <div class="table-wrap">
        <table>
          <caption>Sections are left out when Herdall has nothing for them</caption>
          <thead>
            <tr>
              <th scope="col">Part</th>
              <th scope="col">What it says</th>
            </tr>
          </thead>
          <tbody>
            <tr>
              <td><strong>Your words</strong></td>
              <td>Your first message and as many of the newest ones as fit. Herdall keeps the full messages on your computer for up to 7 days.</td>
            </tr>
            <tr>
              <td><strong>Last answers</strong></td>
              <td>What the agent said last, marked as claims, not proof.</td>
            </tr>
            <tr>
              <td><strong>Plan</strong></td>
              <td>The plan file’s path, and which steps are done, failed or still open.</td>
            </tr>
            <tr>
              <td><strong>Checks</strong></td>
              <td>The last tests and builds it ran, and which ones failed.</td>
            </tr>
            <tr>
              <td><strong>Files and Git</strong></td>
              <td>Files it edited, commits before and after it stopped, and uncommitted files, leaving out ones like <code>.env</code>.</td>
            </tr>
            <tr>
              <td><strong>Where it stopped</strong></td>
              <td>The last error, and whether the agent was stuck.</td>
            </tr>
          </tbody>
        </table>
      </div>
      <p>It’s a brief, not a transcript. It won’t say why the first agent chose an approach, so add a line if that matters. The next agent is told to change nothing until it has compared the brief with the repo, told you what it understood and you’ve agreed. Herdall strips the keys and tokens it recognizes, but skim the brief before you share it.</p>

      <h2>How to hand off</h2>
      <ol>
        <li><strong>On your Mac:</strong> right-click the session, choose <strong>Hand off…</strong> and pick who continues. <strong>Start Claude</strong> and <strong>Start Antigravity</strong> open a terminal in your project, where the agent reads the brief in plan mode and waits for your OK. For Codex, Herdall copies the brief and opens the app. For the others, copy the brief and paste it.</li>
        <li><strong>On your phone:</strong> open the session and choose Hand off in its menu. You can read, copy or share the brief.</li>
        <li><strong>In a terminal:</strong> run the command below. It picks the run that most needs it.</li>
      </ol>

      ${renderCodeBlock(
        'baton-cli',
        'Hand off from the terminal',
        `# Print the brief
herdall handoff

# Copy it, addressed to Codex
herdall handoff --to codex --copy`,
      )}

      <p>On Linux, <code>--copy</code> needs <code>wl-copy</code>, <code>xclip</code> or <code>xsel</code>. If the first agent is still running, pause it before another one edits the same files. Claude usually goes on by itself after a limit resets, so press Esc in it or close it first.</p>

      <h2>Start the next agent read-only</h2>
      <p>Herdall can also start Codex or Gemini CLI in its own read-only or plan mode and ask it for a plan. It runs in the background, with no terminal window, for up to 10 minutes. You can also do this from your phone, there with Claude Code too. For phones it’s off until you turn on <strong>Start a handoff</strong> in the Mac app’s Settings, under Advanced, set the phone to <strong>Watch, answer and send messages</strong> and add the folders under Phones.</p>

      <h2>When Herdall suggests it</h2>
      <p>Herdall suggests a handoff on your Mac or phone when:</p>
      <ul>
        <li>the agent has hit its limit</li>
        <li>25% or less of a limit is left (on the Mac you can pick 15% or 35%)</li>
        <li>it keeps failing, or a tool has been silent for five minutes</li>
        <li>its context window is nearly full</li>
      </ul>
      <p>If Claude hit its limit and it resets within a day, Herdall says when. Claude usually continues by itself then, so waiting may be the better choice.</p>
      <p>Only Claude Code, Codex and Antigravity give live limits, so those are the only ones it can warn you about early. <a href="/agents">See what each agent reports</a>.</p>
    `,
    faqs: [
      {
        q: 'Does the brief go to your servers?',
        a: 'It’s built on your machine and we don’t store it. If you open it on your phone away from home, it crosses the relay end-to-end encrypted. Once you paste it into an agent, that agent’s provider sees it like any other prompt.',
      },
      {
        q: 'What if Claude Code stops with a 429 before it can sum up?',
        a: 'You still get a brief, from what Herdall saw before the error. Whatever the agent was halfway through only shows up in the files.',
      },
      {
        q: 'Which agents can take over?',
        a: 'Any agent you can paste text into. Herdall lists the ones on your machine and puts those with the most room left first. You can also continue with the same agent in a new session, which helps when it was stuck.',
      },
    ],
    related: [
      { href: '/guides/claude-code-5-hour-limit-handoff', label: 'What to do when Claude Code hits its 5-hour limit' },
      { href: '/agents/claude-code', label: 'Herdall with Claude Code' },
      { href: '/agents/codex-cli', label: 'Herdall with Codex CLI' },
      { href: '/compare', label: 'How Herdall compares' },
    ],
  },

  // 3. /docs/linux-vps
  {
    route: '/docs/linux-vps',
    title: 'Monitor coding agents on a Linux VPS from your phone | Herdall',
    description:
      'Install Herdall on a Linux server or VPS to see Claude Code, Codex and other agents from any SSH session or your phone. You don’t open a port.',
    h1: 'Run Herdall on a Linux server',
    metaNote: 'Updated January 2, 2027 · Herdall 1.7.0 · x86_64 and arm64',
    lead: 'Herdall runs on Linux without a desktop. It only connects out, so you don’t open a port. There’s no app window: you get <code>herdall watch</code> in any SSH session, and your phone if you pair it.',
    navActive: 'guides',
    breadcrumbs: [
      { name: 'Docs', route: '/docs/linux-vps' },
      { name: 'Linux and VPS', route: '/docs/linux-vps' },
    ],
    bodyHtml: `
      <h2>Install it</h2>
      ${renderCodeBlock(
        'vps-install',
        'Install on Linux (x86_64 and arm64)',
        `# 1. Download, check the SHA-256 and install to ~/.herdall/bin/herdall
curl -fsSL https://raw.githubusercontent.com/Herdall-Dev/herdall-releases/main/scripts/install-linux.sh | sh

# 2. Add herdall to PATH for this and future shells (zsh: use ~/.zshrc)
echo 'export PATH="$HOME/.herdall/bin:$PATH"' >> ~/.bashrc
. ~/.bashrc

# 3. Keep your user services running after you disconnect from SSH
loginctl enable-linger "$USER"

# 4. Add the hooks, start the service and show a QR code for your phone
herdall setup --profile vps --pair`,
      )}

      <p>Restart any agent session that is already open so it picks up the hooks. For Codex CLI, type <code>/hooks</code> once and trust Herdall. Pairing a server needs Herdall 0.5 or later on your phone; earlier versions reject the relay-only QR code. If no QR code appears, run <code>herdall doctor</code>, fix what it reports, then run <code>herdall pair</code>.</p>
      <p>A QR code works once and expires after five minutes. Don’t need your phone? Leave out <code>--pair</code>.</p>

      <h2>If your setup is different</h2>
      <ul>
        <li><strong>No systemd:</strong> in a container, add <code>--no-service</code> to the setup command and keep <code>herdall daemon</code> running yourself. Then run <code>herdall pair</code> for the QR code.</li>
        <li><strong>Linux desktop:</strong> use <code>--profile local</code> instead. Your phone then tries your own network first, on port 7338, and uses the relay when you’re away.</li>
      </ul>

      <h2>What your phone gets</h2>
      <p>Sessions and approvals are end-to-end encrypted, and the relay can’t open them. iPhone alerts and Live Activities are different: the session title, status, computer name and a short summary pass through the relay and Apple as readable text. We don’t store them. <code>herdall relay privacy on</code> hides the details and turns Live Activities off.</p>
      <p>Answering from the phone is off by default. To allow it for Claude Code, turn it on and approve your phone by its ID. There’s no command for the other agents.</p>
      ${renderCodeBlock(
        'vps-answer',
        'Let one phone answer permission prompts',
        `herdall gate enable --relay
herdall devices list
herdall gate allow-device <device-id>`,
      )}
      <p>Then restart any Claude Code session that’s already open.</p>
      <p>Replies to an agent that has finished are a separate right, and off too. When you turn them on, your message goes into the session you left open, as if you typed it there. Gemini CLI, Antigravity CLI and Grok Build need tmux for it.</p>
      ${renderCodeBlock(
        'vps-replies',
        'Let one phone reply to open sessions',
        `herdall replies enable
herdall devices list
herdall replies allow-device <device-id>`,
      )}
      <p><code>herdall replies</code> shows who may reply. <code>herdall replies revoke-device</code> takes the right from one phone, and <code>herdall replies disable</code> turns it off for all.</p>

      <h2>Check on it</h2>
      ${renderCodeBlock(
        'vps-diag',
        'Check the service',
        `herdall doctor
systemctl --user status herdall
herdall relay status
herdall devices list`,
      )}
      <p>To upgrade, run the install script again, then <code>systemctl --user restart herdall</code>.</p>
    `,
    faqs: [
      {
        q: 'Do I need to open a port or set up Nginx?',
        a: 'No. With the vps profile, Herdall makes an outgoing connection to relay.herdall.dev, or to your own relay, and your phone meets it there.',
      },
      {
        q: 'Will restarting Herdall kill my agent?',
        a: 'No. Agents run in your own shell or tmux session. While Herdall is down, their hooks give up within 50 milliseconds and the agents carry on.',
      },
      {
        q: 'Can one phone watch my Mac and several servers?',
        a: 'Yes. Pair each one and switch between them in the app. It shows one at a time. Alerts still arrive from the others, but the Live Activity follows the one you have open.',
      },
    ],
    related: [
      { href: '/guides/monitor-vps-coding-agents-zero-open-ports', label: 'Step by step: watch agents on a VPS' },
      { href: '/guides/remote-approve-claude-code-from-phone', label: 'Answer Claude Code from your phone' },
      { href: '/security', label: 'What’s encrypted, and running your own relay' },
      { href: '/agents', label: 'What works with each agent' },
      { href: '/support', label: 'Troubleshooting' },
    ],
  },
  // 3b. /docs/cloud-sessions
  {
    route: '/docs/cloud-sessions',
    title: 'See Claude Code, Cursor and Devin cloud sessions | Herdall',
    description:
      'Show cloud sessions of Claude Code, Cursor, Grok Build and Devin on your computer, on your phone while the computer is off, or on both. Setup, limits, what the relay keeps.',
    h1: 'See your cloud sessions in Herdall',
    metaNote: 'Updated January 2, 2027 · Herdall 1.7.0',
    lead: 'Sessions of Claude Code on the web, of Cursor and Grok Build Cloud Agents and of Devin can appear in the same list as the ones on your computer. You choose where: on your computer, on your phone even while the computer is off, or on both. It’s off until you turn it on.',
    navActive: 'guides',
    datePublished: '2026-12-29',
    breadcrumbs: [
      { name: 'Docs', route: '/docs/linux-vps' },
      { name: 'Cloud sessions', route: '/docs/cloud-sessions' },
    ],
    bodyHtml: `
      <h2>Turn it on</h2>
      <p>You need Herdall 1.5.0 or later on your computer, and on your phone to see them there. Run this on your computer:</p>
      ${renderCodeBlock('cloud-on', 'Turn cloud sessions on', 'herdall cloud on')}
      <ul>
        <li>As it is, the sessions appear on this computer and on the phones paired with it, while it’s on.</li>
        <li>Add <code>--show phone</code> to see them on the phone itself, also while the computer is off.</li>
        <li>Add <code>--show both</code> for both.</li>
      </ul>
      <p>The command prints a variable and a script. Put both where your agents run. Devin needs a plugin instead of the script. One link works for all your environments.</p>

      <h2 id="claude-code">Claude Code on the web</h2>
      <p>Open <a href="https://claude.ai/code">claude.ai/code</a>, edit your environment and fill in:</p>
      <ol>
        <li><strong>Network access:</strong> choose Limited and add <code>relay.herdall.dev</code> to the allowed domains. Leave <strong>Allow package managers</strong> on, because the setup script downloads Herdall from GitHub.</li>
        <li><strong>Environment variables:</strong> paste the line that starts with <code>HERDALL_CLOUD_LINK=</code>.</li>
        <li><strong>Setup script:</strong> paste the two lines that install Herdall there.</li>
      </ol>
      <p>New sessions in that environment then appear by themselves.</p>

      <h2 id="cursor">Cursor and Grok Build</h2>
      <p>Open your <a href="https://grok.com/dashboard/cloud-agents">Cloud Agents dashboard</a>, edit your environment and fill in:</p>
      <ol>
        <li><strong>Platform:</strong> Ubuntu or macOS. Herdall doesn’t run on Windows.</li>
        <li><strong>Install script:</strong> paste the two lines that install Herdall, below what is there already.</li>
        <li><strong>Network access:</strong> only if you limit it. Choose Default + allowlist and add <code>relay.herdall.dev</code>.</li>
        <li><strong>Secret:</strong> on the <a href="https://grok.com/dashboard/cloud-agents/secrets">Secrets page</a>, not in the environment, add a user secret of the type <strong>Runtime Secret</strong>. Its name is <code>HERDALL_CLOUD_LINK</code>, its value is what follows the <code>=</code> sign.</li>
      </ol>
      <p>If you can’t edit the environment, the file <code>.cursor/environment.json</code> in your repository sets it up. Add the two lines to <code>install</code> there.</p>
      <p>Saving starts a Build. Agents that you start after it succeeded then appear by themselves. Older ones don’t.</p>

      <h2 id="devin">Devin</h2>
      <p>Open <a href="https://app.devin.ai">app.devin.ai</a>. This is for Devin’s cloud sessions.</p>
      <ol>
        <li><strong>Secret:</strong> on the <a href="https://app.devin.ai/secrets">Secrets page</a>, add a secret. Choose the type <strong>Key-value</strong> and the scope <strong>Only me</strong>, and leave <strong>Require approval</strong> off. Its name is <code>HERDALL_CLOUD_LINK</code>, its value is what follows the <code>=</code> sign.</li>
        <li><strong>Plugin:</strong> on the <a href="https://app.devin.ai/customize">Customize page</a>, open <strong>Myself</strong>, then <strong>Plugins</strong>. Choose the gear, then <strong>Edit manifest</strong>. Add this between the brackets of <code>requiredPlugins</code>. If a plugin is there already, put a comma between the two.</li>
      </ol>
      ${renderCodeBlock('devin-plugin', 'Herdall’s plugin for Devin', DEVIN_PLUGIN)}
      <p>Only if a security profile limits the network, an admin has to allow <code>relay.herdall.dev</code>, <code>github.com</code>, <code>raw.githubusercontent.com</code> and <code>release-assets.githubusercontent.com</code> in it.</p>
      <p>New cloud sessions then appear by themselves. If one doesn’t, check the name of the secret first: it has to match exactly.</p>

      <h2 id="own-server">Your own server or codespace</h2>
      <p>Set the variable for your agents and run the script once.</p>

      <h2 id="update">Get a new version of Herdall there</h2>
      <p>When a new version is out, it depends on where the agent runs:</p>
      <ul>
        <li><strong>Claude Code</strong> keeps a copy of your set-up environment for about two days. New sessions get the new version after that. To get it at once, change the setup script, for example with a comment line, and save.</li>
        <li><strong>Cursor and Grok Build</strong> get it with the next Build of your environment. Without new commits in your repository there may be none, so choose <strong>Trigger build</strong> in the Builds tab.</li>
        <li><strong>Devin</strong> gets it in new sessions.</li>
        <li><strong>Your own server or codespace</strong> doesn’t get it by itself. Run the two lines of the script again.</li>
      </ul>

      <h2>Add your phone</h2>
      <p>With <code>phone</code> or <code>both</code>, the command also prints a QR code. Scan it with Herdall on your phone. The phone then has an entry named <strong>Cloud</strong> next to your computers.</p>
      <p>Whoever has this code can read your cloud sessions, so don’t share it. To use it on another computer, copy the link under the code, run <code>herdall cloud add</code> there and paste the link when it asks.</p>

      <h2>Change where they appear</h2>
      <ul>
        <li><code>herdall cloud</code> says whether it’s on and where the sessions appear.</li>
        <li><code>herdall cloud show both</code> changes it. Use <code>computer</code> or <code>phone</code> for only one.</li>
        <li><code>herdall cloud on</code> prints the values, and the phone’s QR code, again.</li>
      </ul>
      <p>Going back to <code>computer</code> doesn’t take the link from a phone that has it. Remove the Cloud entry on the phone too.</p>

      <h2>What you can’t do</h2>
      <ul>
        <li><strong>You can only watch.</strong> To answer or write, open the session in its agent. In Herdall you can pin, mute and remove it.</li>
        <li><strong>The cloud machine sleeps a few minutes after a turn.</strong> Herdall then shows the session as finished. It stays in the list for 24 hours, or as long as you pin it.</li>
        <li><strong>Alerts come from one place.</strong> With <code>phone</code> or <code>both</code>, the cloud machine sends them, and only to phones that scanned the code. Otherwise your computer sends them while it’s on.</li>
        <li><strong>There’s no Live Activity</strong> for sessions your phone reads itself.</li>
        <li><strong>Cursor and Grok Build start quietly.</strong> In the first turn they don’t pass on your message and the answer. Both appear from the second turn on. On macOS a session has the name of its project.</li>
        <li><strong>Devin starts quietly too.</strong> It doesn’t pass on your first message and its title. A session has the name of its repository, or Devin.</li>
        <li><strong>Herdall misses Devin’s very early questions.</strong> If Devin asks something in the first seconds, before its machine is up, you get no alert. After a few minutes the session shows that there’s no news. Later questions appear.</li>
        <li><strong>Other agents’ clouds don’t work yet,</strong> such as Codex Cloud.</li>
      </ul>

      <h2 id="what-the-relay-keeps">What the relay keeps</h2>
      <p>Sessions on your own computer only pass through our relay. A cloud machine isn’t there when your phone asks, so if you turn this on, the relay keeps:</p>
      <ul>
        <li>The last state of up to 40 sessions, sealed on the cloud machine, for up to 7 days.</li>
        <li>For each phone that reads them, where its alerts go and the sessions you muted, also sealed, for up to 60 days. This never includes the phone’s push token. Your computer adds what you muted there and whether alerts hide details.</li>
        <li>When each of these was written, its size and number, and IDs that don’t name you.</li>
      </ul>
      <p>The relay can’t open what’s sealed. The key stays on your devices and in the variable of your cloud environment, and is never sent to the relay.</p>
      <p>The variable in your environment can add sessions to your list and send alerts to your phones, until you turn cloud sessions off. It can’t read sessions. In Claude Code, everyone who uses that environment can see it, so don’t put it into one you share. In Cursor and Grok Build, a user secret goes only to your own agents, but a secret of the team or the environment goes to everyone’s. In Devin, a secret with the scope <strong>Only me</strong> goes only to your own sessions. iPhone alerts from a cloud machine pass through the relay and Apple as readable text. <strong>Hide details in iPhone alerts</strong> on your computer applies to them too, within a few minutes.</p>

      <h2>Turn it off</h2>
      ${renderCodeBlock('cloud-off', 'Turn cloud sessions off', 'herdall cloud off')}
      <p>This ends the link for every device and cloud machine, and deletes everything above from the relay at once. A mark that the link is closed stays for 60 days. If the relay can’t be reached, the command says so and the link still works, so run it again. Then delete the variable or secret and the script from your cloud environment. In Devin, delete the secret and the plugin’s entry in the manifest.</p>
    `,
    related: [
      { href: '/privacy', label: 'Privacy policy' },
      { href: '/security', label: 'What Herdall can see, and what it can’t' },
      { href: '/agents/claude-code', label: 'Herdall with Claude Code' },
      { href: '/agents/cursor', label: 'Herdall with Cursor and Grok Build' },
    ],
  },
  // 4. /agents hub (Tier 2)
  {
    route: '/agents',
    title: 'Supported coding agents: what works with each | Herdall',
    description:
      'What works with Claude Code, Codex CLI, Antigravity, Gemini CLI, OpenCode, Cursor, Grok Build, Cline and Windsurf, and what doesn’t.',
    h1: 'What works with your agent.',
    navActive: 'agents',
    breadcrumbs: [{ name: 'Agents', route: '/agents' }],
    schemaType: 'CollectionPage',
    mainHtml: renderAgentsMain(),
  },

  // 5. /security
  {
    route: '/security',
    title: 'Security: end-to-end encryption and self-hosting | Herdall',
    description:
      'What Herdall encrypts, what it can’t, and what leaves your machine. Covers the relay, pairing, lost phones, file previews and running your own relay.',
    h1: 'What Herdall can see, and what it can’t',
    metaNote: 'Updated January 2, 2027. The <a href="https://github.com/Herdall-Dev/herdall">source is on GitHub</a>, MIT licensed.',
    lead: 'Herdall runs on your computer. Your phone talks to it directly on your own network, and through our relay everywhere else. Live sessions, approvals and file previews are end-to-end encrypted, so the relay can’t read them. iPhone alerts and Live Activities aren’t, but you can <a href="#push-privacy">hide the details</a>.',
    navActive: 'security',
    breadcrumbs: [{ name: 'Security', route: '/security' }],
    bodyHtml: `
      <h2>How data moves</h2>
      <ul>
        <li><strong>From your agent to Herdall.</strong> Hooks write to a local socket, <code>~/.herdall/herdall.sock</code>, that only your user can open. Known kinds of keys and tokens are stripped before anything is sent. That works by pattern, so an unusual secret can slip through.</li>
        <li><strong>To your phone on the same network, or over Tailscale.</strong> It’s TLS 1.3 with a certificate your computer makes itself. The pairing QR code carries its fingerprint, and the phone only connects if it matches.</li>
        <li><strong>To your phone anywhere else.</strong> If the app can’t reach your computer directly within 2.5 seconds, it uses <code>relay.herdall.dev</code>. Each connection starts with a fresh P-256 key exchange, authenticated with a key your phone got when you paired it. Everything after that is AES-256-GCM, and replayed messages are rejected. Pull request links are removed before anything goes to the relay.</li>
      </ul>
      <p>The admin API, which changes settings and pairs phones, only listens on <code>127.0.0.1</code>.</p>
      <p>The relay stores a key to recognize your computer, connection counters, when it was last used and a record of phones you’ve revoked. It deletes them after 30 days without use.</p>

      <h2 id="cloud-sessions">Cloud sessions</h2>
      <p>Off by default. If you turn on <a href="/docs/cloud-sessions">cloud sessions</a>, the relay also keeps the last state of up to 40 of them for up to 7 days, because the cloud machine sleeps soon after a turn.</p>
      <ul>
        <li><strong>They’re sealed with AES-256-GCM</strong> on the cloud machine, and the relay can’t open them. The key stays on your devices and in the variable of your cloud environment.</li>
        <li><strong>The variable in the cloud environment can add sessions, not read them.</strong> It can also send alerts to your phones. The phone link can read everything, so keep it to yourself.</li>
        <li><strong>Nothing goes back.</strong> Herdall can’t answer or write to a cloud session.</li>
        <li><strong>To delete everything,</strong> run <code>herdall cloud off</code>. That closes the link for every device and machine at once.</li>
      </ul>

      <h2>What stays on your computer</h2>
      <p>For the handoff brief, Herdall keeps your messages to an agent and the agent’s last answers in <code>~/.herdall/</code> for up to 7 days. Known kinds of secrets are stripped first. The <a href="/privacy">privacy policy</a> has the details.</p>

      <h2>Replies into open sessions</h2>
      <p>Off by default. When you turn it on, a message you type in Herdall goes into the agent session you left open. You find the switch in the Mac app’s Settings, under Advanced, in Replies. Phones need a second switch there. On Linux, <code>herdall replies enable</code> turns it on, and you allow each phone by its ID.</p>
      <ul>
        <li>A reply counts as if you typed it in that window, with the permissions the session has. So only allow it for a phone you trust.</li>
        <li>Herdall only sends text you wrote for that one message. It never sends a note or a handoff brief this way.</li>
        <li>The text goes to the agent as you wrote it. Secrets in it aren’t removed.</li>
        <li>Gemini CLI and Antigravity CLI have no other way in, and neither does Grok Build without its shared leader. So Herdall may paste the text into their tmux or Rex pane. It reads that pane first and only presses Enter if your message stands alone in the input box.</li>
        <li>If the agent is busy or asks something, the reply is refused. Nothing is sent again by itself.</li>
      </ul>

      <h2>If you lose your phone</h2>
      <p>On your Mac, open Settings, then Phones, pick the phone and click <strong>Remove this phone</strong>. Or find its ID with <code>herdall devices list</code> and run <code>herdall devices revoke &lt;id&gt;</code>. Its access and push registration are removed right away. If the relay is on, your computer also sends it a signed notice, so the phone stays locked out while your computer is asleep.</p>

      <h2>File previews</h2>
      <p>Previews are off by default. You turn them on in the Mac app’s Settings, under Advanced, and letting phones open them is a second switch. Once they’re on:</p>
      <ul>
        <li>Herdall opens files read-only, and only files the session touched. It rejects symlinks and checks where the opened file really is before reading it.</li>
        <li>It refuses files like <code>.env</code>, private keys and anything in <code>.ssh</code> or <code>.aws</code>. It strips known kinds of secrets from text files, and stops at 96 KiB.</li>
        <li>Images (PNG, JPEG, GIF and WebP, up to 5 MB) are sent as they are, because Herdall can’t find secrets inside a picture. Your phone needs version 1.0 of the app to show them.</li>
        <li>HTML opens with JavaScript off and network requests blocked. You can turn JavaScript on, but the network stays blocked.</li>
      </ul>

      <h2 id="push-privacy">Alerts, Live Activities and voice</h2>
      <ul>
        <li><strong>iPhone alerts and Live Activities aren’t end-to-end encrypted.</strong> Apple needs readable text to draw them. The session title, status, computer name and a short summary, such as the current command or question, pass through the relay and Apple. An alert about a low limit has the agent’s name, how much is left and when it resets. The relay doesn’t store or log them.</li>
        <li><strong>To hide the details,</strong> turn on <strong>Hide details in iPhone alerts</strong> in the Mac app’s Settings, under Alerts, or run <code>herdall relay privacy on</code>. Alerts then say only “An agent needs your attention”, “An agent session finished” or “An agent limit is running low”, and your computer stops sending Live Activity updates.</li>
        <li><strong>Android alerts are encrypted</strong> on your computer and decrypted on your phone. Google and the relay can’t read them.</li>
        <li><strong>Voice dictation stays on your phone.</strong> If the phone can’t recognize speech offline, dictation doesn’t work. It never falls back to a cloud service.</li>
      </ul>

      <h2>Run your own relay</h2>
      <p>The relay is a Cloudflare Worker in <a href="https://github.com/Herdall-Dev/herdall/tree/main/relay"><code>relay/</code></a>, with no runtime npm dependencies. From a clone of the repo, with Node.js 22 or later:</p>
      ${renderCodeBlock(
        'self-host-relay',
        'Deploy your own relay',
        `npm --prefix relay install
npm --prefix relay test && npm --prefix relay run typecheck
npx --prefix relay wrangler deploy --config relay/wrangler.toml
herdall relay url https://your-relay.example.com`,
      )}
      <p>Pair your phone again afterwards. The catch: sending alerts to the published apps takes our Apple and Google keys, which your relay won’t have. So alerts and Live Activity updates stop when the app is closed. <code>herdall apns configure</code> can send straight to Apple with your own <code>.p8</code> key, but only to an iPhone app you’ve built under your own developer team.</p>
      <p>Don’t want a relay at all? <code>herdall relay disable</code> turns it off, with the same effect on alerts.</p>
    `,
    faqs: [
      {
        q: 'Can the relay read my live sessions, file previews or approvals?',
        a: 'No. It can read the text of iPhone alerts and Live Activities, but it doesn’t store or log it. Run herdall relay privacy on to hide the details. Cloud sessions, which are off by default, work differently: the relay keeps them sealed for up to 7 days.',
      },
      {
        q: 'How do I report a security problem?',
        a: 'Email security@herdall.dev. Please give us a chance to fix it before you publish the details.',
      },
    ],
    related: [
      { href: '/privacy', label: 'Privacy policy' },
      { href: '/docs/cloud-sessions', label: 'See your cloud sessions in Herdall' },
      { href: '/docs/linux-vps', label: 'Herdall on a Linux server' },
      { href: '/compare', label: 'How Herdall compares' },
    ],
  },

  // 6. /changelog (Tier 2 Freshness Signal)
  {
    route: '/changelog',
    title: 'Changelog & Release Notes | Herdall',
    description:
      'What changed in each Herdall release, from 0.2.0 to 1.7.0, for the Mac app, the Linux build, the relay and the phone apps.',
    h1: 'Changelog',
    metaNote: 'Latest release: 1.7.0, January 2, 2027',
    lead: 'What changed in each release, for the Mac app, the Linux build, the relay and the phone apps.',
    navActive: 'changelog',
    breadcrumbs: [{ name: 'Changelog', route: '/changelog' }],
    bodyHtml: `
      <section class="changelog-entry">
        <div class="changelog-head">
          <h2>v1.7.0 &mdash; Crash Reports, If You Say Yes</h2>
          <span class="pill">Jan 2, 2027</span>
        </div>
        <ul>
          <li><strong>The Phone App Asks First:</strong> If the iPhone or Android app crashed, it asks at the next start whether it may send a report. You can send it, always send reports or delete it. Nothing leaves your phone before you answer.</li>
          <li><strong>What’s in a Report:</strong> Where in the app it crashed, the error, your phone model and its system version. Nothing from your sessions is added. It goes to Google Firebase, without Google Analytics. <a href="/privacy#crash-reports">More on the privacy page</a>.</li>
          <li><strong>Change Your Mind:</strong> Turn <strong>Send crash reports</strong> on or off in the phone app’s settings.</li>
          <li><strong>The Relay Counts, Without Names:</strong> It counts requests, alerts and how many computers connect in a day. It keeps no ID, address or text with the numbers.</li>
          <li><strong>Mac and Linux:</strong> Nothing new there, and no crash reports. 1.6.0 and 1.7.0 work together, so you can update in any order.</li>
        </ul>
      </section>
      <section class="changelog-entry">
        <div class="changelog-head">
          <h2>v1.6.0 &mdash; A New Icon</h2>
          <span class="pill">Jan 1, 2027</span>
        </div>
        <ul>
          <li><strong>Meet the Dog:</strong> Herdall has a new icon, a border collie with its head tilted. It’s on the Mac, iPhone and Android apps, in the menu bar and in Android’s status bar.</li>
          <li><strong>Fits Your Home Screen:</strong> On iPhone it has its own dark, tinted and clear versions. On Android it follows themed icons.</li>
          <li><strong>Nothing Else Changed:</strong> Your settings, paired phones and cloud sessions stay as they are. 1.5.0 and 1.6.0 work together, so you can update in any order.</li>
        </ul>
      </section>
      <section class="changelog-entry">
        <div class="changelog-head">
          <h2>v1.5.0 &mdash; Cursor, Grok Build and Devin Cloud Sessions</h2>
          <span class="pill">Dec 31, 2026</span>
        </div>
        <ul>
          <li><strong>More Clouds in Your List:</strong> Cloud sessions of Cursor, Grok Build and Devin can now appear next to those of Claude Code and the ones on your computer. <a href="/docs/cloud-sessions">How to set it up</a>.</li>
          <li><strong>Your Own Servers Too:</strong> The same link works for agents on your own server or codespace.</li>
          <li><strong>Mac Cloud Machines:</strong> The setup script also works on the macOS machines of Cursor and Grok Build.</li>
          <li><strong>Questions Look Like Questions:</strong> When Claude asks you something in the cloud, the alert shows its question instead of a request for permission. The session shows the options too.</li>
          <li><strong>Still Off, Still Watch Only:</strong> It’s off until you run <code>herdall cloud on</code>. To answer, open the session in its agent.</li>
          <li><strong>If You Use Cloud Sessions Already:</strong> Your link stays. New Claude Code sessions get 1.5.0 within about two days, or at once if you change the setup script and save. To add another cloud, run <code>herdall cloud on</code> again. It prints the steps.</li>
          <li><strong>Update Both:</strong> You need 1.5.0 on your computer and on your phone. The stores can get the phone update a few days later.</li>
        </ul>
      </section>
      <section class="changelog-entry">
        <div class="changelog-head">
          <h2>v1.4.0 &mdash; Claude Code Cloud Sessions</h2>
          <span class="pill">Dec 29, 2026</span>
        </div>
        <ul>
          <li><strong>Cloud Sessions in Your List:</strong> Claude Code sessions on the web can appear next to the ones on your computer. It’s off until you run <code>herdall cloud on</code>. <a href="/docs/cloud-sessions">How to set it up</a>.</li>
          <li><strong>You Choose Where:</strong> On your computer, on your phone even while the computer is off, or on both.</li>
          <li><strong>Watch Only:</strong> You can pin, mute and remove these sessions. To answer or write, open the session in Claude.</li>
          <li><strong>What the Relay Keeps:</strong> If you turn this on, the relay keeps the last state of up to 40 sessions for up to 7 days, sealed so it can’t read them. <code>herdall cloud off</code> deletes them at once.</li>
          <li><strong>Update Both:</strong> You need 1.4.0 on your computer and on your phone. The stores can get the phone update a few days later.</li>
        </ul>
      </section>
      <section class="changelog-entry">
        <div class="changelog-head">
          <h2>v1.3.0 &mdash; Open Sessions Stay, and a History</h2>
          <span class="pill">Dec 29, 2026</span>
        </div>
        <ul>
          <li><strong>Open Sessions Stay in the List:</strong> A finished session stays under Earlier while it’s still open on your computer. Close its window or remove it from the list, and it moves to the history.</li>
          <li><strong>History:</strong> A new button next to the settings on iPhone, Android and Mac shows the sessions of the last 30 days that were closed or that you removed. After 7 days only the summary is left.</li>
          <li><strong>Claude Desktop:</strong> A session stays until you archive it, or until you haven’t used it for 7 days.</li>
          <li><strong>Where Herdall Can’t Tell:</strong> In Cursor, Windsurf, Cline in VS Code, and the Antigravity and Grok apps, Herdall doesn’t know what’s still open. Finished sessions leave the list after a while, as before, and are now in the history.</li>
          <li><strong>Update Both:</strong> You need 1.3.0 on your computer and on your phone to see this there. The stores can get the phone update a few days later.</li>
        </ul>
      </section>
      <section class="changelog-entry">
        <div class="changelog-head">
          <h2>v1.2.0 &mdash; Replies on Linux, and Safer Replies in Grok and Gemini</h2>
          <span class="pill">Dec 28, 2026</span>
        </div>
        <ul>
          <li><strong>Replies on Linux:</strong> Run <code>herdall replies enable</code> to reply into sessions you left open. Phones need their own permission: <code>herdall replies allow-device</code>. <code>herdall replies status</code> shows what’s on. Both are off until you turn them on.</li>
          <li><strong>Fixed, Replies in the Wrong Conversation:</strong> In Grok Build, a reply could land in another conversation of the same window after <code>/resume</code>. In Gemini CLI it could happen with two windows in one folder. When Herdall can’t tell which conversation a window shows, it no longer types anything.</li>
          <li><strong>Grok Build After /new:</strong> Close and reopen the window before you reply from Herdall, or run Grok with <code>grok --leader</code>.</li>
          <li><strong>Fixed, Stuck on Working:</strong> A Grok Build session that used a subagent, and an Antigravity session you stopped with Esc, no longer look busy forever.</li>
          <li><strong>Gemini CLI:</strong> Google no longer lets personal accounts sign in to it. When you hand off a task, Herdall now lists it after the agents that still have some of their limit left.</li>
        </ul>
      </section>
      <section class="changelog-entry">
        <div class="changelog-head">
          <h2>v1.1.0 &mdash; Reply Into the Session You Left Open</h2>
          <span class="pill">Dec 26, 2026</span>
        </div>
        <ul>
          <li><strong>Your Reply Lands in the Open Session:</strong> When an agent has finished, type your next message in Herdall. It goes into the session that’s still open on your computer, as if you typed it there.</li>
          <li><strong>Off Until You Turn It On:</strong> The switch is in the Mac app’s Settings, under Advanced, in Replies. Phones need a second switch there, and the phone has to be set to <strong>Watch, answer and send messages</strong>. On Linux there’s no switch for it yet.</li>
          <li><strong>Which Agents:</strong> Claude Code 2.1.336 or later, Codex 0.149 or later, OpenCode and the Cline CLI. Gemini CLI 0.39 or later, Antigravity CLI and Grok Build work in tmux or Rex. Cursor, Windsurf, the Antigravity app and Cline in VS Code can’t take replies.</li>
          <li><strong>Closed Sessions:</strong> If the session is closed, Herdall can still continue it in a new run, with Claude Code, Codex and Gemini CLI.</li>
        </ul>
      </section>
      <section class="changelog-entry">
        <div class="changelog-head">
          <h2>v1.0.0 &mdash; One List for Every Agent</h2>
          <span class="pill">Dec 26, 2026</span>
        </div>
        <ul>
          <li><strong>One List, Same Everywhere:</strong> The Mac, iPhone and Android apps show every session under Needs you, Failed, Done, Working or Earlier. Open one and you get the request, the error, the answer or the current steps.</li>
          <li><strong>One Choice per Phone:</strong> Each phone can watch, watch and answer, or watch, answer and send messages. You pick it on the Mac in Settings, under Phones.</li>
          <li><strong>A Better Handoff Brief:</strong> It starts with your own messages, then the agent’s last answers, the plan, the checks it ran and the Git state. The next agent reports back before it changes anything. Full messages stay on your computer for up to 7 days.</li>
          <li><strong>Start the Next Agent from the Mac:</strong> Herdall can start Claude or Antigravity with the brief in a terminal, in plan mode, or copy it and open the Codex app. You can also go on with the same agent in a new session.</li>
          <li><strong>Wait or Hand Off:</strong> When Claude hits a limit that resets within a day, Herdall tells you when, because Claude usually goes on by itself.</li>
          <li><strong>Low-Limit Alerts:</strong> Your Mac and phone tell you when 25% or less of a 5-hour or weekly limit is left.</li>
          <li><strong>Images on Your Phone:</strong> With file preview on, PNG, JPEG, GIF and WebP files up to 5 MB open on the phone.</li>
        </ul>
      </section>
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
      { href: '/agents/claude-code', label: 'Herdall with Claude Code' },
      { href: '/docs/linux-vps', label: 'Run it on a Linux server' },
      { href: '/features/baton-pass', label: 'How the handoff works' },
    ],
  },

  // 7..14. Individual Agent Pages
  ...AGENT_DEFINITIONS.map((agent) => ({
    route: `/agents/${agent.slug}`,
    title: agent.title,
    description: agent.description,
    h1: agent.h1,
    metaNote: `Updated January 2, 2027 for Herdall 1.7.0`,
    lead: agent.lead,
    navActive: 'agents',
    breadcrumbs: [
      { name: 'Agents', route: '/agents' },
      { name: agent.shortName, route: `/agents/${agent.slug}` },
    ],
    bodyHtml: `
      <div class="callout">
        <p><strong>How it connects:</strong> ${esc(agent.hookSummary)}</p>
      </div>

      <h2>What you get with ${esc(agent.shortName)}</h2>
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

      <h2>Set it up</h2>
      ${renderCodeBlock(`setup-${agent.slug}`, `Install Herdall for ${agent.shortName}`, agent.setupCode)}
    `,
    faqs: agent.faqs,
    related: [
      { href: '/agents', label: 'What works with each agent' },
      { href: '/features/baton-pass', label: 'How the handoff works' },
      { href: '/compare', label: 'How Herdall compares' },
      { href: '/docs/linux-vps', label: 'Run it on a Linux server' },
    ],
  })),

  // 15. /guides hub
  {
    route: '/guides',
    title: 'Guides for Claude Code, Codex and other agents | Herdall',
    description:
      'Short guides: hand off Claude Code at the 5-hour limit, follow runs on your iPhone, approve tool calls from your phone, and watch agents on a Linux VPS.',
    h1: 'Guides',
    metaNote: 'Updated January 2, 2027 for Herdall 1.7.0',
    lead: 'How to handle a usage limit, follow a run from your phone, and answer an agent when you’re away from the desk.',
    navActive: 'guides',
    datePublished: '2026-12-22',
    breadcrumbs: [{ name: 'Guides', route: '/guides' }],
    wide: true,
    schemaType: 'CollectionPage',
    bodyHtml: `
      <div class="agent-grid">
        <article class="card">
          <h2><a href="/guides/claude-code-5-hour-limit-handoff">Claude Code hit the 5-hour limit. Continue in Codex.</a></h2>
          <p>Do it by hand with a <code>HANDOFF.md</code> and a commit, or let Herdall write the brief.</p>
          <a href="/guides/claude-code-5-hour-limit-handoff" class="card-link">Read the handoff guide &rarr;</a>
        </article>
        <article class="card">
          <h2><a href="/guides/monitor-claude-code-iphone-dynamic-island">Follow Claude Code and Codex in the Dynamic Island</a></h2>
          <p>Pair your iPhone, see what shows up on the Lock Screen, and decide how much of it Apple gets to see.</p>
          <a href="/guides/monitor-claude-code-iphone-dynamic-island" class="card-link">Read the iPhone guide &rarr;</a>
        </article>
        <article class="card">
          <h2><a href="/guides/remote-approve-claude-code-from-phone">Approve Claude Code from your phone</a></h2>
          <p>How to turn it on, what you see before you tap Allow, and what happens if you don’t answer.</p>
          <a href="/guides/remote-approve-claude-code-from-phone" class="card-link">Read the approval guide &rarr;</a>
        </article>
        <article class="card">
          <h2><a href="/guides/monitor-vps-coding-agents-zero-open-ports">Watch agents on a Linux VPS</a></h2>
          <p>Install Herdall over SSH and follow the server from your phone. You don’t open a port.</p>
          <a href="/guides/monitor-vps-coding-agents-zero-open-ports" class="card-link">Read the VPS guide &rarr;</a>
        </article>
      </div>

      <h2>Before you install</h2>
      <div class="card-grid-2">
        <article class="card">
          <h3><a href="/compare">How Herdall compares</a></h3>
          <p>Herdall next to Claude’s own Remote Control, Mac notch apps and a script of your own.</p>
        </article>
        <article class="card">
          <h3><a href="/security">Security and self-hosting</a></h3>
          <p>What’s encrypted, what isn’t, and how to run your own relay.</p>
        </article>
      </div>
    `,
    related: [
      { href: '/agents', label: 'What works with each agent' },
      { href: '/features/baton-pass', label: 'How the handoff works' },
      { href: '/docs/linux-vps', label: 'Linux reference' },
      { href: '/changelog', label: 'Changelog' },
    ],
  },

  // 16. /guides/claude-code-5-hour-limit-handoff
  {
    route: '/guides/claude-code-5-hour-limit-handoff',
    title: 'Claude Code 5-hour limit: hand off to Codex CLI | Herdall',
    description:
      'Claude Code hit its 5-hour limit mid-task? Continue in Codex CLI, either by hand with a HANDOFF.md and a commit, or with a brief that Herdall writes for you.',
    h1: 'Hand off Claude Code to Codex at the 5-hour limit',
    metaNote: 'Published December 23, 2026. The manual way needs no extra tools.',
    lead: 'Claude Code and Codex work on the same files in the same repo, so your code is already where Codex needs it. What’s missing is the context: the goal, what’s done and what’s next. You can write that down yourself before the limit hits, or let Herdall do it.',
    navActive: 'guides',
    datePublished: '2026-12-22',
    breadcrumbs: [
      { name: 'Guides', route: '/guides' },
      { name: 'Claude Code 5-hour limit', route: '/guides/claude-code-5-hour-limit-handoff' },
    ],
    howTo: {
      name: 'How to hand off a Claude Code session to Codex CLI at the 5-hour limit',
      totalTime: 'PT2M',
      steps: [
        {
          name: 'Keep an eye on the 5-hour limit',
          text: 'Check how much is left before you start something big. If you write the handoff by hand, do it while Claude Code can still answer.',
        },
        {
          name: 'Write down where things stand',
          text: 'Ask Claude Code to write HANDOFF.md and commit your work in progress, or run herdall handoff --copy to copy a brief.',
        },
        {
          name: 'Continue in Codex CLI',
          text: 'Start Codex in the same folder, give it the file or paste the brief, and have it check git status and the tests before it edits anything.',
        },
      ],
    },
    bodyHtml: `
      <h2>How the limit works</h2>
      <p>The 5-hour window starts with your first message, not at a fixed time of day. There’s a weekly limit on top. A big refactor or a long test-and-fix loop can use up the window mid-task, and then Claude can’t write you a summary.</p>

      <h2>By hand, before the limit hits</h2>
      <p>This works between any two agents that share a repo.</p>
      <ol>
        <li>Ask Claude Code for a handoff note while it can still answer:</li>
      </ol>
      ${renderCodeBlock(
        'handoff-prompt',
        'Prompt for Claude Code',
        `Write a concise HANDOFF.md (under 80 lines) covering:
1. Original goal and key architectural decisions made.
2. Modified files and uncommitted changes (do NOT include secrets or .env values).
3. Tests/builds run and their exact pass/fail status.
4. The exact next step to execute so another coding agent can resume immediately.`,
      )}
      <ol start="2">
        <li>Commit what you have, so you can get back to it, then start Codex in the same folder:</li>
      </ol>
      ${renderCodeBlock(
        'handoff-git',
        'Commit, then continue in Codex',
        `git status
git add -p
git commit -m "wip: checkpoint before Claude 5h limit handoff"

# Start Codex in the same repository
codex "Read HANDOFF.md and git status. Verify current tests first, then continue the next step."`,
      )}
      <p><code>git add -p</code> skips new files, so add those by name. If you switch agents often, keep your repo rules in <code>AGENTS.md</code> and point to it from <code>CLAUDE.md</code>, so both follow the same ones.</p>

      <h2>With Herdall, even after the limit hits</h2>
      <p>Herdall follows the session as it runs, so it can still write a brief once Claude has stopped. It has to be running before you hit the limit, because it can’t reconstruct a session it never saw.</p>
      <p>The brief has:</p>
      <ul>
        <li>your own messages: the first one and as many of the newest as fit</li>
        <li>Claude’s last answers</li>
        <li>the plan and how far it got</li>
        <li>the last tests and builds it ran, and which ones failed</li>
        <li>the branch, commits, uncommitted files and files it edited</li>
      </ul>
      <p>Known kinds of keys and tokens are stripped, and files like <code>.env</code> are left out of the git list. Read it before you paste it anyway. It’s not a transcript, so a decision from the middle of a long session may be missing.</p>
      ${renderCodeBlock(
        'handoff-herdall',
        'Install once, then copy a brief when you need it',
        `brew install --cask herdall-dev/tap/herdall
herdall setup           # adds hooks to the agents it finds, starts the service

# Later, when Claude runs out
herdall handoff --copy`,
      )}
      <p>Restart any session that’s already open after setup. In the menu bar, right-click the session and choose <strong>Hand off…</strong>. Herdall copies the brief and opens the Codex app, or starts Claude or Antigravity with it in a terminal. At 25% left, it already suggests the agent with the most room. If Claude’s limit resets within a day, it tells you when, because Claude usually goes on by itself.</p>
      <p>You can also have Herdall start Codex or Gemini CLI in read-only mode with the brief. It runs in the background and proposes a plan without editing files. From your phone, that also works with Claude Code, but it’s off until you allow it.</p>

      <h2>Which one to use</h2>
      <div class="table-wrap">
        <table>
          <caption>Ways to move a task from Claude Code to Codex</caption>
          <thead>
            <tr>
              <th scope="col">What matters</th>
              <th scope="col"><code>HANDOFF.md</code></th>
              <th scope="col">Shared <code>AGENTS.md</code></th>
              <th scope="col">Herdall</th>
            </tr>
          </thead>
          <tbody>
            <tr>
              <td><strong>After the limit hits</strong></td>
              <td><span class="badge-no">Too late to ask Claude</span></td>
              <td><span class="badge-partial">Has your rules, not the task</span></td>
              <td><span class="badge-yes">Works, if it was running</span></td>
            </tr>
            <tr>
              <td><strong>Why a decision was made</strong></td>
              <td><span class="badge-yes">Yes, if you ask for it</span></td>
              <td><span class="badge-no">No</span></td>
              <td><span class="badge-partial">Only what’s in your messages and its last answers</span></td>
            </tr>
            <tr>
              <td><strong>Extra install</strong></td>
              <td><span class="badge-yes">None</span></td>
              <td><span class="badge-yes">None</span></td>
              <td><span class="badge-partial">Herdall</span></td>
            </tr>
          </tbody>
        </table>
      </div>
    `,
    faqs: [
      {
        q: 'Do I lose my changes when I switch from Claude Code to Codex?',
        a: 'No. Both edit the files in your working tree, so the changes stay where they are. Commit first if you want a point to go back to.',
      },
      {
        q: 'Claude Code already hit the limit and I have no HANDOFF.md. What now?',
        a: 'If Herdall was running, use herdall handoff --copy. If not, start Codex in the same folder, have it read git status and git diff, and paste in your original prompt and the last thing Claude said.',
      },
      {
        q: 'Can I hand off to Antigravity or OpenCode instead?',
        a: 'Yes. The brief is plain Markdown, so you can paste it into any agent. Starting one from Herdall in plan or read-only mode works with Claude Code, Codex, Gemini CLI and, on a Mac, Antigravity.',
      },
    ],
    related: [
      { href: '/features/baton-pass', label: 'How the handoff works' },
      { href: '/agents/claude-code', label: 'Herdall with Claude Code' },
      { href: '/agents/codex-cli', label: 'Herdall with Codex CLI' },
      { href: '/compare', label: 'How Herdall compares' },
    ],
  },

  // 17. /guides/monitor-claude-code-iphone-dynamic-island
  {
    route: '/guides/monitor-claude-code-iphone-dynamic-island',
    title: 'Claude Code and Codex in the iPhone Dynamic Island | Herdall',
    description:
      'Follow Claude Code, Codex and other agents from your iPhone’s Dynamic Island and Lock Screen. How to set it up, and what Apple can read.',
    h1: 'Follow Claude Code and Codex in the Dynamic Island',
    metaNote: 'Published December 23, 2026. Needs iOS 17 or later.',
    lead: 'Install Herdall on your Mac or Linux machine, pair your iPhone with a QR code, and a running agent shows up in the Dynamic Island and on the Lock Screen. There’s no account to create. The app is <a href="https://apps.apple.com/us/app/herdall/id6845359298" target="_blank" rel="noopener noreferrer">on the App Store</a>.',
    navActive: 'guides',
    datePublished: '2026-12-22',
    breadcrumbs: [
      { name: 'Guides', route: '/guides' },
      { name: 'iPhone and Dynamic Island', route: '/guides/monitor-claude-code-iphone-dynamic-island' },
    ],
    howTo: {
      name: 'How to follow Claude Code and Codex in the iPhone Dynamic Island',
      totalTime: 'PT2M',
      steps: [
        {
          name: 'Install Herdall on your computer',
          text: 'On a Mac, run brew install --cask herdall-dev/tap/herdall or download the DMG. On Linux, use the install script.',
        },
        {
          name: 'Connect your agents',
          text: 'Run herdall setup, or open the Mac app and tick your agents. Restart any session that is already open. In Codex, type /hooks once and trust Herdall.',
        },
        {
          name: 'Pair your iPhone',
          text: 'Install Herdall from the App Store, run herdall pair on your computer, and scan the QR code.',
        },
      ],
    },
    bodyHtml: `
      <h2>Set it up</h2>
      ${renderCodeBlock(
        'di-setup',
        'On your Mac',
        `brew install --cask herdall-dev/tap/herdall

# Adds hooks to the agents it finds, starts the service and prints a QR code
herdall setup --pair`,
      )}
      <p>Scan the code with the iPhone app. It works once and expires after five minutes; <code>herdall pair</code> prints a new one. Restart any session that’s already open. Using Codex? Type <code>/hooks</code> once and trust Herdall. For a server, follow the <a href="/guides/monitor-vps-coding-agents-zero-open-ports">Linux VPS guide</a>.</p>

      <h2>What you’ll see</h2>
      <p>The Live Activity shows what the agent is doing or asking. With several agents running, it leads with the one that needs you most and lists or counts the others. Tap it to open that session.</p>
      <p>When an agent is waiting for approval, the Lock Screen can hand the request back to your computer. It never shows an Allow button. To answer from the app, <a href="/guides/remote-approve-claude-code-from-phone">turn on approvals</a> first.</p>
      <p>There’s also a widget for the Home Screen and Lock Screen.</p>

      <h2>What Apple and the relay can read</h2>
      <p>What you see in the app is end-to-end encrypted. Alerts and Live Activity updates aren’t. Apple delivers those, so the session title, status, computer name and a short summary, such as the current command or question, pass through the relay and Apple as readable text. An alert about a low limit has the agent’s name, how much is left and when it resets. The relay doesn’t store or log them. To hide the details:</p>
      ${renderCodeBlock(
        'di-privacy',
        'Hide details on the Lock Screen',
        `herdall relay privacy on`,
      )}
      <p>Alerts then only say something like “An agent needs your attention”. The trade-off: your computer stops sending Live Activity updates, so the Dynamic Island only keeps up while the app is open.</p>

      <h2>Other ways to do it</h2>
      <div class="table-wrap">
        <table>
          <caption>Ways to follow a coding agent, December 2026</caption>
          <thead>
            <tr>
              <th scope="col">Option</th>
              <th scope="col">Agents</th>
              <th scope="col">Where you see it</th>
              <th scope="col">How it gets there</th>
            </tr>
          </thead>
          <tbody>
            <tr>
              <td><strong>Herdall</strong></td>
              <td><a href="/agents">Nine</a></td>
              <td>iPhone, menu bar, Android (closed beta)</td>
              <td>Your own network or an encrypted relay; alerts through Apple or Google</td>
            </tr>
            <tr>
              <td><strong>Claude Code Remote Control</strong></td>
              <td>Claude Code</td>
              <td>Claude app</td>
              <td>Your Anthropic account</td>
            </tr>
            <tr>
              <td><strong>Mac notch apps</strong></td>
              <td>Depends on the app</td>
              <td>Your Mac’s notch</td>
              <td>Usually stays on the Mac</td>
            </tr>
          </tbody>
        </table>
      </div>
      <p>If you only use Claude Code and already have the Claude app, try Remote Control first.</p>
    `,
    faqs: [
      {
        q: 'Does it keep updating when I leave Wi-Fi?',
        a: 'Yes. If the app can’t reach your computer directly within 2.5 seconds, it switches to the encrypted relay, and it switches back when you’re home. Your computer has to be awake and online.',
      },
      {
        q: 'Can I follow more than one computer?',
        a: 'Yes. Pair each one and switch between them in the app. Alerts come from all of them, but the Live Activity follows only the computer you have selected.',
      },
      {
        q: 'Is there an Android version?',
        a: 'Yes, in closed beta. It has a Home Screen widget and live notifications on Android 16. Alerts are encrypted on your computer, so Google can’t read them.',
      },
    ],
    related: [
      { href: '/guides/remote-approve-claude-code-from-phone', label: 'Approve Claude Code from your phone' },
      { href: '/agents/claude-code', label: 'Herdall with Claude Code' },
      { href: '/agents/codex-cli', label: 'Herdall with Codex CLI' },
      { href: '/compare', label: 'How Herdall compares' },
    ],
  },

  // 18. /guides/remote-approve-claude-code-from-phone
  {
    route: '/guides/remote-approve-claude-code-from-phone',
    title: 'Approve Claude Code from your phone, safely | Herdall',
    description:
      'Answer Claude Code’s permission prompts from your phone. How to turn it on, what you see before you tap Allow, and what happens when you don’t answer.',
    h1: 'Approve Claude Code from your phone',
    metaNote: 'Published December 23, 2026. Off by default. Also works with Codex, OpenCode, Gemini CLI, Cursor and Grok Build, with some limits.',
    lead: 'Claude asks for permission, you’re in the kitchen, and nothing happens until you’re back. Herdall can send that question to your phone and pass your answer back. It’s off until you turn it on, and you choose which phone may answer.',
    navActive: 'guides',
    datePublished: '2026-12-22',
    breadcrumbs: [
      { name: 'Guides', route: '/guides' },
      { name: 'Approve from your phone', route: '/guides/remote-approve-claude-code-from-phone' },
    ],
    howTo: {
      name: 'How to approve Claude Code tool calls from your phone with Herdall',
      totalTime: 'PT2M',
      steps: [
        {
          name: 'Pair your phone',
          text: 'Run herdall pair on your computer, or choose Pair a phone in the Mac app’s Settings, under Phones, and scan the code with the Herdall app.',
        },
        {
          name: 'Let this phone answer',
          text: 'On your Mac, open Settings, then Phones, and set “This phone can” to “Watch and answer”. That also turns answering on, over your network and the relay. Other paired phones stay on Watch.',
        },
        {
          name: 'Pick the agents',
          text: 'In Settings, under Agents, turn on the agents you want to answer for in the list “Answer from Herdall”.',
        },
      ],
    },
    bodyHtml: `
      <h2>Turn it on</h2>
      <p>On a Mac, once your phone is paired:</p>
      <ol>
        <li>Open Settings, then <strong>Phones</strong>, and set <strong>This phone can</strong> to <strong>Watch and answer</strong>. That also turns answering on, over your network and the relay.</li>
        <li>Under <strong>Agents</strong>, look at <strong>Answer from Herdall</strong>. Check that Claude Code is on, and turn on any other agent you want to answer for.</li>
        <li>Want only one connection to work? Under <strong>Advanced</strong>, turn off <strong>On phones in this network</strong> or <strong>On phones through the relay</strong>.</li>
      </ol>
      <p>On Linux, these commands do the same for Claude Code. There’s no command for the other agents.</p>
      ${renderCodeBlock(
        'approve-linux',
        'Turn on approvals from a terminal',
        `herdall gate enable --lan --relay
herdall devices list
herdall gate allow-device <device-id>`,
      )}
      <p>Restart any session that’s already open. If you turned on Codex, type <code>/hooks</code> there and trust Herdall again, because its hook has changed.</p>

      <h2>What you see before you answer</h2>
      <p>You get the command, or a short piece of the diff, and high-risk ones are marked, with the reason. The mark comes from fixed rules, so treat it as a hint. Things like <code>rm -r</code>, <code>sudo</code>, <code>git push</code> and <code>DROP TABLE</code> count as high.</p>
      <ul>
        <li><strong>Allow is only in the app.</strong> From the Lock Screen you can only hand the request back to your computer or mute the session.</li>
        <li><strong>High risk takes a second step.</strong> You press and hold, or confirm in a dialog.</li>
        <li><strong>Deny can carry a reason.</strong> Type or dictate what the agent should do instead. Dictation stays on your phone.</li>
        <li><strong>Some commands and edits can be allowed for 30 minutes,</strong> for that session only. You can see and remove those rules in the app. High-risk commands never get one.</li>
      </ul>

      <h2>If you don’t answer</h2>
      <p>Herdall waits a minute by default. After that, you answer in the terminal as usual. In the Mac app’s Settings, under Advanced, you can change the wait to 30 seconds, 2 minutes or 3 minutes. With Claude Code and Codex, <strong>More time</strong> in the app adds a minute per tap, up to 9 minutes in total.</p>

      <h2>What’s different for each agent</h2>
      <ul>
        <li><strong>Claude Code</strong> keeps its own prompt open in the terminal. Answer in either place; the card on your phone clears once Claude moves on.</li>
        <li><strong>Codex</strong> waits for Herdall before showing its own prompt. Press Esc in the terminal and the turn is canceled.</li>
        <li><strong>OpenCode</strong> can be answered in either place too. A reason you add to a Deny may not reach it.</li>
        <li><strong>Gemini CLI, Cursor and Grok Build</strong> may ask again after you allow something. Deny does block the tool.</li>
        <li><strong>Antigravity, Cline and Windsurf</strong> don’t let Herdall answer their prompts. You answer those where they run.</li>
      </ul>

      <h2>Why not a Telegram or ntfy bot?</h2>
      <p>For “it’s done” messages, a bot is fine. For approvals, think about three things. Your commands and file paths go through someone else’s server in readable form, unless you encrypt or host it yourself. A bare Allow button is easy to tap without reading. And if you answer in the terminal, your script has to clear the button on your phone.</p>
      <p>Herdall encrypts the approval itself between your computer and phone. The iPhone alert about it is still readable to the relay and Apple, unless you <a href="/security#push-privacy">hide the details</a>.</p>
    `,
    faqs: [
      {
        q: 'What happens if my phone loses signal?',
        a: 'Nothing gets approved. The wait runs out and you answer in the terminal. The same happens if Herdall crashes.',
      },
      {
        q: 'I lost my phone. How do I stop it from approving things?',
        a: 'On your Mac, open Settings, then Phones, pick the phone if you have more than one, and click Remove this phone. Or run herdall devices revoke <id>. It loses access right away.',
      },
      {
        q: 'Is dictation sent to a cloud service?',
        a: 'No. Speech is recognized on your phone. If the phone can’t do that offline, dictation doesn’t work and you type instead.',
      },
    ],
    related: [
      { href: '/security', label: 'What’s encrypted and what isn’t' },
      { href: '/agents/claude-code', label: 'Herdall with Claude Code' },
      { href: '/agents', label: 'What works with each agent' },
      { href: '/guides/monitor-claude-code-iphone-dynamic-island', label: 'Follow agents in the Dynamic Island' },
    ],
  },

  // 19. /guides/monitor-vps-coding-agents-zero-open-ports
  {
    route: '/guides/monitor-vps-coding-agents-zero-open-ports',
    title: 'Monitor coding agents on a Linux VPS, no open ports | Herdall',
    description:
      'Run Claude Code or Codex in tmux on a Linux VPS and follow it from your phone. Herdall only connects out, so you don’t open a port.',
    h1: 'Watch coding agents on a Linux VPS without opening a port',
    metaNote: 'Published December 23, 2026. For x86_64 and arm64 servers with systemd, such as Ubuntu, Debian, Fedora and Arch.',
    lead: '<code>tmux</code> keeps your agent running after you close the laptop. It doesn’t tell you when the agent stops to ask something. Herdall runs next to it on the server, connects out to an end-to-end encrypted relay, and shows the session on your phone.',
    navActive: 'guides',
    datePublished: '2026-12-22',
    breadcrumbs: [
      { name: 'Guides', route: '/guides' },
      { name: 'Agents on a Linux VPS', route: '/guides/monitor-vps-coding-agents-zero-open-ports' },
    ],
    howTo: {
      name: 'How to monitor coding agents on a Linux VPS without opening a port',
      totalTime: 'PT3M',
      steps: [
        {
          name: 'Install Herdall on the server',
          text: 'Run install-linux.sh. It checks the download’s SHA-256 and puts one file in ~/.herdall/bin. Then add that folder to PATH in ~/.bashrc (or ~/.zshrc).',
        },
        {
          name: 'Keep it running after you log out',
          text: 'Run loginctl enable-linger "$USER" so the service stays up when your SSH session ends.',
        },
        {
          name: 'Set it up and pair your phone',
          text: 'Run herdall setup --profile vps --pair. It adds hooks to the agents it finds, starts the service and prints a QR code to scan with version 0.5 or later of the phone app.',
        },
      ],
    },
    bodyHtml: `
      <h2>Set it up</h2>
      ${renderCodeBlock(
        'guide-vps-setup',
        'Run this on the server',
        `# 1. Download, check the SHA-256 and install to ~/.herdall/bin/herdall
curl -fsSL https://raw.githubusercontent.com/Herdall-Dev/herdall-releases/main/scripts/install-linux.sh | sh

# 2. Add herdall to PATH for this and future shells (zsh: use ~/.zshrc)
echo 'export PATH="$HOME/.herdall/bin:$PATH"' >> ~/.bashrc
. ~/.bashrc

# 3. Keep your user services running after you disconnect from SSH
loginctl enable-linger "$USER"

# 4. Add the hooks, start the service and show a QR code for your phone
herdall setup --profile vps --pair

# 5. Check that it works
herdall doctor
systemctl --user status herdall`,
      )}

      <p>Restart any agent session that’s already open so it picks up the hooks. Using Codex? Type <code>/hooks</code> once and trust Herdall.</p>
      <p>Pairing a server needs version 0.5 or later of the phone app; earlier versions reject the QR code. If no QR code appears, run <code>herdall doctor</code>, fix what it reports, then run <code>herdall pair</code>.</p>

      <h2>What you get</h2>
      <ul>
        <li><strong>On your phone:</strong> each session and what it’s doing. You get an alert when an agent needs you, hits an error or finishes a turn that took a minute or more. Claude Code, Codex and Antigravity can also warn you at 25% or less of a limit.</li>
        <li><strong>Over SSH:</strong> <code>herdall watch</code> shows the same sessions in the terminal. There’s no Linux app window.</li>
        <li><strong>Answering from your phone:</strong> off until you <a href="/guides/remote-approve-claude-code-from-phone">turn it on</a>.</li>
      </ul>

      <h2>What it does on the server</h2>
      <ul>
        <li><strong>It doesn’t listen on a public port.</strong> With <code>--profile vps</code>, the phone always goes through the relay, and your firewall needs no new rule.</li>
        <li><strong>It doesn’t run your agents.</strong> You can restart or update Herdall and whatever’s in <code>tmux</code> keeps going.</li>
        <li><strong>It runs as your user,</strong> as a <code>systemd --user</code> service. It doesn’t need root.</li>
      </ul>
      <p>If you’d rather not use our relay, you can <a href="/security">run your own</a>. The catch is that phone alerts then stop when the app is closed.</p>

      <p>Got a Mac or more servers? Pair each one with the same phone and switch between them in the app. Alerts come from all of them.</p>
    `,
    faqs: [
      {
        q: 'Which Linux systems does it run on?',
        a: 'x86_64 and arm64, on distributions that use systemd, such as Ubuntu, Debian, Fedora and Arch. The binary is static, so your glibc version doesn’t matter.',
      },
      {
        q: 'Can I keep blocking all inbound traffic except SSH?',
        a: 'Yes. Herdall makes an outbound HTTPS connection to relay.herdall.dev, or to your own relay, and everything your phone needs goes through that.',
      },
      {
        q: 'Does the relay store my code or logs?',
        a: 'No. Live sessions and file previews are end-to-end encrypted, so it can’t read them. iPhone alerts and Live Activities pass through it to Apple as readable text: the session title, status, computer name and a short summary, and for a low limit the agent’s name, how much is left and when it resets. It doesn’t store or log those. Run herdall relay privacy on to hide the details.',
      },
    ],
    related: [
      { href: '/docs/linux-vps', label: 'Linux reference' },
      { href: '/security', label: 'Security and running your own relay' },
      { href: '/guides/claude-code-5-hour-limit-handoff', label: 'Claude Code hit the 5-hour limit' },
      { href: '/guides/monitor-claude-code-iphone-dynamic-island', label: 'Follow agents in the Dynamic Island' },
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
    .replace(/src="\/app\.js[^"]*"/, `src="${SCRIPT_URL}"`)
    .replace(/releases\/download\/v[\d.]+\/Herdall-[\d.]+\.apk/g, `releases/download/v${VERSION}/Herdall-${VERSION}.apk`);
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
  { loc: `${ORIGIN}/docs/cloud-sessions`, priority: '0.8', changefreq: 'weekly' },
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
