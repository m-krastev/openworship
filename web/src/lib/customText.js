// The custom slide editor's one text box <-> the slides stored in OpenLP's custom_slide.
// Slides are separated by a blank line, or by a line holding only [===] when a slide itself
// has blank lines (OpenLP allows them): then only [===] separates slides, so opening and
// saving a custom slide never splits one of its slides in two.

const SEPARATOR_LINE = /^[ \t]*\[===\][ \t]*$/m;

/** The editor text for these slides. */
export function customSlidesToText(slides) {
  const hasBlankLine = slides.some((s) => /\n[ \t]*\r?\n/.test(s));
  return slides.join(hasBlankLine ? '\n[===]\n' : '\n\n');
}

/** The slides typed in the editor (empty ones left out). */
export function customTextToSlides(text) {
  const parts = SEPARATOR_LINE.test(text)
    ? text.split(/\r?\n?^[ \t]*\[===\][ \t]*$\r?\n?/m)
    : text.split(/\n\s*\n/);
  return parts.map((x) => x.trim()).filter(Boolean);
}

/** (line) => does a slide end there? For the formatting buttons, whose tags stay inside a slide. */
export const customTextEnds = (text) => (SEPARATOR_LINE.test(text) ? (line) => SEPARATOR_LINE.test(line) : (line) => !line.trim());
