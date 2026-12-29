import { api } from '../api.js';
import { ask } from '../ask.js';
import { intoOther, whereNow } from '../ownWords.js';
import { noteOf, noteScope, notesAt } from '../slideNotes.js';

/** Songs and custom slides have words that can be changed for one service. */
export const canHaveWords = (item) => ['song', 'custom'].includes(item?.kind) && !!item.slides?.length;

/** The small text dialogs: an item's words for this service, a service item's note, a team note on a slide. */
export class Editors {
  // Words for this service only: { id, title, was: the slides then, only, rows: [{ key, from, tag, section, same }], texts, problem, changed, saving };
  // `same`: which of `texts` the row shows (slides that are the same share one).
  words = $state(null);
  note = $state(null); // { id, title, notes, was }
  slideNote = $state(null); // { where, item: its id, idx, tag, title, note, had, scope } (team note on a slide)
  // The small editors ask before they throw typed text away, as the song editor does.
  #discard = async (changed) => !changed || (await ask(this.app.t('discard_changes'), this.app.t('ask_discard'), { no: this.app.t('ask_keep_editing') }));

  /** Words for this service only: of slide `only`, or of the whole item. */
  openWords = (item, only = null) => {
    if (!canHaveWords(item)) return;
    const same = (a, b) => a.tag === b.tag && a.raw_text === b.raw_text;
    const rows = item.slides.map((s, i) => ({ key: i, from: i, tag: s.tag, section: s.section_type, same: item.slides.findIndex((o) => same(o, s)) }));
    this.words = { id: item.id, title: item.title, was: item.slides, numbered: item.kind === 'custom', only, rows, texts: item.slides.map((s) => s.raw_text), problem: '', changed: false, saving: false };
    this.#wordsWere = this.#wordsNow();
  };
  #wordsWere = '';
  #wordsNow = () => JSON.stringify(this.words.rows.map((r) => ({ from: r.from, text: this.words.texts[r.same] })));

  moveWords = (i, by) => {
    const { rows } = this.words;
    rows.splice(i + by, 0, ...rows.splice(i, 1));
  };

  dropWords = (i) => this.words.rows.splice(i, 1);

  /** Once more, with words of its own from here on. */
  copyWords = (i) => {
    const { rows, texts } = this.words;
    texts.push(texts[rows[i].same]);
    rows.splice(i + 1, 0, { ...rows[i], key: texts.length, same: texts.length - 1 });
  };

  closeWords = async () => {
    if (await this.#discard(this.#wordsNow() !== this.#wordsWere)) this.words = null;
  };

  #itemNow = (id) => [...this.app.server.service, this.app.server.preview?.item, this.app.server.live?.item].find((i) => i?.id === id);

  /** `anyway`: somebody changed the item meanwhile; what was typed here goes into it as it is now. */
  saveWords = async (anyway = false) => {
    const w = this.words;
    if (!w || w.saving) return;
    const now = this.#wordsNow();
    if (now === this.#wordsWere) {
      this.words = null;
      return;
    }
    w.saving = true;
    try {
      const item = anyway ? this.#itemNow(w.id) : null;
      if (anyway && !item) throw Object.assign(new Error(), { status: 404 });
      const had = item?.slides ?? w.was;
      const slides = item ? intoOther($state.snapshot(w.was), JSON.parse(now), had, w.numbered) : JSON.parse(now);
      if (!slides) {
        w.problem = this.app.t('words_slide_gone');
        return;
      }
      await api.changeWords(w.id, had.map((s) => s.raw_text), slides);
      if (this.words === w) this.words = null;
    } catch (e) {
      w.changed = e.status === 409;
      w.problem = this.app.t({ 404: 'words_gone', 409: 'words_changed' }[e.status] ?? 'words_not_saved');
    } finally {
      w.saving = false;
    }
  };

  /** The words as they are now, instead of what was typed here. */
  reloadWords = () => {
    const { id, only, was, numbered } = this.words;
    const item = this.#itemNow(id);
    if (!canHaveWords(item)) return;
    // (The slide is gone: all of them.)
    const at = only == null ? -1 : whereNow(only, was, item.slides, numbered);
    this.openWords(item, at < 0 ? null : at);
  };

  /** The item as it is in the library again. */
  libraryWords = (item) => api.libraryWords(item.id).catch((e) => alert(this.app.t(e.status === 404 ? 'words_no_library' : 'words_not_saved')));

  openNote = (item) => {
    this.note = { id: item.id, title: item.title, notes: item.notes || '', was: item.notes || '' };
  };

  closeNote = async () => {
    if (await this.#discard(this.note.notes !== this.note.was)) this.note = null;
  };

  saveNote = async () => {
    const n = this.note;
    if (!n || n.saving) return;
    n.saving = true;
    try {
      await api.serviceNotes(n.id, n.notes);
      if (this.note === n) this.note = null;
    } finally {
      n.saving = false;
    }
  };

  openSlideNote = ({ where, item, sl, idx, serviceIndex = null }) => {
    if (!item) return;
    const notes = where === 'preview' ? this.app.server.previewNotes : where === 'live' ? this.app.server.liveNotes : notesAt(this.app.server.teamNotes, where, serviceIndex);
    this.slideNote = { where, item: item.id, idx, text: sl?.raw_text, tag: sl?.tag || String(idx + 1), title: item.title, note: noteOf(notes, idx), was: noteOf(notes, idx), had: !!noteOf(notes, idx), scope: noteScope(item, idx) };
  };

  closeSlideNote = async () => {
    if (await this.#discard(this.slideNote.note !== this.slideNote.was)) this.slideNote = null;
  };

  saveSlideNote = async (note = this.slideNote?.note ?? '') => {
    const m = this.slideNote;
    if (!m || m.saving) return;
    m.saving = true;
    try {
      await api.setSlideNote(m.where, m.item, m.idx, note, m.text);
      if (this.slideNote === m) this.slideNote = null;
    } catch (e) {
      alert(`${this.app.t('team_note_failed')}: ${e.message}`);
    } finally {
      m.saving = false;
    }
  };

  constructor(app) {
    this.app = app;
  }
}
