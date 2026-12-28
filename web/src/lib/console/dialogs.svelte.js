import { api } from '../api.js';
import { ask } from '../ask.js';

/** Which menu, dialog or right-click menu is open. */
export class Dialogs {
  openMenu = $state(null); // 'file' | 'view' | 'tools' | 'settings' | 'help' | null
  menuAnchor = $state.raw(null); // its button in the menu bar

  toggleMenu = (e, name) => {
    this.menuAnchor = e.currentTarget;
    this.openMenu = this.openMenu === name ? null : name;
  };

  settingsOpen = $state(false);
  settingsTab = $state('general');

  openSettings = (tabName = 'general') => {
    this.openMenu = null;
    this.settingsTab = tabName;
    this.settingsOpen = true;
  };

  shortcutsOpen = $state(false);
  aboutOpen = $state(false);
  songEditorOpen = $state(false);
  songEditorId = $state(null);

  openSongEditor = (id = null) => {
    this.songEditorId = id;
    this.songEditorOpen = true;
  };

  songMaintOpen = $state(false); // Song Maintenance (authors / topics / song books)
  duplicatesOpen = $state(false); // Find Duplicate Songs
  songImportOpen = $state(false);
  songExportOpen = $state(false);
  songUsageOpen = $state(false);
  chordSheetSongId = $state(null);
  bibleImportOpen = $state(false);
  backupsOpen = $state(false); // Tools > Backups… (list and restore)
  macrosOpen = $state(false); // Tools > Manage Macros…
  qrOpen = $state(false);
  stageOpen = $state(false);
  printOpen = $state(false); // File → Print Service

  printItem = $state.raw(null); // only this item's slides, not the service

  openPrint = (item = null) => {
    this.openMenu = null;
    this.printItem = item;
    this.printOpen = true;
  };

  itemTheme = $state(null); // { id, title, theme }
  // Overlays and slide layouts (LayoutEditor, OverlayPanel; src/overlays.rs).
  layoutEditor = $state(null); // { mode: 'slide', item, index, theme } | { mode: 'overlay', overlay }

  // Right-click context menu ({ x, y, kind: 'song'|'service'|'custom'|'theme', target })
  ctxMenu = $state(null);

  openContextMenu = (e, kind, target) => {
    e.preventDefault();
    e.stopPropagation();
    // The menu key (or Shift+F10) starts in the menu; the mouse doesn't, so the slide keys go on.
    this.ctxMenu = { x: e.clientX, y: e.clientY, kind, target, byKey: e.button !== 2 && !e.ctrlKey };
  };

  /** Right-click on a slide in Preview, Live or the Show grid: its words (songs and custom slides),
      Edit layout and the team note. `where` is 'preview', 'live' or 'service' (a
      Show grid item, with its row as serviceIndex). */
  slideMenu = (e, item, idx, where, theme, serviceIndex = null) => {
    if (!item || !(idx >= 0)) return;
    this.openContextMenu(e, 'slide', { item, idx, where, theme, serviceIndex, sl: item.slides?.[idx] });
  };

  /** Right-click on a Preview slide (list row or grid card): the slide menu. */
  previewSlideMenu = (e, sl, idx) => {
    if (!this.app.server.preview?.item) return;
    this.slideMenu(e, this.app.server.preview.item, idx, 'preview', this.app.server.previewTheme);
  };

  /** Right-click on a Live slide (list row or grid card): the slide menu. */
  liveSlideMenu = (e, sl, idx) => {
    if (!this.app.server.live?.item) return;
    this.slideMenu(e, this.app.server.live.item, idx, 'live', this.app.server.liveTheme);
  };

  /** The dialogs that are open, by name (a dialog opened by a shortcut has the action's id). */
  openNames = () => {
    const dialogs = {
      quick_search: this.app.search.open,
      words: !!this.app.editors.words,
      note: !!this.app.editors.note,
      slide_note: !!this.app.editors.slideNote,
      qr: this.qrOpen,
      pco: this.app.pco.open,
      stage: this.stageOpen,
      configure: this.settingsOpen,
      shortcuts: this.shortcutsOpen,
      alerts: this.app.alerts.open,
      screens: !!this.app.display.picker,
      item_theme: !!this.itemTheme,
      web_page: !!this.app.webPages.draft,
      playlist: !!this.app.playlists.naming || !!this.app.playlists.picking,
      save_template: this.app.templates.saving != null,
      templates: this.app.templates.manageOpen,
      about: this.aboutOpen,
      print_service: this.printOpen,
      song_editor: this.songEditorOpen,
      theme_editor: this.app.themes.editorOpen,
      song_maintenance: this.songMaintOpen,
      duplicates: this.duplicatesOpen,
      backups: this.backupsOpen,
      macros: this.macrosOpen,
      song_import: this.songImportOpen,
      song_export: this.songExportOpen,
      song_usage: this.songUsageOpen,
      chord_sheet: this.chordSheetSongId != null,
      bible_import: this.bibleImportOpen,
      theme_import: this.app.themes.asking,
      layout_editor: !!this.layoutEditor,
      question: !!this.app.question
    };
    return Object.keys(dialogs).filter((k) => dialogs[k]);
  };

  anyOpen = () => {
    return this.openNames().length > 0;
  };

  stopped = $state(false); // OpenWorship was quit from the menu

  quitApp = async () => {
    this.openMenu = null;
    if (!(await ask(this.app.t('quit_confirm'), this.app.t('quit_app')))) return;
    await fetch('/api/quit', { method: 'POST' }).catch(() => {});
    this.stopped = true;
  };

  constructor(app) {
    this.app = app;
  }
}
