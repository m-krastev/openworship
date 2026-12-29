import { goToLogin } from './auth.js';

async function req(url, opts = {}) {
  const res = await fetch(url, {
    headers: { 'Content-Type': 'application/json', ...(opts.headers || {}) },
    ...opts
  });
  if (!res.ok) {
    const msg = await res.text().catch(() => res.statusText);
    // A password was set or this device was removed on the main computer: log in again.
    if (res.status === 401 && msg.includes('login_required')) goToLogin();
    throw Object.assign(new Error(msg || `HTTP ${res.status}`), { status: res.status });
  }
  const ct = res.headers.get('content-type') || '';
  if (ct.includes('application/json')) return res.json();
  return res.text();
}

// Pages that want to know when this page puts something in the Preview (the Show layout opens
// its preview area then). Only this page's own picks: a Preview set from another device doesn't
// open anything here.
const previewWatchers = new Set();
export function onPreviewSet(fn) {
  previewWatchers.add(fn);
  return () => previewWatchers.delete(fn);
}
async function previewed(promise) {
  const res = await promise;
  for (const fn of previewWatchers) fn();
  return res;
}

/** A service row in an address: the item's id, so that it is the same item also after another device
    moved it (or a place, a number). */
const rowPath = (row) => (typeof row === 'number' ? row : `id:${encodeURIComponent(row)}`);

