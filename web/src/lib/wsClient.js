import { outputFromPath } from './outputs.js';

export const BACKOFF_STEPS = [400, 800, 1600, 3000, 5000];
export const STALE_TIMEOUT_MS = 45_000;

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

  let ws = null;
  let retryTimer = null;
  let staleTimer = null;
  let retryAttempt = 0;
  let started = false;

  const isActive = (sock) =>
    Boolean(sock && (sock.readyState === WebSocketImpl.OPEN || sock.readyState === WebSocketImpl.CONNECTING));

  function clearStaleTimer() {
    if (staleTimer != null) {
      clearTimer(staleTimer);
      staleTimer = null;
    }
  }

  function armStaleTimer(sock) {
    clearStaleTimer();
    staleTimer = setTimer(() => {
      if (sock !== ws) return;
      staleTimer = null;
      connectedStore.set(false);
      try {
        sock.close();
      } catch {
        // ignore
      }
    }, staleTimeoutMs);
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

    sock.onopen = () => {
      if (sock !== ws) return;
      retryAttempt = 0;
      connectedStore.set(true);
      armStaleTimer(sock);
    };

    sock.onmessage = (ev) => {
      if (sock !== ws) return;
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
