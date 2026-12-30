<script>
  // The console's optional Grid view of an item's slides (ProPresenter / FreeShow style): every
  // slide as a small 16:9 card, so the operator sees the whole song and clicks the one wanted.
  //
  // A card is the slide as the projector shows it, made small: the same text box, font and size
  // (lib/slideText.js) on a 1920x1080 stage that CSS scales down, so the lines break at the same
  // words. Built to stay cheap on an old laptop without a usable GPU: no SlideCanvas, video or blur
  // per card, only the rim of a text outline, and pictures are the server's small cached copies.
  // Clicks and keys call the same handlers the list uses.
  import { untrack } from 'svelte';
  import { mdiMusicNote, mdiPlay, mdiViewDashboardEditOutline, mdiWeb } from '@mdi/js';
  import Icon from './Icon.svelte';
  import { pictureUrl } from '../lib/api.js';
  import { sectionColor } from '../lib/chords.js';
  import { renderBalancedLines } from '../lib/balancedLines.js';
  import { renderOpenLpTags, stripOpenLpTags } from '../lib/formatTags.js';
  import { useConsole } from '../lib/console/console.svelte.js';
  import { footerBoxStyle, footerShown, mainBoxStyle } from '../lib/slideText.js';
  import { mediaLabel } from '../lib/items.js';
  import { soundOnly } from '../lib/player.js';
  import { CARD_PICTURE_WIDTH, cardBackground, cardPicture, cssColor, gridColumns, gridMove } from '../lib/slideGrid.js';
  import { capsForItem } from '../lib/caps.js';
  import { inTurn, pictures } from '../lib/pictures.js';

  let {
    /** Show layout: a strip in the colour of the slide's section under each picture. */
    strip = false,
    item = null,
    index = 0,
    theme = null,
    size = 'm',
    live = false,
    hint = '',
    /** Arrow keys move the selection through the grid (Preview). Off for Live, where the
        arrows keep their configured meaning (next / previous slide) like a presentation clicker. */
    navigate = false,
    onselect = () => {},
    /** Double-click / Enter (Preview: send that slide live). */
    onactivate = null,
    /** Right-click on a card: (event, slide, index). */
    oncardmenu = null,
    /** Team notes, slide index -> note (lib/slideNotes.js); shown under the card. */
    notes = null,
    emptyText = '',
    /** Show layout: follow the selected card by bringing it a third of the way down the
        scrolling area when it nears an edge, so the slides after it stay in sight. */
    comfortable = false,
    /** Show layout: the grid is one block of a longer page and doesn't scroll by itself. An
        `index` of -1 then means no card of this item is selected (another item is live). */
    flow = false,
    /** (index) => true for slides that have a layout (items placed on them): a small mark. */
    marked = null,
    markHint = '',
    /** The words in the console's own letters, as large as can be read from a step away, on a plain
        card that grows with them; not the slide's picture. */
    large = false
  } = $props();
  const { t, server } = useConsole();
  const customFormatTags = $derived(server.customFormatTags);
  const balance = $derived(server.settings?.balance_lines ?? false);

  let gridEl = $state(null);

  const words = (text) => (balance ? renderBalancedLines(text, customFormatTags) : renderOpenLpTags(text, customFormatTags));

  // Cards are rebuilt only for slides that changed. The console keeps unchanged parts of the
  // server's state as the same objects (keepEqual in lib/showLayout.js), so a Live step or any
  // other state update hands this grid the same slide objects: their cards are reused, and when
  // none changed the very same list is returned, so Svelte doesn't touch the cards at all. With
  // the whole service in the Show layout (~250 cards) this is what keeps a Live step cheap.
  let lastCards = [];
  let lastFor = null;
  let cards = $derived.by(() => {
    const slides = item?.slides ?? [];
    // One card without words of its own: a video, or a web page (never loaded for a card).
    const media = item?.kind === 'media' ? (soundOnly(item) ? mdiMusicNote : mdiPlay) : item?.kind === 'web' ? mdiWeb : null;
    // Cards are kept per item: another item gets new cards (a reused card would show the last
    // item's picture until the new one loads), the same item keeps them across state updates.
    const itemKey = item?.id ?? '';
    const mediaName = media ? (item.media_path && mediaLabel(item.media_path, item.title)) || item.title : '';
    const sameItem = lastFor && lastFor.itemKey === itemKey && lastFor.tags === customFormatTags && lastFor.balance === balance && lastFor.media === media && lastFor.mediaName === mediaName;
    const prev = sameItem ? lastCards : [];
    // Another item (or none) always gives new cards, even an empty list.
    let changed = !sameItem || prev.length !== slides.length;
    const out = slides.map((sl, idx) => {
      const num = slides.length < 2 || sl.tag === String(idx + 1) ? '' : String(idx + 1);
      const old = prev[idx];
      if (old && old.sl === sl && old.num === num) return old;
      changed = true;
      const text = media || sl.image ? '' : stripOpenLpTags(sl.text, customFormatTags);
      return {
        key: `${itemKey}|${idx}`,
        sl,
        picture: sl.image ? pictureUrl(sl.image, CARD_PICTURE_WIDTH) : null,
        media,
        text,
        html: text ? words(sl.text) : '',
        second: text && sl.second_text != null ? words(sl.second_text) : null,
        footer: text ? sl.footer : null,
        // Under a card with words: how they begin, in the console's own letters.
        name: media ? mediaName : sl.image ? sl.text : (text.split('\n').find((l) => l.trim()) ?? '').trim(),
        color: sectionColor(sl.section_type),
        num
      };
    });
    lastFor = { itemKey, tags: customFormatTags, balance, media, mediaName };
    if (!changed) return lastCards;
    lastCards = out;
    return out;
  });

  // The theme's picture waits its turn (lib/pictures.js): the colour until it is here.
  let backdrop = $derived(cardPicture(theme));
  let loadedBackdrop = $state('');
  $effect(() => {
    const url = backdrop;
    if (!url) return;
    return pictures.want(url, (ok) => ok && (loadedBackdrop = url), {});
  });

  // One background for all text cards of the item, set once on the grid (not per card).
  let gridStyle = $derived.by(() => {
    const pictures = cards.some((c) => c.picture);
    const bg = pictures && !theme ? cssColor(server.settings?.image_background_color) : cardBackground(theme, loadedBackdrop === backdrop);
    return `--sg-bg: ${bg};`;
  });
  let mainBox = $derived(mainBoxStyle(theme, { caps: capsForItem(server.allCaps, item), light: true }));
  let footerBox = $derived(footerBoxStyle(theme, { light: true }));

  // Keep the selected (Live: the live) card in sight, and keep keyboard focus on it when the
  // operator is working in the grid, wherever the change came from (keys, clicker, phone).
  // Only when the slide or the item really changes: every state update from the server brings
  // new objects, and those must not pull the grid back while the operator scrolls through it.
  let selectedKey = $derived(`${item?.id ?? ''}|${cards.length}|${index}`);
  $effect(() => {
    void selectedKey;
    untrack(() => {
      // Show layout: Live left this item while one of its cards had the focus (it was clicked,
      // then a clicker or the phone moved on). Drop that focus, or Enter / Space would press the
      // old card and pull Live back to it.
      if (flow && index < 0 && gridEl?.contains(document.activeElement)) document.activeElement.blur();
      const el = gridEl?.children?.[index];
      if (!el || !el.classList.contains('sg-card')) return;
      if (gridEl.contains(document.activeElement) && document.activeElement !== el) el.focus({ preventScroll: true });
      if (comfortable && followComfortably(el)) return;
      el.scrollIntoView({ block: 'nearest' });
    });
  });

  // The scrolling area found last time: looking it up walks the ancestors with
  // getComputedStyle, which is not free on every Live step.
  let scrollBox = null;
  function scrollParent(el) {
    if (scrollBox?.isConnected && scrollBox.contains(el) && scrollBox.scrollHeight > scrollBox.clientHeight) return scrollBox;
    scrollBox = null;
    for (let p = el.parentElement; p; p = p.parentElement) {
      const o = getComputedStyle(p).overflowY;
      if ((o === 'auto' || o === 'scroll') && p.scrollHeight > p.clientHeight) return (scrollBox = p);
    }
    return null;
  }
  /** Scroll only when the card is outside the comfortable band (10%–80% of the view). */
  function followComfortably(el) {
    const sp = scrollParent(el);
    if (!sp) return false;
    const box = sp.getBoundingClientRect();
    const r = el.getBoundingClientRect();
    const h = box.height;
    if (r.top < box.top + h * 0.1 || r.bottom > box.top + h * 0.8) {
      const delta = r.top - box.top - h * 0.3;
      // A short move glides; a jump further than a screen (another item went live) is instant.
      sp.scrollTo({ top: Math.max(0, sp.scrollTop + delta), behavior: Math.abs(delta) > h ? 'auto' : 'smooth' });
    }
    return true;
  }

  function activate(idx) {
    if (!onactivate) return;
    onactivate(idx);
    // Like OpenLP after "go live": the keys drive Live again, not this grid.
    if (gridEl?.contains(document.activeElement)) document.activeElement.blur();
  }

  const NAV_KEYS = new Set(['ArrowLeft', 'ArrowRight', 'ArrowUp', 'ArrowDown', 'Home', 'End']);

  function onkeydown(e) {
    const card = e.target?.closest?.('.sg-card');
    if (!card) return;
    const idx = Number(card.dataset.idx);
    const mods = e.ctrlKey || e.metaKey || e.altKey || e.shiftKey;
    if (e.key === 'Enter' && onactivate && !mods) {
      e.preventDefault();
      e.stopPropagation();
      activate(idx);
      return;
    }
    // Space presses the focused card (selects it) like any button, and in the Preview grid it
    // belongs to the grid like the arrows: it never steps Live there. In Live it stays the
    // next-slide key (the console's handler takes it).
    if (navigate && !mods && (e.key === ' ' || e.code === 'Space')) {
      e.stopPropagation();
      return;
    }
    if (!navigate || mods || !NAV_KEYS.has(e.key)) return;
    // These keys belong to the grid here, even at its edges: they never reach Live.
    e.preventDefault();
    e.stopPropagation();
    const next = gridMove(idx, e.key, gridColumns(gridEl), cards.length);
    if (next == null) return;
    gridEl.children[next]?.focus();
    onselect(next);
  }
