import { api } from '../api.js';

/** Dragging songs, slides, verses, service rows and themes between the panels. */
export class Drag {
  payload = $state(null); // { type: 'song'|'custom'|'bible_recent'|'bible_hit'|'service'|'theme', ... }
  target = $state(null); // 'preview' | 'live' | 'service' | 'service-row-<idx>'

  start = (e, payload) => {
    this.payload = payload;
    try {
      e.dataTransfer.effectAllowed = 'copyMove';
      e.dataTransfer.setData('application/x-openworship', JSON.stringify(payload));
    } catch {
      // ignore
    }
  };

  end = () => {
    this.payload = null;
    this.target = null;
  };

  allow = (e, zone) => {
    if (!this.payload) return;
    e.preventDefault();
    this.target = zone;
  };

  #resolve = async (payload) => {
    if (!payload) return null;
    if (payload.resolve) return await payload.resolve(); // e.g. Planning Center items, built on drop
    if (payload.type === 'song') return await api.getSong(payload.id);
    if (payload.type === 'custom') return await api.getCustom(payload.id);
    if (payload.type === 'bible_recent') {
      return await this.app.bibles.recentItem(payload.rec);
    }
    if (payload.type === 'bible_hit') {
      if (this.app.bibles.picked.includes(payload.idx) && this.app.bibles.picked.length > 1) {
        return await this.app.bibles.passageFromHits([...this.app.bibles.picked].sort((a, b) => a - b).map((i) => this.app.bibles.results[i]));
      }
      const m = payload.meta;
      return await api.biblePassage(m.bible_id, [[m.book_id, m.chapter, m.verse]], this.app.bibles.second);
    }
    if (payload.type === 'service') return this.app.server.service[payload.index] || null;
    // Images/Presentations library rows build their item on drop.
    if (payload.type === 'built') return await payload.build();
    return null;
  };

  dropOnPreview = async (e) => {
    e.preventDefault();
    const p = this.payload;
    this.end();
    if (!p) return;
    if (p.type === 'theme') {
      await api.applyItemTheme('preview', p.name);
      return;
    }
    const item = await this.#resolve(p);
    if (item) await api.setPreview(item, 0);
  };

  dropOnLive = async (e) => {
    e.preventDefault();
    const p = this.payload;
    this.end();
    if (!p) return;
    if (p.type === 'theme') {
      await api.applyItemTheme('live', p.name);
      return;
    }
    if (p.type === 'service') {
      await api.serviceSelect(p.index, true);
      return;
    }
    const item = await this.#resolve(p);
    if (item) await api.setLive(item, 0);
  };

  dropOnService = async (e, insertAt = null) => {
    e.preventDefault();
    e.stopPropagation();
    const p = this.payload;
    this.end();
    if (!p) return;
    if (p.type === 'theme') {
      if (insertAt != null) await api.applyItemTheme('service', p.name, insertAt);
      return;
    }
    if (p.type === 'service') {
      const target = insertAt != null ? insertAt : this.app.server.service.length - 1;
      if (p.index !== target && target >= 0 && target < this.app.server.service.length) {
        await api.serviceMove(p.index, target);
        this.app.serviceList.selected = target;
      }
      return;
    }
    const item = await this.#resolve(p);
    if (!item) return;
    if (insertAt != null) await api.serviceInsert(insertAt, item);
    else await api.serviceAdd(item);
  };

  constructor(app) {
    this.app = app;
  }
}
