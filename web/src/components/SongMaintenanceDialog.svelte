<script>
  // OpenLP's Song Maintenance dialog: authors, topics and song books, with add / edit / delete,
  // merging when an edit makes an entry identical to an existing one, and delete only when unused.
  import { maint } from '../lib/maintenanceApi.js';
  import { tr } from '../lib/i18n.js';

  let { open = false, lang = 'en', onClose = () => {}, onChanged = () => {} } = $props();

  const t = (k) => tr(lang, k);
  const KINDS = ['authors', 'topics', 'books'];
  const KIND_LABEL = { authors: 'sm_authors', topics: 'sm_topics', books: 'sm_books' };
  const KIND_ONE = { authors: 'author', topics: 'topic', books: 'book' };

  let kind = $state('authors');
  let lists = $state({ authors: [], topics: [], books: [] });
  let selected = $state({ authors: null, topics: null, books: null });
  let filter = $state('');
  let form = $state(null); // { mode: 'add'|'edit', id, first_name, last_name, display_name, name, publisher, auto }
  let prompt = $state(null); // { text, yes, onYes }
  let msg = $state({ text: '', error: false });
  let usedBy = $state([]);
  let busy = $state(false);
  let firstInput = $state(null);

  $effect(() => {
    if (open) {
      kind = 'authors';
      filter = '';
      form = null;
      prompt = null;
      msg = { text: '', error: false };
      reload();
    }
  });

  function label(k, e) {
    if (!e) return '';
    if (k === 'authors') return e.display_name || `${e.first_name} ${e.last_name}`.trim();
    return e.name;
  }

  function countText(n) {
    if (!n) return t('sm_unused');
    return n === 1 ? t('sm_songs_1') : t('sm_songs_n').replace('{n}', n);
  }

  async function reload() {
    try {
      lists = await maint.lists();
    } catch (e) {
      msg = { text: t('error_msg').replace('{msg}', e.message), error: true };
    }
    loadUsedBy();
  }

  let visible = $derived.by(() => {
    const q = filter.trim().toLowerCase();
    const all = lists[kind] || [];
    if (!q) return all;
    return all.filter((e) => `${label(kind, e)} ${e.publisher || ''} ${e.first_name || ''} ${e.last_name || ''}`.toLowerCase().includes(q));
  });
  let current = $derived((lists[kind] || []).find((e) => e.id === selected[kind]) || null);

  async function loadUsedBy() {
    usedBy = [];
    const e = (lists[kind] || []).find((x) => x.id === selected[kind]);
    if (!e || !e.songs) return;
    const k = kind;
    const id = e.id;
    try {
      const titles = await maint.songsUsing(k, id);
      if (k === kind && id === selected[kind]) usedBy = titles;
    } catch {
      /* the count is still shown */
    }
  }

  function select(id) {
    selected[kind] = id;
    prompt = null;
    if (form?.mode === 'edit') form = null;
    loadUsedBy();
  }

  function switchKind(k) {
    kind = k;
    filter = '';
    form = null;
    prompt = null;
    msg = { text: '', error: false };
    loadUsedBy();
  }

  function focusForm() {
    setTimeout(() => firstInput?.focus(), 20);
  }

  function startAdd() {
    prompt = null;
    msg = { text: '', error: false };
    form = { mode: 'add', id: null, first_name: '', last_name: '', display_name: '', name: '', publisher: '', auto: true };
    focusForm();
  }

  function startEdit() {
    const e = current;
    if (!e) return;
    prompt = null;
    msg = { text: '', error: false };
    form = {
      mode: 'edit',
      id: e.id,
      first_name: e.first_name || '',
      last_name: e.last_name || '',
      display_name: e.display_name || '',
      name: e.name || '',
      publisher: e.publisher || '',
      auto: false,
      oldLabel: label(kind, e)
    };
    focusForm();
  }

  // OpenLP fills the display name from first + last name while adding a new author.
  function onNamePart() {
    if (form?.auto) form.display_name = `${form.first_name.trim()} ${form.last_name.trim()}`.trim();
  }

  function entryPayload() {
    return {
      first_name: form.first_name,
      last_name: form.last_name,
      display_name: form.display_name,
      name: form.name,
      publisher: form.publisher
    };
  }

  async function afterChange(id, text) {
    await reload();
    if (id != null) selected[kind] = id;
    loadUsedBy();
    msg = { text, error: false };
    onChanged();
  }

  async function save() {
    if (!form || busy) return;
    const k = kind;
    const nameEmpty = k === 'authors' ? !(form.display_name.trim() || form.first_name.trim() || form.last_name.trim()) : !form.name.trim();
    if (nameEmpty) {
      msg = { text: t('sm_name_required'), error: true };
      return;
    }
    busy = true;
    try {
      const payload = entryPayload();
      if (form.mode === 'add') {
        const r = await maint.add(k, payload);
        if (r.status === 'exists') {
          msg = { text: t(`sm_exists_${k}`), error: true };
        } else {
          form = null;
          await afterChange(r.id, t('sm_saved'));
        }
      } else {
        const id = form.id;
        const r = await maint.update(k, id, payload, false);
        if (r.status === 'exists') {
          const oldLabel = form.oldLabel;
          prompt = {
            text: t(`sm_merge_${k}`).replaceAll('{original}', r.existing_name).replaceAll('{new}', oldLabel),
            yes: t('sm_merge_yes'),
            onYes: async () => {
              const m = await maint.update(k, id, payload, true);
              form = null;
              await afterChange(m.id, t('sm_merged').replace('{n}', m.songs).replace('{name}', r.existing_name));
            },
            onNo: () => (msg = { text: t('sm_not_saved'), error: true })
          };
        } else {
          form = null;
          await afterChange(r.id, t('sm_saved'));
        }
      }
    } catch (e) {
      msg = { text: e.message === 'name_required' ? t('sm_name_required') : t('error_msg').replace('{msg}', e.message), error: true };
    } finally {
      busy = false;
    }
  }

  function askDelete() {
    const e = current;
    if (!e) return;
    form = null;
    if (e.songs > 0) {
      msg = { text: t(`sm_in_use_${kind}`), error: true };
      return;
    }
    const k = kind;
    prompt = {
      text: `${t(`sm_confirm_delete_${k}`)} (${label(k, e)})`,
      yes: t('delete'),
      danger: true,
      onYes: async () => {
        const r = await maint.remove(k, e.id);
        if (r.status === 'in_use') {
          usedBy = r.songs;
          msg = { text: t(`sm_in_use_${k}`), error: true };
          await reload();
          return;
        }
        selected[k] = null;
        await afterChange(null, t('sm_deleted'));
      }
    };
  }

  async function answer(yes) {
    const p = prompt;
    prompt = null;
    if (!p) return;
    if (!yes) {
      p.onNo?.();
      return;
    }
    busy = true;
    try {
      await p.onYes();
    } catch (e) {
      msg = { text: t('error_msg').replace('{msg}', e.message), error: true };
    } finally {
      busy = false;
    }
  }

  function onKey(e) {
    if (!open) return;
    if (e.key === 'Escape') {
      e.preventDefault();
      e.stopPropagation();
      if (prompt) prompt = null;
      else if (form) form = null;
      else onClose();
    }
  }

  function listKey(e) {
    const arr = visible;
    if (!arr.length) return;
    const i = arr.findIndex((x) => x.id === selected[kind]);
    if (e.key === 'ArrowDown') {
      e.preventDefault();
      select(arr[Math.min(arr.length - 1, i + 1)].id);
    } else if (e.key === 'ArrowUp') {
      e.preventDefault();
      select(arr[Math.max(0, i - 1)].id);
    } else if (e.key === 'Enter' && current) {
      e.preventDefault();
      startEdit();
    } else if (e.key === 'Delete' && current) {
      e.preventDefault();
      askDelete();
    }
  }
