<script>
  // OpenLP's Duplicate Song Removal wizard: search (on the server, off the UI thread) with a
  // progress bar, then review each group of likely duplicates side by side and remove songs.
  import { maint } from '../lib/maintenanceApi.js';
  import { tr } from '../lib/i18n.js';
  import { stripOpenLpTags } from '../lib/formatTags.js';

  let { open = false, lang = 'en', onClose = () => {}, onChanged = () => {} } = $props();

  const t = (k) => tr(lang, k);

  let phase = $state('intro'); // intro | searching | results | review
  let progress = $state({ done: 0, total: 0, seconds: 0 });
  let groups = $state([]); // [[{id, title}]]
  let error = $state('');
  let gi = $state(0);
  let details = $state({}); // id -> review song | { missing: true }
  let removed = $state({}); // id -> true
  let confirmId = $state(null);
  let busy = $state(false);
  let timer = null;

  $effect(() => {
    if (open) {
      error = '';
      confirmId = null;
      removed = {};
      details = {};
      // A search started earlier (e.g. before a reload) is picked up where it is.
      maint
        .duplicatesStatus()
        .then((s) => {
          if (s.running) {
            phase = 'searching';
            progress = s;
            poll();
          } else {
            phase = 'intro';
          }
        })
        .catch(() => (phase = 'intro'));
    }
    return () => clearTimeout(timer);
  });

  async function start() {
    error = '';
    groups = [];
    progress = { done: 0, total: 0, seconds: 0 };
    phase = 'searching';
    try {
      await maint.duplicatesStart();
      poll();
    } catch (e) {
      error = e.message;
      phase = 'intro';
    }
  }

  function poll() {
    clearTimeout(timer);
    timer = setTimeout(async () => {
      if (!open) return;
      try {
        const s = await maint.duplicatesStatus();
        progress = s;
        if (s.running) return poll();
        if (s.error) {
          error = s.error === 'cancelled' ? '' : s.error;
          phase = 'intro';
          return;
        }
        groups = s.groups || [];
        phase = 'results';
      } catch (e) {
        error = e.message;
        phase = 'intro';
      }
    }, 300);
  }

  let percent = $derived(progress.total ? Math.floor((progress.done / progress.total) * 100) : 0);

  async function loadGroup(i) {
    gi = i;
    confirmId = null;
    const need = (groups[i] || []).filter((s) => !details[s.id]);
    const loaded = await Promise.all(
      need.map((s) =>
        maint
          .reviewSong(s.id)
          .then((d) => [s.id, d])
          .catch(() => [s.id, { id: s.id, title: s.title, missing: true, verses: [] }])
      )
    );
    const next = { ...details };
    for (const [id, d] of loaded) next[id] = d;
    details = next;
  }

  async function review() {
    phase = 'review';
    await loadGroup(0);
  }

  let group = $derived(groups[gi] || []);
  let liveIds = $derived(group.filter((s) => !removed[s.id] && !details[s.id]?.missing).map((s) => s.id));

  const norm = (s) => stripOpenLpTags(s || '').toLowerCase().replace(/\s+/g, ' ').trim();

  // Verses of one song whose text is not found in any verse of the other songs in the group
  // (whatever its tag), so the operator sees which copy has extra or changed lines.
  function differing(id) {
    const others = [];
    for (const oid of liveIds) {
      if (oid === id) continue;
      for (const v of details[oid]?.verses || []) others.push(norm(v[1]));
    }
    const out = new Set();
    (details[id]?.verses || []).forEach((v, i) => {
      const mine = norm(v[1]);
      if (mine && !others.some((o) => o.includes(mine))) out.add(i);
    });
    return out;
  }

  async function remove(id) {
    busy = true;
    try {
      await maint.deleteSong(id);
      removed = { ...removed, [id]: true };
      onChanged();
    } catch (e) {
      error = t('error_msg').replace('{msg}', e.message);
    } finally {
      busy = false;
      confirmId = null;
    }
  }

  function close() {
    clearTimeout(timer);
    if (phase === 'searching') maint.duplicatesCancel().catch(() => {});
    onClose();
  }

  function onKey(e) {
    if (!open) return;
    if (e.key === 'Escape') {
      e.preventDefault();
      e.stopPropagation();
      if (confirmId != null) confirmId = null;
      else close();
    }
  }

  function field(d, key) {
    const v = d?.[key];
    if (Array.isArray(v)) return v.join(', ');
    return v || '';
  }

  const FIELDS = [
    ['alternate_title', 'alternate_title'],
    ['authors', 'authors'],
    ['dup_last_modified', 'last_modified'],
    ['theme', 'theme_name'],
    ['dup_ccli', 'ccli_number'],
    ['dup_copyright', 'copyright'],
    ['comments', 'comments'],
    ['verse_order', 'verse_order'],
    ['songbooks', 'songbooks'],
    ['topics', 'topics']
  ];
</script>

<svelte:window onkeydown={onKey} />

