import { api } from '../api.js';

/** Alerts (OpenLP Tools > Alert, F7). */
export class Alerts {
  open = $state(false);
  saved = $state([]);
  draft = $state({ id: null, text: '' });
  param = $state('');
  active = $derived(this.app.server.layers?.props?.alert_text || null);

  show = async () => {
    this.open = true;
    this.saved = await api.listAlerts().catch(() => []);
  };

  /** OpenLP alerts can hold "<>", filled in from the parameter box when shown. */
  #textFor = (text) => {
    return text.includes('<>') ? text.replaceAll('<>', this.param.trim()) : text;
  };

  display = async (close = false) => {
    const text = this.draft.text.trim();
    if (!text) return;
    if (text.includes('<>') && !this.param.trim()) {
      alert(this.app.t('alert_param_needed'));
      return;
    }
    await api.showAlert(this.#textFor(text));
    if (close) this.open = false;
  };

  saveDraft = async () => {
    const text = this.draft.text.trim();
    if (!text) return;
    const res = await api.saveAlert(this.draft.id, text);
    this.draft = { id: res.id, text };
    this.saved = await api.listAlerts();
  };

  remove = async (a) => {
    await api.deleteAlert(a.id);
    if (this.draft.id === a.id) this.draft = { id: null, text: '' };
    this.saved = await api.listAlerts();
  };

  constructor(app) {
    this.app = app;
  }
}