</script>

<svelte:window onkeydown={onKey} />

{#if open}
  <div class="sm-backdrop">
    <div class="sm-window" role="dialog" aria-modal="true" aria-label={t('sm_title')}>
      <header class="sm-header">
        <strong>{t('sm_title')}</strong>
        <button class="sm-close" title={t('close')} onclick={onClose}>×</button>
      </header>

      <div class="sm-body">
        <nav class="sm-types">
          {#each KINDS as k}
            <button class:active={kind === k} onclick={() => switchKind(k)}>
              <span>{t(KIND_LABEL[k])}</span>
              <span class="sm-badge">{lists[k]?.length ?? 0}</span>
            </button>
          {/each}
        </nav>

        <section class="sm-main">
          <div class="sm-listcol">
            <input class="sm-input" type="search" placeholder={t('sm_filter')} bind:value={filter} />
            <!-- svelte-ignore a11y_no_noninteractive_tabindex -->
            <div class="sm-list" tabindex="0" role="listbox" onkeydown={listKey}>
              {#each visible as e (e.id)}
                <button
                  class="sm-row"
                  class:selected={selected[kind] === e.id}
                  role="option"
                  aria-selected={selected[kind] === e.id}
                  tabindex="-1"
                  onclick={() => select(e.id)}
                  ondblclick={() => { select(e.id); startEdit(); }}
                >
                  <span class="sm-name">
                    {label(kind, e)}{#if kind === 'books' && e.publisher}<span class="sm-muted"> ({e.publisher})</span>{/if}
                  </span>
                  <span class="sm-count" class:zero={!e.songs}>{countText(e.songs)}</span>
                </button>
              {:else}
                <p class="sm-empty">{t('sm_empty')}</p>
              {/each}
            </div>
            <div class="sm-actions">
              <button class="btn-sm" onclick={startAdd}>+ {t('sm_add')}</button>
              <button class="btn-sm" disabled={!current} onclick={startEdit}>{t('sm_edit')}</button>
              <button
                class="btn-sm danger"
                disabled={!current || current.songs > 0}
                title={current && current.songs > 0 ? t(`sm_in_use_${kind}`) : ''}
                onclick={askDelete}>{t('delete')}</button
              >
            </div>
          </div>

          <div class="sm-detail">
            {#if prompt}
              <div class="sm-prompt" class:danger={prompt.danger}>
                <p>{prompt.text}</p>
                <div class="sm-btns">
                  <button class="btn-sm" onclick={() => answer(false)}>{t('sm_no')}</button>
                  <button class="btn-sm" class:primary={!prompt.danger} class:danger-solid={prompt.danger} disabled={busy} onclick={() => answer(true)}>{prompt.yes}</button>
                </div>
              </div>
            {/if}

            {#if form}
              <form class="sm-form" onsubmit={(e) => { e.preventDefault(); save(); }}>
                <h3>{t(`sm_${form.mode === 'add' ? 'new' : 'edit'}_${KIND_ONE[kind]}`)}</h3>
                {#if kind === 'authors'}
                  <label class="sm-field">
                    <span>{t('sm_first_name')}</span>
                    <input class="sm-input" bind:this={firstInput} bind:value={form.first_name} oninput={onNamePart} />
                  </label>
                  <label class="sm-field">
                    <span>{t('sm_last_name')}</span>
                    <input class="sm-input" bind:value={form.last_name} oninput={onNamePart} />
                  </label>
                  <label class="sm-field">
                    <span>{t('sm_display_name')}</span>
                    <input class="sm-input" bind:value={form.display_name} oninput={() => (form.auto = false)} />
                  </label>
                {:else}
                  <label class="sm-field">
                    <span>{t('sm_name')}</span>
                    <input class="sm-input" bind:this={firstInput} bind:value={form.name} />
                  </label>
                  {#if kind === 'books'}
                    <label class="sm-field">
                      <span>{t('sm_publisher')}</span>
                      <input class="sm-input" bind:value={form.publisher} />
                    </label>
                  {/if}
                {/if}
                <div class="sm-btns">
                  <button type="button" class="btn-sm" onclick={() => (form = null)}>{t('cancel')}</button>
                  <button type="submit" class="btn-sm primary" disabled={busy || !!prompt}>{t('save')}</button>
                </div>
              </form>
            {:else if current}
              <div class="sm-info">
                <h3>{label(kind, current)}</h3>
                {#if kind === 'authors'}
                  <dl>
                    <dt>{t('sm_first_name')}</dt><dd>{current.first_name || '—'}</dd>
                    <dt>{t('sm_last_name')}</dt><dd>{current.last_name || '—'}</dd>
                  </dl>
                {:else if kind === 'books'}
                  <dl><dt>{t('sm_publisher')}</dt><dd>{current.publisher || '—'}</dd></dl>
                {/if}
                <div class="sm-usedby-head">{t('sm_used_by')}: {countText(current.songs)}</div>
                {#if usedBy.length}
                  <ul class="sm-usedby">
                    {#each usedBy as title}<li>{title}</li>{/each}
                  </ul>
                {/if}
              </div>
            {:else}
              <p class="sm-hint">{t('sm_delete_hint')}</p>
            {/if}
          </div>
        </section>
      </div>

      <footer class="sm-footer">
        <span class="sm-msg" class:error={msg.error}>{msg.text}</span>
        <button class="btn-sm" onclick={onClose}>{t('close')}</button>
      </footer>
    </div>
  </div>
{/if}

<style>
  .sm-backdrop {
    position: fixed;
    inset: 0;
    background: rgba(0, 0, 0, 0.72);
    display: flex;
    align-items: center;
    justify-content: center;
    z-index: 85;
    padding: 16px;
  }
  .sm-window {
    width: min(880px, 100%);
    height: min(600px, 92vh);
    background: var(--surface-1);
    border: 1px solid var(--line-strong);
    border-radius: var(--r-md);
    display: flex;
    flex-direction: column;
    overflow: hidden;
  }
  .sm-header,
  .sm-footer {
    display: flex;
    justify-content: space-between;
    align-items: center;
    gap: 10px;
    padding: 10px 14px;
    background: var(--surface-2);
  }
  .sm-header {
    border-bottom: 1px solid var(--line-strong);
  }
  .sm-footer {
    border-top: 1px solid var(--line-strong);
  }
  .sm-close {
    background: transparent;
    border: none;
    color: var(--text-2);
    font-size: 1.2rem;
  }
  .sm-body {
    flex: 1;
    display: flex;
    min-height: 0;
  }
  .sm-types {
    width: 170px;
    flex-shrink: 0;
    background: var(--bg);
    border-right: 1px solid var(--line);
    padding: 8px;
    display: flex;
    flex-direction: column;
    gap: 4px;
  }
  .sm-types button {
    display: flex;
    justify-content: space-between;
    align-items: center;
    background: transparent;
    border: 1px solid transparent;
    border-radius: var(--r-sm);
    padding: 8px 10px;
    color: var(--text-1);
    font-size: var(--text-md);
    font-weight: 600;
    text-align: left;
  }
  .sm-types button.active {
    background: var(--accent-tint);
    border-color: var(--accent-line);
    color: var(--text-1);
  }
  .sm-badge {
    font-size: var(--text-xs);
    color: var(--text-2);
    font-weight: 500;
  }
  .sm-main {
    flex: 1;
    display: flex;
    min-width: 0;
  }
  .sm-listcol {
    flex: 1.2;
    display: flex;
    flex-direction: column;
    gap: 8px;
    padding: 10px;
    min-width: 0;
    border-right: 1px solid var(--line);
  }
  .sm-list {
    flex: 1;
    overflow-y: auto;
    background: var(--bg);
    border: 1px solid var(--line);
    border-radius: var(--r-sm);
    outline: none;
  }
  .sm-list:focus-visible {
    border-color: var(--accent);
  }
  .sm-row {
    width: 100%;
    display: flex;
    justify-content: space-between;
    align-items: center;
    gap: 8px;
    background: transparent;
    border: none;
    border-bottom: 1px solid var(--line);
    padding: 6px 10px;
    color: var(--text-1);
    font-size: var(--text-sm);
    text-align: left;
  }
  .sm-row:nth-child(even) {
    background: var(--bg);
  }
  .sm-row.selected {
    background: var(--accent-tint);
    color: var(--text-1);
  }
  .sm-name {
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .sm-muted {
    color: var(--text-2);
  }
  .sm-row.selected .sm-muted,
  .sm-row.selected .sm-count {
    color: var(--text-1);
  }
  .sm-count {
    flex-shrink: 0;
    font-size: var(--text-xs);
    color: var(--text-2);
  }
  .sm-count.zero {
    color: var(--text-2);
    font-style: italic;
  }
  .sm-empty,
  .sm-hint {
    color: var(--text-2);
    font-size: var(--text-sm);
    padding: 10px;
    margin: 0;
  }
  .sm-actions,
  .sm-btns {
    display: flex;
    gap: 6px;
  }
  .sm-btns {
    justify-content: flex-end;
  }
  .sm-detail {
    flex: 1;
    padding: 12px;
    overflow-y: auto;
    display: flex;
    flex-direction: column;
    gap: 12px;
    min-width: 0;
  }
  .sm-detail h3 {
    margin: 0;
    font-size: var(--text-lyric);
    color: var(--text-1);
  }
  .sm-form,
  .sm-info {
    display: flex;
    flex-direction: column;
    gap: 10px;
  }
  .sm-field {
    display: flex;
    flex-direction: column;
    gap: 4px;
    font-size: var(--text-sm);
    color: var(--text-2);
  }
  .sm-input {
    background: var(--bg);
    border: 1px solid var(--line-strong);
    border-radius: var(--r-sm);
    padding: 6px 8px;
    color: var(--text-1);
    font-size: var(--text-sm);
  }
  dl {
    display: grid;
    grid-template-columns: auto 1fr;
    gap: 4px 12px;
    margin: 0;
    font-size: var(--text-sm);
  }
  dt {
    color: var(--text-2);
  }
  dd {
    margin: 0;
    color: var(--text-1);
  }
  .sm-usedby-head {
    font-size: var(--text-sm);
    color: var(--text-2);
    font-weight: 600;
  }
  .sm-usedby {
    margin: 0;
    padding: 0 0 0 18px;
    font-size: var(--text-sm);
    color: var(--text-1);
    display: flex;
    flex-direction: column;
    gap: 2px;
  }
  .sm-prompt {
    background: var(--accent-tint);
    border: 1px solid var(--accent-line);
    border-radius: var(--r-sm);
    padding: 10px 12px;
    display: flex;
    flex-direction: column;
    gap: 8px;
  }
  .sm-prompt.danger {
    background: var(--live-tint);
    border-color: var(--live-line);
  }
  .sm-prompt p {
    margin: 0;
    font-size: var(--text-sm);
    color: var(--text-1);
    line-height: 1.4;
  }
  .sm-msg {
    font-size: var(--text-sm);
    color: #86efac;
  }
  .sm-msg.error {
    color: #f87171;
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