export const api = {
  info: () => req('/api/info'),
  state: () => req('/api/state'),

  // Songs
  searchSongs: (q = '', limit = 80, mode = 'all') =>
    req(`/api/songs?q=${encodeURIComponent(q)}&limit=${limit}&mode=${encodeURIComponent(mode)}`),
  getSong: (id, verse_order = '') =>
    req(`/api/songs/${id}${verse_order ? `?verse_order=${encodeURIComponent(verse_order)}` : ''}`),
  getEditableSong: (id) => req(`/api/songs/${id}/edit`),
  songLibraryMeta: () => req('/api/songs/meta'),
  createSong: (song) => req('/api/songs', { method: 'POST', body: JSON.stringify(song) }),
  updateSong: (id, song) => req(`/api/songs/${id}`, { method: 'PUT', body: JSON.stringify(song) }),
  songAudio: (id) => req(`/api/songs/${id}/audio`),
  saveSongAudio: (id, change) => req(`/api/songs/${id}/audio`, { method: 'PUT', body: JSON.stringify(change) }),
  pickSongAudio: () => req('/api/songs/audio/pick', { method: 'POST' }),
  deleteSong: (id) => fetch(`/api/songs/${id}`, { method: 'DELETE' }),
  /** Team note on a slide of the item in Preview, Live or the service ('' removes it). */
  setSlideNote: (where, item, slide_index, note, text) =>
    req('/api/slide-notes', { method: 'PUT', body: JSON.stringify({ where, item, slide_index, note, text }) }),
  /** Star or unstar a song (openworship_favourites.json). */
  setFavourite: (id, favourite) =>
    req(`/api/favourites/${id}`, { method: 'PUT', body: JSON.stringify({ favourite: !!favourite }) }),
  /** Another text for item `id` in this service only (src/own_words.rs). `had`: the words of its
      slides as they were read (another console may change them too); `slides`: [{ from, text }]. */
  changeWords: (id, had, slides) => req('/api/words', { method: 'POST', body: JSON.stringify({ id, had, slides }) }),
  /** The item as it is in the library again. */
  libraryWords: (id) => req('/api/words', { method: 'POST', body: JSON.stringify({ id }) }),

  // New versions (src/updates.rs)
  checkUpdates: (by_hand = false) => req('/api/updates/check', { method: 'POST', body: JSON.stringify({ by_hand }) }),
  dismissUpdate: (version) => req('/api/updates/dismiss', { method: 'POST', body: JSON.stringify({ version }) }),

  // Web pages (src/webpage.rs)
  checkWebPage: (url) => req('/api/web/check', { method: 'POST', body: JSON.stringify({ url }) }),
  webPageItem: (page) => req('/api/web/item', { method: 'POST', body: JSON.stringify(page) }),
  changeWebPage: (page) => req('/api/web/change', { method: 'POST', body: JSON.stringify(page) }),
  /** Scroll, click or zoom the page of `item`; `of`: 'live' (in its own window) | 'preview' (src/web_control.rs). */
  actOnWebPage: (of, item, act) => req('/api/web/act', { method: 'POST', body: JSON.stringify({ of, item, ...act }) }),
  /** Look at the live page again, or show it whatever was found. */
  retryWebPage: (anyway = false) => req('/api/web/live', { method: 'POST', body: JSON.stringify({ anyway }) }),

  // Bibles
  listBibles: () => req('/api/bibles'),
  listBooks: (bibleId) => req(`/api/bibles/${encodeURIComponent(bibleId)}/books`),
  lookupBibleRef: (bibleId, ref, second = '') =>
    req(
      `/api/bibles/${encodeURIComponent(bibleId)}/lookup?ref=${encodeURIComponent(ref)}` +
        (second ? `&second=${encodeURIComponent(second)}` : '')
    ),
  lookupBibleByIds: (bibleId, book_id, chapter, start_verse, end_verse) => {
    const qs = new URLSearchParams({ book_id: String(book_id), chapter: String(chapter) });
    if (start_verse != null) qs.set('start_verse', String(start_verse));
    if (end_verse != null) qs.set('end_verse', String(end_verse));
    return req(`/api/bibles/${encodeURIComponent(bibleId)}/lookup?${qs.toString()}`);
  },
  /** Exact verse list `[[book_id, chapter, verse], ...]` -> passage item laid out for the current theme. */
  biblePassage: (bibleId, verses, second = '') =>
    req(`/api/bibles/${encodeURIComponent(bibleId)}/passage`, {
      method: 'POST',
      body: JSON.stringify({ verses, second: second || null })
    }),
  searchBibleText: (bibleId, q, limit = 40) =>
    req(`/api/bibles/${encodeURIComponent(bibleId)}/search?q=${encodeURIComponent(q)}&limit=${limit}`),
  importBibleFile: async (file, format = 'auto', name = '') => {
    const qs = new URLSearchParams({ filename: file.name || 'bible', format });
    if (name.trim()) qs.set('name', name.trim());
    const res = await fetch(`/api/bibles/import?${qs.toString()}`, {
      method: 'POST',
      body: file
    });
    if (!res.ok) {
      const msg = await res.text().catch(() => res.statusText);
      if (res.status === 401 && msg.includes('login_required')) goToLogin();
      throw new Error(msg || `HTTP ${res.status}`);
    }
    return res.json();
  },
  createWebBible: (name, source, version_code) =>
    req('/api/bibles/web', {
      method: 'POST',
      body: JSON.stringify({ name, source, version_code })
    }),

  // Custom
  listCustom: (q = '') => req(`/api/custom?q=${encodeURIComponent(q)}`),
  getCustom: (id) => req(`/api/custom/${id}`),
  createCustom: (title, slides, credits = '', theme_name = '') =>
    req('/api/custom', {
      method: 'POST',
      body: JSON.stringify({ title, slides, credits, theme_name })
    }),
  updateCustom: (id, title, slides, credits = '', theme_name = '') =>
    req(`/api/custom/${id}`, {
      method: 'PUT',
      body: JSON.stringify({ title, slides, credits, theme_name })
    }),
  deleteCustom: (id) => fetch(`/api/custom/${id}`, { method: 'DELETE' }),

  // Preview / Live / Layers
  setPreview: (item, slide_index = 0) =>
    previewed(req('/api/preview', { method: 'POST', body: JSON.stringify({ item, slide_index }) })),
  setPreviewSlide: (index) => req(`/api/preview/slide/${index}`, { method: 'POST' }),
  setLive: (item, slide_index = 0, service_index = null) =>
    req('/api/live', {
      method: 'POST',
      body: JSON.stringify({ item, slide_index, service_index })
    }),
  previewToLive: () => req('/api/live/from-preview', { method: 'POST' }),
  liveSelectSlide: (index) => req(`/api/live/slide/${index}`, { method: 'POST' }),
  liveJumpTag: (tag) => req(`/api/live/tag/${encodeURIComponent(tag)}`, { method: 'POST' }),
  liveNext: () => req('/api/live/next', { method: 'POST' }),
  livePrev: () => req('/api/live/prev', { method: 'POST' }),
  /** Back to the service after an interruption (src/live_steps.rs). */
  liveReturn: () => req('/api/live/return', { method: 'POST' }),
  liveUndo: () => req('/api/live/undo', { method: 'POST' }),
  /** OpenLP's "Replace Background": a picture of the Images library behind the live text. */
  setLiveBackground: (image_id) => req('/api/live/background', { method: 'POST', body: JSON.stringify({ image_id }) }),
  resetLiveBackground: () => req('/api/live/background', { method: 'DELETE' }),
  /** OpenLP "Play Slides": in a loop, or `once` to the last slide. */
  setAutoLoop: (enabled, interval_secs = 8, once = false) =>
    req('/api/live/loop', { method: 'POST', body: JSON.stringify({ enabled, interval_secs, once }) }),

  setMask: (mode) => req('/api/layers/mask', { method: 'POST', body: JSON.stringify({ mode }) }),
  clearLayer: (layer) => req(`/api/layers/clear/${layer}`, { method: 'POST' }),
  updateMediaLayer: (media) =>
    req('/api/layers/media', { method: 'PUT', body: JSON.stringify(media) }),
  updateProps: (props) =>
    req('/api/layers/props', { method: 'PUT', body: JSON.stringify(props) }),
  updateStage: (stage) => req('/api/stage', { method: 'PUT', body: JSON.stringify(stage) }),

  // Service
  serviceAdd: (item) => req('/api/service/add', { method: 'POST', body: JSON.stringify(item) }),
  serviceInsert: (index, item) =>
    req('/api/service/insert', { method: 'POST', body: JSON.stringify({ index, item }) }),
  serviceRemove: (id) => req(`/api/service/remove/${rowPath(id)}`, { method: 'POST' }),
  /** Item `id` goes to place `to`. */
  serviceMove: (id, to) => req('/api/service/move', { method: 'POST', body: JSON.stringify({ from: id, to }) }),
  serviceClear: () => req('/api/service/clear', { method: 'POST' }),
  serviceUndo: (redo = false) => req(`/api/service/${redo ? 'redo' : 'undo'}`, { method: 'POST' }),
  // Service templates (src/service_templates.rs), on this computer only.
  serviceTemplates: () => req('/api/service-templates'),
  saveServiceTemplate: (name, replace = false) =>
    req('/api/service-templates', { method: 'POST', body: JSON.stringify({ name, replace }) }),
  openServiceTemplate: (name) => req('/api/service-templates/open', { method: 'POST', body: JSON.stringify({ name }) }),
  renameServiceTemplate: (name, to) =>
    req('/api/service-templates/rename', { method: 'POST', body: JSON.stringify({ name, to }) }),
  deleteServiceTemplate: (name) => req('/api/service-templates/delete', { method: 'POST', body: JSON.stringify({ name }) }),
  mediaLibrary: () => req('/api/media/library'),
  youtube: () => req('/api/youtube'),
  youtubeDownload: (what) => req('/api/youtube', { method: 'POST', body: JSON.stringify(what) }),
  youtubeCancel: (id) => req('/api/youtube/cancel', { method: 'POST', body: JSON.stringify({ id }) }),
  youtubeProgram: () => req('/api/youtube/program'),
  youtubeGetProgram: () => req('/api/youtube/program', { method: 'POST' }),
  youtubeChoose: (change) => req('/api/youtube/settings', { method: 'POST', body: JSON.stringify(change) }),
  mediaAdd: (paths) => req('/api/media/add', { method: 'POST', body: JSON.stringify({ paths }) }),
  // Alerts (OpenLP alerts.sqlite)
  listAlerts: () => req('/api/alerts'),
  saveAlert: (id, text) => req('/api/alerts', { method: 'POST', body: JSON.stringify({ id, text }) }),
  deleteAlert: (id) => fetch(`/api/alerts/${id}`, { method: 'DELETE' }),
  showAlert: (text) => req('/api/alerts/show', { method: 'POST', body: JSON.stringify({ text }) }),
  serviceMarkSaved: () => req('/api/service/mark-saved', { method: 'POST' }),
  /** Open an OpenLP .osz; replaces the service (or appends with mode='append'). */
  /** Make the service's .osz: { id, name, skipped }, to download from exportOszUrl(id). */
  exportOsz: () => req('/api/service/export', { method: 'POST' }),
  exportOszUrl: (id) => `/api/service/export.osz?id=${encodeURIComponent(id)}`,
  importOsz: async (file, mode = 'replace') => {
    const res = await fetch(`/api/service/import-osz?mode=${mode}`, { method: 'POST', body: file });
    if (!res.ok) throw new Error((await res.text()) || `HTTP ${res.status}`);
    return res.json();
  },
  /** Pick a local .osz via the native dialog (local console only) and record it in Recent Services. */
  openLocalService: (mode = 'replace') =>
    req(`/api/service/open-local?mode=${encodeURIComponent(mode)}`, { method: 'POST' }),
  /** Open a previously opened .osz from Recent Services (local console only). */
  openRecentService: (path, mode = 'replace') =>
    req('/api/service/open-recent', { method: 'POST', body: JSON.stringify({ path, mode }) }),
  /** The services opened last on this computer, newest first (local console only). */
  recentServices: () => req('/api/service/recent'),
  /** Clear the Recent Services list (local console only). */
  clearRecentServices: () => req('/api/service/recent', { method: 'DELETE' }),
  serviceSelect: (id, live = false) => {
    const r = req(`/api/service/${rowPath(id)}/select`, { method: 'POST', body: JSON.stringify({ live }) });
    return live ? r : previewed(r);
  },
  serviceNotes: (id, notes) =>
    req(`/api/service/${rowPath(id)}/notes`, { method: 'PUT', body: JSON.stringify({ notes }) }),
  /** `target`: 'live', 'preview' or 'service' (then of item `id`). */
  applyItemTheme: (target, theme_name, id = null) =>
    req('/api/item/theme', {
      method: 'POST',
      body: JSON.stringify({ target, theme_name, service_index: id })
    }),

  // Macros
  runMacro: (id) => req(`/api/macros/${encodeURIComponent(id)}/run`, { method: 'POST' }),
  createMacro: (macro) => req('/api/macros', { method: 'POST', body: JSON.stringify(macro) }),
  updateMacro: (id, macro) =>
    req(`/api/macros/${encodeURIComponent(id)}`, { method: 'PUT', body: JSON.stringify(macro) }),
  deleteMacro: (id) => req(`/api/macros/${encodeURIComponent(id)}`, { method: 'DELETE' }),
  resetMacros: () => req('/api/macros/reset', { method: 'POST' }),

  // mpv
  mpvPlay: (path, loop_file = false, audio_only = false) =>
    req('/api/mpv/play', {
      method: 'POST',
      body: JSON.stringify({ path, loop_file, audio_only })
    }),
  mpvTogglePause: () => req('/api/mpv/toggle-pause', { method: 'POST' }),
  /** Start the live song's background audio again (after Stop). */
  replayLiveMedia: () => req('/api/live/background-audio', { method: 'POST' }),
  mpvStop: () => req('/api/mpv/stop', { method: 'POST' }),
  mpvVolume: (volume, kind) =>
    req('/api/mpv/volume', { method: 'POST', body: JSON.stringify({ volume, kind }) }),
  mpvOptions: () => req('/api/mpv/options'),
  setMpvOptions: (options) => req('/api/mpv/options', { method: 'POST', body: JSON.stringify({ options }) }),
  mpvLoop: (loop_file) =>
    req('/api/mpv/loop', { method: 'POST', body: JSON.stringify({ loop_file }) }),
  mpvSeek: (seconds) =>
    req('/api/mpv/seek', { method: 'POST', body: JSON.stringify({ seconds }) }),
  mpvSeekTo: (position) =>
    req('/api/mpv/seek', { method: 'POST', body: JSON.stringify({ position }) }),
  // Music playlists (src/playlists_api.rs); change, delete and add answer with all of them.
  playlists: () => req('/api/playlists'),
  playlistCreate: (name) => req('/api/playlists', { method: 'POST', body: JSON.stringify({ name }) }),
  /** `changes`: any of { name, shuffle, repeat, tracks: [track ids in their new order] } */
  playlistChange: (id, changes) => req(`/api/playlists/${id}`, { method: 'PUT', body: JSON.stringify(changes) }),
  playlistDelete: (id) => req(`/api/playlists/${id}`, { method: 'DELETE' }),
  playlistAdd: (id, media) => req(`/api/playlists/${id}/tracks`, { method: 'POST', body: JSON.stringify({ media }) }),
  playlistPlay: (id, track = null) => req(`/api/playlists/${id}/play`, { method: 'POST', body: JSON.stringify({ track }) }),
  playlistNext: () => req('/api/playlists/next', { method: 'POST' }),
  playlistPrevious: () => req('/api/playlists/previous', { method: 'POST' }),
  mpvFadeOut: (duration_ms = 1500) =>
    req('/api/mpv/fade-out', { method: 'POST', body: JSON.stringify({ duration_ms }) }),
  mpvFadeIn: (duration_ms = 1500, target_volume = 100) =>
    req('/api/mpv/fade-in', {
      method: 'POST',
      body: JSON.stringify({ duration_ms, target_volume })
    }),

  // Song export URLs
  songExportUrl: (id, format = 'openlyrics') =>
    `/api/songs/${encodeURIComponent(id)}/export?format=${encodeURIComponent(format)}`,
  songsExportZipUrl: (format = 'openlyrics', ids = []) => {
    const qs = new URLSearchParams({ format });
    if (ids && ids.length) qs.set('ids', ids.join(','));
    return `/api/songs/export.zip?${qs.toString()}`;
  },

  // Song usage
  listUsage: (from = '', to = '') => {
    const qs = new URLSearchParams();
    if (from) qs.set('from', from);
    if (to) qs.set('to', to);
    const q = qs.toString();
    return req(`/api/usage${q ? `?${q}` : ''}`);
  },
  previewDeleteUsage: (before) =>
    req(`/api/usage/prune-preview?before=${encodeURIComponent(before)}`),
  deleteUsageBefore: (before) =>
    req(`/api/usage?before=${encodeURIComponent(before)}`, { method: 'DELETE' }),
  usageExportCsvUrl: (from = '', to = '') => {
    const qs = new URLSearchParams();
    if (from) qs.set('from', from);
    if (to) qs.set('to', to);
    const q = qs.toString();
    return `/api/usage/export.csv${q ? `?${q}` : ''}`;
  },
  setUsageTracking: (enabled) =>
    req('/api/usage/tracking', { method: 'POST', body: JSON.stringify({ enabled }) }),

  // Planning Center Services
  pcoStatus: () => req('/api/pco/status'),
  pcoSaveConfig: (app_id, secret) =>
    req('/api/pco/config', { method: 'POST', body: JSON.stringify({ app_id, secret }) }),
  pcoDisconnect: () => req('/api/pco/config', { method: 'DELETE' }),
  pcoServiceTypes: () => req('/api/pco/service-types'),
  pcoPlans: (serviceTypeId) =>
    req(`/api/pco/service-types/${encodeURIComponent(serviceTypeId)}/plans`),
  pcoSync: (service_type_id, plan_id, plan_title, plan_dates, replace = true, use_local = true) =>
    req('/api/pco/sync', {
      method: 'POST',
      body: JSON.stringify({ service_type_id, plan_id, plan_title, plan_dates, replace, use_local })
    }),
  pcoResync: () => req('/api/pco/resync', { method: 'POST' }),

  // OpenLP Themes & Persistent Settings
  /** The fonts of the computer that runs OpenWorship (and its projector). */
  listFonts: () => req('/api/fonts'),
  listThemes: () => req('/api/themes'),
  getTheme: (name) => req(`/api/themes/${encodeURIComponent(name)}`),
  /** Create a new theme (fails if one with that name exists). */
  createTheme: (theme) => req('/api/themes', { method: 'POST', body: JSON.stringify(theme) }),
  /** Save an existing theme; renames it if `theme.name` differs from `name`. */
  updateTheme: (name, theme) =>
    req(`/api/themes/${encodeURIComponent(name)}`, { method: 'PUT', body: JSON.stringify(theme) }),
  /** Delete Theme: { ok } or { ok: false, in_use: { default, songs, custom, bibles, images } }. */
  deleteTheme: async (name) => {
    const res = await fetch(`/api/themes/${encodeURIComponent(name)}`, { method: 'DELETE' });
    if (res.ok) return { ok: true };
    const body = await res.json().catch(() => ({}));
    if (res.status === 409) return { ok: false, in_use: body };
    throw new Error(body.message || body.error || `HTTP ${res.status}`);
  },
  duplicateTheme: (name, new_name) =>
    req(`/api/themes/${encodeURIComponent(name)}/duplicate`, {
      method: 'POST',
      body: JSON.stringify({ new_name })
    }),
  setDefaultTheme: (theme_name) =>
    req('/api/themes/default', { method: 'POST', body: JSON.stringify({ theme_name }) }),
  setAllCaps: (all_caps) =>
    req('/api/display/all-caps', { method: 'POST', body: JSON.stringify({ all_caps }) }),
  getSettings: () => req('/api/settings'),
  /** Save only these fields: sending all of them back would undo what another console just changed. */
  saveSettings: (changes) =>
    req('/api/settings', { method: 'PATCH', body: JSON.stringify(changes) }),
  reindexSongs: () => req('/api/songs/reindex', { method: 'POST' }),
  // OBS text files: status, and the folder (action: 'pick' | 'default'; this computer only)
  obsTextStatus: () => req('/api/obs/text'),
  obsTextFolder: (action) => req('/api/obs/text/folder', { method: 'POST', body: JSON.stringify({ action }) }),

  // File → Print Service
  printMediaLengths: (paths) =>
    req('/api/print/media-lengths', { method: 'POST', body: JSON.stringify({ paths }) }),
  /** `item`: the only service item printed; null = the whole service. */
  printUsage: (item = null) => req('/api/print/usage', { method: 'POST', body: JSON.stringify({ item }) }),
  /** -> { [service item id]: [the notes of each page] } */
  printSpeakerNotes: () => req('/api/print/speaker-notes'),
  // Images / Presentations libraries (kind = 'images' | 'presentations')
  libTree: (kind) => req(`/api/${kind}`),
  libPick: (kind, folder_id = null) =>
    req(`/api/${kind}/pick`, { method: 'POST', body: JSON.stringify({ folder_id }) }),
  libAdd: (kind, paths, folder_id = null) =>
    req(`/api/${kind}/add`, { method: 'POST', body: JSON.stringify({ paths, folder_id }) }),
  /** -> { item, missing }: a service item for the chosen files/folders. */
  libItem: (kind, ids = [], folder_ids = []) =>
    req(`/api/${kind}/item`, { method: 'POST', body: JSON.stringify({ ids, folder_ids }) }),
  libMove: (kind, ids, folder_id = null) =>
    req(`/api/${kind}/move`, { method: 'POST', body: JSON.stringify({ ids, folder_id }) }),
  libDelete: (kind, ids) => req(`/api/${kind}/delete`, { method: 'POST', body: JSON.stringify({ ids }) }),
  libAddFolder: (kind, name, parent_id = null) =>
    req(`/api/${kind}/folders`, { method: 'POST', body: JSON.stringify({ name, parent_id }) }),
  libRenameFolder: (kind, id, name) =>
    req(`/api/${kind}/folders/${id}`, { method: 'PUT', body: JSON.stringify({ name }) }),
  libDeleteFolder: (kind, id) => req(`/api/${kind}/folders/${id}`, { method: 'DELETE' }),
  /** PDF support and the office programs found for PowerPoint/Impress files. */
  presStatus: () => req('/api/presentations/status'),
  /** OpenLP "Auto play slides" for a service item: mode 'off' | 'loop' | 'once'. */
  serviceAutoPlay: (id, mode, interval_secs = 0) =>
    req(`/api/service/${rowPath(id)}/auto-play`, { method: 'PUT', body: JSON.stringify({ mode, interval_secs }) }),
  /** How a video or audio in the service is played: { audio_only, loop }. */
  servicePlay: (id, play) => req(`/api/service/${rowPath(id)}/play`, { method: 'PUT', body: JSON.stringify(play) }),
  /** Upload or clear the startup/blank logo image. */
  uploadLogo: async (file) => {
    const res = await fetch(`/api/settings/logo?name=${encodeURIComponent(file.name || 'logo.png')}`, {
      method: 'POST',
      headers: { 'Content-Type': file.type || 'application/octet-stream' },
      body: file
    });
    if (!res.ok) throw new Error((await res.text()) || `HTTP ${res.status}`);
    return res.json();
  },
  deleteLogo: () => req('/api/settings/logo', { method: 'DELETE' })
};

/** URL of a slide picture drawn `width` device pixels wide (the server scales and caches it). */
export function pictureUrl(path, width = 1920) {
  return `/api/pictures/file?w=${width}&path=${encodeURIComponent(path)}`;
}
