// Backups (src/backup on the server): API calls and the small pieces of logic the Backups tab
// and the Backups dialog share.

async function req(url, opts = {}) {
  const res = await fetch(url, { headers: { 'Content-Type': 'application/json' }, ...opts });
  if (!res.ok) {
    const msg = await res.text().catch(() => res.statusText);
    throw new Error(msg || res.statusText);
  }
  return res.status === 204 ? null : res.json();
}

const post = (url, body) => req(url, { method: 'POST', body: body === undefined ? undefined : JSON.stringify(body) });

export const backupApi = {
  status: () => req('/api/backup/status'),
  notice: () => req('/api/backup/notice'),
  setOptions: (opts) => post('/api/backup/settings', opts),
  folder: (action, folder) => post('/api/backup/folder', folder ? { action, folder } : { action }),
  openFolder: () => post('/api/backup/open-folder'),
  now: () => post('/api/backup/now'),
  list: () => req('/api/backups'),
  restore: (name, groups) => post('/api/backups/restore', { name, groups })
};

/** What can be restored, in the order the dialog shows it. */
export const GROUPS = ['songs', 'custom', 'themes', 'bibles', 'settings', 'other'];
const GROUP_MAIN_PART = { songs: 'songs', custom: 'custom', themes: 'themes', bibles: 'bibles', settings: 'settings', other: 'other' };

/** The groups a backup (its manifest's `parts`) has something for. */
export function availableGroups(parts) {
  if (!parts) return [];
  return GROUPS.filter((g) => parts[GROUP_MAIN_PART[g]]);
}

/** Sizes the way an operator reads them. */
export function formatSize(bytes) {
  const n = Number(bytes) || 0;
  if (n < 1024) return `${n} B`;
  if (n < 1024 * 1024) return `${Math.max(1, Math.round(n / 1024))} KB`;
  if (n < 1024 * 1024 * 1024) return `${(n / 1024 / 1024).toFixed(n < 10 * 1024 * 1024 ? 1 : 0)} MB`;
  return `${(n / 1024 / 1024 / 1024).toFixed(1)} GB`;
}

/** "OpenWorship backup 2026-12-21 0930-2.zip" -> "2026-12-21 09:30"; '' for other names. */
export function nameDate(name) {
  const m = /^OpenWorship backup (\d{4}-\d{2}-\d{2}) (\d{2})(\d{2})(?:-\d+)?\.zip$/.exec(name || '');
  return m ? `${m[1]} ${m[2]}:${m[3]}` : '';
}

/** "2026-12-21T09:30…" -> "09:30" (local time as the server wrote it). */
export function timeOf(iso) {
  const m = /T(\d{2}:\d{2})/.exec(iso || '');
  return m ? m[1] : '';
}

/**
 * What a backup holds, as [{ key, n?, heldIn? }] for the contents column: counts for songs,
 * custom slides, themes and Bibles; `heldIn` when a part is in an older backup.
 */
export function contentsOf(parts) {
  if (!parts) return [];
  const out = [];
  const add = (part, key, counted = true) => {
    const p = parts[part];
    if (!p) return;
    const item = { key };
    if (counted && p.count != null) item.n = p.count;
    if (p.stored_in) item.heldIn = nameDate(p.stored_in) || p.stored_in;
    out.push(item);
  };
  add('songs', 'bk_n_songs');
  add('custom', 'bk_n_custom');
  add('themes', 'bk_n_themes');
  add('bibles', 'bk_n_bibles');
  add('song_audio', 'bk_song_audio', false);
  add('theme_files', 'bk_theme_pictures', false);
  return out;
}

/** A failure in the operator's language when the server knows its kind, else its message. */
export function failureText(t, r) {
  return r?.code ? t('bk_err_' + r.code) : r?.error || '';
}

/** Groups ticked when the restore dialog opens: songs only (what is usually lost). */
export function defaultGroups(parts) {
  return availableGroups(parts).includes('songs') ? ['songs'] : [];
}
