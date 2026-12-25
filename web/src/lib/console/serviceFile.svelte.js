import { api } from '../api.js';
import { ask } from '../ask.js';
import { isLocalConsole } from '../screens.js';

/** New, open and save: the service as an OpenLP file. */
export class ServiceFile {

  /** Start an empty service, asking first if the current one has items (OpenLP asks to save). */
  startNew = async () => {
    this.app.dialogs.openMenu = null;
    if (this.app.server.service.length > 0 && this.app.server.serviceModified && !(await ask(this.app.t('confirm_new_service').replace('{n}', String(this.app.server.service.length)), this.app.t('ask_new_service')))) return;
    await api.serviceClear();
    this.app.serviceList.selected = null;
    this.app.serviceList.expanded = {};
  };

  /** Saving or opening a service file: with videos in it, that takes a while (OpenLP shows the
      busy cursor too). A second Ctrl+S or Ctrl+O waits for the first to end. */
  #busy = false;

  #whileBusy = async (work) => {
    if (this.#busy) return;
    this.#busy = true;
    document.documentElement.style.cursor = 'progress';
    try {
      await work();
    } finally {
      this.#busy = false;
      document.documentElement.style.cursor = '';
    }
  };

  /** Save the service as an OpenLP .osz (opens in OpenLP 3 too). */
  save = async () => {
    this.app.dialogs.openMenu = null;
    await this.#whileBusy(async () => {
      let made;
      try {
        made = await api.exportOsz();
      } catch (e) {
        alert(`${this.app.t('save_failed')}: ${e.message}`);
        return;
      }
      const a = document.createElement('a');
      a.href = api.exportOszUrl(made.id);
      a.download = made.name;
      a.click();
      if (made.skipped.length) alert(`${this.app.t('osz_media_skipped')}\n\n${made.skipped.join('\n')}`);
    });
  };

  #confirmReplace = async () => {
    if (this.app.server.service.length > 0 && this.app.server.serviceModified) {
      return ask(this.app.t('confirm_replace_service').replace('{n}', String(this.app.server.service.length)), this.app.t('ask_open_service'));
    }
    return true;
  };

  /** After a service file replaced the service: what came with it, and nothing selected. */
  #opened = (res) => {
    if (res.cancelled) return;
    if (res.added_songs?.length) this.app.songs.refresh();
    if (res.skipped?.length) alert(`${this.app.t('osz_items_skipped')}\n\n${res.skipped.join('\n')}`);
    this.app.serviceList.selected = null;
    this.app.serviceList.expanded = {};
  };

  /** Open an OpenLP .osz (via native picker on this computer so Recent Services remembers it,
      or via browser file upload on remote devices). */
  open = async () => {
    this.app.dialogs.openMenu = null;
    if (isLocalConsole) {
      if (!(await this.#confirmReplace())) return;
      let noDialog = false;
      await this.#whileBusy(async () => {
        try {
          this.#opened(await api.openLocalService('replace'));
        } catch (e) {
          // No system dialog here (a Linux without zenity or kdialog): the browser's own.
          if (e.status === 501) noDialog = true;
          else alert(`${this.app.t('invalid_service_file')}: ${e.message}`);
        }
      });
      if (!noDialog) return;
    }
    const input = document.createElement('input');
    input.type = 'file';
    input.accept = '.osz,.oszl,.osj,.json';
    input.onchange = async () => {
      const file = input.files?.[0];
      if (!file) return;
      if (!(await this.#confirmReplace())) return;
      try {
        if (/\.json$/i.test(file.name) && !/\.osj$/i.test(file.name)) {
          const items = JSON.parse(await file.text());
          if (!Array.isArray(items)) throw new Error('not a service list');
          await api.serviceClear();
          for (const it of items) await api.serviceAdd(it);
          await api.serviceMarkSaved();
        } else {
          await this.#whileBusy(async () => {
            const res = await api.importOsz(file);
            if (res.added_songs?.length) this.app.songs.refresh();
            if (res.skipped?.length) alert(`${this.app.t('osz_items_skipped')}\n\n${res.skipped.join('\n')}`);
          });
        }
        this.app.serviceList.selected = null;
        this.app.serviceList.expanded = {};
      } catch (e) {
        alert(`${this.app.t('invalid_service_file')}: ${e.message}`);
      }
    };
    input.click();
  };

  openRecent = async (path) => {
    this.app.dialogs.openMenu = null;
    if (!(await this.#confirmReplace())) return;
    await this.#whileBusy(async () => {
      try {
        this.#opened(await api.openRecentService(path, 'replace'));
      } catch (e) {
        alert(`${this.app.t('recent_service_open_failed')}: ${e.message}`);
      }
    });
  };

  clearRecent = async () => {
    this.app.dialogs.openMenu = null;
    try {
      await api.clearRecentServices();
    } catch (e) {
      alert(e.message);
    }
  };

  constructor(app) {
    this.app = app;
  }
}
