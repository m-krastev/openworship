import { api } from '../api.js';
import { ask } from '../ask.js';
import { customSlidesToText, customTextToSlides } from '../customText.js';

/** Custom slides: the list and the small editor over it. */
export class Custom {
  list = $state([]);
  draft = $state(null); // { id|null, title, text, credits, theme_name } while editing

  startNew = () => {
    this.draft = { id: null, title: '', text: '', credits: '', theme_name: '' };
  };

  edit = async (id) => {
    const item = await api.getCustom(id);
    this.app.library.tab = 'custom';
    this.draft = {
      id,
      title: item.title,
      text: customSlidesToText(item.slides.map((sl) => sl.raw_text)),
      credits: item.subtitle || '',
      theme_name: item.theme_name || ''
    };
  };

  saveDraft = async () => {
    const d = this.draft;
    if (!d || !d.title.trim()) return;
    const slides = customTextToSlides(d.text);
    if (slides.length === 0) return;
    const item = d.id == null
      ? await api.createCustom(d.title.trim(), slides, d.credits, d.theme_name)
      : await api.updateCustom(d.id, d.title.trim(), slides, d.credits, d.theme_name);
    this.list = await api.listCustom('');
    this.draft = null;
    await api.setPreview(item, 0);
  };

  remove = async (c) => {
    if (!(await ask(this.app.t('confirm_delete_custom').replace('{title}', c.title), this.app.t('ask_delete_slide')))) return;
    await api.deleteCustom(c.id);
    this.list = await api.listCustom('');
  };

  open = async (id, goLive = false) => {
    const item = await api.getCustom(id);
    if (goLive) await api.setLive(item, 0);
    else await api.setPreview(item, 0);
  };

  addToService = async (id) => {
    const item = await api.getCustom(id);
    await this.app.serviceList.add(item);
  };

  constructor(app) {
    this.app = app;
  }
}
