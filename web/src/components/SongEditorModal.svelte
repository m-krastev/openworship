<script>
  import { untrack } from 'svelte';
  import { api } from '../lib/api.js';
  import { tr } from '../lib/i18n.js';
  import { comboFromEvent } from '../lib/shortcuts.js';

  let {
    open = false,
    songId = null, // null = create new song
    themes = [],
    lang = 'en',
    onClose = () => {},
    onSaved = () => {}
  } = $props();

  const t = (k) => tr(lang, k);
  const AUTHOR_TYPES = ['', 'words', 'music', 'words+music', 'translation'];
  const VERSE_TYPES = ['v', 'c', 'b', 'p', 'i', 'e', 'o'];

  let tab = $state('lyrics'); // lyrics | meta | arrangements
  let draft = $state(null);
  let original = $state('');
  let saving = $state(false);
  let error = $state('');
  let library = $state({ authors: [], topics: [], songbooks: [] });

  let newArrName = $state('');
  let newArrOrder = $state('');
  let newTopic = $state('');

  $effect(() => {
    if (open) {
      tab = 'lyrics';
      error = '';
      // Untracked: a new song's draft is made (and read back) synchronously, which would make
      // this effect depend on the draft it writes and loop ("effect_update_depth_exceeded").
      void songId; // another song opened in the editor loads again
      untrack(loadDraft);
      api.songLibraryMeta().then((m) => (library = m)).catch(() => {});
    }
  });

  async function loadDraft() {
    if (songId != null) {
      // Not the song edited last time while this one loads: what's typed into it would be lost.
      draft = null;
      try {
        const data = await api.getEditableSong(songId);
        const authors = (data.authors || []).map((name, i) => ({ name, type: data.author_types?.[i] ?? '' }));
        draft = {
          ...data,
          alternate_title: data.alternate_title || '',
          copyright: data.copyright || '',
          ccli_number: data.ccli_number || '',
          theme_name: data.theme_name || '',
          comments: data.comments || '',
          authorRows: authors,
          songbooks: data.songbooks || [],
          topics: data.topics || []
        };
      } catch (e) {
        error = e.message;
        return;
      }
    } else {
      draft = {
        id: null,
        title: '',
        alternate_title: '',
        verse_order: '',
        copyright: '',
        ccli_number: '',
        theme_name: '',
        comments: '',
        verses: [{ verse_type: 'v', label: '1', raw_text: '' }],
        arrangements: [],
        authorRows: [],
        songbooks: [],
        topics: []
      };
    }
    original = JSON.stringify(draft);
  }

  let dirty = $derived(draft != null && JSON.stringify(draft) !== original);

  /** Verse-order tags that don't match any verse (OpenLP warns about these before saving). */
  let unknownOrderTags = $derived.by(() => {
    if (!draft?.verse_order?.trim()) return [];
    const keys = new Set(draft.verses.map((v) => `${v.verse_type}${v.label}`.toLowerCase()));
    const types = new Set(draft.verses.map((v) => v.verse_type.toLowerCase()));
    return draft.verse_order
      .split(/[\s,]+/)
      .filter(Boolean)
      .filter((tag) => {
        const lc = tag.toLowerCase();
        return !keys.has(lc) && !(lc.length === 1 && types.has(lc));
      });
  });

  function requestClose() {
    if (dirty && !confirm(t('discard_changes'))) return;
    onClose();
  }

  function onKey(e) {
    if (!open) return;
    if (e.key === 'Escape') {
      e.preventDefault();
      requestClose();
    } else if (comboFromEvent(e) === 'Ctrl+S') {
      // By the key's place too, so Ctrl+S saves with a Bulgarian layout (e.key is "я" / "с").
      e.preventDefault();
      save();
    }
  }

  function addVerse(type = 'v') {
    if (!draft) return;
    const count = draft.verses.filter((v) => v.verse_type === type).length + 1;
    draft.verses = [...draft.verses, { verse_type: type, label: String(count), raw_text: '' }];
  }

  function removeVerse(idx) {
    if (!draft || draft.verses.length <= 1) return;
    draft.verses = draft.verses.filter((_, i) => i !== idx);
  }

  function moveVerse(idx, delta) {
    if (!draft) return;
    const target = idx + delta;
    if (target < 0 || target >= draft.verses.length) return;
    const arr = [...draft.verses];
    const [item] = arr.splice(idx, 1);
    arr.splice(target, 0, item);
    draft.verses = arr;
  }

  function addArrangement() {
    if (!draft || !newArrName.trim() || !newArrOrder.trim()) return;
    draft.arrangements = [
      ...(draft.arrangements || []),
      { name: newArrName.trim(), verse_order: newArrOrder.trim() }
    ];
    newArrName = '';
    newArrOrder = '';
  }

  function removeArrangement(idx) {
    if (!draft) return;
    draft.arrangements = draft.arrangements.filter((_, i) => i !== idx);
  }

  function addTopic() {
    const name = newTopic.trim();
    if (!name || draft.topics.includes(name)) return;
    draft.topics = [...draft.topics, name];
    newTopic = '';
  }

  async function save() {
    if (!draft || saving) return;
    if (!draft.title.trim()) {
      error = t('song_title_required');
      tab = 'lyrics';
      return;
    }
    if (unknownOrderTags.length && !confirm(t('verse_order_unknown').replace('{tags}', unknownOrderTags.join(' ')))) {
      tab = 'lyrics';
      return;
    }
    saving = true;
    error = '';
    try {
      const rows = draft.authorRows.filter((a) => a.name.trim());
      const { authorRows, ...rest } = draft;
      const payload = {
        ...rest,
        authors: rows.map((a) => a.name.trim()),
        author_types: rows.map((a) => a.type || ''),
        songbooks: draft.songbooks.filter((b) => b.name.trim()),
        topics: draft.topics
      };
      const res =
        payload.id != null
          ? await api.updateSong(payload.id, payload)
          : await api.createSong(payload);
      original = JSON.stringify(draft);
      onSaved(res);
      onClose();
    } catch (e) {
      error = e.message;
    } finally {
      saving = false;
    }
  }
