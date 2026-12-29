import { untrack } from 'svelte';
import { api } from '../api.js';
import { itemThemeName, keepEqual, liveServiceIndex, liveSlideIn, loadSplit, showClick, whatNext } from '../showLayout.js';
import { GRID_SIZES, loadSlidePref, saveSlidePref } from '../slideGrid.js';

/** The Show layout: the service as one scrolling grid, what comes next, and the preview area. */
export class Show {
  // Show: the preview area under the service slides (opens when something is picked here).
  previewOpen = $state(false);

  closePreview = () => {
    this.previewOpen = false;
    // Focus left inside the closed area would leave the keys nowhere useful.
    if (document.activeElement === document.body || !document.activeElement?.isConnected) return;
    if (document.activeElement.closest?.('.show-preview')) document.activeElement.blur();
  };

  cardSize = $state(loadSlidePref('show', 'size', GRID_SIZES, 'm'));

  setCardSize = (sz) => {
    this.cardSize = sz;
    saveSlidePref('show', 'size', sz);
  };

  // The words large, in the console's own letters, instead of the slide's picture.
  textCards = $state(loadSlidePref('show', 'text', ['1'], '') === '1');

  toggleTextCards = () => {
    this.textCards = !this.textCards;
    saveSlidePref('show', 'text', this.textCards ? '1' : '');
  };

  scrollEl = $state(null);
  // Show: the library's share of the left column, the preview's share of the middle one.
  split = $state({ library: loadSplit('library'), preview: loadSplit('preview') });

  // Show layout: which service row is live, what comes next, and what a click on a slide does.
  liveRow = $derived(liveServiceIndex(this.app.server.service, this.app.server.activeServiceIdx, this.app.server.live?.item));
  /** The live row's slide that is on the projector, or -1. */
  liveCard = $derived(this.liveRow < 0 ? -1 : liveSlideIn(this.app.server.service[this.liveRow], this.app.server.live?.item, this.app.server.live?.slide_index ?? 0));
  next = $derived.by(() => {
    const { service, activeServiceIdx, live, settings } = this.app.server;
    return whatNext(service, activeServiceIdx, this.liveRow, live?.item, live?.slide_index ?? 0, settings);
  });
  /** The slide on the "next" card: the one the Next key brings, else the next service item's first. */
  upNext = $derived(this.next.card ?? (this.next.item?.slide ? { ...this.next.item, index: 0 } : null));
  upNextItem = $derived(
    this.upNext ? { id: `next|${this.upNext.item.id}|${this.upNext.index}`, kind: this.upNext.item.kind, title: this.upNext.item.title, media_path: this.upNext.item.media_path, play: this.upNext.item.play, slides: [this.upNext.slide] } : null
  );

  select = (row, idx) => {
    const a = showClick(this.app.server.service, row, idx, this.liveRow, this.app.server.live?.item);
    if (!a) return;
    if (a.type === 'slide') api.liveSelectSlide(a.index);
    else api.setLive(a.item, a.index, a.serviceIndex);
  };

  /** Service manager click in Show: bring that item's slides to the top of the grid. */
  scrollTo = (row) => {
    if (this.app.layout.mode !== 'show') return;
    this.scrollEl?.querySelector(`.show-block[data-row="${row}"]`)?.scrollIntoView({ block: 'start' });
  };

  // Card backgrounds and text colours in the Show grid come from each item's own theme (as the
  // server resolves it), fetched once per theme name in use; edited themes are fetched again.
  // The list of names is kept as the same array while it doesn't change, so the fetch below runs
  // when the service or the themes change, not on every Live step. A theme that fails to load
  // (deleted, renamed) is not asked for again until the theme list changes.
  themeCache = $state({});
  themeNameSet = $derived(new Set(this.app.themes.list.map((th) => th.name)));
  #lastThemeNames = [];
  itemThemes = $derived.by(() => {
    const names = this.app.layout.mode === 'show' ? this.app.server.service.map((it) => itemThemeName(it, this.app.server.settings, (n) => this.themeNameSet.has(n))) : [];
    return (this.#lastThemeNames = keepEqual(this.#lastThemeNames, names));
  });
  #themeRequests = new Set();
  #themeFailed = new Set();
  #themesOf = null; // the theme list the cache belongs to

  themeFor = (row) => {
    if (row === this.liveRow && this.app.server.liveTheme) return this.app.server.liveTheme;
    const n = this.itemThemes[row];
    return n ? (this.themeCache[n] ?? null) : null;
  };

  constructor(app) {
    this.app = app;
    $effect(() => {
      const names = this.itemThemes;
      const list = this.app.themes.list;
      untrack(() => {
        if (list !== this.#themesOf) {
          this.#themesOf = list;
          this.themeCache = {};
          this.#themeFailed = new Set();
          this.#themeRequests.clear();
        }
        for (const n of names) {
          if (!n || this.themeCache[n] || this.#themeRequests.has(n) || this.#themeFailed.has(n)) continue;
          this.#themeRequests.add(n);
          api
            .getTheme(n)
            .then((th) => {
              if (this.#themesOf === list) this.themeCache = { ...this.themeCache, [n]: th };
            })
            .catch(() => {
              if (this.#themesOf === list) this.#themeFailed.add(n);
            })
            .finally(() => {
              if (this.#themesOf === list) this.#themeRequests.delete(n);
            });
        }
      });
    });
  }
}
