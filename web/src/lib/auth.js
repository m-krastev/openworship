// Network access on the web side (server: src/auth.rs, src/auth_api.rs). The device cookie is
// HttpOnly, so pages never see it: they only ask the server whether they have access, and go to
// the login page when a request says "login_required".

/** Read-only screens, which may open without logging in when the operator allows it. */
export const VIEWER_PAGES = ['display', 'stage', 'obs', 'chords'];

/** The page name of a path ('/remote/' → 'remote', '/' → 'control'). */
export function pageOf(pathname) {
  return (pathname || '/').replace(/\/+$/, '').split('/').pop() || 'control';
}

/**
 * Where to go after logging in: only a path on this server (never another site, never the
 * login page itself).
 */
export function safeNext(next, fallback = '/control') {
  if (typeof next !== 'string' || !next.startsWith('/')) return fallback;
  if (next.startsWith('//') || next.startsWith('/\\') || /^\/login(\/|\?|$)/.test(next)) return fallback;
  return next;
}

/** The login page's address for coming back to `loc` afterwards. */
export function loginUrl(loc) {
  return `/login?next=${encodeURIComponent((loc.pathname || '/') + (loc.search || ''))}`;
}

/** Does this status (GET /api/auth/status) mean the page at `pathname` must log in? */
export function needsLogin(status, pathname) {
  if (!status || status.access !== 'none') return false;
  return !(VIEWER_PAGES.includes(pageOf(pathname)) && status.allow_viewers);
}

/** Seconds to wait, from a refused login's answer. */
export function waitSeconds(body) {
  const s = Number(body?.retry_after);
  return Number.isFinite(s) && s > 0 ? Math.ceil(s) : 0;
}

/** A refused port: { code, suggest } ("port_in_use 4318": taken, 4318 can be used instead). */
export function portError(text) {
  const m = /^port_in_use(?: (\d+))?$/.exec(text || '');
  return m ? { code: 'port_in_use', suggest: m[1] ? Number(m[1]) : null } : { code: text || '', suggest: null };
}

export function goToLogin() {
  if (typeof location === 'undefined' || pageOf(location.pathname) === 'login') return;
  location.replace(loginUrl(location));
}

async function call(url, opts = {}) {
  const res = await fetch(url, {
    headers: { 'Content-Type': 'application/json' },
    cache: 'no-store',
    ...opts
  });
  const body = await res.json().catch(() => null);
  return { ok: res.ok, status: res.status, body };
}

async function must(url, opts) {
  const r = await call(url, opts);
  if (!r.ok) throw new Error(r.body?.message || `HTTP ${r.status}`);
  return r.body;
}

export const authApi = {
  status: () => must('/api/auth/status'),
  login: (password) => call('/api/auth/login', { method: 'POST', body: JSON.stringify({ password }) }),
  pair: (code) => call('/api/auth/pair', { method: 'POST', body: JSON.stringify({ code }) }),
  logout: () => call('/api/auth/logout', { method: 'POST' }),
  // Only on the computer running OpenWorship:
  settings: () => call('/api/auth/settings'),
  port: () => must('/api/server/port'),
  setPort: async (port) => {
    const res = await fetch('/api/server/port', {
      method: 'PUT',
      headers: { 'Content-Type': 'application/json' },
      cache: 'no-store',
      body: JSON.stringify({ port })
    });
    if (!res.ok) throw new Error((await res.text().catch(() => '')) || `HTTP ${res.status}`);
    return res.json();
  },
  setPassword: (password, logout_all = false) =>
    must('/api/auth/password', { method: 'POST', body: JSON.stringify({ password, logout_all }) }),
  setLyrics: (on) => must('/api/auth/lyrics', { method: 'PUT', body: JSON.stringify({ on }) }),
  setViewers: (allow) => must('/api/auth/viewers', { method: 'PUT', body: JSON.stringify({ allow }) }),
  renameDevice: (id, label) =>
    must(`/api/auth/devices/${encodeURIComponent(id)}`, { method: 'PUT', body: JSON.stringify({ label }) }),
  removeDevice: (id) => must(`/api/auth/devices/${encodeURIComponent(id)}`, { method: 'DELETE' }),
  removeAllDevices: () => must('/api/auth/devices', { method: 'DELETE' })
};

let lastCheck = 0;

/**
 * After the WebSocket closed: is it because this device lost access (removed on the main
 * computer, a password was set)? Then go to the login page. Asks at most every few seconds.
 */
export async function checkAccess() {
  const now = Date.now();
  if (now - lastCheck < 3000) return;
  lastCheck = now;
  try {
    const st = await authApi.status();
    if (needsLogin(st, location.pathname)) goToLogin();
  } catch {
    // Server away: the socket keeps retrying.
  }
}