</script>

<svelte:window onkeydown={onKey} />

{#if open && draft}
  <datalist id="ow-authors">{#each library.authors as a}<option value={a}></option>{/each}</datalist>
  <datalist id="ow-songbooks">{#each library.songbooks as b}<option value={b}></option>{/each}</datalist>
  <datalist id="ow-topics">{#each library.topics as tp}<option value={tp}></option>{/each}</datalist>
  <div class="ed-backdrop">
    <div class="ed-window" role="dialog" aria-modal="true">
      <header class="ed-header">
        <strong>{draft.id != null ? `${t('edit_song')} — ${draft.title}` : t('new_song')}{dirty ? ' •' : ''}</strong>
        <button class="ed-close" title={t('close')} onclick={requestClose}>×</button>
      </header>

      <div class="ed-tabs">
        <button class:active={tab === 'lyrics'} onclick={() => (tab = 'lyrics')}>{t('song_tab_lyrics')}</button>
        <button class:active={tab === 'meta'} onclick={() => (tab = 'meta')}>{t('song_tab_meta')}</button>
        <button class:active={tab === 'arrangements'} onclick={() => (tab = 'arrangements')}>{t('song_tab_arrangements')} ({draft.arrangements?.length || 0})</button>
      </div>

      <div class="ed-body">
        {#if tab === 'lyrics'}
          <div class="row-2">
            <label class="field">
              <span>{t('title')}</span>
              <input class="ed-input" bind:value={draft.title} />
            </label>
            <label class="field">
              <span>{t('verse_order')}</span>
              <input class="ed-input" bind:value={draft.verse_order} placeholder={t('verse_order_placeholder')} />
              {#if unknownOrderTags.length}
                <span class="ed-warn">{t('verse_order_unknown_short')}: {unknownOrderTags.join(' ')}</span>
              {/if}
            </label>
          </div>

          <div class="verses-list">
            {#each draft.verses as v, idx}
              <div class="verse-box">
                <div class="verse-head">
                  <select class="ed-select" bind:value={v.verse_type}>
                    {#each VERSE_TYPES as vt}
                      <option value={vt}>{t(`verse_type_${vt}`)} ({vt.toUpperCase()})</option>
                    {/each}
                  </select>
                  <input class="ed-input small-num" bind:value={v.label} />
                  <span class="hint-key">{v.verse_type}{v.label}</span>
                  <div class="spacer"></div>
                  <button class="btn-xs" title={t('move_up')} onclick={() => moveVerse(idx, -1)} disabled={idx === 0}>↑</button>
                  <button class="btn-xs" title={t('move_down')} onclick={() => moveVerse(idx, 1)} disabled={idx === draft.verses.length - 1}>↓</button>
                  <button class="btn-xs danger" title={t('delete')} onclick={() => removeVerse(idx)} disabled={draft.verses.length <= 1}>×</button>
                </div>
                <textarea class="ed-textarea" rows="4" bind:value={v.raw_text} placeholder={t('lyrics_placeholder')}></textarea>
              </div>
            {/each}
          </div>

          <div class="add-row">
            <button class="btn-sm" onclick={() => addVerse('v')}>+ {t('verse_type_v')}</button>
            <button class="btn-sm" onclick={() => addVerse('c')}>+ {t('verse_type_c')}</button>
            <button class="btn-sm" onclick={() => addVerse('b')}>+ {t('verse_type_b')}</button>
            <button class="btn-sm" onclick={() => addVerse('p')}>+ {t('verse_type_p')}</button>
          </div>

        {:else if tab === 'meta'}
          <div class="meta-grid">
            <label class="field">
              <span>{t('alternate_title')}</span>
              <input class="ed-input" bind:value={draft.alternate_title} />
            </label>

            <div class="field">
              <span>{t('authors')}</span>
              {#each draft.authorRows as a, i}
                <div class="pair-row">
                  <input class="ed-input grow" list="ow-authors" bind:value={a.name} />
                  <select class="ed-select" bind:value={a.type}>
                    {#each AUTHOR_TYPES as at}
                      <option value={at}>{t(`author_type_${at.replace('+', '_') || 'none'}`)}</option>
                    {/each}
                  </select>
                  <button class="btn-xs danger" title={t('delete')} onclick={() => (draft.authorRows = draft.authorRows.filter((_, j) => j !== i))}>×</button>
                </div>
              {/each}
              <button class="btn-sm self-start" onclick={() => (draft.authorRows = [...draft.authorRows, { name: '', type: '' }])}>+ {t('add_author')}</button>
            </div>

            <div class="field">
              <span>{t('songbooks')}</span>
              {#each draft.songbooks as b, i}
                <div class="pair-row">
                  <input class="ed-input grow" list="ow-songbooks" bind:value={b.name} placeholder={t('songbook_name')} />
                  <input class="ed-input entry-num" bind:value={b.entry} placeholder="#" />
                  <button class="btn-xs danger" title={t('delete')} onclick={() => (draft.songbooks = draft.songbooks.filter((_, j) => j !== i))}>×</button>
                </div>
              {/each}
              <button class="btn-sm self-start" onclick={() => (draft.songbooks = [...draft.songbooks, { name: '', entry: '' }])}>+ {t('add_songbook')}</button>
            </div>

            <div class="field">
              <span>{t('topics')}</span>
              <div class="chips">
                {#each draft.topics as tp, i}
                  <span class="chip">{tp} <button class="chip-x" title={t('delete')} onclick={() => (draft.topics = draft.topics.filter((_, j) => j !== i))}>×</button></span>
                {/each}
              </div>
              <div class="pair-row">
                <input class="ed-input grow" list="ow-topics" bind:value={newTopic} onkeydown={(e) => { if (e.key === 'Enter') { e.preventDefault(); addTopic(); } }} />
                <button class="btn-sm" onclick={addTopic}>+ {t('add_topic')}</button>
              </div>
            </div>

            <label class="field">
              <span>{t('theme')}</span>
              <select class="ed-input" bind:value={draft.theme_name}>
                <option value="">{t('theme_default_option')}</option>
                {#each themes as th}
                  <option value={th.name}>{th.name}</option>
                {/each}
              </select>
            </label>
            <div class="row-2">
              <label class="field">
                <span>{t('song_search_ccli')}</span>
                <input class="ed-input" bind:value={draft.ccli_number} />
              </label>
              <label class="field">
                <span>{t('song_search_copyright')}</span>
                <input class="ed-input" bind:value={draft.copyright} />
              </label>
            </div>
            <label class="field">
              <span>{t('comments')}</span>
              <textarea class="ed-textarea" rows="3" bind:value={draft.comments}></textarea>
            </label>
          </div>

        {:else if tab === 'arrangements'}
          <p class="hint">{t('arrangements_hint')}</p>
          {#each draft.arrangements || [] as arr, idx}
            <div class="arr-row">
              <strong>{arr.name}</strong>
              <code>{arr.verse_order}</code>
              <button class="btn-xs" onclick={() => (draft.verse_order = arr.verse_order)}>{t('apply')}</button>
              <button class="btn-xs danger" title={t('delete')} onclick={() => removeArrangement(idx)}>×</button>
            </div>
          {/each}
          <div class="row-2" style="margin-top: 8px;">
            <input class="ed-input" placeholder={t('arrangement_name')} bind:value={newArrName} />
            <input class="ed-input" placeholder={t('verse_order_placeholder')} bind:value={newArrOrder} />
          </div>
          <button class="btn-sm" onclick={addArrangement}>+ {t('add_arrangement')}</button>
        {/if}
      </div>

      <footer class="ed-footer">
        <span class="ed-err">{error}</span>
        <div class="ed-btns">
          <button class="btn-sm" onclick={requestClose}>{t('cancel')}</button>
          <button class="btn-sm primary" disabled={saving} onclick={save} title="Ctrl/Cmd+S">
            {saving ? t('saving') : t('save')}
          </button>
        </div>
      </footer>
    </div>
  </div>
{/if}

<style>
  .ed-backdrop {
    position: fixed;
    inset: 0;
    background: rgba(0, 0, 0, 0.72);
    display: flex;
    align-items: center;
    justify-content: center;
    z-index: 85;
    padding: 16px;
  }
  .ed-window {
    width: min(820px, 100%);
    height: min(640px, 92vh);
    background: var(--surface-1);
    border: 1px solid var(--line-strong);
    border-radius: var(--r-md);
    display: flex;
    flex-direction: column;
    overflow: hidden;
  }
  .ed-header {
    display: flex;
    justify-content: space-between;
    align-items: center;
    padding: 10px 14px;
    background: var(--surface-2);
    border-bottom: 1px solid var(--line-strong);
  }
  .ed-close {
    background: transparent;
    border: none;
    color: var(--text-2);
    font-size: 1.2rem;
  }
  .ed-tabs {
    display: flex;
    gap: 4px;
    padding: 6px 12px 0;
    background: var(--bg);
    border-bottom: 1px solid var(--line);
  }
  .ed-tabs button {
    background: transparent;
    border: none;
    border-bottom: 2px solid transparent;
    padding: 7px 12px;
    color: var(--text-2);
    font-size: var(--text-sm);
    font-weight: 600;
  }
  .ed-tabs button.active {
    color: var(--text-1);
    border-bottom-color: var(--accent);
  }
  .ed-body {
    flex: 1;
    overflow-y: auto;
    padding: 14px;
    display: flex;
    flex-direction: column;
    gap: 10px;
  }
  .row-2 {
    display: grid;
    grid-template-columns: 1fr 1fr;
    gap: 10px;
  }
  .meta-grid {
    display: flex;
    flex-direction: column;
    gap: 10px;
  }
  .field {
    display: flex;
    flex-direction: column;
    gap: 4px;
    font-size: var(--text-sm);
    color: var(--text-2);
  }
  .ed-input,
  .ed-select,
  .ed-textarea {
    background: var(--bg);
    border: 1px solid var(--line-strong);
    border-radius: var(--r-sm);
    padding: 6px 8px;
    color: var(--text-1);
    font-size: var(--text-sm);
  }
  .small-num {
    width: 52px;
  }
  .verses-list {
    display: flex;
    flex-direction: column;
    gap: 8px;
  }
  .verse-box {
    background: var(--bg);
    border: 1px solid var(--line);
    border-radius: var(--r-sm);
    padding: 8px;
    display: flex;
    flex-direction: column;
    gap: 6px;
  }
  .verse-head {
    display: flex;
    align-items: center;
    gap: 6px;
  }
  .hint-key {
    font-size: var(--text-xs);
    color: var(--accent-hover);
    font-family: monospace;
  }
  .spacer {
    flex: 1;
  }
  .add-row {
    display: flex;
    gap: 6px;
  }
  .arr-row {
    display: flex;
    align-items: center;
    gap: 10px;
    padding: 6px 8px;
    background: var(--bg);
    border: 1px solid var(--line);
    border-radius: var(--r-sm);
    font-size: var(--text-sm);
  }
  .arr-row code {
    color: var(--accent-hover);
    margin-right: auto;
  }
  .hint {
    font-size: var(--text-sm);
    color: var(--text-2);
    margin: 0;
  }
  .ed-footer {
    display: flex;
    justify-content: space-between;
    align-items: center;
    padding: 10px 14px;
    background: var(--surface-2);
    border-top: 1px solid var(--line-strong);
  }
  .ed-err {
    font-size: var(--text-sm);
    color: #f87171;
  }
  .ed-btns {
    display: flex;
    gap: 6px;
  }
  .btn-sm,
  .btn-xs {
    background: var(--surface-2);
    border: 1px solid var(--line-strong);
    border-radius: var(--r-sm);
    color: var(--text-1);
    font-weight: 600;
  }
  .btn-sm {
    padding: 5px 12px;
    font-size: var(--text-sm);
  }
  .btn-xs {
    padding: 2px 7px;
    font-size: var(--text-xs);
  }
  .btn-sm.primary {
    background: var(--accent);
    border-color: var(--accent);
    color: var(--on-accent);
  }
  .pair-row {
    display: flex;
    gap: 6px;
    align-items: center;
  }
  .grow {
    flex: 1;
  }
  .entry-num {
    width: 80px;
  }
  .self-start {
    align-self: flex-start;
  }
  .chips {
    display: flex;
    flex-wrap: wrap;
    gap: 4px;
  }
  .chip {
    background: var(--surface-2);
    border: 1px solid var(--line-strong);
    border-radius: var(--r-lg);
    padding: 2px 4px 2px 10px;
    color: var(--text-1);
    font-size: var(--text-sm);
  }
  .chip-x {
    background: transparent;
    border: none;
    color: var(--text-2);
    padding: 0 4px;
  }
  .ed-warn {
    color: #fbbf24;
    font-size: var(--text-xs);
  }
  .btn-xs.danger:hover {
    background: var(--live);
    border-color: var(--live);
  }
</style>
