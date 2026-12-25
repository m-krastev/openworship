import { tick } from 'svelte';
import { api } from '../api.js';
import { ask } from '../ask.js';
import ThemeTransfer from '../../components/ThemeTransfer.svelte';

/** The theme list, its selection, and the theme editor. */
export class Themes {
  list = $state([]);
  query = $state('');
  selected = $state(null);
  multi = $state([]); // Ctrl/Shift-click selection in the Themes panel (for Export Theme)
  transfer = $state(null); // .otz import / export (ThemeTransfer)
  asking = $state(false); // ThemeTransfer's "theme already exists" question is up
  shown = $derived.by(() => {
    // The default theme sits at the top of the Themes panel (OpenLP marks it "(default)").
    const q = this.query.trim().toLowerCase();
    const list = q ? this.list.filter((t) => t.name.toLowerCase().includes(q)) : this.list;
    const d = list.find((t) => t.name === this.app.server.defaultTheme);
    return d ? [d, ...list.filter((t) => t !== d)] : list;
  });
  editorOpen = $state(false);
  editorName = $state(null);
  // From Settings > Themes the editor takes the place of Settings, and gives it back.
  #settingsAfter = false;

  openEditor = (name = null) => {
    this.#settingsAfter = this.app.dialogs.settingsOpen;
    this.app.dialogs.settingsOpen = false;
    this.editorName = name;
    this.editorOpen = true;
  };

  closeEditor = () => {
    this.editorOpen = false;
    if (this.#settingsAfter) this.app.dialogs.openSettings('appearance');
    this.#settingsAfter = false;
  };

  onSaved = async (name) => {
    this.list = await api.listThemes();
    if (name) this.selected = name;
  };

  /** Themes panel click: plain = one theme, Ctrl/Cmd = add or remove, Shift = range. */
  click = (e, name) => {
    if (e.ctrlKey || e.metaKey) {
      const base = this.multi.length ? this.multi : this.selected ? [this.selected] : [];
      this.multi = base.includes(name) ? base.filter((n) => n !== name) : [...base, name];
    } else if (e.shiftKey && this.selected) {
      const names = this.shown.map((th) => th.name);
      const a = names.indexOf(this.selected);
      const b = names.indexOf(name);
      if (a >= 0 && b >= 0) {
        this.multi = names.slice(Math.min(a, b), Math.max(a, b) + 1);
        return; // the first clicked one stays the anchor
      }
    } else {
      this.multi = [];
    }
    this.selected = name;
  };

  exportSelected = (name = null) => {
    this.app.dialogs.openMenu = null;
    const picked = this.multi.length ? this.multi : this.selected ? [this.selected] : [];
    this.transfer?.exportThemes(name && !picked.includes(name) ? [name] : picked);
  };

  importFiles = () => {
    this.app.dialogs.openMenu = null;
    this.transfer?.importThemes();
  };

  onImported = async (name) => {
    this.list = await api.listThemes();
    if (name) {
      this.selected = name;
      this.multi = [];
      this.query = '';
      await tick();
      document.querySelector('.themes-list .theme-row.selected')?.scrollIntoView({ block: 'nearest' });
    }
  };

  /** OpenLP's Delete Theme: asks first; the default theme and themes in use are refused. */
  remove = async (name) => {
    if (!name || !(await ask(this.app.t('confirm_delete_theme').replace('{name}', name), this.app.t('delete_theme')))) return;
    try {
      const r = await api.deleteTheme(name);
      if (!r.ok) {
        const u = r.in_use || {};
        const why = [
          u.default && this.app.t('theme_in_use_default'),
          u.songs && this.app.t('theme_in_use_songs').replace('{n}', String(u.songs)),
          u.custom && this.app.t('theme_in_use_custom').replace('{n}', String(u.custom)),
          u.bibles && this.app.t('theme_in_use_bibles'),
          u.images && this.app.t('theme_in_use_images')
        ].filter(Boolean);
        alert([this.app.t('theme_in_use').replace('{name}', name), ...why].join('\n'));
        return;
      }
      if (this.selected === name) this.selected = null;
      this.multi = this.multi.filter((n) => n !== name);
      this.list = await api.listThemes();
    } catch (e) {
      alert(`${this.app.t('delete_theme')}: ${e.message}`);
    }
  };

  duplicate = async (name) => {
    const newName = prompt(this.app.t('duplicate_theme_prompt'), `${name} ${this.app.t('copy_suffix')}`);
    if (!newName || !newName.trim()) return;
    await api.duplicateTheme(name, newName.trim());
    this.list = await api.listThemes();
  };

  constructor(app) {
    this.app = app;
  }
}
