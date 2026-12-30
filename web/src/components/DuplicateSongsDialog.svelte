<script>
  // OpenLP's Duplicate Song Removal wizard: search (on the server, off the UI thread) with a
  // progress bar, then review each group of likely duplicates side by side and remove songs.
  import { maint } from '../lib/maintenanceApi.js';
  import { tr } from '../lib/i18n.js';
  import { stripOpenLpTags } from '../lib/formatTags.js';
  import Button from '../lib/ui/Button.svelte';
  import Dialog from '../lib/ui/Dialog.svelte';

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

  // Escape: the question about one song goes first, then the dialog.
  function onEscape() {
    if (confirmId != null) confirmId = null;
    else close();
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

{#if open}
  <Dialog
    open flush
    class="dp-window"
    title={phase === 'review' ? t('dup_review').replace('{current}', gi + 1).replace('{total}', groups.length) : t('dup_title')}
    info={phase === 'review' ? t('dup_review_hint') : ''} infoLabel={t('info')}
    width={phase === 'review' ? '1100px' : '640px'} height={phase === 'review' ? '92vh' : ''}
    closeLabel={t('close')} onClose={close} {onEscape}
  >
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
                    <Button variant="secondary" size="sm" class="btn-sm" onclick={() => (confirmId = null)}>{t('cancel')}</Button>
                    <Button variant="danger" size="sm" class="btn-sm danger-solid" disabled={busy} onclick={() => remove(s.id)}>{t('delete')}</Button>
                  </span>
                {:else}
                  <Button
                    variant="danger" size="sm" class="btn-sm danger"
                    disabled={liveIds.length <= 1 || !d}
                    title={liveIds.length <= 1 ? t('dup_last_left') : ''}
                    onclick={() => (confirmId = s.id)}>{t('dup_remove')}</Button>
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
    {#snippet footer()}
      {#if phase === 'intro'}
        <Button variant="secondary" size="sm" class="btn-sm" onclick={close}>{t('cancel')}</Button>
        <Button variant="primary" size="sm" class="btn-sm primary" onclick={start}>{t('dup_start')}</Button>
      {:else if phase === 'searching'}
        <Button variant="secondary" size="sm" class="btn-sm" onclick={close}>{t('cancel')}</Button>
      {:else if phase === 'results'}
        <Button variant="secondary" size="sm" class="btn-sm" onclick={close}>{t('close')}</Button>
        {#if groups.length}<Button variant="primary" size="sm" class="btn-sm primary" onclick={review}>{t('dup_review_start')}</Button>{/if}
      {:else if phase === 'review'}
        <Button variant="secondary" size="sm" class="foot-left" disabled={gi === 0} onclick={() => loadGroup(gi - 1)}>{t('dup_back')}</Button>
        {#if gi < groups.length - 1}
          <Button variant="secondary" size="sm" class="btn-sm" onclick={close}>{t('close')}</Button>
          <Button variant="primary" size="sm" class="btn-sm primary" onclick={() => loadGroup(gi + 1)}>{t('dup_next')}</Button>
        {:else}
          <Button variant="primary" size="sm" class="btn-sm primary" onclick={close}>{t('dup_finish')}</Button>
        {/if}
      {/if}
    {/snippet}
  </Dialog>
{/if}

<style>
  .dp-body {
    flex: 1;
    overflow-y: auto;
    padding: var(--sp-4);
    display: flex;
    flex-direction: column;
    gap: var(--sp-2);
    min-height: 0;
    color: var(--text-1);
    font-size: var(--text-md);
    line-height: var(--lh-md);
  }
  .dp-body p {
    margin: 0;
  }
  .dp-note {
    color: var(--text-2);
    font-size: var(--text-md);
  }
  .dp-error {
    color: var(--live-text);
  }
  .dp-progress-label {
    font-weight: 600;
  }
  .dp-bar {
    position: relative;
    height: 24px;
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
    padding: var(--sp-2) var(--sp-2) var(--sp-2) var(--sp-8);
    background: var(--bg);
    border: 1px solid var(--line);
    border-radius: var(--r-sm);
    max-height: 300px;
    overflow-y: auto;
    font-size: var(--text-md);
  }
  .dp-cols {
    flex: 1;
    display: flex;
    gap: var(--sp-2);
    min-height: 0;
    overflow-x: auto;
  }
  .dp-col {
    flex: 1 0 300px;
    display: flex;
    flex-direction: column;
    gap: var(--sp-2);
    background: var(--bg);
    border: 1px solid var(--line);
    border-radius: var(--r-sm);
    padding: var(--sp-2);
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
    gap: var(--sp-2);
  }
  .dp-col-head h3 {
    margin: 0;
    font-size: var(--text-lg);
    color: var(--text-1);
  }
  .dp-confirm {
    display: flex;
    gap: var(--sp-1);
    flex-shrink: 0;
  }
  .dp-confirm-text {
    color: var(--live-text);
    font-size: var(--text-md);
  }
  .dp-tag {
    flex-shrink: 0;
    font-size: var(--text-xs);
    color: var(--live-text);
    border: 1px solid var(--live-line);
    border-radius: var(--r-md);
    padding: 0 var(--sp-2);
  }
  dl {
    display: grid;
    grid-template-columns: auto 1fr;
    gap: var(--sp-1) var(--sp-2);
    margin: 0;
    font-size: var(--text-md);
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
    gap: var(--sp-2);
  }
  .dp-verse {
    display: flex;
    gap: var(--sp-2);
    border-radius: var(--r-sm);
    padding: var(--sp-1) var(--sp-2);
  }
  .dp-verse.differs {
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
    font-size: var(--text-md);
    white-space: pre-wrap;
  }
</style>
