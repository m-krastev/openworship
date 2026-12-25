import { api } from '../api.js';
import { ask } from '../ask.js';
import { noteOf, noteScope, notesAt } from '../slideNotes.js';

/** The small text dialogs: Quick Edit of a slide, a service item's note, a team note on a slide. */
export class Editors {
  // Quick Edit modal
  quickEdit = $state(null); // { songId, openlpKey, tag, rawText }
  note = $state(null); // { index, title, notes }
  slideNote = $state(null); // { where, serviceIndex, idx, tag, title, note, had, scope } (team note on a slide)
  // The small editors ask before they throw typed text away, as the song editor does.
  #discard = async (changed) => !changed || (await ask(this.app.t('discard_changes'), this.app.t('ask_discard'), { no: this.app.t('ask_keep_editing') }));

  // Quick Edit
  openQuickEdit = (item, slide) => {
    if (!item?.source_id || !slide?.openlp_key) return;
    this.quickEdit = {
      songId: item.source_id,
      openlpKey: slide.openlp_key,
      tag: slide.tag,
      rawText: slide.raw_text,
      originalRawText: slide.raw_text
    };
  };

  closeQuickEdit = async () => {
    if (await this.#discard(this.quickEdit.rawText !== this.quickEdit.originalRawText)) this.quickEdit = null;
  };

  saveQuickEdit = async () => {
    if (!this.quickEdit) return;
    await api.quickEditSong(this.quickEdit.songId, this.quickEdit.openlpKey, this.quickEdit.rawText, this.quickEdit.originalRawText);
    this.quickEdit = null;
  };

  closeNote = async () => {
    if (await this.#discard(this.note.notes !== (this.app.server.service[this.note.index]?.notes || ''))) this.note = null;
  };

  saveNote = async () => {
    if (!this.note) return;
    await api.serviceNotes(this.note.index, this.note.notes);
    this.note = null;
  };

  openSlideNote = ({ where, item, sl, idx, serviceIndex = null }) => {
    if (!item) return;
    const notes = where === 'preview' ? this.app.server.previewNotes : where === 'live' ? this.app.server.liveNotes : notesAt(this.app.server.teamNotes, where, serviceIndex);
    this.slideNote = { where, serviceIndex, idx, tag: sl?.tag || String(idx + 1), title: item.title, note: noteOf(notes, idx), was: noteOf(notes, idx), had: !!noteOf(notes, idx), scope: noteScope(item, idx) };
  };

  closeSlideNote = async () => {
    if (await this.#discard(this.slideNote.note !== this.slideNote.was)) this.slideNote = null;
  };

  saveSlideNote = async (note = this.slideNote?.note ?? '') => {
    if (!this.slideNote) return;
    const m = this.slideNote;
    try {
      await api.setSlideNote(m.where, m.idx, note, m.serviceIndex);
      this.slideNote = null;
    } catch (e) {
      alert(`${this.app.t('team_note_failed')}: ${e.message}`);
    }
  };

  constructor(app) {
    this.app = app;
  }
}
