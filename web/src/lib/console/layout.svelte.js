import { api } from '../api.js';
import { cleanWidth, loadLayout, loadWidths, saveLayout, saveWidths } from '../showLayout.js';
import { GRID_SIZES, SLIDE_VIEWS, loadSlidePref } from '../slideGrid.js';

/** How the console is laid out: Classic or Show, which panels, list or cards. The panels are
 * settings on the server; the rest is remembered on this device. */
export class Layout {
  // Console layout, chosen per device in View → Layout (lib/showLayout.js): Classic (OpenLP's
  // panels, the default) or Show (the whole service as one scrolling grid of slides).
  mode = $state(loadLayout());

  set = (v) => {
    this.app.dialogs.openMenu = null;
    this.mode = v;
    saveLayout(v);
    if (v !== 'show') this.app.show.previewOpen = false;
  };

  showLibrary = $derived(this.app.server.settings?.show_library ?? true);
  showPreview = $derived(this.app.server.settings?.show_preview ?? true);
  showLive = $derived(this.app.server.settings?.show_live ?? true);
  showService = $derived(this.app.server.settings?.show_service ?? true);

  toggle = async (key) => {
    this.app.dialogs.openMenu = null;
    if (!this.app.server.settings) return;
    await api.saveSettings({ [key]: !this.app.server.settings[key] });
  };

  // Preview / Live slides as OpenLP's list or as a grid of cards, chosen per panel (remembered).
  previewView = $state(loadSlidePref('preview', 'view', SLIDE_VIEWS, 'list'));
  liveView = $state(loadSlidePref('live', 'view', SLIDE_VIEWS, 'list'));
  previewCardSize = $state(loadSlidePref('preview', 'size', GRID_SIZES, 'm'));
  liveCardSize = $state(loadSlidePref('live', 'size', GRID_SIZES, 'm'));

  // Column widths chosen by dragging (ColumnBar.svelte), per device; none: the usual ones.
  widths = $state.raw(loadWidths());

  setWidth = (column, value, save = false) => {
    const { [column]: _, ...rest } = this.widths;
    const width = cleanWidth(column, value);
    this.widths = width == null ? rest : { ...rest, [column]: width };
    if (save) saveWidths(this.widths);
  };

  constructor(app) {
    this.app = app;
  }
}
