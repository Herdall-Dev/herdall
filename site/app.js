// herdall.dev interactions. No dependencies; runs under script-src 'self'.

(() => {
  // --- Copy buttons (Invoker Commands, with a click fallback) ---
  const copyTimers = new WeakMap();

  function showCopyResult(button, ok) {
    const label = button.querySelector('[data-copy-label]');
    const status = button.nextElementSibling;
    clearTimeout(copyTimers.get(button));
    if (label) label.textContent = ok ? 'Copied' : 'Failed';
    if (status) status.textContent = ok ? 'Copied' : 'Copy failed. Select the text and copy it yourself.';
    copyTimers.set(
      button,
      setTimeout(() => {
        if (label) label.textContent = 'Copy';
        if (status) status.textContent = '';
      }, 1600),
    );
  }

  async function runCopy(button, target) {
    if (!button || !target) return;
    try {
      await navigator.clipboard.writeText(target.textContent.trim());
      showCopyResult(button, true);
    } catch {
      showCopyResult(button, false);
    }
  }

  if ('CommandEvent' in window) {
    document.addEventListener(
      'command',
      (event) => {
        if (event.command === '--copy') runCopy(event.source, event.target);
      },
      true,
    );
  } else {
    document.addEventListener('click', (event) => {
      const button = event.target.closest('button[command="--copy"]');
      if (button) runCopy(button, document.getElementById(button.getAttribute('commandfor')));
    });
  }

  // --- macOS / Linux install switch ---
  const osButtons = Array.from(document.querySelectorAll('[data-os-pick]'));
  const osPanels = Array.from(document.querySelectorAll('[data-os-panel]'));

  function pickOs(os) {
    osButtons.forEach((b) => b.setAttribute('aria-pressed', String(b.dataset.osPick === os)));
    osPanels.forEach((p) => {
      if (p.dataset.osPanel === os) p.removeAttribute('hidden');
      else p.setAttribute('hidden', 'until-found');
    });
  }

  if (osButtons.length) {
    osButtons.forEach((b) => b.addEventListener('click', () => pickOs(b.dataset.osPick)));
    document.querySelectorAll('[data-os-link]').forEach((a) => {
      a.addEventListener('click', () => pickOs(a.dataset.osLink));
    });
    osPanels.forEach((p) => p.addEventListener('beforematch', () => pickOs(p.dataset.osPanel)));
    if (/Linux/.test(navigator.userAgent) && !/Android/.test(navigator.userAgent)) pickOs('linux');
  }

  // --- Links that open a dialog here and lead to a page without JavaScript ---
  document.querySelectorAll('[data-dialog]').forEach((link) => {
    const dialog = document.getElementById(link.dataset.dialog);
    if (!dialog || !dialog.showModal) return;
    link.addEventListener('click', (event) => {
      if (event.metaKey || event.ctrlKey || event.shiftKey) return;
      event.preventDefault();
      dialog.showModal();
    });
    dialog.addEventListener('click', (event) => {
      if (event.target === dialog) dialog.close();
    });
  });

  // --- Hero: answer the waiting agent ---
  const hero = document.getElementById('hero');
  if (hero) {
    const START_SECONDS = 396;
    const find = (name) => hero.querySelector(`[data-hero="${name}"]`);
    const reducedMotion = window.matchMedia('(prefers-reduced-motion: reduce)');
    const themeColor = document.querySelector('meta[name="theme-color"]');
    const WAITING = { pill: 'APPROVE', tab: 'WAIT', caption: 'Needs approval · src/session.ts' };
    const VIEWS = {
      waiting: { ...WAITING, note: 'Go on, answer it. In the app, answering is off until you turn it on.' },
      steering: { ...WAITING, note: 'Say no and tell it what to do instead.' },
      deferred: { ...WAITING, note: 'Back to the prompt in your terminal, as usual.' },
      allowed: { pill: 'EDIT', tab: 'EDIT', caption: 'Editing session.ts', note: 'Claude carries on. Nobody’s waiting.' },
      steered: { pill: 'BUILD', tab: 'BUILD', caption: 'Building & testing', note: '' },
    };
    let seconds = START_SECONDS;
    let ticker = null;

    function renderClock() {
      const pad = (n) => String(n).padStart(2, '0');
      find('clock').textContent = `${pad(Math.floor(seconds / 60))}:${pad(seconds % 60)}`;
    }

    function setGate(gate, steer = '') {
      const view = VIEWS[gate];
      const running = gate === 'allowed' || gate === 'steered';
      hero.dataset.gate = gate;
      hero.querySelectorAll('[data-when]').forEach((el) => {
        el.hidden = !el.dataset.when.split(' ').includes(gate);
      });
      find('badge').textContent = running ? '3' : '! 1';
      find('pill').textContent = view.pill;
      find('tab').textContent = view.tab;
      find('caption').textContent = view.caption;
      find('note').textContent = steer ? `Denied. Claude got your note: “${steer}”` : view.note;
      find('claude').textContent = running ? 'editing' : 'needs you';
      if (themeColor) themeColor.content = running ? '#34d399' : '#fbbf24';

      clearInterval(ticker);
      if (gate === 'waiting') seconds = START_SECONDS;
      renderClock();
      if (running && !reducedMotion.matches) {
        ticker = setInterval(() => {
          if (document.hidden) return;
          seconds += 1;
          renderClock();
        }, 1000);
      }
    }

    // The pressed button disappears, so hand focus to the next useful control.
    hero.addEventListener('click', (event) => {
      const button = event.target.closest('button[data-gate-set]');
      if (!button) return;
      const next = button.dataset.gateSet;
      setGate(next, button.dataset.steer);
      const focusTarget = { waiting: 'allow', steering: 'steer' }[next] ?? 'reset';
      find(focusTarget).focus({ preventScroll: true });
    });
  }

  // --- Usage window slider ---
  const limit = document.getElementById('limit');
  if (limit) {
    const slider = limit.querySelector('input[type="range"]');
    const fill = limit.querySelector('.limit-fill');
    const row = limit.querySelector('[data-limit="row"]');
    const nudge = limit.querySelector('[data-limit="nudge"]');

    function renderLimit() {
      const left = 100 - Number(slider.value);
      const level = left <= 10 ? 'critical' : left <= 25 ? 'low' : 'ok';
      const mark = { critical: '▲ ', low: '! ', ok: '' }[level];
      limit.dataset.level = level;
      fill.style.inlineSize = `${left}%`;
      slider.setAttribute('aria-valuetext', `${left}% left`);
      document.querySelectorAll('[data-limit="left"]').forEach((el) => {
        el.textContent = String(left);
      });
      row.textContent = left === 0 ? '▲ Limit reached · HTTP 429' : `${mark}${left}% left · ↻ 48m`;
      const text =
        left === 0
          ? 'Hand off to Codex (82% left)'
          : left <= 25
            ? 'Low runway · Hand off to Codex (82% left)'
            : 'Plenty left. Herdall stays quiet.';
      // Only the advice is announced, and only when it changes.
      if (nudge.textContent !== text) nudge.textContent = text;
    }

    slider.addEventListener('input', renderLimit);
    renderLimit();
  }
})();
