import { api } from '../api.js';

/** "Йоан 3:16", "1 Кор 13" — a book name followed by a chapter number. */
function looksLikeReference(q) {
  return /\S\s*\d+\s*([:,.]\s*\d+)?/.test(q) && /^\s*\d?\s*\p{L}/u.test(q);
}

/** The Bibles tab: looking up a passage or a word, picking verses, sending them. */
export class Bibles {
  list = $state([]);
  selected = $state('');
  input = $state('');
  results = $state([]);
  picked = $state([]);
  anchor = $state(null);
  status = $state('');
  resultsArePassage = $state(false); // results came from a reference (not a word search)
  second = $state(''); // OpenLP "Second" version, shown side by side
  keepResults = $state(false); // OpenLP's lock: add new results to the list instead of replacing

  refresh = async (imported) => {
    const bList = await api.listBibles();
    this.list = bList;
    if (imported?.id && bList.some((b) => b.id === imported.id)) {
      this.selected = imported.id;
      this.clear();
    } else if (!this.selected && bList.length > 0) {
      this.selected = bList[0].id;
    }
    if (this.app.server.info) this.app.server.info = { ...this.app.server.info, bible_count: bList.length };
  };

  selectRow = (idx, e) => {
    if (e?.shiftKey && this.anchor != null) {
      const lo = Math.min(this.anchor, idx);
      const hi = Math.max(this.anchor, idx);
      const range = [];
      for (let i = lo; i <= hi; i++) range.push(i);
      this.picked = range;
    } else if (e?.metaKey || e?.ctrlKey) {
      if (this.picked.includes(idx)) {
        this.picked = this.picked.filter((i) => i !== idx);
      } else {
        this.picked = [...this.picked, idx].sort((a, b) => a - b);
      }
      this.anchor = idx;
    } else {
      this.picked = [idx];
      this.anchor = idx;
    }
  };

  /** Turn a list of verse hits into one passage item, keeping exactly those verses (gaps included). */
  passageFromHits = async (hits) => {
    const metas = hits.map((h) => h.bible_meta).filter(Boolean);
    if (metas.length === 0) return null;
    return await api.biblePassage(
      metas[0].bible_id,
      metas.map((m) => [m.book_id, m.chapter, m.verse]),
      this.second
    );
  };

  itemFromPicked = async (fallbackIdx = null) => {
    let indices;
    if (this.picked.length > 0) indices = [...this.picked].sort((a, b) => a - b);
    else if (fallbackIdx != null) indices = [fallbackIdx];
    else if (this.resultsArePassage) indices = this.results.map((_, i) => i);
    else {
      // A word search: never send every hit at once; make the operator pick.
      this.status = this.app.t('bible_pick_verses');
      return null;
    }
    const picked = indices.map((i) => this.results[i]).filter(Boolean);
    if (picked.length === 0) return null;
    return await this.passageFromHits(picked);
  };

  send = async (mode = 'preview', fallbackIdx = null) => {
    const item = await this.itemFromPicked(fallbackIdx);
    if (!item) return;
    if (mode === 'live') await api.setLive(item, 0);
    else if (mode === 'service') await this.app.serviceList.add(item);
    else await api.setPreview(item, 0);
  };

  lookup = async (goLive = false) => {
    const q = this.input.trim();
    if (!this.selected || !q) return;
    this.status = '';
    const keep = this.keepResults && this.results.length > 0;
    if (!keep) {
      this.picked = [];
      this.anchor = null;
    }
    try {
      const [hits, passage] = await Promise.all([
        api.searchBibleText(this.selected, q, 200),
        api.lookupBibleRef(this.selected, q, this.second).catch(() => null)
      ]);
      if (keep) {
        const seen = new Set(this.results.map((h) => h.id));
        this.results = [...this.results, ...hits.filter((h) => !seen.has(h.id))];
        this.resultsArePassage = this.resultsArePassage && !!passage;
      } else {
        this.results = hits;
        this.resultsArePassage = !!passage;
      }
      const n = this.results.length;
      if (n === 0) {
        const info = this.list.find((b) => b.id === this.selected);
        const webKey = this.app.server.settings?.web_bible_mode === 'off' ? 'bible_web_off' : 'bible_web_partial';
        this.status = info?.download_source && looksLikeReference(q)
          ? this.app.t(webKey).replaceAll('{source}', info.download_source).replace('{count}', String(info.verse_count))
          : this.app.t('bible_no_results');
        return;
      }
      const count = `${n} ${this.app.t(n === 1 ? 'verse_one' : 'verse_many')}`;
      this.status = passage && !keep ? `${passage.title} · ${count}` : `${count}${hits.length >= 200 ? ' (200+)' : ''}`;
      if (goLive) {
        if (keep || !passage) await this.send('live');
        else await api.setLive(passage, 0);
      }
    } catch (e) {
      if (!keep) this.results = [];
      this.status = `${this.app.t('bible_no_results')} (${e.message})`;
    }
  };

  clear = () => {
    this.results = [];
    this.picked = [];
    this.anchor = null;
    this.status = '';
    this.resultsArePassage = false;
  };

  recentItem = (rec) => {
    if (rec.verses?.length) return api.biblePassage(rec.bible_id, rec.verses);
    return api.lookupBibleByIds(rec.bible_id, rec.book_id, rec.chapter, rec.start_verse, rec.end_verse);
  };

  openRecent = async (rec, goLive = false) => {
    const item = await this.recentItem(rec);
    if (goLive) await api.setLive(item, 0);
    else await api.setPreview(item, 0);
  };

  constructor(app) {
    this.app = app;
  }
}
