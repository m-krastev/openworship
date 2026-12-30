<script>
  // OpenLP's Song Maintenance dialog: authors, topics and song books, with add / edit / delete,
  // merging when an edit makes an entry identical to an existing one, and delete only when unused.
  import { maint } from '../lib/maintenanceApi.js';
  import { tr, trCount } from '../lib/i18n.js';
  import Button from '../lib/ui/Button.svelte';
  import Dialog from '../lib/ui/Dialog.svelte';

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
    return trCount(lang, n, 'sm_songs_1', 'sm_songs_n');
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

  // Escape: the question or the form inside goes first, then the dialog.
  function onEscape() {
    if (prompt) prompt = null;
    else if (form) form = null;
    else onClose();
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

{#if open}
  <Dialog
    open flush
    class="sm-window" title={t('sm_title')} info={t('sm_delete_hint')} infoLabel={t('info')} width="880px" height="620px"
    closeLabel={t('close')} {onClose} {onEscape}
  >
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
            <Button variant="secondary" size="sm" class="btn-sm" onclick={startAdd}>+ {t('sm_add')}</Button>
            <Button variant="secondary" size="sm" class="btn-sm" disabled={!current} onclick={startEdit}>{t('sm_edit')}</Button>
            <Button
              variant="danger" size="sm" class="btn-sm danger"
              disabled={!current || current.songs > 0}
              title={current && current.songs > 0 ? t(`sm_in_use_${kind}`) : ''}
              onclick={askDelete}>{t('delete')}</Button>
          </div>
        </div>

        <div class="sm-detail">
          {#if prompt}
            <div class="sm-prompt" class:danger={prompt.danger}>
              <p>{prompt.text}</p>
              <div class="sm-btns">
                <Button variant="secondary" size="sm" class="btn-sm" onclick={() => answer(false)}>{t('sm_no')}</Button>
                <Button variant={prompt.danger ? 'danger' : 'primary'} size="sm" class="btn-sm" disabled={busy} onclick={() => answer(true)}>{prompt.yes}</Button>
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
                <Button variant="secondary" size="sm" class="btn-sm" onclick={() => (form = null)}>{t('cancel')}</Button>
                <Button type="submit" variant="primary" size="sm" class="btn-sm primary" disabled={busy || !!prompt}>{t('save')}</Button>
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
          {/if}
        </div>
      </section>
    </div>
    {#snippet footer()}
      <span class="sm-msg" class:error={msg.error}>{msg.text}</span>
      <Button variant="secondary" size="sm" class="btn-sm" onclick={onClose}>{t('close')}</Button>
    {/snippet}
  </Dialog>
{/if}

<style>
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
    padding: var(--sp-2);
    display: flex;
    flex-direction: column;
    gap: var(--sp-1);
  }
  .sm-types button {
    display: flex;
    justify-content: space-between;
    align-items: center;
    background: transparent;
    border: 1px solid transparent;
    border-radius: var(--r-sm);
    padding: var(--sp-2) var(--sp-3);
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
    font-weight: 400;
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
    gap: var(--sp-2);
    padding: var(--sp-2);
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
    gap: var(--sp-2);
    background: transparent;
    border: none;
    border-bottom: 1px solid var(--line);
    padding: var(--sp-1) var(--sp-3);
    color: var(--text-1);
    font-size: var(--text-md);
    text-align: left;
  }
  .sm-row:nth-child(even) {
    background: var(--row-alt);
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
  .sm-actions,
  .sm-btns {
    display: flex;
    gap: var(--sp-2);
  }
  .sm-btns {
    justify-content: flex-end;
  }
  .sm-detail {
    flex: 1;
    padding: var(--sp-3);
    overflow-y: auto;
    display: flex;
    flex-direction: column;
    gap: var(--sp-3);
    min-width: 0;
  }
  .sm-detail h3 {
    margin: 0;
    font-size: var(--text-lg);
    color: var(--text-1);
  }
  .sm-form,
  .sm-info {
    display: flex;
    flex-direction: column;
    gap: var(--sp-2);
  }
  .sm-field {
    display: flex;
    flex-direction: column;
    gap: var(--sp-1);
    font-size: var(--text-md);
    color: var(--text-2);
  }
  .sm-input {
    background: var(--bg);
    border: 1px solid var(--line-strong);
    border-radius: var(--r-sm);
    padding: var(--sp-1) var(--sp-2);
    color: var(--text-1);
    font-size: var(--text-md);
  }
  dl {
    display: grid;
    grid-template-columns: auto 1fr;
    gap: var(--sp-1) var(--sp-3);
    margin: 0;
    font-size: var(--text-md);
  }
  dt {
    color: var(--text-2);
  }
  dd {
    margin: 0;
    color: var(--text-1);
  }
  .sm-usedby-head {
    font-size: var(--text-md);
    color: var(--text-2);
    font-weight: 600;
  }
  .sm-usedby {
    margin: 0;
    padding: 0 0 0 var(--sp-4);
    font-size: var(--text-md);
    color: var(--text-1);
    display: flex;
    flex-direction: column;
    gap: var(--sp-1);
  }
  .sm-prompt {
    background: var(--accent-tint);
    border: 1px solid var(--accent-line);
    border-radius: var(--r-sm);
    padding: var(--sp-2) var(--sp-3);
    display: flex;
    flex-direction: column;
    gap: var(--sp-2);
  }
  .sm-prompt.danger {
    background: var(--live-tint);
    border-color: var(--live-line);
  }
  .sm-prompt p {
    margin: 0;
    font-size: var(--text-md);
    color: var(--text-1);
    line-height: var(--lh-md);
  }
  .sm-msg {
    margin-right: auto;
    font-size: var(--text-md);
    color: var(--ok-text);
  }
  .sm-msg.error {
    color: var(--live-text);
  }
</style>
