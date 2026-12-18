(() => {
  'use strict';
  // These pages need a normal browser, never the application's JavaScript bridge.
  // The native remote-origin ACL remains the security boundary if a property is sealed.
  for (const name of ['__TAURI__', '__TAURI_INTERNALS__', '__TAURI_IPC__', 'ipc']) {
    try { delete window[name]; } catch (_) { /* native ACL still denies IPC */ }
  }
  if (window.top !== window || location.protocol !== 'https:' || location.hostname !== 'music.youtube.com') return;

  const profileLabels = ['Your channel', 'Votre chaîne'];
  const normalize = value => String(value ?? '').normalize('NFKC').replace(/\s+/g, ' ').trim().toLowerCase();
  const visible = node => node && !node.hidden && node.getClientRects().length > 0 && getComputedStyle(node).visibility !== 'hidden';
  const menuSelector = 'ytmusic-menu-popup-renderer, ytd-multi-page-menu-renderer, ytmusic-multi-page-menu-renderer';
  const itemSelector = 'ytmusic-menu-navigation-item-renderer, ytd-compact-link-renderer, ytmusic-compact-link-renderer, [role="menuitem"], tp-yt-paper-item, a, button';
  const accepted = new Set(profileLabels.map(normalize));
  const profileItem = () => {
    for (const root of document.querySelectorAll(menuSelector)) {
      if (!visible(root)) continue;
      for (const node of root.querySelectorAll(itemSelector)) {
        const label = node.getAttribute('aria-label') || node.querySelector('#label, .title, yt-formatted-string')?.textContent || node.textContent;
        if (visible(node) && !node.matches('[disabled], [aria-disabled="true"]') && accepted.has(normalize(label))) return node;
      }
    }
    return null;
  };
  const storageKey = 'seaow:account-service:profile';
  let phase = 'avatar';
  try { phase = sessionStorage.getItem(storageKey) || phase; } catch (_) { /* optional UI continuity */ }
  let observer, frame = 0, timeout = 0, stopped = false;
  const setPhase = value => {
    phase = value;
    try { sessionStorage.setItem(storageKey, value); } catch (_) { /* optional UI continuity */ }
  };
  const stop = () => {
    stopped = true;
    observer?.disconnect();
    cancelAnimationFrame(frame);
    clearTimeout(timeout);
    document.removeEventListener('click', takeOver, true);
  };
  const takeOver = event => { if (event.isTrusted) stop(); };
  const select = node => {
    // Only the exact, existing public-profile navigation entry is selected.
    node.click();
  };
  const step = () => {
    frame = 0;
    if (stopped || phase === 'done') return;
    if (phase === 'avatar') {
      // Already-open menus are preserved instead of toggling them closed.
      if ([...document.querySelectorAll(menuSelector)].some(visible)) setPhase('menu');
      else {
        const avatar = [...document.querySelectorAll('ytmusic-nav-bar ytmusic-settings-button button, ytmusic-nav-bar ytmusic-settings-button tp-yt-paper-icon-button, ytmusic-nav-bar #avatar-btn, ytmusic-nav-bar [aria-label="Account menu"], ytmusic-nav-bar [aria-label="Menu du compte"]')].find(visible);
        if (!avatar) return;
        setPhase('menu');
        select(avatar);
        return;
      }
    }
    if (phase === 'menu') {
      const target = profileItem();
      if (!target) return;
      setPhase('done');
      select(target);
      stop();
    }
  };
  const schedule = () => { if (!stopped && !frame) frame = requestAnimationFrame(step); };
  const start = () => {
    if (phase === 'done') return;
    observer = new MutationObserver(schedule);
    observer.observe(document.documentElement, { childList: true, subtree: true, attributes: true, attributeFilter: ['hidden', 'aria-hidden', 'open'] });
    document.addEventListener('click', takeOver, true);
    timeout = setTimeout(stop, 10000);
    schedule();
  };
  if (document.readyState === 'loading') document.addEventListener('DOMContentLoaded', start, { once: true });
  else start();
})();
