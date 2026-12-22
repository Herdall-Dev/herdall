// Herdall static site interactivity (zero external deps, zero inline styles, CSP script-src 'self')

(() => {
  const reducedMotionQuery = window.matchMedia('(prefers-reduced-motion: reduce)');

  // --- 1. Copy-to-Clipboard (Invoker Commands + progressive fallback, VoiceOver dedup) ---
  const copyTimers = new WeakMap();
  let lastCopyAnnouncement = '';

  function announceCopy(button, ok) {
    const tip = button.nextElementSibling;
    clearTimeout(copyTimers.get(button));
    button.removeAttribute('data-copied');
    button.removeAttribute('data-failed');

    let message = ok ? 'Copied' : 'Copy failed';
    if (message === lastCopyAnnouncement) message += '\u00A0';
    lastCopyAnnouncement = message;

    if (tip) tip.textContent = '';
    void button.offsetWidth;
    button.setAttribute(ok ? 'data-copied' : 'data-failed', '');
    requestAnimationFrame(() => {
      if (tip) tip.textContent = message;
    });

    copyTimers.set(
      button,
      setTimeout(() => {
        button.removeAttribute('data-copied');
        button.removeAttribute('data-failed');
        if (tip) tip.textContent = '';
      }, 2000),
    );
  }

  async function runCopy(button, target) {
    if (!button || !target) return;
    const text = target.matches('input, textarea')
      ? target.value.trim()
      : (target.innerText || target.textContent || '').trim();
    if (!text) return;
    try {
      await navigator.clipboard.writeText(text);
      announceCopy(button, true);
    } catch {
      announceCopy(button, false);
    }
  }

  if ('CommandEvent' in window) {
    document.addEventListener(
      'command',
      (event) => {
        if (event.command === '--copy') {
          runCopy(event.source, event.target);
        }
      },
      true,
    );
  } else {
    document.addEventListener('click', (event) => {
      if (event.defaultPrevented) return;
      const button = event.target.closest('button[command="--copy"]');
      if (!button) return;
      const targetId = button.getAttribute('commandfor');
      const target = targetId ? document.getElementById(targetId) : null;
      if (target) runCopy(button, target);
    });
  }

  // --- 2. Native Modal Dialog Progressive Fallbacks & Android Beta Step Feedback ---
  let supportsDisplayTransition;
  function canTransitionDisplay() {
    if (supportsDisplayTransition !== undefined) return supportsDisplayTransition;
    if (!window.CSS?.supports?.('transition-behavior', 'allow-discrete') || !document.body) {
      return false;
    }
    const probe = document.createElement('div');
    probe.style.cssText = 'transition: display 1s allow-discrete !important; display: block;';
    document.body.appendChild(probe);
    getComputedStyle(probe).display;
    probe.style.display = 'none';
    supportsDisplayTransition = getComputedStyle(probe).display === 'block';
    probe.remove();
    return supportsDisplayTransition;
  }

  function supportsTopLayerExit() {
    return window.CSS?.supports?.('overlay', 'auto') && canTransitionDisplay();
  }

  async function closeTopLayerDialog(dialog) {
    if (!dialog || !dialog.open) return;
    if (!supportsTopLayerExit()) {
      dialog.setAttribute('data-closing', '');
      const animations = dialog.getAnimations({ subtree: true });
      if (animations.length > 0) {
        await Promise.race([
          Promise.allSettled(animations.map((a) => a.finished)),
          new Promise((resolve) => setTimeout(resolve, 400)),
        ]);
      }
      if (!dialog.hasAttribute('data-closing')) return;
      dialog.removeAttribute('data-closing');
    }
    dialog.close();
  }

  // Fallback for browsers without native Invoker Commands (`command` / `commandfor`)
  if (!('commandForElement' in HTMLButtonElement.prototype)) {
    document.addEventListener('click', (event) => {
      if (event.defaultPrevented) return;
      const button = event.target.closest('button[command][commandfor]');
      if (!button) return;
      const cmd = button.getAttribute('command');
      const target = document.getElementById(button.getAttribute('commandfor'));
      if (!(target instanceof HTMLDialogElement)) return;
      if (cmd === 'show-modal' && !target.open) {
        target.showModal();
      } else if (cmd === 'close' && target.open) {
        closeTopLayerDialog(target);
      }
    });
  }

  // Smooth exit animation on Safari/Firefox + light-dismiss fallback when `closedby` is unsupported
  const dialogs = Array.from(document.querySelectorAll('dialog[closedby="any"]'));
  dialogs.forEach((dialog) => {
    dialog.addEventListener('cancel', (event) => {
      if (!supportsTopLayerExit()) {
        event.preventDefault();
        closeTopLayerDialog(dialog);
      }
    });

    if (!('closedBy' in HTMLDialogElement.prototype)) {
      const outside = (e) => {
        const r = dialog.getBoundingClientRect();
        return e.clientX < r.left || e.clientX > r.right || e.clientY < r.top || e.clientY > r.bottom;
      };
      let pressedOutside = false;
      dialog.addEventListener('pointerdown', (e) => {
        pressedOutside = outside(e);
      });
      dialog.addEventListener('pointerup', (e) => {
        if (pressedOutside && outside(e)) closeTopLayerDialog(dialog);
        pressedOutside = false;
      });
    }
  });

  // Android Closed Beta 2-step visual progression (clicking Step 1 elevates Step 2 CTA)
  const joinGroupLink = document.getElementById('beta-join-group-link');
  const betaStep1 = document.getElementById('beta-step-1');
  const betaOptInLink = document.getElementById('beta-optin-link');
  if (joinGroupLink && betaStep1 && betaOptInLink) {
    joinGroupLink.addEventListener('click', () => {
      betaStep1.setAttribute('data-step-done', '');
      joinGroupLink.classList.remove('primary');
      betaOptInLink.classList.add('primary');
    });
  }

  // --- 2b. Generic Accessible Tablists (e.g., Install macOS / Linux VPS switcher) ---
  document.querySelectorAll('[data-tabs]').forEach((group) => {
    const groupTabs = Array.from(group.querySelectorAll('[role="tab"]'));
    const groupPanels = Array.from(group.querySelectorAll('[role="tabpanel"]'));
    if (!groupTabs.length || !groupPanels.length) return;

    function activateGroupTab(nextTab, { focus = false } = {}) {
      const targetId = nextTab.dataset.panel;
      groupTabs.forEach((tab) => {
        const active = tab === nextTab;
        tab.setAttribute('aria-selected', String(active));
        tab.tabIndex = active ? 0 : -1;
      });
      groupPanels.forEach((tp) => {
        if (tp.id === targetId) tp.removeAttribute('hidden');
        else tp.setAttribute('hidden', 'until-found');
      });
      if (focus) nextTab.focus();
    }

    groupTabs.forEach((tab, index) => {
      tab.addEventListener('click', () => activateGroupTab(tab));
      tab.addEventListener('keydown', (event) => {
        let nextIndex = null;
        if (event.key === 'ArrowRight') nextIndex = (index + 1) % groupTabs.length;
        else if (event.key === 'ArrowLeft') nextIndex = (index - 1 + groupTabs.length) % groupTabs.length;
        else if (event.key === 'Home') nextIndex = 0;
        else if (event.key === 'End') nextIndex = groupTabs.length - 1;
        if (nextIndex !== null) {
          event.preventDefault();
          activateGroupTab(groupTabs[nextIndex], { focus: true });
        }
      });
    });

    groupPanels.forEach((tp) => {
      tp.addEventListener('beforematch', () => {
        const owner = groupTabs.find((tab) => tab.dataset.panel === tp.id);
        if (owner) activateGroupTab(owner);
      });
    });
  });

  // --- 3. Interactive Hero Mission Control Simulator ---
  const panel = document.getElementById('mission-simulator');
  if (!panel) return;

  const statusLive = document.getElementById('sim-status-text');
  let lastSimAnnouncement = '';
  function setStatus(text) {
    if (!statusLive) return;
    let msg = text;
    if (msg === lastSimAnnouncement) msg += '\u00A0';
    lastSimAnnouncement = msg;
    statusLive.textContent = msg;
  }

  // 2a. Scenario Tabs (ARIA APG roving tabindex + Arrow/Home/End + hidden="until-found" beforematch)
  const tablist = panel.querySelector('[role="tablist"]');
  const tabs = tablist ? Array.from(tablist.querySelectorAll('[role="tab"]')) : [];
  const panels = Array.from(panel.querySelectorAll('[role="tabpanel"]'));

  function selectTab(nextTab, { focus = false, announce = true } = {}) {
    if (!nextTab) return;
    const targetPanelId = nextTab.dataset.panel;
    tabs.forEach((tab) => {
      const active = tab === nextTab;
      tab.setAttribute('aria-selected', String(active));
      tab.tabIndex = active ? 0 : -1;
    });
    panels.forEach((tp) => {
      const match = tp.id === targetPanelId;
      if (match) {
        tp.removeAttribute('hidden');
      } else {
        tp.setAttribute('hidden', 'until-found');
      }
    });
    if (focus) nextTab.focus();
    if (announce) {
      setStatus(`Preview scenario: ${nextTab.textContent.trim()}`);
    }
  }

  tabs.forEach((tab, index) => {
    tab.addEventListener('click', () => selectTab(tab));
    tab.addEventListener('keydown', (event) => {
      let nextIndex = null;
      if (event.key === 'ArrowRight') nextIndex = (index + 1) % tabs.length;
      else if (event.key === 'ArrowLeft') nextIndex = (index - 1 + tabs.length) % tabs.length;
      else if (event.key === 'Home') nextIndex = 0;
      else if (event.key === 'End') nextIndex = tabs.length - 1;
      if (nextIndex !== null) {
        event.preventDefault();
        selectTab(tabs[nextIndex], { focus: true });
      }
    });
  });

  panels.forEach((tp) => {
    tp.addEventListener('beforematch', () => {
      const owner = tabs.find((tab) => tab.dataset.panel === tp.id);
      if (owner) selectTab(owner, { announce: false });
    });
  });

  // 2b. WCAG 2.2.2 Live Timer with Pause/Resume & prefers-reduced-motion respect
  const timerEl = document.getElementById('sim-timer');
  const timerToggle = document.getElementById('sim-timer-toggle');
  let elapsedSeconds = 396; // 06:36
  let timerPaused = reducedMotionQuery.matches;
  let timerId = null;

  function renderTimer() {
    if (!timerEl) return;
    const mins = String(Math.floor(elapsedSeconds / 60)).padStart(2, '0');
    const secs = String(elapsedSeconds % 60).padStart(2, '0');
    timerEl.textContent = `${mins}:${secs}`;
  }

  function syncTimerUi() {
    if (timerToggle) {
      timerToggle.dataset.paused = String(timerPaused);
      timerToggle.setAttribute(
        'aria-label',
        timerPaused ? 'Resume live preview timer' : 'Pause live preview timer',
      );
    }
    const liveDots = panel.querySelectorAll('.status-dot');
    liveDots.forEach((dot) => dot.classList.toggle('live', !timerPaused));
  }

  function stopTimerInterval() {
    if (timerId !== null) {
      clearInterval(timerId);
      timerId = null;
    }
  }

  function startTimerInterval() {
    stopTimerInterval();
    if (timerPaused || document.hidden) return;
    timerId = setInterval(() => {
      elapsedSeconds += 1;
      renderTimer();
    }, 1000);
  }

  if (timerToggle) {
    timerToggle.addEventListener('click', () => {
      timerPaused = !timerPaused;
      syncTimerUi();
      if (timerPaused) {
        stopTimerInterval();
        setStatus('Preview timer paused');
      } else {
        startTimerInterval();
        setStatus('Preview timer resumed');
      }
    });
  }

  reducedMotionQuery.addEventListener('change', (event) => {
    if (event.matches) {
      timerPaused = true;
      stopTimerInterval();
      syncTimerUi();
    }
  });

  document.addEventListener('visibilitychange', () => {
    if (document.hidden) stopTimerInterval();
    else startTimerInterval();
  });

  renderTimer();
  syncTimerUi();
  startTimerInterval();

  // 2c. LAN <-> 5G E2EE Transport Failover Toggle
  const transportToggle = document.getElementById('sim-transport-toggle');
  if (transportToggle) {
    transportToggle.addEventListener('click', () => {
      const next = panel.dataset.transport === 'lan' ? 'relay' : 'lan';
      panel.dataset.transport = next;
      if (next === 'relay') {
        transportToggle.setAttribute('aria-label', 'Switch preview transport to Direct LAN');
        setStatus('5G E2EE Relay · P-256 ECDH + AES-256-GCM');
      } else {
        transportToggle.setAttribute('aria-label', 'Switch preview transport to 5G E2EE Relay');
        setStatus('Direct LAN · Certificate-pinned TLS 1.3');
      }
    });
  }

  // 2d. Folded Subagents Disclosure
  const subagentBtn = document.getElementById('sim-subagents-btn');
  const subagentDrawer = document.getElementById('sim-subagents-drawer');
  if (subagentBtn && subagentDrawer) {
    subagentBtn.addEventListener('click', () => {
      const open = subagentBtn.getAttribute('aria-expanded') === 'true';
      subagentBtn.setAttribute('aria-expanded', String(!open));
      subagentDrawer.hidden = open;
      setStatus(open ? 'Subagents folded beneath parent session' : 'Showing 2 folded child subagents');
    });
  }

  // 2e. Baton Pass Handoff Interactive Scenario
  const batonPanel = document.getElementById('panel-baton');
  const batonHarnessEl = document.getElementById('baton-harness-title');
  const batonSubEl = document.getElementById('baton-harness-sub');
  const batonBurstEl = document.getElementById('baton-burst-val');
  const batonBannerEl = document.getElementById('baton-result-text');

  if (batonPanel) {
    batonPanel.querySelectorAll('[data-handoff-target]').forEach((btn) => {
      btn.addEventListener('click', () => {
        const target = btn.dataset.handoffTarget;
        batonPanel.dataset.baton = 'passed';
        if (batonHarnessEl) batonHarnessEl.textContent = target;
        if (batonSubEl) batonSubEl.textContent = `${target} · main · Resumed auth middleware refactor`;
        if (batonBurstEl) {
          batonBurstEl.textContent = '18% · 4h 52m left';
          batonBurstEl.classList.remove('warn');
          batonBurstEl.classList.add('ok');
        }
        if (batonBannerEl) {
          batonBannerEl.textContent = `Baton passed to ${target} · Context preserved`;
        }
        setStatus(`Baton passed → ${target} · Burst reset to 18%`);
      });
    });

    const batonReset = document.getElementById('baton-reset-btn');
    if (batonReset) {
      batonReset.addEventListener('click', () => {
        batonPanel.dataset.baton = 'ready';
        if (batonHarnessEl) batonHarnessEl.textContent = 'Claude Code';
        if (batonSubEl) batonSubEl.textContent = 'Claude Code · main · Refactoring auth middleware';
        if (batonBurstEl) {
          batonBurstEl.textContent = '92% · 14m left';
          batonBurstEl.classList.remove('ok');
          batonBurstEl.classList.add('warn');
        }
        setStatus('Baton Pass scenario reset');
      });
    }
  }

  // 2f. Opt-In Permission Gate Interactive Scenario
  const gatePanel = document.getElementById('panel-gate');
  if (gatePanel) {
    const approveBtn = document.getElementById('gate-approve-btn');
    const denyBtn = document.getElementById('gate-deny-btn');
    const replayBtn = document.getElementById('gate-replay-btn');

    if (approveBtn) {
      approveBtn.addEventListener('click', () => {
        gatePanel.dataset.gate = 'approved';
        setStatus('Tool call approved over E2EE. Claude Code resumed Build.');
      });
    }
    if (denyBtn) {
      denyBtn.addEventListener('click', () => {
        gatePanel.dataset.gate = 'denied';
        setStatus('Tool call denied. Agent paused safely without running command.');
      });
    }
    if (replayBtn) {
      replayBtn.addEventListener('click', () => {
        gatePanel.dataset.gate = 'pending';
        setStatus('Permission Gate prompt reset');
      });
    }
  }

  // 2g. Interactive Harness Chips -> Sync Runway Preview
  const harnessChips = Array.from(document.querySelectorAll('button.agent-chip[data-harness]'));
  const runwayRepoEl = document.getElementById('sim-repo');
  const runwaySubEl = document.getElementById('sim-sub');
  const runwayFilesEl = document.getElementById('sim-files');
  const runwayContextEl = document.getElementById('sim-context');
  const runwayTab = document.getElementById('tab-runway');

  harnessChips.forEach((chip) => {
    chip.addEventListener('click', () => {
      harnessChips.forEach((c) => c.setAttribute('aria-pressed', String(c === chip)));
      if (runwayRepoEl && chip.dataset.repo) runwayRepoEl.textContent = chip.dataset.repo;
      if (runwaySubEl && chip.dataset.sub) runwaySubEl.textContent = chip.dataset.sub;
      if (runwayFilesEl && chip.dataset.files) runwayFilesEl.textContent = chip.dataset.files;
      if (runwayContextEl && chip.dataset.context) runwayContextEl.textContent = chip.dataset.context;
      if (runwayTab) selectTab(runwayTab, { announce: false });
      setStatus(`Previewing ${chip.dataset.harness} session in Mission Control`);
    });
  });
})();