</script>

{#if cards.length}
  <!-- svelte-ignore a11y_no_noninteractive_element_interactions -->
  <div
    class="sg size-{size}"
    class:live
    class:flow
    class:large
    role="group"
    aria-label={t(live ? 'slides_live_grid' : 'slides_preview_grid')}
    style={gridStyle}
    bind:this={gridEl}
    {onkeydown}
  >
    {#each cards as c, idx (c.key)}
      <button
        type="button"
        class="sg-card"
        class:selected={index === idx}
        aria-current={index === idx ? 'true' : undefined}
        tabindex={index === idx || (index < 0 && idx === 0) ? 0 : -1}
        data-idx={idx}
        title={hint}
        onclick={() => onselect(idx)}
        ondblclick={() => activate(idx)}
        oncontextmenu={oncardmenu ? (e) => oncardmenu(e, c.sl, idx) : undefined}
      >
        <span class="sg-face" class:pic={c.picture} class:media={c.media}>
          {#if c.picture}
            <img {@attach inTurn(c.picture)} alt="" decoding="async" draggable="false" />
          {:else if c.media}
            <Icon path={c.media} size={24} />
          {:else if large}
            <span class="sg-words">{c.text}{#if c.sl.second_text}<span class="sg-second">{stripOpenLpTags(c.sl.second_text, customFormatTags)}</span>{/if}</span>
          {:else}
            <span class="sg-stage">
              <span class="sg-text" class:balanced={balance} style={mainBox}>
                {#if c.second != null}
                  <span class="sg-dual"><span>{@html c.html}</span><span>{@html c.second}</span></span>
                {:else}
                  <span class="sg-lines">{@html c.html}</span>
                {/if}
              </span>
              {#if footerShown(theme, c.footer)}<span class="sg-text" style={footerBox}>{c.footer}</span>{/if}
            </span>
          {/if}
        </span>
        {#if strip}<span class="sg-strip" style="background: {c.color};"></span>{/if}
        <span class="sg-cap">
          <span class="sg-chip" style="--chip: {c.color};">{c.sl.tag}</span>
          {#if c.name && !(large && c.text)}<span class="sg-name">{c.name}</span>{/if}
          {#if c.num}<span class="sg-num">{c.num}</span>{/if}
          {#if marked?.(idx)}<span class="sg-mark" title={markHint}><Icon path={mdiViewDashboardEditOutline} size={16} /></span>{/if}
        </span>
        {#if notes?.[idx]}<span class="sg-note" title={notes[idx]}>{notes[idx]}</span>{/if}
      </button>
    {/each}
  </div>
{:else}
  <div class="sg-empty">{emptyText}</div>
{/if}

<style>
  .sg-mark {
    display: inline-flex;
    flex-shrink: 0;
    color: var(--accent-hover);
  }
  /* Narrowest card per size. On a 1280x800 laptop the Preview and Live panels are ~300 px
     wide: 3 / 2 / 1 cards per row; at 1440 px wide, 3 / 2 / 2. */
  .sg {
    --sg-min: 136px;
    flex: 1 1 0;
    min-height: 0;
    overflow-y: auto;
    display: grid;
    grid-template-columns: repeat(auto-fill, minmax(var(--sg-min), 1fr));
    align-content: start;
    gap: var(--sp-2);
    padding: var(--sp-2);
    background: var(--bg);
  }
  /* Show layout: one block of the page; the page scrolls, not the grid. */
  .sg.flow {
    flex: none;
    overflow: visible;
    background: transparent;
  }
  .sg.size-s {
    --sg-min: 92px;
  }
  .sg.size-l {
    --sg-min: 180px;
  }

  .sg-card {
    display: flex;
    flex-direction: column;
    gap: var(--sp-1);
    min-width: 0;
    padding: var(--sp-1);
    background: var(--surface-1);
    border: 1px solid var(--line-strong);
    border-radius: var(--r-sm);
    color: var(--text-1);
    text-align: left;
    /* A change inside one card (the selection moving) never re-lays-out the others.
       Deliberately NOT content-visibility: auto. Measured with the CPU throttled 6x, it made
       every scroll and every Live step re-lay-out the cards coming into view (scrolling a
       30-slide song cost ~370 ms of main-thread time instead of ~30 ms, a Live step ~47 ms
       instead of ~27 ms) and saved nothing worth having when an item loads, even at 200
       slides. The cards are cheap enough to all be laid out once. */
    contain: layout paint style;
  }
  .sg-card:hover {
    background: var(--surface-2);
    border-color: var(--text-3);
  }
  .sg-card.selected {
    background: var(--accent-tint);
    border-color: var(--accent);
    box-shadow: 0 0 0 1px var(--accent);
  }
  .live .sg-card.selected {
    background: var(--live-tint);
    border-color: var(--live);
    box-shadow: 0 0 0 1px var(--live);
  }
  .sg-card:focus-visible {
    outline: 2px solid var(--text-1);
    outline-offset: 2px;
  }

  .sg-face {
    container-type: inline-size;
    position: relative;
    display: flex;
    align-items: center;
    justify-content: center;
    aspect-ratio: 16 / 9;
    width: 100%;
    overflow: hidden;
    background: var(--sg-bg);
  }
  .sg-face.media {
    background: #000;
    color: var(--text-2);
  }
  /* Large text: the card is as high as its words, a row as high as its longest; wider than a slide's
     picture, so that few lines wrap. */
  .sg.large {
    --sg-min: calc(180px * var(--ui-scale));
  }
  .sg.large.size-s {
    --sg-min: calc(136px * var(--ui-scale));
  }
  .sg.large.size-l {
    --sg-min: calc(260px * var(--ui-scale));
  }
  .large .sg-face:not(.pic, .media) {
    flex: 1;
    aspect-ratio: auto;
    min-height: 72px;
    align-items: flex-start;
    justify-content: flex-start;
    container-type: normal;
    background: var(--bg);
  }
  .sg-words {
    padding: var(--sp-1) var(--sp-2);
    font-size: var(--text-lg);
    font-weight: 400;
    line-height: var(--lh-lg);
    white-space: pre-line;
    overflow-wrap: anywhere;
    color: var(--text-1);
  }
  .sg-second {
    display: block;
    margin-top: var(--sp-2);
    color: var(--text-2);
  }
  .sg-face img {
    width: 100%;
    height: 100%;
    object-fit: contain;
    display: block;
  }
  /* The projector's 1920x1080, as wide as the card (tan(atan2()) is one length over another). */
  .sg-stage {
    position: absolute;
    left: 0;
    top: 0;
    width: 1920px;
    height: 1080px;
    transform: scale(tan(atan2(100cqw, 1920px)));
    transform-origin: 0 0;
  }
  .sg-text {
    position: absolute;
    display: flex;
    flex-direction: column;
    overflow: hidden;
    overflow-wrap: break-word;
  }
  .sg-lines {
    display: block;
  }
  .sg-dual {
    display: grid;
    grid-template-columns: 1fr 1fr;
    gap: 40px;
  }
  .sg-text.balanced :global(.ow-line) {
    text-wrap: balance;
  }
  .sg-text :global(sup) {
    position: relative;
    top: -0.45em;
    font-size: 0.75em;
    line-height: 0;
    vertical-align: baseline;
  }

  /* The section's colour right under the picture: the chorus is found without reading. */
  .sg-strip {
    flex-shrink: 0;
    height: 4px;
    margin-top: calc(-1 * var(--sp-1));
    border-radius: 0 0 var(--r-sm) var(--r-sm);
  }
  .sg-cap {
    display: flex;
    align-items: center;
    gap: var(--sp-1);
    min-width: 0;
    min-height: 20px;
    font-size: var(--text-xs);
    color: var(--text-2);
  }
  .sg-chip {
    flex-shrink: 0;
    font-size: var(--text-xs);
    font-weight: 600;
    line-height: max(20px, var(--lh-xs));
    padding: 0 var(--sp-2);
    border-radius: var(--r-sm);
    color: var(--chip);
    background: color-mix(in srgb, var(--chip) 16%, transparent);
  }
  .sg-name {
    flex: 1;
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .sg-num {
    margin-left: auto;
    font-variant-numeric: tabular-nums;
  }
  .sg-card.selected .sg-cap {
    color: var(--text-1);
  }

  /* Team note (operator / band only): one line, the whole note in the tooltip. */
  .sg-note {
    display: block;
    min-width: 0;
    padding: 0 var(--sp-1);
    font-size: var(--text-xs);
    font-weight: 600;
    line-height: var(--lh-xs);
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
    color: var(--warn-text);
    background: var(--warn-tint);
    border: 1px solid var(--warn-line);
    border-radius: var(--r-sm);
  }
  .sg-empty {
    flex: 1;
    padding: var(--sp-4);
    text-align: center;
    color: var(--text-2);
    font-size: var(--text-md);
  }
</style>
