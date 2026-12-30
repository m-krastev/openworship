<script>
  import { untrack } from 'svelte';
  import { api } from '../lib/api.js';
  import { tr } from '../lib/i18n.js';
  import { ask } from '../lib/ask.js';
  import { comboFromEvent } from '../lib/shortcuts.js';
  import Button from '../lib/ui/Button.svelte';
  import Chip from '../lib/ui/Chip.svelte';
  import Dialog from '../lib/ui/Dialog.svelte';
  import FormatBar from '../lib/ui/FormatBar.svelte';
  import Segmented from '../lib/ui/Segmented.svelte';
  import { SongText, placeHeading } from '../lib/songText.js';
  import { allTags, breakText } from '../lib/formatText.js';
  import { orderOf, withPart } from '../lib/verseOrder.js';
  import { goToLine, setText } from '../lib/textField.js';
  import { SongAudio } from '../lib/songAudio.svelte.js';
  import SongAudioTab from './SongAudioTab.svelte';

  let {
    open = false,
    songId = null, // null = create new song
    themes = [],
    /** The operator's own formatting tags. */
    customTags = [],
    lang = 'en',
    /** The song on the screen, if saving it here changes it there. */
    onScreen = null,
    onClose = () => {},
    onSaved = () => {},
    onPrintChordSheet = null
  } = $props();

  const t = (k) => tr(lang, k);
  const AUTHOR_TYPES = ['', 'words', 'music', 'words+music', 'translation'];
  const VERSE_TYPES = ['v', 'c', 'b', 'p', 'i', 'e', 'o'];

  let tab = $state('lyrics'); // lyrics | meta | arrangements | audio
  const audio = new SongAudio(t);
  let draft = $state(null);
  let original = $state('');
  let saving = $state(false);
  let error = $state('');
  let library = $state({ authors: [], topics: [], songbooks: [] });

  // The words verse by verse, or as one text with headings (lib/songText.js). Both change draft.verses.
  let view = $state(loadView());
  let song = null; // the song as it was when the Text view opened
  let text = $state('');
  let parts = $state.raw([]); // what the text's headings and stanzas were read as
  let textEl = $state(null);
  // The verse order before the text's own ("v1 c1 v2 c1", from parts that come again in it), and that one.
  let orderWas = '';
  let orderRead = null;

  function loadView() {
    try {
      return localStorage.getItem('ow_song_editor_view') === 'text' ? 'text' : 'verses';
    } catch {
      return 'verses';
    }
  }

  function setView(v) {
    view = v;
    try {
      localStorage.setItem('ow_song_editor_view', v);
    } catch {
      /* not remembered then */
    }
    if (v !== 'text' || !draft) return;
    song = new SongText($state.snapshot(draft.verses), (type) => t(`verse_type_${type}`));
    text = song.text;
    parts = song.read(text).at;
    orderWas = draft.verse_order;
    orderRead = null;
  }

  function onText() {
    const { verses, order, at } = song.read(text);
    draft.verses = verses;
    parts = at;
    // An order that was typed meanwhile stays.
    if (order != null && [orderWas, orderRead].includes(draft.verse_order)) draft.verse_order = orderRead = order;
    else if (order == null && orderRead != null && draft.verse_order === orderRead) {
      draft.verse_order = orderWas;
      orderRead = null;
    }
  }

  const TONES = { v: 'verse', c: 'chorus', b: 'bridge', p: 'pre' };
  /** The lines that no tag reaches over. */
  const partEnds = (value) => {
    const ends = song.ends(value);
    return (line, n) => ends.has(n);
  };

  // What the screen will show of it, and the parts that it won't.
  const shown = $derived(draft ? orderOf(draft.verse_order, draft.verses) : { shown: [], left: [] });
  let leftWas = []; // parts that were left out when the song was opened: nobody is asked about those

  function addToOrder() {
    for (const tag of shown.left) draft.verse_order = withPart(draft.verse_order, draft.verses, tag);
  }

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
    audio.load(songId);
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
    leftWas = shown.left;
    setView(view);
  }

  let dirty = $derived(draft != null && (JSON.stringify(draft) !== original || audio.dirty));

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

  async function requestClose() {
    if (dirty && !(await ask(t('discard_changes'), t('ask_discard'), { no: t('ask_keep_editing') }))) return;
    onClose();
  }

  function onKey(e) {
    if (!open) return;
    if (comboFromEvent(e) === 'Ctrl+S') {
      // By the key's place too, so Ctrl+S saves with a Bulgarian layout (e.key is "я" / "с").
      e.preventDefault();
      save();
    }
  }

  function addVerse(type = 'v') {
    if (!draft) return;
    if (view === 'text') {
      // (Also those with nothing under them yet.)
      const heads = song.headings(text);
      const tags = [...parts, ...[...heads.values()].map((h) => ({ type: h.type, tag: h.type + h.label }))];
      const numbers = tags.filter((p) => p.type === type).map((p) => parseInt(p.tag.slice(type.length), 10) || 0);
      const { at, insert, caret } = placeHeading(text, textEl.selectionStart, song.heading(type, Math.max(0, ...numbers) + 1), (n) => heads.has(n));
      const { left, right } = breakText(text, at, { tags: allTags(customTags), isEnd: partEnds(text) });
      setText(textEl, left + insert + right, caret + left.length - at);
      return;
    }
    const next = Math.max(0, ...draft.verses.filter((v) => v.verse_type === type).map((v) => parseInt(v.label, 10) || 0)) + 1;
    draft.verses = [...draft.verses, { verse_type: type, label: String(next), raw_text: '' }];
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
    if (unknownOrderTags.length && !(await ask(t('verse_order_unknown').replace('{tags}', unknownOrderTags.join(' ')), t('ask_save_anyway'), { danger: false }))) {
      tab = 'lyrics';
      return;
    }
    const left = shown.left.filter((tag) => !leftWas.includes(tag));
    if (left.length && !(await ask(t('ed_order_ask').replace('{tags}', left.join(' ').toUpperCase()), t('ask_save_anyway'), { no: t('ask_keep_editing'), danger: false }))) {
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
      draft.id = res.id; // a new song is added once, also when Save is pressed again
      original = JSON.stringify(draft);
      const linked = await audio.save(res.id);
      onSaved(linked.changed ? { ...res, item: await api.getSong(res.id).catch(() => res.item) } : res);
      if (linked.error) {
        error = linked.error;
        tab = 'audio';
        return;
      }
      onClose();
    } catch (e) {
      error = e.message;
    } finally {
      saving = false;
    }
  }
