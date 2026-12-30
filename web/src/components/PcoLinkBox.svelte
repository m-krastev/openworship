<script>
  // The link of one Planning Center song to a library song, in the Planning Center panel's
  // details: linked (Change / Unlink), broken, suggestions (Link), or a picker that searches
  // the song library.
  import { api } from '../lib/api.js';
  import { linkState, songLabel, pickerQuery } from '../lib/pcoLinks.js';
  import Icon from './Icon.svelte';
  import { mdiLink, mdiLinkOff, mdiLinkPlus, mdiMagnify } from '@mdi/js';

  let { t, song, disabled = false, onlink = () => {}, onunlink = () => {} } = $props();

  let picking = $state(false);
  let query = $state('');
  let results = $state([]);
  let resultsFor = null; // the query `results` are for
  let searching = $state(false);
  let pickerSeq = 0;
  let timer = null;
  let inputEl = $state(null);
  let boxEl = $state(null);

  let st = $derived(linkState(song));
  let suggestions = $derived((song?.suggestions || []).filter((c) => c.song_id !== song?.link?.song_id || song?.link?.broken));

  // A different Planning Center song: close the picker.
  let forId = '';
  $effect(() => {
    if (song?.id !== forId) {
      forId = song?.id || '';
      closePicker();
      results = [];
      resultsFor = null;
    }
  });

  function why(c) {
    return (c.reasons || [])
      .map((r) => {
        const key = `pcol_why_${r}`;
        const s = t(key);
        return s === key ? '' : s;
      })
      .filter(Boolean)
      .join(', ');
  }

  function openPicker() {
    picking = true;
    query = pickerQuery(song?.title || '');
    search();
    setTimeout(() => inputEl?.focus(), 0);
  }

  function onInput() {
    clearTimeout(timer);
    timer = setTimeout(search, 220);
  }

  async function search() {
    clearTimeout(timer);
    const my = ++pickerSeq;
    const q = query.trim();
    searching = true;
    let list = [];
    try {
      // A number alone is a songbook entry ("79" -> Песни 79, Песнарка 79).
      const mode = /^\d{1,4}$/.test(q) ? 'songbook' : 'all';
      list = await api.searchSongs(q, 20, mode);
    } catch {
      list = [];
    }
    if (my !== pickerSeq) return false;
    results = list;
    resultsFor = q;
    searching = false;
    return true;
  }

  // Enter links the first result of what is typed now: while the search for it is still to run
  // (the 220 ms pause) or on its way, it waits for that search, never using the last query's list.
  async function pickFirst() {
    const q = query.trim();
    if (resultsFor !== q && !(await search())) return;
    if (picking && query.trim() === q && results[0]) pick(results[0].id);
  }

  function closePicker() {
    picking = false;
    clearTimeout(timer);
    pickerSeq++;
    searching = false;
  }

  function pick(songId) {
    closePicker();
    onlink(songId);
  }

  // Escape closes the picker from anywhere in it (the search field or a result row).
  function pickerKey(e) {
    if (e.key !== 'Escape') return;
    e.preventDefault();
    e.stopPropagation();
    const wasInside = boxEl?.contains(document.activeElement);
    closePicker();
    // Keep the keyboard here: back on the button that opened the picker.
    if (wasInside) setTimeout(() => boxEl?.querySelector('.acts .opener')?.focus(), 0);
  }

  function inputKey(e) {
    if (e.key !== 'Enter') return;
    e.preventDefault();
    e.stopPropagation();
    pickFirst();
  }
</script>

