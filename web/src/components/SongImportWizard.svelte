<script>
  // File > Import > Songs: OpenLP's Song Import Wizard (format → sources → preview → summary).
  import { tr } from '../lib/i18n.js';
  import { codepageFor } from '../lib/locales.js';
  import Button from '../lib/ui/Button.svelte';
  import Dialog from '../lib/ui/Dialog.svelte';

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
  let codepage = $state(codepageFor(lang));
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
    codepage = codepageFor(lang);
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

{#if open}
  <Dialog
    open flush
    class="wz-window" title={t('import_wizard_title')} width="900px" height="660px"
    closeLabel={t('close')} closeDisabled={busy} onClose={close}
  >
    {#snippet head()}
      <ol class="wz-steps">
        {#each STEPS as s, i}
          <li class:active={i === stepIndex} class:done={i < stepIndex}>{i + 1}. {t(`import_step_${s}`)}</li>
        {/each}
      </ol>
    {/snippet}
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
              <Button variant="secondary" size="sm" class="btn-sm" onclick={() => pick(true)} disabled={busy}>{t('import_pick_folder')}</Button>
            {:else}
              <Button variant="secondary" size="sm" class="btn-sm" onclick={() => pick(false)} disabled={busy}>{t('import_pick_files')}</Button>
              {#if format !== 'open_lp' && format !== 'easy_worship_service'}
                <Button variant="secondary" size="sm" class="btn-sm" onclick={() => pick(true)} disabled={busy}>{t('import_pick_folder')}</Button>
              {/if}
            {/if}
          {/if}
          {#if !fmt.folder}
            <Button variant="secondary" size="sm" class="btn-sm" onclick={() => fileInput?.click()} disabled={busy}>
              {local ? t('import_upload_files') : t('import_pick_files')}
            </Button>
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
                <Button variant="danger" size="xs" class="btn-xs danger" title={t('delete')} onclick={() => removeSource(i)} disabled={busy}>×</Button>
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
            <Button variant="secondary" size="xs" class="btn-xs" onclick={() => setAll(true)}>{t('select_all')}</Button>
            <Button variant="secondary" size="xs" class="btn-xs" onclick={() => setAll(false)}>{t('select_none')}</Button>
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
            <Button variant="secondary" size="xs" class="btn-xs" onclick={copyReport}>{t('import_copy_report')}</Button>
          {/if}
        </div>
      {/if}
    </div>
    {#snippet footer()}
      <span class="wz-err">{error}</span>
      <div class="wz-btns">
        {#if step === 'format'}
          <Button variant="secondary" size="sm" class="btn-sm" onclick={close}>{t('cancel')}</Button>
          <Button variant="primary" size="sm" class="btn-sm primary" onclick={goToSources}>{t('next')} ›</Button>
        {:else if step === 'sources'}
          <Button variant="secondary" size="sm" class="btn-sm" onclick={() => (step = 'format')} disabled={busy}>‹ {t('back')}</Button>
          <Button variant="primary" size="sm" class="btn-sm primary" onclick={loadPreview} disabled={busy || !sources.length}>{busy ? t('import_reading') : `${t('next')} ›`}</Button>
        {:else if step === 'preview'}
          <Button variant="secondary" size="sm" class="btn-sm" onclick={() => (step = 'sources')} disabled={busy}>‹ {t('back')}</Button>
          <Button variant="primary" size="sm" class="btn-sm primary" onclick={runImport} disabled={busy || !keptCount}>{t('import_go').replace('{n}', String(keptCount))}</Button>
        {:else if step === 'done'}
          <Button variant="secondary" size="sm" class="btn-sm" onclick={reset}>{t('import_more')}</Button>
          <Button variant="primary" size="sm" class="btn-sm primary" onclick={close}>{t('close')}</Button>
        {/if}
      </div>
    {/snippet}
  </Dialog>
{/if}

<style>
  .wz-steps {
    display: flex;
    gap: var(--sp-1);
    list-style: none;
    margin: 0 auto 0 var(--sp-2);
    padding: 0;
    font-size: var(--text-xs);
    color: var(--text-2);
  }
  .wz-steps li {
    padding: var(--sp-1) var(--sp-2);
    border-radius: var(--r-md);
  }
  .wz-steps li.done {
    color: var(--text-2);
  }
  .wz-steps li.active {
    background: var(--accent-tint);
    color: var(--text-1);
  }
  .wz-body {
    flex: 1;
    min-height: 0;
    overflow-y: auto;
    padding: var(--sp-4);
    display: flex;
    flex-direction: column;
    gap: var(--sp-2);
  }
  .hint,
  .fmt-hint {
    margin: 0;
    font-size: var(--text-md);
    color: var(--text-2);
  }
  .fmt-hint {
    padding: var(--sp-2) var(--sp-3);
    background: color-mix(in srgb, var(--accent) 10%, var(--bg));
    border: 1px solid color-mix(in srgb, var(--accent) 40%, transparent);
    border-radius: var(--r-sm);
    color: var(--text-1);
  }
  .format-list {
    display: grid;
    grid-template-columns: 1fr 1fr;
    gap: var(--sp-1);
  }
  .format-row {
    display: flex;
    align-items: center;
    gap: var(--sp-2);
    padding: var(--sp-2) var(--sp-2);
    border: 1px solid var(--line);
    border-radius: var(--r-sm);
    background: var(--bg);
    cursor: pointer;
    font-size: var(--text-md);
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
    gap: var(--sp-2);
    font-size: var(--text-md);
    color: var(--text-2);
  }
  .wz-select {
    background: var(--bg);
    border: 1px solid var(--line-strong);
    border-radius: var(--r-sm);
    padding: var(--sp-1) var(--sp-2);
    color: var(--text-1);
    font-size: var(--text-md);
  }
  .src-buttons {
    display: flex;
    gap: var(--sp-2);
    flex-wrap: wrap;
    align-items: center;
  }
  .src-list {
    list-style: none;
    margin: 0;
    padding: 0;
    display: flex;
    flex-direction: column;
    gap: var(--sp-1);
  }
  .src-list li {
    display: flex;
    align-items: center;
    gap: var(--sp-2);
    padding: var(--sp-1) var(--sp-2);
    background: var(--bg);
    border: 1px solid var(--line);
    border-radius: var(--r-sm);
    font-size: var(--text-md);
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
    font-size: var(--text-md);
    margin: 0;
  }
  .center {
    margin: auto;
    font-size: var(--text-lg);
    color: var(--text-1);
  }
  .pv-bar {
    display: flex;
    align-items: center;
    gap: var(--sp-2);
    font-size: var(--text-md);
    color: var(--text-1);
    flex-wrap: wrap;
  }
  .dup-choice {
    display: flex;
    align-items: center;
    gap: var(--sp-2);
    margin-left: auto;
  }
  .dup-choice label {
    display: flex;
    align-items: center;
    gap: var(--sp-1);
  }
  .dup-badge {
    background: var(--warn-tint);
    color: var(--warn-text);
    border-radius: var(--r-md);
    padding: 0 var(--sp-2);
    font-size: var(--text-xs);
    white-space: nowrap;
  }
  .pv-split {
    flex: 1;
    min-height: 0;
    display: grid;
    grid-template-columns: minmax(0, 1.1fr) minmax(0, 1fr);
    gap: var(--sp-2);
  }
  .pv-list,
  .pv-detail {
    overflow-y: auto;
    border: 1px solid var(--line);
    border-radius: var(--r-sm);
    background: var(--bg);
  }
  .pv-file {
    padding: var(--sp-1) var(--sp-2);
    font-size: var(--text-xs);
    color: var(--accent-hover);
    background: var(--bg);
    border-bottom: 1px solid var(--line);
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }
  .pv-error {
    padding: var(--sp-1) var(--sp-2);
    font-size: var(--text-xs);
    color: var(--live-text);
    border-bottom: 1px solid var(--line);
  }
  .pv-row {
    display: flex;
    align-items: center;
    gap: var(--sp-2);
    padding: var(--sp-1) var(--sp-2);
    border-bottom: 1px solid var(--line);
    cursor: pointer;
  }
  .pv-row:nth-child(even) {
    background: var(--row-alt);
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
    font-size: var(--text-md);
    color: var(--text-1);
    display: flex;
    gap: var(--sp-2);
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
    padding: var(--sp-2);
  }
  .pv-detail h4 {
    margin: 0 0 var(--sp-1);
    font-size: var(--text-lg);
  }
  .meta {
    font-size: var(--text-xs);
    color: var(--text-2);
  }
  .meta-list {
    display: grid;
    grid-template-columns: auto 1fr;
    gap: var(--sp-1) var(--sp-2);
    font-size: var(--text-xs);
    margin: var(--sp-2) 0;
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
    gap: var(--sp-2);
    margin-top: var(--sp-2);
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
    font-size: var(--text-md);
    white-space: pre-wrap;
    color: var(--text-1);
  }
  .wz-warn {
    color: var(--warn-text);
    font-size: var(--text-md);
    margin: var(--sp-1) 0;
  }
  .summary p {
    margin: 0 0 var(--sp-2);
    font-size: var(--text-md);
    color: var(--text-1);
  }
  .summary .ok-line {
    font-size: var(--text-lg);
    color: var(--ok-text);
  }
  .err-head {
    color: var(--live-text) !important;
    margin-top: var(--sp-2) !important;
  }
  .err-list {
    margin: 0 0 var(--sp-2);
    padding-left: var(--sp-4);
    font-size: var(--text-md);
    color: var(--live-text);
    max-height: 260px;
    overflow-y: auto;
  }
  .wz-err {
    margin-right: auto;
    font-size: var(--text-md);
    color: var(--live-text);
  }
  .wz-btns {
    display: flex;
    gap: var(--sp-2);
  }
  @media (max-width: 700px) {
    .format-list,
    .pv-split {
      grid-template-columns: 1fr;
    }
  }
</style>
