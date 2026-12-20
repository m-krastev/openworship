<script>
  import { api } from '../lib/api.js';

  let {
    open = false,
    songId = null, // null = create new song
    themes = [],
    onClose = () => {},
    onSaved = () => {}
  } = $props();

  let tab = $state('lyrics'); // lyrics | meta | arrangements
  let draft = $state(null);
  let authorsText = $state('');
  let saving = $state(false);
  let error = $state('');

  let newArrName = $state('');
  let newArrOrder = $state('');

  $effect(() => {
    if (open) {
      tab = 'lyrics';
      error = '';
      loadDraft();
    }
  });

  async function loadDraft() {
    if (songId != null) {
      try {
        const data = await api.getEditableSong(songId);
        draft = data;
        authorsText = (data.authors || []).join(', ');
      } catch (e) {
        error = e.message;
      }
    } else {
      draft = {
        id: null,
        title: '',
        alternate_title: '',
        authors: [],
        verse_order: '',
        copyright: '',
        ccli_number: '',
        theme_name: '',
        comments: '',
        verses: [{ verse_type: 'v', label: '1', raw_text: '' }],
        arrangements: []
      };
      authorsText = '';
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

  async function save() {
    if (!draft || !draft.title.trim()) {
      error = 'Въведи заглавие на песента.';
      return;
    }
    saving = true;
    error = '';
    try {
      const payload = {
        ...draft,
        authors: authorsText
          .split(',')
          .map((s) => s.trim())
          .filter(Boolean)
      };
      const res =
        payload.id != null
          ? await api.updateSong(payload.id, payload)
          : await api.createSong(payload);
      onSaved(res);
      onClose();
    } catch (e) {
      error = e.message;
    } finally {
      saving = false;
    }
  }
</script>

{#if open && draft}
  <!-- svelte-ignore a11y_click_events_have_key_events a11y_no_static_element_interactions -->
  <div class="ed-backdrop" onclick={onClose}>
    <div class="ed-window" onclick={(e) => e.stopPropagation()}>
      <header class="ed-header">
        <strong>{draft.id != null ? `Edit Song — ${draft.title}` : 'New Song'}</strong>
        <button class="ed-close" onclick={onClose}>×</button>
      </header>

      <div class="ed-tabs">
        <button class:active={tab === 'lyrics'} onclick={() => (tab = 'lyrics')}>Title &amp; Lyrics</button>
        <button class:active={tab === 'meta'} onclick={() => (tab = 'meta')}>Authors, Theme &amp; CCLI</button>
        <button class:active={tab === 'arrangements'} onclick={() => (tab = 'arrangements')}>Arrangements ({draft.arrangements?.length || 0})</button>
      </div>

      <div class="ed-body">
        {#if tab === 'lyrics'}
          <div class="row-2">
            <label class="field">
              <span>Title</span>
              <input class="ed-input" bind:value={draft.title} placeholder="Song title" />
            </label>
            <label class="field">
              <span>Verse Order (e.g. v1 c1 v2 c1)</span>
              <input class="ed-input" bind:value={draft.verse_order} placeholder="blank = sequential" />
            </label>
          </div>

          <div class="verses-list">
            {#each draft.verses as v, idx}
              <div class="verse-box">
                <div class="verse-head">
                  <select class="ed-select" bind:value={v.verse_type}>
                    <option value="v">Verse (V)</option>
                    <option value="c">Chorus (C)</option>
                    <option value="b">Bridge (B)</option>
                    <option value="p">Pre-Chorus (P)</option>
                    <option value="i">Intro (I)</option>
                    <option value="e">Ending (E)</option>
                    <option value="o">Other (O)</option>
                  </select>
                  <input class="ed-input small-num" bind:value={v.label} />
                  <span class="hint-key">{v.verse_type}{v.label}</span>
                  <div class="spacer"></div>
                  <button class="btn-xs" onclick={() => moveVerse(idx, -1)} disabled={idx === 0}>↑</button>
                  <button class="btn-xs" onclick={() => moveVerse(idx, 1)} disabled={idx === draft.verses.length - 1}>↓</button>
                  <button class="btn-xs danger" onclick={() => removeVerse(idx)} disabled={draft.verses.length <= 1}>×</button>
                </div>
                <textarea class="ed-textarea" rows="4" bind:value={v.raw_text} placeholder="Lyrics (supports [G] chords and {'{y}'}...{'{/y}'} OpenLP tags)"></textarea>
              </div>
            {/each}
          </div>

          <div class="add-row">
            <button class="btn-sm" onclick={() => addVerse('v')}>+ Verse</button>
            <button class="btn-sm" onclick={() => addVerse('c')}>+ Chorus</button>
            <button class="btn-sm" onclick={() => addVerse('b')}>+ Bridge</button>
          </div>

        {:else if tab === 'meta'}
          <div class="meta-grid">
            <label class="field">
              <span>Alternate Title</span>
              <input class="ed-input" bind:value={draft.alternate_title} />
            </label>
            <label class="field">
              <span>Authors (comma-separated)</span>
              <input class="ed-input" bind:value={authorsText} placeholder="Author 1, Author 2" />
            </label>
            <label class="field">
              <span>Theme (from Data/themes/)</span>
              <select class="ed-input" bind:value={draft.theme_name}>
                <option value="">Default Theme</option>
                {#each themes as t}
                  <option value={t.name}>{t.name}</option>
                {/each}
              </select>
            </label>
            <label class="field">
              <span>CCLI Number</span>
              <input class="ed-input" bind:value={draft.ccli_number} />
            </label>
            <label class="field">
              <span>Copyright</span>
              <input class="ed-input" bind:value={draft.copyright} />
            </label>
            <label class="field">
              <span>Comments</span>
              <textarea class="ed-textarea" rows="3" bind:value={draft.comments}></textarea>
            </label>
          </div>

        {:else if tab === 'arrangements'}
          <p class="hint">
            Save named arrangements (e.g. "Default", "Short Sunday", "Acoustic") without duplicating the song in the database.
          </p>
          {#each draft.arrangements || [] as arr, idx}
            <div class="arr-row">
              <strong>{arr.name}</strong>
              <code>{arr.verse_order}</code>
              <button class="btn-xs" onclick={() => (draft.verse_order = arr.verse_order)}>Apply</button>
              <button class="btn-xs danger" onclick={() => removeArrangement(idx)}>×</button>
            </div>
          {/each}
          <div class="row-2" style="margin-top: 8px;">
            <input class="ed-input" placeholder="Name (e.g. Short)" bind:value={newArrName} />
            <input class="ed-input" placeholder="Order (e.g. v1 c1 v2 c1)" bind:value={newArrOrder} />
          </div>
          <button class="btn-sm" onclick={addArrangement}>+ Add Arrangement</button>
        {/if}
      </div>

      <footer class="ed-footer">
        <span class="ed-err">{error}</span>
        <div class="ed-btns">
          <button class="btn-sm" onclick={onClose}>Cancel</button>
          <button class="btn-sm primary" disabled={saving} onclick={save}>
            {saving ? 'Saving…' : 'Save'}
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
    background: #141923;
    border: 1px solid #2b364d;
    border-radius: 8px;
    display: flex;
    flex-direction: column;
    overflow: hidden;
  }
  .ed-header {
    display: flex;
    justify-content: space-between;
    align-items: center;
    padding: 10px 14px;
    background: #1b2230;
    border-bottom: 1px solid #2b364d;
  }
  .ed-close {
    background: transparent;
    border: none;
    color: #94a3b8;
    font-size: 1.2rem;
  }
  .ed-tabs {
    display: flex;
    gap: 4px;
    padding: 6px 12px 0;
    background: #10141d;
    border-bottom: 1px solid #263044;
  }
  .ed-tabs button {
    background: transparent;
    border: none;
    border-bottom: 2px solid transparent;
    padding: 7px 12px;
    color: #94a3b8;
    font-size: 0.83rem;
    font-weight: 600;
  }
  .ed-tabs button.active {
    color: #fff;
    border-bottom-color: #3b82f6;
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
    font-size: 0.8rem;
    color: #94a3b8;
  }
  .ed-input,
  .ed-select,
  .ed-textarea {
    background: #0b0e14;
    border: 1px solid #2b364d;
    border-radius: 5px;
    padding: 6px 8px;
    color: #fff;
    font-size: 0.85rem;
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
    background: #0e121a;
    border: 1px solid #263044;
    border-radius: 6px;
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
    font-size: 0.76rem;
    color: #93c5fd;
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
    background: #0e121a;
    border: 1px solid #263044;
    border-radius: 6px;
    font-size: 0.84rem;
  }
  .arr-row code {
    color: #93c5fd;
    margin-right: auto;
  }
  .hint {
    font-size: 0.8rem;
    color: #94a3b8;
    margin: 0;
  }
  .ed-footer {
    display: flex;
    justify-content: space-between;
    align-items: center;
    padding: 10px 14px;
    background: #1b2230;
    border-top: 1px solid #2b364d;
  }
  .ed-err {
    font-size: 0.8rem;
    color: #f87171;
  }
  .ed-btns {
    display: flex;
    gap: 6px;
  }
  .btn-sm,
  .btn-xs {
    background: #232c40;
    border: 1px solid #334155;
    border-radius: 5px;
    color: #e2e8f0;
    font-weight: 600;
  }
  .btn-sm {
    padding: 5px 12px;
    font-size: 0.82rem;
  }
  .btn-xs {
    padding: 2px 7px;
    font-size: 0.78rem;
  }
  .btn-sm.primary {
    background: #2563eb;
    border-color: #2563eb;
    color: #fff;
  }
  .btn-xs.danger:hover {
    background: #dc2626;
    border-color: #dc2626;
  }
</style>
