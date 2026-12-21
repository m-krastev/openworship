import { writable } from 'svelte/store';
import { checkAccess } from './auth.js';
import { outputFromPath } from './outputs.js';

export const snapshot = writable(null);
export const connected = writable(false);

let ws = null;
let retryTimer = null;
let started = false;

export function connectWs() {
  if (started) return;
  started = true;
  openSocket();

  if (typeof document !== 'undefined') {
    document.addEventListener('visibilitychange', () => {
      if (document.visibilityState === 'visible' && (!ws || ws.readyState !== WebSocket.OPEN)) {
        clearTimeout(retryTimer);
        openSocket();
      }
    });
  }
}

function openSocket() {
  const proto = location.protocol === 'https:' ? 'wss:' : 'ws:';
  // Say which page this is, so the server knows whether a projector window is open.
  // A named output (/display/lobby) is a display too, of its own output (src/outputs.rs).
  const output = outputFromPath(location.pathname);
  const role = output ? 'display' : location.pathname.replace(/\/+$/, '').split('/').pop() || 'control';
  const url = `${proto}//${location.host}/ws?role=${encodeURIComponent(role)}${output ? `&output=${encodeURIComponent(output)}` : ''}`;
  try {
    ws = new WebSocket(url);
  } catch {
    scheduleRetry();
    return;
  }

  ws.onopen = () => {
    connected.set(true);
  };

  ws.onmessage = (ev) => {
    try {
      const data = JSON.parse(ev.data);
      snapshot.set(data);
    } catch {
      // ignore malformed frame
    }
  };

  ws.onclose = () => {
    connected.set(false);
    // Closed because this device lost access (removed, a password was set)? Then log in.
    checkAccess();
    scheduleRetry();
  };

  ws.onerror = () => {
    try {
      ws.close();
    } catch {
      // ignore
    }
  };
}

function scheduleRetry() {
  clearTimeout(retryTimer);
  retryTimer = setTimeout(openSocket, 400);
}
