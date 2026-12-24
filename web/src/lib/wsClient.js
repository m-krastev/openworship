import { outputFromPath } from './outputs.js';

export const BACKOFF_STEPS = [400, 800, 1600, 3000, 5000];
export const STALE_TIMEOUT_MS = 45_000;
/** A connection that isn't there after this long won't come (the phone is still joining the Wi-Fi). */
export const CONNECT_TIMEOUT_MS = 10_000;
/** The server says something at least every 20 s: silent for longer than this, a page that is
    looked at again doesn't trust its connection. */
export const FRESH_MS = 25_000;

export function nextBackoffMs(attempt) {
  const idx = Math.max(0, Math.min(attempt, BACKOFF_STEPS.length - 1));
  return BACKOFF_STEPS[idx];
}

export function createWsClient(deps = {}) {
  const WebSocketImpl = deps.WebSocket ?? globalThis.WebSocket;
  const loc = deps.location ?? globalThis.location;
  const doc = deps.document ?? (typeof document !== 'undefined' ? document : null);
  const win = deps.window ?? (typeof window !== 'undefined' ? window : null);
  const setTimer = deps.setTimeout ?? globalThis.setTimeout;
  const clearTimer = deps.clearTimeout ?? globalThis.clearTimeout;
  const onAccessCheck = deps.checkAccess ?? (() => {});
  const snapshotStore = deps.snapshot;
  const connectedStore = deps.connected;
  const staleTimeoutMs = deps.staleTimeoutMs ?? STALE_TIMEOUT_MS;
  // The wall clock, not performance.now(): that one stands still while a phone sleeps.
  const now = deps.now ?? (() => Date.now());

  let ws = null;
  let retryTimer = null;
  let staleTimer = null;
  let retryAttempt = 0;
  let lastHeard = 0;
  let started = false;

  const isActive = (sock) =>
    Boolean(sock && (sock.readyState === WebSocketImpl.OPEN || sock.readyState === WebSocketImpl.CONNECTING));

  function clearStaleTimer() {
    if (staleTimer != null) {
      clearTimer(staleTimer);
      staleTimer = null;
    }
  }

  /** Let go of a socket at once: on a dead connection the browser reports the close only after
      waiting for an answer that can't come. */
  function abandon(sock) {
    clearStaleTimer();
    ws = null;
    connectedStore.set(false);
    try {
      sock.close();
    } catch {
      // ignore
    }
  }

  function armStaleTimer(sock, ms = staleTimeoutMs) {
    clearStaleTimer();
    staleTimer = setTimer(() => {
      if (sock !== ws) return;
      abandon(sock);
      scheduleRetry();
    }, ms);
  }

  function scheduleRetry() {
    if (retryTimer != null) clearTimer(retryTimer);
    const delay = nextBackoffMs(retryAttempt);
    retryAttempt += 1;
    retryTimer = setTimer(() => {
      retryTimer = null;
      openSocket();
    }, delay);
  }

  function buildUrl() {
    const proto = loc.protocol === 'https:' ? 'wss:' : 'ws:';
    // Say which page this is, so the server knows whether a projector window is open.
    // A named output (/display/lobby) is a display too, of its own output (src/outputs.rs).
    const output = outputFromPath(loc.pathname);
    const role = output ? 'display' : loc.pathname.replace(/\/+$/, '').split('/').pop() || 'control';
    return `${proto}//${loc.host}/ws?role=${encodeURIComponent(role)}${output ? `&output=${encodeURIComponent(output)}` : ''}`;
  }

  function openSocket() {
    if (isActive(ws)) return;
    const url = buildUrl();
    let sock;
    try {
      sock = new WebSocketImpl(url);
    } catch {
      scheduleRetry();
      return;
    }
    ws = sock;
    armStaleTimer(sock, CONNECT_TIMEOUT_MS);

    sock.onopen = () => {
      if (sock !== ws) return;
      retryAttempt = 0;
      lastHeard = now();
      connectedStore.set(true);
      armStaleTimer(sock);
    };

    sock.onmessage = (ev) => {
      if (sock !== ws) return;
      lastHeard = now();
      armStaleTimer(sock);
      try {
        const data = JSON.parse(ev.data);
        if (data && data.type === 'ping') return;
        snapshotStore.set(data);
      } catch {
        // ignore malformed frame
      }
    };

    sock.onclose = () => {
      if (sock !== ws) return;
      clearStaleTimer();
      ws = null;
      connectedStore.set(false);
      // Closed because this device lost access (removed, a password was set)? Then log in.
      onAccessCheck();
      scheduleRetry();
    };

    sock.onerror = () => {
      if (sock !== ws) return;
      try {
        sock.close();
      } catch {
        // ignore
      }
    };
  }

  function reconnectNow(resetBackoff = false) {
    if (isActive(ws)) return;
    if (resetBackoff) retryAttempt = 0;
    if (retryTimer != null) {
      clearTimer(retryTimer);
      retryTimer = null;
    }
    openSocket();
  }

  function connect() {
    if (started) return;
    started = true;
    openSocket();

    if (doc && typeof doc.addEventListener === 'function') {
      doc.addEventListener('visibilitychange', () => {
        if (doc.visibilityState === 'visible') {
          // Back from sleep, the browser still calls a dead connection open: don't show an old
          // slide as current until the timer above finds out.
          if (ws && ws.readyState === WebSocketImpl.OPEN && now() - lastHeard > FRESH_MS) abandon(ws);
          reconnectNow(false);
        }
      });
    }
    if (win && typeof win.addEventListener === 'function') {
      win.addEventListener('online', () => {
        reconnectNow(true);
      });
    }
  }

  return { connect };
}
