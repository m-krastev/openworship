import { api } from '../api.js';
import { ask } from '../ask.js';

/** Service templates: File > Save as Template, New from Template and Manage Templates. */
export class Templates {
  list = $state([]); // [{ name }], read when the File menu or the dialog opens
  saving = $state(null); // the name being typed in Save as Template, null when it is closed
  manageOpen = $state(false);
  busy = $state(false);

  load = async () => {
    try {
      this.list = await api.serviceTemplates();
    } catch {
      this.list = [];
    }
  };

  openSave = () => {
    this.app.dialogs.openMenu = null;
    this.saving = '';
    this.load();
  };

  closeSave = () => (this.saving = null);

  openManage = () => {
    this.app.dialogs.openMenu = null;
    this.manageOpen = true;
    this.load();
  };

  #text = (key, name) => this.app.t(key).replace('{name}', () => name);
  #failed = (e) => alert(`${this.app.t('tpl_failed')}: ${e.message}`);

  save = async () => {
    const name = this.saving?.trim();
    if (!name || this.busy) return;
    this.busy = true;
    try {
      let made;
      try {
        made = await api.saveServiceTemplate(name);
      } catch (e) {
        if (e.status !== 409) throw e;
        if (!(await ask(this.#text('tpl_replace_confirm', name), this.app.t('tpl_replace')))) return;
        made = await api.saveServiceTemplate(name, true);
      }
      this.saving = null;
      if (made.skipped.length) alert(`${this.app.t('tpl_skipped')}\n\n${made.skipped.join('\n')}`);
    } catch (e) {
      this.#failed(e);
    } finally {
      this.busy = false;
    }
  };

  /** A new service from the template; asks first like New Service. */
  start = async (name) => {
    this.app.dialogs.openMenu = null;
    const { server, serviceList, t } = this.app;
    if (this.busy) return;
    if (server.service.length > 0 && server.serviceModified) {
      const text = this.#text('tpl_new_confirm', name).replace('{n}', String(server.service.length));
      if (!(await ask(text, t('ask_new_service')))) return;
    }
    this.busy = true;
    document.documentElement.style.cursor = 'progress';
    try {
      const res = await api.openServiceTemplate(name);
      serviceList.selected = null;
      serviceList.expanded = {};
      if (res.skipped.length) alert(`${t('osz_items_skipped')}\n\n${res.skipped.join('\n')}`);
    } catch (e) {
      this.#failed(e);
    } finally {
      this.busy = false;
      document.documentElement.style.cursor = '';
    }
  };

  /** True when it is renamed (or nothing was to change). */
  rename = async (name, to) => {
    to = to.trim();
    if (!to || to === name) return true;
    try {
      await api.renameServiceTemplate(name, to);
      await this.load();
      return true;
    } catch (e) {
      if (e.status === 409) alert(this.#text('tpl_exists', to));
      else this.#failed(e);
      return false;
    }
  };

  remove = async (name) => {
    if (!(await ask(this.#text('tpl_delete_confirm', name), this.app.t('tpl_delete')))) return;
    try {
      await api.deleteServiceTemplate(name);
    } catch (e) {
      this.#failed(e);
    }
    await this.load();
  };

  constructor(app) {
    this.app = app;
  }
}