{#if open}
  <div class="dp-backdrop">
    <div class="dp-window" class:wide={phase === 'review'} role="dialog" aria-modal="true" aria-label={t('dup_title')}>
      <header class="dp-header">
        <strong>
          {#if phase === 'review'}
            {t('dup_review').replace('{current}', gi + 1).replace('{total}', groups.length)}
          {:else}
            {t('dup_title')}
          {/if}
        </strong>
        <button class="dp-close" title={t('close')} onclick={close}>×</button>
      </header>

      <div class="dp-body">
        {#if phase === 'intro'}
          <p>{t('dup_intro')}</p>
          <p class="dp-note">{t('dup_cpu_note')}</p>
        {:else if phase === 'searching' || phase === 'results'}
          <div class="dp-progress-label">
            {phase === 'searching'
              ? t('dup_searching')
              : groups.length
                ? t('dup_found').replace('{n}', groups.length).replace('{s}', (progress.seconds || 0).toFixed(1))
                : t('dup_none')}
          </div>
          <div class="dp-bar" role="progressbar" aria-valuemin="0" aria-valuemax="100" aria-valuenow={phase === 'results' ? 100 : percent}>
            <div class="dp-fill" style="width: {phase === 'results' ? 100 : percent}%"></div>
            <span>{phase === 'results' ? 100 : percent}%</span>
          </div>
          {#if phase === 'results' && groups.length}
            <ol class="dp-found">
              {#each groups as g}
                <li>{g.map((s) => s.title).join('  =  ')}</li>
              {/each}
            </ol>
          {/if}
        {:else if phase === 'review'}
          <p class="dp-note">{t('dup_review_hint')}</p>
          <div class="dp-cols">
            {#each group as s (s.id)}
              {@const d = details[s.id]}
              {@const diff = d && !d.missing && !removed[s.id] ? differing(s.id) : new Set()}
              <article class="dp-col" class:gone={removed[s.id] || d?.missing}>
                <div class="dp-col-head">
                  <h3 title={s.title}>{d?.title || s.title}</h3>
                  {#if removed[s.id]}
                    <span class="dp-tag">{t('dup_removed')}</span>
                  {:else if d?.missing}
                    <span class="dp-tag">{t('dup_missing')}</span>
                  {:else if confirmId === s.id}
                    <span class="dp-confirm">
                      <button class="btn-sm" onclick={() => (confirmId = null)}>{t('cancel')}</button>
                      <button class="btn-sm danger-solid" disabled={busy} onclick={() => remove(s.id)}>{t('delete')}</button>
                    </span>
                  {:else}
                    <button
                      class="btn-sm danger"
                      disabled={liveIds.length <= 1 || !d}
                      title={liveIds.length <= 1 ? t('dup_last_left') : ''}
                      onclick={() => (confirmId = s.id)}>{t('dup_remove')}</button
                    >
                  {/if}
                </div>
                {#if confirmId === s.id}
                  <p class="dp-confirm-text">{t('dup_confirm_remove').replace('{title}', s.title)}</p>
                {/if}
                {#if d && !d.missing && !removed[s.id]}
                  <dl>
                    {#each FIELDS as [labelKey, key]}
                      {#if field(d, key)}
                        <dt>{t(labelKey)}</dt>
                        <dd>{field(d, key)}</dd>
                      {/if}
                    {/each}
                    {#if d.audio_files}
                      <dt>{t('dup_audio')}</dt>
                      <dd>{d.audio_files}</dd>
                    {/if}
                  </dl>
                  <div class="dp-verses">
                    {#each d.verses as v, i}
                      <div class="dp-verse" class:differs={diff.has(i)} title={diff.has(i) ? t('dup_verse_differs') : ''}>
                        <span class="dp-vtag">{v[0]}</span>
                        <pre>{stripOpenLpTags(v[1])}</pre>
                      </div>
                    {/each}
                  </div>
                {/if}
              </article>
            {/each}
          </div>
        {/if}
        {#if error}<p class="dp-error">{t('error_msg').replace('{msg}', error)}</p>{/if}
      </div>

      <footer class="dp-footer">
        {#if phase === 'intro'}
          <button class="btn-sm" onclick={close}>{t('cancel')}</button>
          <button class="btn-sm primary" onclick={start}>{t('dup_start')}</button>
        {:else if phase === 'searching'}
          <button class="btn-sm" onclick={close}>{t('cancel')}</button>
        {:else if phase === 'results'}
          <button class="btn-sm" onclick={close}>{t('close')}</button>
          {#if groups.length}<button class="btn-sm primary" onclick={review}>{t('dup_review_start')}</button>{/if}
        {:else if phase === 'review'}
          <button class="btn-sm" disabled={gi === 0} onclick={() => loadGroup(gi - 1)}>{t('dup_back')}</button>
          <span class="dp-spacer"></span>
          {#if gi < groups.length - 1}
            <button class="btn-sm" onclick={close}>{t('close')}</button>
            <button class="btn-sm primary" onclick={() => loadGroup(gi + 1)}>{t('dup_next')}</button>
          {:else}
            <button class="btn-sm primary" onclick={close}>{t('dup_finish')}</button>
          {/if}
        {/if}
      </footer>
    </div>
  </div>
{/if}

<style>
  .dp-backdrop {
    position: fixed;
    inset: 0;
    background: rgba(0, 0, 0, 0.72);
    display: flex;
    align-items: center;
    justify-content: center;
    z-index: 85;
    padding: 16px;
  }
  .dp-window {
    width: min(640px, 100%);
    max-height: 92vh;
    background: var(--surface-1);
    border: 1px solid var(--line-strong);
    border-radius: var(--r-md);
    display: flex;
    flex-direction: column;
    overflow: hidden;
  }
  .dp-window.wide {
    width: min(1100px, 100%);
    height: 92vh;
  }
  .dp-header,
  .dp-footer {
    display: flex;
    align-items: center;
    gap: 8px;
    padding: 10px 14px;
    background: var(--surface-2);
  }
  .dp-header {
    justify-content: space-between;
    border-bottom: 1px solid var(--line-strong);
  }
  .dp-footer {
    justify-content: flex-end;
    border-top: 1px solid var(--line-strong);
  }
  .dp-spacer {
    flex: 1;
  }
  .dp-close {
    background: transparent;
    border: none;
    color: var(--text-2);
    font-size: 1.2rem;
  }
  .dp-body {
    flex: 1;
    overflow-y: auto;
    padding: 14px;
    display: flex;
    flex-direction: column;
    gap: 10px;
    min-height: 0;
    color: var(--text-1);
    font-size: var(--text-md);
    line-height: 1.45;
  }
  .dp-body p {
    margin: 0;
  }
  .dp-note {
    color: var(--text-2);
    font-size: var(--text-sm);
  }
  .dp-error {
    color: #f87171;
  }
  .dp-progress-label {
    font-weight: 600;
  }
  .dp-bar {
    position: relative;
    height: 22px;
    background: var(--bg);
    border: 1px solid var(--line-strong);
    border-radius: var(--r-sm);
    overflow: hidden;
  }
  .dp-fill {
    height: 100%;
    background: var(--accent);
  }
  .dp-bar span {
    position: absolute;
    inset: 0;
    display: flex;
    align-items: center;
    justify-content: center;
    font-size: var(--text-xs);
    font-weight: 600;
  }
  .dp-found {
    margin: 0;
    padding: 8px 8px 8px 30px;
    background: var(--bg);
    border: 1px solid var(--line);
    border-radius: var(--r-sm);
    max-height: 300px;
    overflow-y: auto;
    font-size: var(--text-sm);
  }
  .dp-cols {
    flex: 1;
    display: flex;
    gap: 10px;
    min-height: 0;
    overflow-x: auto;
  }
  .dp-col {
    flex: 1 0 300px;
    display: flex;
    flex-direction: column;
    gap: 8px;
    background: var(--bg);
    border: 1px solid var(--line);
    border-radius: var(--r-sm);
    padding: 10px;
    overflow-y: auto;
  }
  .dp-col.gone {
    opacity: 0.55;
    flex: 0 0 220px;
  }
  .dp-col-head {
    display: flex;
    align-items: flex-start;
    justify-content: space-between;
    gap: 8px;
  }
  .dp-col-head h3 {
    margin: 0;
    font-size: var(--text-lyric);
    color: var(--text-1);
  }
  .dp-confirm {
    display: flex;
    gap: 4px;
    flex-shrink: 0;
  }
  .dp-confirm-text {
    color: #fca5a5;
    font-size: var(--text-sm);
  }
  .dp-tag {
    flex-shrink: 0;
    font-size: var(--text-xs);
    color: #fca5a5;
    border: 1px solid var(--live-line);
    border-radius: var(--r-md);
    padding: 1px 8px;
  }
  dl {
    display: grid;
    grid-template-columns: auto 1fr;
    gap: 3px 10px;
    margin: 0;
    font-size: var(--text-sm);
  }
  dt {
    color: var(--text-2);
  }
  dd {
    margin: 0;
    overflow-wrap: anywhere;
  }
  .dp-verses {
    display: flex;
    flex-direction: column;
    gap: 6px;
  }
  .dp-verse {
    display: flex;
    gap: 8px;
    border-left: 3px solid var(--line);
    padding: 2px 0 2px 8px;
  }
  .dp-verse.differs {
    border-left-color: var(--warn);
    background: var(--warn-tint);
  }
  .dp-vtag {
    font-family: monospace;
    font-size: var(--text-xs);
    color: var(--accent-hover);
    min-width: 26px;
  }
  .dp-verse pre {
    margin: 0;
    font-family: inherit;
    font-size: var(--text-sm);
    white-space: pre-wrap;
  }
  .btn-sm {
    background: var(--surface-2);
    border: 1px solid var(--line-strong);
    border-radius: var(--r-sm);
    color: var(--text-1);
    font-weight: 600;
    padding: 5px 12px;
    font-size: var(--text-sm);
  }
  .btn-sm:disabled {
    opacity: 0.45;
  }
  .btn-sm.primary {
    background: var(--accent);
    border-color: var(--accent);
    color: var(--on-accent);
  }
  .btn-sm.danger:not(:disabled):hover,
  .btn-sm.danger-solid {
    background: var(--live);
    border-color: var(--live);
    color: #fff;
  }
</style>
