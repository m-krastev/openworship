import { untrack } from 'svelte';
import { indexKeys, slideRefFor, slideRefKey } from '../layoutItems.js';
import { startLanguage } from '../locales.js';
import { overlaysApi } from '../overlaysApi.js';
import { keepEqual, sectionButtons } from '../showLayout.js';
import { notesAt } from '../slideNotes.js';

const NO_TAGS = [];

/** The server's state (the WebSocket snapshot) and everything read straight from it. */
export class Server {
  #read;
  /** The snapshot as it came, for what must not go through keepEqual. */
  get snapshot() {
    return this.#read();
  }

  // The server's state, with the parts that didn't change since the last snapshot kept as the
  // same objects (lib/showLayout.js keepEqual). A Live step then changes only the live slide,
  // and the service, themes and settings (with every card and row drawn from them) are left as
  // they are instead of being rebuilt on every step.
  #lastSnap = null;
  snap = $derived.by(() => (this.#lastSnap = keepEqual(this.#lastSnap, this.snapshot)));
  // The settings and the favourite songs as signals of their own, replaced only when they
  // change. Read through a $derived of `snap`, every reader (every label of the ~500 library
  // rows, every Show grid block) would be visited and checked on each Live step, even with the
  // value unchanged; this way only this effect is.
  settings = $state.raw(null);
  favouriteIds = $state.raw(null);
  info = $state(null);

  layers = $derived(this.snap?.layers);
  preview = $derived(this.snap?.preview);
  live = $derived(this.layers?.slide);
  service = $derived(this.snap?.service || []);
  activeServiceIdx = $derived(this.snap?.active_service_index);
  serviceModified = $derived(this.snap?.service_modified ?? false);
  serviceUndo = $derived(this.snap?.service_undo ?? null); // what Undo would take back: { what, title }
  serviceRedo = $derived(this.snap?.service_redo ?? null);
  macros = $derived(this.snap?.macros || []);
  recentPassages = $derived(this.snap?.recent_passages || []);
  mpv = $derived(this.snap?.mpv);
  /** The live web page: { state: 'checking' | 'shown' | 'failed', why }, or null. */
  webPage = $derived(this.snap?.web ?? null);
  /** The same for the one in Preview, which is the page itself without a window. */
  webPreview = $derived(this.snap?.web_preview ?? null);
  webPages = $derived({ live: this.webPage, preview: this.webPreview });
  mask = $derived(this.layers?.mask || 'normal');
  /** The projector doesn't show the live slide (black, theme only, desktop, a web page that didn't
      open): the live marks turn amber and the badge names what is on instead of saying the slide
      is on the screen. */
  offAir = $derived(this.mask !== 'normal' || (!!this.webPage && this.webPage.state !== 'shown'));
  /** The text for that badge. */
  offAirKey = $derived(this.mask !== 'normal' ? `mask_${this.mask}` : 'web_off');
  canUndo = $derived(this.snap?.can_undo || false);
  /** Something from outside the service is live: { title, tag } of where it was left, or null. */
  returnTo = $derived(this.snap?.return_to ?? null);
  stage = $derived(this.snap?.stage);
  defaultTheme = $derived(this.snap?.default_theme ?? null);
  liveTheme = $derived(this.snap?.live_theme ?? null);
  previewTheme = $derived(this.snap?.preview_theme ?? null);
  lang = $derived(this.settings?.language || startLanguage());
  allCaps = $derived(this.settings?.all_caps ?? false);
  customFormatTags = $derived(this.settings?.custom_format_tags ?? NO_TAGS);
  autoLoop = $derived(this.snap?.auto_loop ?? { enabled: false, interval_secs: 8 });
  previewSlide = $derived(this.preview?.item?.slides?.[this.preview?.slide_index ?? 0] ?? null);
  liveSlide = $derived(this.live?.item?.slides?.[this.live?.slide_index ?? 0] ?? null);
  /** The live web page for the Live picture (a stand-in: the page itself is on the projector only). */
  livePage = $derived(this.live?.item?.web ? { url: this.live.item.web.url, title: this.live.item.title, shown: this.webPage?.state === 'shown' } : null);
  previewPage = $derived(this.preview?.item?.web ? { url: this.preview.item.web.url, title: this.preview.item.title, shown: true } : null);
  /** A picture is in place of the live theme's background (OpenLP's "Replace Background"). */
  liveBackground = $derived(this.live?.background ?? null);
  /** What is live has text over a background, so its background can be replaced. */
  liveHasText = $derived(['song', 'bible', 'custom'].includes(this.live?.item?.kind));
  // The section jump bar (both layouts): one button per section of the live song.
  sections = $derived(sectionButtons(this.live?.item));

  // The overlays the projector shows: an overlay meant for other outputs only (a lobby TV,
  // the stream; src/outputs.rs) is not in the Live picture.
  projectorOverlays = $derived(
    (this.snapshot?.overlays?.active ?? []).filter((o) => {
      const ids = this.snapshot?.prop_targets?.[o.id];
      return !ids?.length || ids.includes('main');
    })
  );
  ovSnap = $derived(this.snap?.overlays ?? null);
  clockOffset = $derived(this.ovSnap?.now_ms ? this.ovSnap.now_ms - Date.now() : 0);
  liveSlideItems = $derived(this.ovSnap?.live_items?.length ? { items: this.ovSnap.live_items, since: this.ovSnap.live_since_ms } : null);
  previewSlideItems = $derived(this.ovSnap?.preview_items?.length ? { items: this.ovSnap.preview_items, since: null } : null);
  activeOverlayIds = $derived((this.ovSnap?.active ?? []).map((o) => o.id));
  // Which slides have a layout (a small mark on them), reloaded when slide items change.
  slideItemKeys = $state(new Set());
  slideItemsVersion = $derived(this.ovSnap?.items_version ?? 0);

  slideHasLayout = (item, idx) => {
    if (!this.slideItemKeys.size) return false;
    const r = slideRefFor(item, idx);
    return !!r && this.slideItemKeys.has(slideRefKey(r));
  };

  // Team notes on slides (lib/slideNotes.js): shown here and on /stage, never on the projector.
  teamNotes = $derived(this.snap?.team_notes);
  previewNotes = $derived(notesAt(this.teamNotes, 'preview'));
  liveNotes = $derived(notesAt(this.teamNotes, 'live'));

  constructor(app, readSnapshot) {
    this.app = app;
    this.#read = readSnapshot;
    $effect.pre(() => {
      const s = this.snap;
      untrack(() => {
        if (s?.settings !== this.settings) this.settings = s?.settings;
        if (s?.favourite_songs !== this.favouriteIds) this.favouriteIds = s?.favourite_songs;
      });
    });
    $effect(() => {
      document.title = `${this.serviceModified ? '* ' : ''}OpenWorship`;
    });
    $effect(() => {
      void this.slideItemsVersion;
      overlaysApi
        .index()
        .then((ix) => (this.slideItemKeys = indexKeys(ix)))
        .catch(() => {});
    });
  }
}