<div class="linkbox" bind:this={boxEl}>
  {#if st === 'linked'}
    <div class="state linked" title={t('pcol_linked_hint')}>
      <Icon path={mdiLink} size={16} />
      <span class="what">{t('pcol_linked_to')} <strong>{songLabel(song.link)}</strong></span>
    </div>
    <div class="acts">
      <button class="btn small opener" {disabled} onclick={openPicker}>{t('pcol_change')}</button>
      <button class="btn small subtle" {disabled} onclick={onunlink}>{t('pcol_unlink')}</button>
    </div>
  {:else}
    {#if st === 'broken'}
      <div class="state broken">
        <Icon path={mdiLinkOff} size={16} />
        <span class="what">{t('pcol_broken').replace('{title}', song.link.title)}</span>
      </div>
    {/if}
    {#each suggestions.slice(0, 3) as c, i (c.song_id)}
      <div class="sugg" class:first={i === 0}>
        {#if i === 0}<Icon path={mdiLinkPlus} size={16} />{:else}<span class="ind"></span>{/if}
        <span class="what">
          {i === 0 ? t(c.strong ? 'pcol_suggested' : 'pcol_possible') : t('pcol_or')}
          <strong>{songLabel(c)}</strong>
          {#if why(c)}<span class="why">· {why(c)}</span>{/if}
        </span>
        <button class="btn small" {disabled} onclick={() => onlink(c.song_id)}>{t('pcol_link')}</button>
      </div>
    {/each}
    {#if st === 'none'}<div class="muted">{t('pcol_not_linked')}</div>{/if}
    <div class="acts">
      {#if st === 'broken'}<button class="btn small subtle" {disabled} onclick={onunlink}>{t('pcol_unlink')}</button>{/if}
      <button class="btn small opener" {disabled} onclick={openPicker}>{t('pcol_link_pick')}</button>
    </div>
  {/if}

  {#if picking}
    <!-- svelte-ignore a11y_no_static_element_interactions -->
    <div class="picker" onkeydown={pickerKey}>
      <div class="pick-search">
        <Icon path={mdiMagnify} size={16} />
        <input
          class="input"
          type="search"
          bind:this={inputEl}
          bind:value={query}
          placeholder={t('pcol_pick_placeholder')}
          oninput={onInput}
          onkeydown={inputKey}
        />
        <button class="btn small subtle" onclick={closePicker}>{t('pcol_cancel')}</button>
      </div>
      <div class="pick-list">
        {#if searching && results.length === 0}
          <div class="muted pad">{t('pco_searching')}</div>
        {:else if results.length === 0}
          <div class="muted pad">{t('pcol_pick_none')}</div>
        {/if}
        {#each results as r (r.id)}
          <button class="pick-row" class:current={r.id === song?.link?.song_id} {disabled} onclick={() => pick(r.id)}>
            <span class="pt">{r.title}</span>
            {#if r.songbooks}<span class="pb">{r.songbooks.replaceAll(' #', ' ')}</span>{/if}
          </button>
        {/each}
      </div>
    </div>
  {/if}
</div>

<style>
  .linkbox {
    display: flex;
    flex-direction: column;
    gap: var(--sp-1);
  }
  .state,
  .sugg {
    display: flex;
    align-items: center;
    gap: var(--sp-2);
    padding: var(--sp-1) var(--sp-2);
    border: 1px solid var(--line-strong);
    border-radius: var(--r-sm);
    background: var(--surface-3);
  }
  .state.linked {
    border-color: var(--ok-line);
    background: var(--ok-tint);
    color: var(--text-1);
  }
  .state.linked :global(svg) {
    color: var(--ok);
    flex-shrink: 0;
  }
  .state.broken {
    border-color: var(--warn-line);
    background: var(--warn-tint);
  }
  .state.broken :global(svg) {
    color: var(--warn);
    flex-shrink: 0;
  }
  .sugg:not(.first) {
    background: transparent;
  }
  .sugg :global(svg) {
    color: var(--accent-hover);
    flex-shrink: 0;
  }
  .ind {
    width: 14px;
    flex-shrink: 0;
  }
  .what {
    flex: 1;
    min-width: 0;
    overflow-wrap: anywhere;
  }
  .why {
    color: var(--text-2);
    font-size: var(--text-xs);
  }
  .acts {
    display: flex;
    gap: var(--sp-2);
    flex-wrap: wrap;
  }
  .muted {
    color: var(--text-2);
  }
  .pad {
    padding: var(--sp-1) var(--sp-2);
  }
  .btn {
    background: var(--surface-3);
    border: 1px solid var(--line-strong);
    padding: var(--sp-1) var(--sp-3);
    border-radius: var(--r-sm);
    font-size: var(--text-md);
    font-weight: 600;
    flex-shrink: 0;
  }
  .btn.small {
    padding: var(--sp-1) var(--sp-2);
    font-size: var(--text-xs);
  }
  .btn:hover:not(:disabled) {
    background: var(--surface-3);
    border-color: var(--line-strong);
  }
  .btn:disabled {
    opacity: 0.45;
    cursor: not-allowed;
  }
  .btn.subtle {
    color: var(--text-2);
  }
  .picker {
    border: 1px solid var(--line-strong);
    border-radius: var(--r-sm);
    overflow: hidden;
  }
  .pick-search {
    display: flex;
    align-items: center;
    gap: var(--sp-2);
    padding: var(--sp-1) var(--sp-2);
    background: var(--surface-3);
    border-bottom: 1px solid var(--line);
    color: var(--text-2);
  }
  .input {
    flex: 1;
    min-width: 0;
    background: var(--bg);
    border: 1px solid var(--line-strong);
    border-radius: var(--r-sm);
    padding: var(--sp-1) var(--sp-2);
    font-size: var(--text-md);
    outline: none;
    color: var(--text-1);
  }
  .input:focus {
    border-color: var(--accent);
  }
  .pick-list {
    max-height: 160px;
    overflow-y: auto;
  }
  .pick-row {
    display: flex;
    width: 100%;
    gap: var(--sp-2);
    align-items: baseline;
    background: transparent;
    border: none;
    border-bottom: 1px solid var(--line);
    padding: var(--sp-1) var(--sp-2);
    text-align: left;
    font-size: var(--text-md);
    color: var(--text-1);
  }
  .pick-row:hover:not(:disabled) {
    background: var(--hover);
  }
  .pick-row.current {
    background: var(--ok-tint);
  }
  .pt {
    flex: 1;
    min-width: 0;
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }
  .pb {
    color: var(--text-2);
    font-size: var(--text-xs);
    white-space: nowrap;
  }
</style>
