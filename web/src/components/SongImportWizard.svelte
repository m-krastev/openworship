<script>
  // File > Import > Songs: OpenLP's Song Import Wizard (format → sources → preview → summary).
  import { tr } from '../lib/i18n.js';

  let {
    open = false,
    lang = 'en',
    /** Console on the computer running OpenWorship: the system file dialog is available. */
    local = true,
    onClose = () => {},
    onImported = () => {}
  } = $props();

  const t = (k) => tr(lang, k);

  // Same order as OpenLP's format list, with the ones that matter most first.
  const FORMATS = [
    { id: 'open_lyrics', ext: ['xml'] },
    { id: 'open_lp', ext: ['sqlite'] },
    { id: 'ccli', ext: ['usr', 'txt', 'bin'] },
    { id: 'chord_pro', ext: ['cho', 'chordpro', 'chopro', 'crd', 'pro', 'txt'] },
    { id: 'generic', ext: ['txt', 'docx', 'odt'] },
    { id: 'open_song', ext: [] },
    { id: 'easy_worship_db', ext: [], folder: true },
    { id: 'easy_worship_service', ext: ['ewsx'] },
    { id: 'pro_presenter', ext: ['pro4', 'pro5', 'pro6'] }
  ];
  const CODEPAGES = ['cp1251', 'cp1252', 'cp1250'];
  // Formats whose files may hold non-Unicode text.
  const NEEDS_CODEPAGE = new Set(['ccli', 'chord_pro', 'generic', 'open_song', 'easy_worship_db', 'easy_worship_service', 'pro_presenter']);

  let step = $state('format'); // format | sources | preview | importing | done
  let format = $state('open_lyrics');
  let codepage = $state(lang === 'bg' ? 'cp1251' : 'cp1252');
  let sources = $state([]); // { kind: 'path', path } | { kind: 'upload', file }
  let busy = $state(false);
  let error = $state('');
  let files = $state([]); // preview result: [{ file, songs: [{ song, duplicate_of, first_line, keep }], errors }]
  let dupMode = $state('skip'); // skip | import
  let selected = $state(null); // { fi, si } for the lyrics pane
  let result = $state(null); // { imported, skippedDup, unchecked, failed: [{title, error}], fileErrors: [{file, error}] }
  let fileInput = $state(null);
  let sourcesFormat = $state(null); // the format the chosen sources were picked for

  let fmt = $derived(FORMATS.find((f) => f.id === format));

  $effect(() => {
    if (open) reset();
  });

  function reset() {
    step = 'format';
    sources = [];
    sourcesFormat = null;
    // OpenLP proposes CP-1252; a Bulgarian church's older files are far more likely CP-1251.
    codepage = lang === 'bg' ? 'cp1251' : 'cp1252';
    files = [];
    result = null;
    selected = null;
    error = '';
    busy = false;
    dupMode = 'skip';
  }

  function close() {
    if (busy) return;
    onClose();
  }

  function onKey(e) {
    if (open && e.key === 'Escape' && !busy) {
      e.preventDefault();
      close();
    }
  }

  function baseName(p) {
    return String(p).split(/[\\/]/).filter(Boolean).pop() || p;
  }

  /** "err:key: detail" from the server → translated text. */
  function errText(e) {
    const m = /^err:([a-z_0-9]+)(?::\s*(.*))?$/s.exec(e || '');
    if (!m) return e;
    const msg = t(`imp_err_${m[1]}`);
    return m[2] ? `${msg}: ${m[2]}` : msg;
  }

  async function post(url, body) {
    const res = await fetch(url, {
      method: 'POST',
      headers: { 'Content-Type': 'application/json' },
      body: JSON.stringify(body)
    });
    if (!res.ok) throw new Error((await res.text()) || res.statusText);
    return res.json();
  }

  async function pick(folder) {
    error = '';
    busy = true;
    try {
      const r = await post('/api/songs/import/pick', { format, folder });
      const have = new Set(sources.filter((s) => s.kind === 'path').map((s) => s.path));
      const add = (r.paths || []).filter((p) => !have.has(p)).map((path) => ({ kind: 'path', path }));
      sources = fmt.folder ? add.slice(0, 1) : [...sources, ...add];
    } catch (e) {
      error = e.message;
    } finally {
      busy = false;
    }
  }

  function goToSources() {
    // Files picked for another format would be read wrongly: start the list again.
    if (sourcesFormat !== format) sources = [];
    sourcesFormat = format;
    step = 'sources';
  }

  function onUpload(e) {
    const list = Array.from(e.target.files || []);
    sources = [...sources, ...list.map((file) => ({ kind: 'upload', file }))];
    e.target.value = '';
  }

  function removeSource(i) {
    sources = sources.filter((_, j) => j !== i);
  }

  async function loadPreview() {
    error = '';
    busy = true;
    try {
      const out = [];
      const paths = sources.filter((s) => s.kind === 'path').map((s) => s.path);
      if (paths.length) {
        const r = await post('/api/songs/import/preview', { format, paths, codepage });
        out.push(...r.files);
      }
      for (const s of sources.filter((s) => s.kind === 'upload')) {
        const q = new URLSearchParams({ format, name: s.file.name, codepage });
        const res = await fetch(`/api/songs/import/upload?${q}`, { method: 'POST', body: s.file });
        if (!res.ok) {
          out.push({ file: s.file.name, songs: [], errors: [(await res.text()) || res.statusText] });
          continue;
        }
        out.push(...(await res.json()).files);
      }
      files = out.map((f) => ({ ...f, songs: f.songs.map((s) => ({ ...s, keep: !s.duplicate_of })) }));
      dupMode = 'skip';
      const first = files.findIndex((f) => f.songs.length);
      selected = first >= 0 ? { fi: first, si: 0 } : null;
      step = 'preview';
    } catch (e) {
      error = e.message;
    } finally {
      busy = false;
    }
  }

  function setDupMode(mode) {
    dupMode = mode;
    for (const f of files) for (const s of f.songs) if (s.duplicate_of) s.keep = mode === 'import';
  }

  let allSongs = $derived(files.flatMap((f) => f.songs));
  let keptCount = $derived(allSongs.filter((s) => s.keep).length);
  let dupCount = $derived(allSongs.filter((s) => s.duplicate_of).length);
  let errorCount = $derived(files.reduce((n, f) => n + f.errors.length, 0));
  let selectedSong = $derived(selected ? files[selected.fi]?.songs[selected.si] : null);

  function setAll(keep) {
    for (const s of allSongs) s.keep = keep;
  }

  async function runImport() {
    const kept = allSongs.filter((s) => s.keep);
    if (!kept.length) return;
    error = '';
    busy = true;
    step = 'importing';
    try {
      const r = await post('/api/songs/import/commit', { songs: kept.map((s) => s.song) });
      result = {
        imported: r.imported,
        skippedDup: allSongs.filter((s) => !s.keep && s.duplicate_of).length,
        unchecked: allSongs.filter((s) => !s.keep && !s.duplicate_of).length,
        failed: r.results.filter((x) => x.error),
        fileErrors: files.flatMap((f) => f.errors.map((e) => ({ file: baseName(f.file), error: e })))
      };
      step = 'done';
      if (r.imported) onImported(r);
    } catch (e) {
      error = e.message;
      step = 'preview';
    } finally {
      busy = false;
    }
  }

  function reportText() {
    if (!result) return '';
    const lines = [];
    for (const f of result.fileErrors) lines.push(`- ${f.file} (${errText(f.error)})`);
    for (const f of result.failed) lines.push(`- ${f.title} (${errText(f.error)})`);
    return lines.join('\n');
  }

  async function copyReport() {
    try {
      await navigator.clipboard.writeText(reportText());
    } catch {
      /* clipboard needs a secure context; the text is on screen anyway */
    }
  }

  function verseTag(v) {
    return `${(v.verse_type || 'v').toUpperCase()}${v.label}`;
  }

  function authorsOf(song) {
    return (song.authors || []).map((a) => a.name).join(', ');
  }

  const STEPS = ['format', 'sources', 'preview', 'done'];
  let stepIndex = $derived(STEPS.indexOf(step === 'importing' ? 'done' : step));
