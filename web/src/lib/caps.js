// "Display song lyrics in ALL CAPS" (Settings > General): capitals for song slides only. Bible
// verses, custom slides and anything else keep their own spelling.

/** Section types of slides that are not song lyrics. */
const NOT_LYRICS = new Set(['bible', 'custom']);

/** Capitals for this slide? `slide.section_type` says whether it is a song's (verse, chorus…). */
export function capsForSlide(allCaps, slide) {
  return !!allCaps && !!slide && !slide.image && !NOT_LYRICS.has(slide.section_type);
}

/** Capitals for this service item's slides? */
export function capsForItem(allCaps, item) {
  return !!allCaps && item?.kind === 'song';
}