</script>

<svelte:window onkeydown={onKey} />

{#if open && !draft && error}
  <!-- The song couldn't be read: say so. Unseen, the open editor would only block the shortcuts. -->
  <Dialog open title={t('edit_song')} width="420px" closeLabel={t('close')} {onClose}>
    <p class="ed-err" role="alert">{error}</p>
    {#snippet footer()}
      <Button variant="secondary" size="sm" onclick={onClose}>{t('close')}</Button>
    {/snippet}
  </Dialog>
{/if}
{#if open && draft}
  <datalist id="ow-authors">{#each library.authors as a}<option value={a}></option>{/each}</datalist>
  <datalist id="ow-songbooks">{#each library.songbooks as b}<option value={b}></option>{/each}</datalist>
  <datalist id="ow-topics">{#each library.topics as tp}<option value={tp}></option>{/each}</datalist>
  <Dialog
    open flush
    class="ed-window"
    title={t(draft.id != null ? 'edit_song' : 'new_song') + (dirty ? ' •' : '')}
    info={tab === 'arrangements' ? t('arrangements_hint') : tab === 'lyrics' && view === 'text' ? t('ed_text_hint') : ''}
    infoLabel={t('info')}
    width="820px" height="660px"
    closeLabel={t('close')} onClose={requestClose}
  >
    <div class="ed-tabs">
      <button class:active={tab === 'lyrics'} onclick={() => (tab = 'lyrics')}>{t('song_tab_lyrics')}</button>
      <button class:active={tab === 'meta'} onclick={() => (tab = 'meta')}>{t('song_tab_meta')}</button>
      <button class:active={tab === 'arrangements'} onclick={() => (tab = 'arrangements')}>{t('song_tab_arrangements')} ({draft.arrangements?.length || 0})</button>
      <button class:active={tab === 'audio'} onclick={() => (tab = 'audio')}>{t('sa_tab')} ({audio.items.length})</button>
    </div>

    <div class="ed-body">
      {#if tab !== 'lyrics' && draft.title}<p class="dialog-subject"><span>{draft.title}</span></p>{/if}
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
        {#if shown.shown.length}
          <div class="ed-order">
            <span class="ed-order-label">{t('ed_order_shown')}</span>
            {#each shown.shown as p, i (i)}<Chip tone={TONES[p.type] ?? 'other'}>{p.tag.toUpperCase()}</Chip>{/each}
            {#if shown.left.length}
              <span class="ed-warn" role="status">{t('ed_order_left')}: {shown.left.join(' ').toUpperCase()}</span>
              <Button variant="secondary" size="xs" class="ed-order-add" onclick={addToOrder}>{t('ed_order_add')}</Button>
            {/if}
          </div>
        {/if}

        {#snippet lead()}
          <Segmented
            value={view}
            ariaLabel={t('ed_view')}
            class="ed-view"
            items={[{ value: 'verses', label: t('ed_view_verses') }, { value: 'text', label: t('ed_view_text') }]}
            onValueChange={setView}
          />
        {/snippet}
        {#if view === 'text'}
        <FormatBar {t} {customTags} {lead} split ends={partEnds}>
          <div class="text-view">
            <textarea class="ed-textarea" aria-label={t('ed_view_text')} spellcheck="false" bind:this={textEl} bind:value={text} oninput={onText} placeholder={t('ed_text_ph')}></textarea>
            <div class="parts">
              {#each parts as p, i (i)}
                <button type="button" class="part" onclick={() => goToLine(textEl, p.line)}><Chip tone={TONES[p.type] ?? 'other'}>{p.tag.toUpperCase()}</Chip></button>
              {/each}
            </div>
          </div>
        </FormatBar>
        {:else}
        <FormatBar {t} {customTags} {lead} split>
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
                <Button variant="secondary" size="xs" class="btn-xs" title={t('move_up')} onclick={() => moveVerse(idx, -1)} disabled={idx === 0}>↑</Button>
                <Button variant="secondary" size="xs" class="btn-xs" title={t('move_down')} onclick={() => moveVerse(idx, 1)} disabled={idx === draft.verses.length - 1}>↓</Button>
                <Button variant="danger" size="xs" class="btn-xs danger" title={t('delete')} onclick={() => removeVerse(idx)} disabled={draft.verses.length <= 1}>×</Button>
              </div>
              <textarea class="ed-textarea" rows="4" bind:value={v.raw_text} placeholder={t('lyrics_placeholder')}></textarea>
            </div>
          {/each}
        </div>
        </FormatBar>
        {/if}

        <div class="add-row">
          <Button variant="secondary" size="sm" class="btn-sm" onclick={() => addVerse('v')}>+ {t('verse_type_v')}</Button>
          <Button variant="secondary" size="sm" class="btn-sm" onclick={() => addVerse('c')}>+ {t('verse_type_c')}</Button>
          <Button variant="secondary" size="sm" class="btn-sm" onclick={() => addVerse('b')}>+ {t('verse_type_b')}</Button>
          <Button variant="secondary" size="sm" class="btn-sm" onclick={() => addVerse('p')}>+ {t('verse_type_p')}</Button>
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
                <Button variant="danger" size="xs" class="btn-xs danger" title={t('delete')} onclick={() => (draft.authorRows = draft.authorRows.filter((_, j) => j !== i))}>×</Button>
              </div>
            {/each}
            <Button variant="secondary" size="sm" class="btn-sm self-start" onclick={() => (draft.authorRows = [...draft.authorRows, { name: '', type: '' }])}>+ {t('add_author')}</Button>
          </div>

          <div class="field">
            <span>{t('songbooks')}</span>
            {#each draft.songbooks as b, i}
              <div class="pair-row">
                <input class="ed-input grow" list="ow-songbooks" bind:value={b.name} placeholder={t('songbook_name')} />
                <input class="ed-input entry-num" bind:value={b.entry} placeholder="#" />
                <Button variant="danger" size="xs" class="btn-xs danger" title={t('delete')} onclick={() => (draft.songbooks = draft.songbooks.filter((_, j) => j !== i))}>×</Button>
              </div>
            {/each}
            <Button variant="secondary" size="sm" class="btn-sm self-start" onclick={() => (draft.songbooks = [...draft.songbooks, { name: '', entry: '' }])}>+ {t('add_songbook')}</Button>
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
              <Button variant="secondary" size="sm" class="btn-sm" onclick={addTopic}>+ {t('add_topic')}</Button>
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
        {#each draft.arrangements || [] as arr, idx}
          <div class="arr-row">
            <strong>{arr.name}</strong>
            <code>{arr.verse_order}</code>
            <Button variant="secondary" size="xs" class="btn-xs" onclick={() => (draft.verse_order = arr.verse_order)}>{t('apply')}</Button>
            <Button variant="danger" size="xs" class="btn-xs danger" title={t('delete')} onclick={() => removeArrangement(idx)}>×</Button>
          </div>
        {/each}
        <div class="row-2" style="margin-top: 8px;">
          <input class="ed-input" placeholder={t('arrangement_name')} bind:value={newArrName} />
          <input class="ed-input" placeholder={t('verse_order_placeholder')} bind:value={newArrOrder} />
        </div>
        <Button variant="secondary" size="sm" class="btn-sm" onclick={addArrangement}>+ {t('add_arrangement')}</Button>

      {:else if tab === 'audio'}
        <SongAudioTab {audio} {t} />
      {/if}
    </div>
    {#snippet footer()}
      <span class="ed-err">{error}</span>
      {#if draft.id != null}
        <div class="ed-export-btns">
          {#if onPrintChordSheet}
            <Button variant="secondary" size="sm" class="btn-sm" onclick={() => onPrintChordSheet(draft.id)}>
              {t('print_chord_sheet')}
            </Button>
          {/if}
          <a class="ed-export-link" href={api.songExportUrl(draft.id, 'openlyrics')} download>
            <Button variant="secondary" size="sm" class="btn-sm">OpenLyrics (.xml)</Button>
          </a>
          <a class="ed-export-link" href={api.songExportUrl(draft.id, 'chordpro')} download>
            <Button variant="secondary" size="sm" class="btn-sm">ChordPro (.cho)</Button>
          </a>
        </div>
      {/if}
      <div class="ed-btns">
        <Button variant="secondary" size="sm" class="btn-sm" onclick={requestClose}>{t('cancel')}</Button>
        <Button variant="primary" size="sm" class="btn-sm primary" disabled={saving} onclick={save} title="Ctrl/Cmd+S">
          {saving ? t('saving') : t(draft.id != null && draft.id === onScreen ? 'save_show' : 'save')}
        </Button>
      </div>
    {/snippet}
  </Dialog>
{/if}

<style>
  .ed-tabs {
    display: flex;
    gap: var(--sp-1);
    padding: var(--sp-1) var(--sp-3) 0;
    background: var(--bg);
    border-bottom: 1px solid var(--line);
  }
  .ed-tabs button {
    background: transparent;
    border: none;
    border-bottom: 2px solid transparent;
    padding: var(--sp-2) var(--sp-3);
    color: var(--text-2);
    font-size: var(--text-md);
    font-weight: 600;
  }
  .ed-tabs button.active {
    color: var(--text-1);
    border-bottom-color: var(--accent);
  }
  .ed-body {
    flex: 1;
    overflow-y: auto;
    padding: var(--sp-4);
    display: flex;
    flex-direction: column;
    gap: var(--sp-2);
  }
  .row-2 {
    display: grid;
    grid-template-columns: 1fr 1fr;
    gap: var(--sp-2);
  }
  .meta-grid {
    display: flex;
    flex-direction: column;
    gap: var(--sp-2);
  }
  .field {
    display: flex;
    flex-direction: column;
    gap: var(--sp-1);
    font-size: var(--text-md);
    color: var(--text-2);
  }
  .ed-input,
  .ed-select,
  .ed-textarea {
    background: var(--bg);
    border: 1px solid var(--line-strong);
    border-radius: var(--r-sm);
    padding: var(--sp-1) var(--sp-2);
    color: var(--text-1);
    font-size: var(--text-md);
  }
  .small-num {
    width: 52px;
  }
  .verses-list {
    display: flex;
    flex-direction: column;
    gap: var(--sp-2);
  }
  /* The buttons stay in sight over a long song. */
  .ed-body :global(.ow-format > .bar) {
    position: sticky;
    top: calc(-1 * var(--sp-4));
    z-index: 1;
    margin: 0 calc(-1 * var(--sp-4));
    padding: var(--sp-1) var(--sp-4);
    background: var(--surface-1);
  }
  .ed-order {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: var(--sp-1);
  }
  .ed-order-label {
    margin-right: var(--sp-1);
    font-size: var(--text-xs);
    color: var(--text-2);
  }
  .ed-order .ed-warn {
    margin-left: var(--sp-2);
  }
  .text-view {
    flex: 1;
    min-height: 180px;
    display: flex;
    gap: var(--sp-2);
  }
  .text-view textarea {
    flex: 1;
    min-width: 0;
    resize: none;
    font-family: inherit;
    font-size: var(--text-lg);
    line-height: var(--lh-lg);
  }
  /* What the text was read as; a press goes there. */
  .parts {
    display: flex;
    flex-direction: column;
    gap: var(--sp-1);
    width: 52px;
    overflow-y: auto;
  }
  .part {
    display: flex;
    padding: 0;
    border: 0;
    background: transparent;
  }
  .part :global(.ow-chip) {
    flex: 1;
    justify-content: center;
  }
  .verse-box {
    background: var(--bg);
    border: 1px solid var(--line);
    border-radius: var(--r-sm);
    padding: var(--sp-2);
    display: flex;
    flex-direction: column;
    gap: var(--sp-2);
  }
  .verse-head {
    display: flex;
    align-items: center;
    gap: var(--sp-2);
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
    gap: var(--sp-2);
  }
  .arr-row {
    display: flex;
    align-items: center;
    gap: var(--sp-2);
    padding: var(--sp-1) var(--sp-2);
    background: var(--bg);
    border: 1px solid var(--line);
    border-radius: var(--r-sm);
    font-size: var(--text-md);
  }
  .arr-row code {
    color: var(--accent-hover);
    margin-right: auto;
  }
  .hint {
    font-size: var(--text-md);
    color: var(--text-2);
    margin: 0;
  }
  .ed-err {
    margin-right: auto;
    font-size: var(--text-md);
    color: var(--live-text);
  }
  .ed-btns {
    display: flex;
    gap: var(--sp-2);
  }
  .ed-export-btns {
    display: flex;
    gap: var(--sp-2);
    align-items: center;
    margin-right: var(--sp-2);
  }
  .ed-export-link {
    text-decoration: none;
  }
  .pair-row {
    display: flex;
    gap: var(--sp-2);
    align-items: center;
  }
  .grow {
    flex: 1;
  }
  .entry-num {
    width: 80px;
  }
  .meta-grid :global(.self-start) {
    align-self: flex-start;
  }
  .chips {
    display: flex;
    flex-wrap: wrap;
    gap: var(--sp-1);
  }
  .chip {
    background: var(--surface-2);
    border: 1px solid var(--line-strong);
    border-radius: var(--r-lg);
    padding: var(--sp-1) var(--sp-1) var(--sp-1) var(--sp-3);
    color: var(--text-1);
    font-size: var(--text-md);
  }
  .chip-x {
    background: transparent;
    border: none;
    color: var(--text-2);
    padding: 0 var(--sp-1);
  }
  .ed-warn {
    color: var(--warn-text);
    font-size: var(--text-xs);
  }
</style>
