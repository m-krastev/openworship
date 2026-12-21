// Settings > Integrations: the server calls, and the MIDI / OSC mapping lines the page edits
// ("note 36 next-slide", "/1/push1 item 3"), as the server's mapping objects
// (src/integrations/mod.rs: { kind, channel, number, action, n | tag | text }).

/** The actions, as the server names them (src/integrations/mod.rs, ACTION_NAMES). */
export const ACTIONS = [
  'next-slide',
  'prev-slide',
  'next-item',
  'prev-item',
  'item',
  'slide',
  'section',
  'blank',
  'theme',
  'desktop',
  'show',
  'toggle-blank',
  'toggle-theme',
  'toggle-desktop',
  'clear-text',
  'alert',
  'clear-alert',
  'go-live',
  'undo'
];

/** Actions that take something after them, and the field it goes in. */
const ARG_FIELD = { item: 'n', slide: 'n', section: 'tag', alert: 'text' };

/** `["item", "3"]` → `{ action: "item", n: 3 }`, or `{ error, name }`. */
function actionFromWords(words) {
  const name = (words[0] || '').toLowerCase();
  if (!ACTIONS.includes(name)) return { error: 'unknown', name };
  const field = ARG_FIELD[name];
  if (!field) return { action: name };
  const rest = words.slice(1).join(' ').trim();
  if (!rest) return { error: 'arg', name };
  if (field === 'n') {
    const n = Number.parseInt(rest, 10);
    if (!(n >= 1)) return { error: 'arg', name };
    return { action: name, n };
  }
  return { action: name, [field]: rest };
}

function actionToWords(m) {
  const field = ARG_FIELD[m.action];
  return field && m[field] != null && m[field] !== '' ? `${m.action} ${m[field]}` : m.action;
}

/**
 * MIDI mapping lines → { mappings, errors }. A line: `note|cc|program <0-127> [ch1-16] <action>
 * [number or text]`. Empty lines and lines starting with # are skipped. Errors: { line, error,
 * name } (line counts from 1).
 */
export function parseMidiLines(text) {
  const mappings = [];
  const errors = [];
  String(text || '')
    .split(/\r?\n/)
    .forEach((raw, i) => {
      const line = raw.trim();
      if (!line || line.startsWith('#')) return;
      const words = line.split(/\s+/);
      const kind = words[0].toLowerCase();
      const number = Number(words[1]);
      if (!['note', 'cc', 'program'].includes(kind) || !Number.isInteger(number) || number < 0 || number > 127) {
        errors.push({ line: i + 1, error: 'bad' });
        return;
      }
      let rest = words.slice(2);
      let channel = null;
      const ch = /^ch(\d{1,2})$/i.exec(rest[0] || '');
      if (ch) {
        channel = Number(ch[1]);
        if (channel < 1 || channel > 16) {
          errors.push({ line: i + 1, error: 'bad' });
          return;
        }
        rest = rest.slice(1);
      }
      const a = actionFromWords(rest);
      if (a.error) errors.push({ line: i + 1, error: a.error, name: a.name });
      else mappings.push({ kind, channel, number, ...a });
    });
  return { mappings, errors };
}

export function formatMidiLines(mappings = []) {
  return mappings
    .map((m) => `${m.kind} ${m.number}${m.channel ? ` ch${m.channel}` : ''} ${actionToWords(m)}`)
    .join('\n');
}

/** OSC mapping lines: `<address> <action> [number or text]`. */
export function parseOscLines(text) {
  const mappings = [];
  const errors = [];
  String(text || '')
    .split(/\r?\n/)
    .forEach((raw, i) => {
      const line = raw.trim();
      if (!line || line.startsWith('#')) return;
      const words = line.split(/\s+/);
      if (!words[0].startsWith('/') || words.length < 2) {
        errors.push({ line: i + 1, error: 'bad' });
        return;
      }
      const a = actionFromWords(words.slice(1));
      if (a.error) errors.push({ line: i + 1, error: a.error, name: a.name });
      else mappings.push({ address: words[0], ...a });
    });
  return { mappings, errors };
}

export function formatOscLines(mappings = []) {
  return mappings.map((m) => `${m.address} ${actionToWords(m)}`).join('\n');
}

/** "192.168.1.5, 192.168.1.6" → ["192.168.1.5", "192.168.1.6"]. */
export function parseAddressList(text) {
  return String(text || '')
    .split(/[\s,;]+/)
    .map((s) => s.trim())
    .filter(Boolean);
}

/** html.ow-low-power on or off, from the settings (web/src/app.css has the rules). */
export function applyLowPower(settings, root = typeof document !== 'undefined' ? document.documentElement : null) {
  root?.classList.toggle('ow-low-power', !!settings?.low_power);
}

async function req(url, opts = {}) {
  const res = await fetch(url, { headers: { 'Content-Type': 'application/json' }, ...opts });
  const ct = res.headers.get('content-type') || '';
  const body = ct.includes('application/json') ? await res.json() : await res.text();
  if (!res.ok) throw new Error(typeof body === 'string' ? body : body?.message || `HTTP ${res.status}`);
  return body;
}

export const integrationsApi = {
  get: () => req('/api/integrations'),
  /** obsPassword: undefined keeps the saved one, '' removes it. */
  save: (config, obsPassword) =>
    req('/api/integrations', {
      method: 'PUT',
      body: JSON.stringify(obsPassword === undefined ? { config } : { config, obs_password: obsPassword })
    }),
  obsTest: (host, port, password) =>
    req('/api/integrations/obs/test', { method: 'POST', body: JSON.stringify({ host, port, password }) }),
  makeKey: (label) => req('/api/integrations/key', { method: 'POST', body: JSON.stringify({ label }) }),
  midiPorts: () => req('/api/integrations/midi/ports')
};