</script>

<svelte:window onkeydown={onKey} />

{#if open}
  <div class="wz-backdrop" role="presentation">
    <div class="wz-window" role="dialog" aria-modal="true" aria-label={t('import_wizard_title')}>
      <header class="wz-header">
        <strong>{t('import_wizard_title')}</strong>
        <ol class="wz-steps">
          {#each STEPS as s, i}
            <li class:active={i === stepIndex} class:done={i < stepIndex}>{i + 1}. {t(`import_step_${s}`)}</li>
          {/each}
        </ol>
        <button class="wz-close" title={t('close')} onclick={close} disabled={busy}>×</button>
      </header>

      <div class="wz-body">
        {#if step === 'format'}
          <p class="hint">{t('import_choose_format')}</p>
          <div class="format-list" role="radiogroup">
            {#each FORMATS as f}
              <label class="format-row" class:checked={format === f.id}>
                <input type="radio" name="song-import-format" value={f.id} bind:group={format} />
                <span class="format-name">{t(`import_fmt_${f.id}`)}</span>
                <span class="format-ext">{f.folder ? t('import_folder') : f.ext.length ? f.ext.map((e) => `*.${e}`).join(' ') : t('import_any_file')}</span>
              </label>
            {/each}
          </div>
          <p class="fmt-hint">{t(`import_hint_${format}`)}</p>
          {#if NEEDS_CODEPAGE.has(format)}
            <label class="cp-row">
              <span>{t('import_codepage')}</span>
              <select class="wz-select" bind:value={codepage}>
                {#each CODEPAGES as cp}
                  <option value={cp}>{t(`codepage_${cp}`)}</option>
                {/each}
              </select>
            </label>
          {/if}
        {:else if step === 'sources'}
          <p class="hint"><strong>{t(`import_fmt_${format}`)}</strong> — {t(`import_hint_${format}`)}</p>
          <div class="src-buttons">
            {#if local}
              {#if fmt.folder}
                <button class="btn-sm" onclick={() => pick(true)} disabled={busy}>{t('import_pick_folder')}</button>
              {:else}
                <button class="btn-sm" onclick={() => pick(false)} disabled={busy}>{t('import_pick_files')}</button>
                {#if format !== 'open_lp' && format !== 'easy_worship_service'}
                  <button class="btn-sm" onclick={() => pick(true)} disabled={busy}>{t('import_pick_folder')}</button>
                {/if}
              {/if}
            {/if}
            {#if !fmt.folder}
              <button class="btn-sm" class:primary-outline={!local} onclick={() => fileInput?.click()} disabled={busy}>
                {local ? t('import_upload_files') : t('import_pick_files')}
              </button>
              <input
                bind:this={fileInput}
                type="file"
                multiple={format !== 'open_lp'}
                accept={fmt.ext.length ? fmt.ext.map((e) => `.${e}`).join(',') : undefined}
                onchange={onUpload}
                hidden
              />
            {:else if !local}
              <p class="wz-warn">{t('import_folder_local_only')}</p>
            {/if}
          </div>
          {#if sources.length}
            <ul class="src-list">
              {#each sources as s, i}
                <li>
                  <span class="src-name" title={s.kind === 'path' ? s.path : s.file.name}><bdi>{s.kind === 'path' ? s.path : s.file.name}</bdi></span>
                  <button class="btn-xs danger" title={t('delete')} onclick={() => removeSource(i)} disabled={busy}>×</button>
                </li>
              {/each}
            </ul>
          {:else}
            <p class="empty">{fmt.folder ? t('import_no_folder') : t('import_no_files')}</p>
          {/if}
        {:else if step === 'preview'}
          {#if allSongs.length === 0}
            <p class="empty">{t('import_nothing_found')}</p>
          {:else}
            <div class="pv-bar">
              <span>{t('import_found').replace('{n}', String(allSongs.length)).replace('{f}', String(files.length))}</span>
              <button class="btn-xs" onclick={() => setAll(true)}>{t('select_all')}</button>
              <button class="btn-xs" onclick={() => setAll(false)}>{t('select_none')}</button>
              {#if dupCount}
                <span class="dup-choice">
                  <span class="dup-badge">{t('import_dups').replace('{n}', String(dupCount))}</span>
                  <label><input type="radio" checked={dupMode === 'skip'} onchange={() => setDupMode('skip')} /> {t('import_dup_skip')}</label>
                  <label><input type="radio" checked={dupMode === 'import'} onchange={() => setDupMode('import')} /> {t('import_dup_import')}</label>
                </span>
              {/if}
            </div>
          {/if}
          <div class="pv-split">
            <div class="pv-list">
              {#each files as f, fi}
                {#if files.length > 1 || f.errors.length}
                  <div class="pv-file" title={f.file}>{baseName(f.file)}</div>
                {/if}
                {#each f.errors as e}
                  <div class="pv-error">⚠ {errText(e)}</div>
                {/each}
                {#each f.songs as s, si}
                  <div
                    class="pv-row"
                    class:sel={selected?.fi === fi && selected?.si === si}
                    class:off={!s.keep}
                    role="button"
                    tabindex="0"
                    onclick={() => (selected = { fi, si })}
                    onkeydown={(e) => { if (e.key === 'Enter') selected = { fi, si }; }}
                  >
                    <input type="checkbox" bind:checked={s.keep} onclick={(e) => e.stopPropagation()} aria-label={t('import_keep')} />
                    <div class="pv-text">
                      <div class="pv-title">
                        {s.song.title}
                        {#if s.duplicate_of}
                          <span class="dup-badge" title={s.duplicate_of.title}>{s.duplicate_of.id != null ? t('import_dup_library') : t('import_dup_batch')}</span>
                        {/if}
                      </div>
                      <div class="pv-sub">{authorsOf(s.song) || '—'} · {s.first_line}</div>
                    </div>
                    <span class="pv-count">{s.song.verses.length}</span>
                  </div>
                {/each}
              {/each}
            </div>
            <div class="pv-detail">
              {#if selectedSong}
                {@const sg = selectedSong.song}
                <h4>{sg.title}</h4>
                {#if sg.alternate_title}<div class="meta">{sg.alternate_title}</div>{/if}
                {#if selectedSong.duplicate_of}
                  <div class="wz-warn">
                    {selectedSong.duplicate_of.id != null ? t('import_dup_library_long') : t('import_dup_batch_long')}: „{selectedSong.duplicate_of.title}“
                  </div>
                {/if}
                <dl class="meta-list">
                  {#if sg.authors?.length}<dt>{t('authors')}</dt><dd>{sg.authors.map((a) => (a.author_type ? `${a.name} (${t(`author_type_${a.author_type.replace('+', '_')}`)})` : a.name)).join(', ')}</dd>{/if}
                  {#if sg.verse_order}<dt>{t('verse_order')}</dt><dd><code>{sg.verse_order}</code></dd>{/if}
                  {#if sg.songbooks?.length}<dt>{t('songbooks')}</dt><dd>{sg.songbooks.map((b) => (b.entry ? `${b.name} #${b.entry}` : b.name)).join(', ')}</dd>{/if}
                  {#if sg.topics?.length}<dt>{t('topics')}</dt><dd>{sg.topics.join(', ')}</dd>{/if}
                  {#if sg.copyright}<dt>{t('song_search_copyright')}</dt><dd>{sg.copyright}</dd>{/if}
                  {#if sg.ccli_number}<dt>{t('song_search_ccli')}</dt><dd>{sg.ccli_number}</dd>{/if}
                </dl>
                {#each sg.verses as v}
                  <div class="pv-verse">
                    <span class="tag">{verseTag(v)}</span>
                    <pre>{v.text}</pre>
                  </div>
                {/each}
              {:else}
                <p class="empty">{t('import_select_song')}</p>
              {/if}
            </div>
          </div>
        {:else if step === 'importing'}
          <p class="center">{t('import_importing').replace('{n}', String(keptCount))}</p>
        {:else if step === 'done' && result}
          <div class="summary">
            <p class="ok-line">{t('import_done').replace('{n}', String(result.imported))}</p>
            {#if result.skippedDup}<p>{t('import_done_dups').replace('{n}', String(result.skippedDup))}</p>{/if}
            {#if result.unchecked}<p>{t('import_done_unchecked').replace('{n}', String(result.unchecked))}</p>{/if}
            {#if result.fileErrors.length || result.failed.length}
              <p class="err-head">{t('import_errors_head')}</p>
              <ul class="err-list">
                {#each result.fileErrors as f}<li><strong>{f.file}</strong> — {errText(f.error)}</li>{/each}
                {#each result.failed as f}<li><strong>{f.title}</strong> — {errText(f.error)}</li>{/each}
              </ul>
              <button class="btn-xs" onclick={copyReport}>{t('import_copy_report')}</button>
            {/if}
          </div>
        {/if}
      </div>

      <footer class="wz-footer">
        <span class="wz-err">{error}</span>
        <div class="wz-btns">
          {#if step === 'format'}
            <button class="btn-sm" onclick={close}>{t('cancel')}</button>
            <button class="btn-sm primary" onclick={goToSources}>{t('next')} ›</button>
          {:else if step === 'sources'}
            <button class="btn-sm" onclick={() => (step = 'format')} disabled={busy}>‹ {t('back')}</button>
            <button class="btn-sm primary" onclick={loadPreview} disabled={busy || !sources.length}>{busy ? t('import_reading') : `${t('next')} ›`}</button>
          {:else if step === 'preview'}
            <button class="btn-sm" onclick={() => (step = 'sources')} disabled={busy}>‹ {t('back')}</button>
            <button class="btn-sm primary" onclick={runImport} disabled={busy || !keptCount}>{t('import_go').replace('{n}', String(keptCount))}</button>
          {:else if step === 'done'}
            <button class="btn-sm" onclick={reset}>{t('import_more')}</button>
            <button class="btn-sm primary" onclick={close}>{t('close')}</button>
          {/if}
        </div>
      </footer>
    </div>
  </div>
{/if}

<style>
  .wz-backdrop {
    position: fixed;
    inset: 0;
    background: rgba(0, 0, 0, 0.72);
    display: flex;
    align-items: center;
    justify-content: center;
    z-index: 86;
    padding: 16px;
  }
  .wz-window {
    width: min(900px, 100%);
    height: min(640px, 94vh);
    background: var(--surface-1);
    border: 1px solid var(--line-strong);
    border-radius: var(--r-md);
    display: flex;
    flex-direction: column;
    overflow: hidden;
  }
  .wz-header {
    display: flex;
    align-items: center;
    gap: 14px;
    padding: 10px 14px;
    background: var(--surface-2);
    border-bottom: 1px solid var(--line-strong);
  }
  .wz-steps {
    display: flex;
    gap: 4px;
    list-style: none;
    margin: 0 auto 0 8px;
    padding: 0;
    font-size: var(--text-xs);
    color: var(--text-2);
  }
  .wz-steps li {
    padding: 3px 8px;
    border-radius: var(--r-md);
  }
  .wz-steps li.done {
    color: var(--text-2);
  }
  .wz-steps li.active {
    background: var(--accent-tint);
    color: var(--text-1);
  }
  .wz-close {
    background: transparent;
    border: none;
    color: var(--text-2);
    font-size: 1.2rem;
  }
  .wz-body {
    flex: 1;
    min-height: 0;
    overflow-y: auto;
    padding: 14px;
    display: flex;
    flex-direction: column;
    gap: 10px;
  }
  .hint,
  .fmt-hint {
    margin: 0;
    font-size: var(--text-sm);
    color: var(--text-2);
  }
  .fmt-hint {
    padding: 8px 10px;
    background: color-mix(in srgb, var(--accent) 10%, var(--bg));
    border: 1px solid color-mix(in srgb, var(--accent) 40%, transparent);
    border-radius: var(--r-xs);
    color: var(--text-1);
  }
  .format-list {
    display: grid;
    grid-template-columns: 1fr 1fr;
    gap: 4px;
  }
  .format-row {
    display: flex;
    align-items: center;
    gap: 8px;
    padding: 7px 9px;
    border: 1px solid var(--line);
    border-radius: var(--r-sm);
    background: var(--bg);
    cursor: pointer;
    font-size: var(--text-sm);
  }
  .format-row.checked {
    border-color: var(--accent);
    background: var(--accent-tint);
  }
  .format-name {
    color: var(--text-1);
  }
  .format-ext {
    margin-left: auto;
    font-size: var(--text-xs);
    color: var(--text-2);
    font-family: monospace;
    text-align: right;
  }
  .cp-row {
    display: flex;
    align-items: center;
    gap: 10px;
    font-size: var(--text-sm);
    color: var(--text-2);
  }
  .wz-select {
    background: var(--bg);
    border: 1px solid var(--line-strong);
    border-radius: var(--r-sm);
    padding: 5px 8px;
    color: var(--text-1);
    font-size: var(--text-sm);
  }
  .src-buttons {
    display: flex;
    gap: 8px;
    flex-wrap: wrap;
    align-items: center;
  }
  .src-list {
    list-style: none;
    margin: 0;
    padding: 0;
    display: flex;
    flex-direction: column;
    gap: 3px;
  }
  .src-list li {
    display: flex;
    align-items: center;
    gap: 8px;
    padding: 5px 8px;
    background: var(--bg);
    border: 1px solid var(--line);
    border-radius: var(--r-sm);
    font-size: var(--text-sm);
  }
  .src-name {
    flex: 1;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
    direction: rtl;
    text-align: left;
  }
  .empty,
  .center {
    color: var(--text-2);
    font-size: var(--text-sm);
    margin: 0;
  }
  .center {
    margin: auto;
    font-size: var(--text-lyric);
    color: var(--text-1);
  }
  .pv-bar {
    display: flex;
    align-items: center;
    gap: 8px;
    font-size: var(--text-sm);
    color: var(--text-1);
    flex-wrap: wrap;
  }
  .dup-choice {
    display: flex;
    align-items: center;
    gap: 10px;
    margin-left: auto;
  }
  .dup-choice label {
    display: flex;
    align-items: center;
    gap: 4px;
  }
  .dup-badge {
    background: var(--warn-tint);
    color: #fbbf24;
    border-radius: 9px;
    padding: 1px 7px;
    font-size: var(--text-xs);
    white-space: nowrap;
  }
  .pv-split {
    flex: 1;
    min-height: 0;
    display: grid;
    grid-template-columns: minmax(0, 1.1fr) minmax(0, 1fr);
    gap: 10px;
  }
  .pv-list,
  .pv-detail {
    overflow-y: auto;
    border: 1px solid var(--line);
    border-radius: var(--r-sm);
    background: var(--bg);
  }
  .pv-file {
    padding: 5px 8px;
    font-size: var(--text-xs);
    color: var(--accent-hover);
    background: var(--bg);
    border-bottom: 1px solid var(--line);
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }
  .pv-error {
    padding: 5px 8px;
    font-size: var(--text-xs);
    color: #fca5a5;
    border-bottom: 1px solid var(--line);
  }
  .pv-row {
    display: flex;
    align-items: center;
    gap: 8px;
    padding: 5px 8px;
    border-bottom: 1px solid var(--line);
    cursor: pointer;
  }
  .pv-row:nth-child(even) {
    background: var(--bg);
  }
  .pv-row.sel {
    background: var(--accent-tint);
  }
  .pv-row.off .pv-text {
    opacity: 0.5;
  }
  .pv-text {
    flex: 1;
    min-width: 0;
  }
  .pv-title {
    font-size: var(--text-sm);
    color: var(--text-1);
    display: flex;
    gap: 6px;
    align-items: center;
  }
  .pv-sub {
    font-size: var(--text-xs);
    color: var(--text-2);
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }
  .pv-count {
    font-size: var(--text-xs);
    color: var(--text-2);
  }
  .pv-detail {
    padding: 10px;
  }
  .pv-detail h4 {
    margin: 0 0 2px;
    font-size: var(--text-lyric);
  }
  .meta {
    font-size: var(--text-xs);
    color: var(--text-2);
  }
  .meta-list {
    display: grid;
    grid-template-columns: auto 1fr;
    gap: 2px 10px;
    font-size: var(--text-xs);
    margin: 8px 0;
  }
  .meta-list dt {
    color: var(--text-2);
  }
  .meta-list dd {
    margin: 0;
    color: var(--text-1);
  }
  .pv-verse {
    display: flex;
    gap: 8px;
    margin-top: 8px;
  }
  .pv-verse .tag {
    font-family: monospace;
    font-size: var(--text-xs);
    color: var(--accent-hover);
    min-width: 26px;
  }
  .pv-verse pre {
    margin: 0;
    font-family: inherit;
    font-size: var(--text-sm);
    white-space: pre-wrap;
    color: var(--text-1);
  }
  .wz-warn {
    color: #fbbf24;
    font-size: var(--text-sm);
    margin: 4px 0;
  }
  .summary p {
    margin: 0 0 6px;
    font-size: var(--text-md);
    color: var(--text-1);
  }
  .summary .ok-line {
    font-size: var(--text-lg);
    color: #86efac;
  }
  .err-head {
    color: #fca5a5 !important;
    margin-top: 10px !important;
  }
  .err-list {
    margin: 0 0 8px;
    padding-left: 18px;
    font-size: var(--text-sm);
    color: #fecaca;
    max-height: 260px;
    overflow-y: auto;
  }
  .wz-footer {
    display: flex;
    justify-content: space-between;
    align-items: center;
    padding: 10px 14px;
    background: var(--surface-2);
    border-top: 1px solid var(--line-strong);
  }
  .wz-err {
    font-size: var(--text-sm);
    color: #f87171;
  }
  .wz-btns {
    display: flex;
    gap: 6px;
  }
  .btn-sm,
  .btn-xs {
    background: var(--surface-2);
    border: 1px solid var(--line-strong);
    color: var(--text-1);
    border-radius: var(--r-sm);
  }
  .btn-sm {
    padding: 6px 12px;
    font-size: var(--text-sm);
  }
  .btn-xs {
    padding: 2px 8px;
    font-size: var(--text-xs);
  }
  .btn-sm.primary {
    background: var(--accent);
    border-color: var(--accent);
    color: var(--on-accent);
  }
  .btn-sm.primary-outline {
    border-color: var(--accent);
  }
  .btn-sm:disabled,
  .btn-xs:disabled {
    opacity: 0.5;
  }
  .btn-xs.danger:hover {
    background: var(--live-tint);
  }
  @media (max-width: 700px) {
    .format-list,
    .pv-split {
      grid-template-columns: 1fr;
    }
  }
</style>
