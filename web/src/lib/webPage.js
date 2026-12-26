// Web pages as service items: what the console makes of the server's look at an address
// (src/webpage.rs).
import { WEB_STRINGS } from './i18n_web.js';

/** Reasons that no "Show anyway" can help with. */
const NO_USE = ['address', 'own', 'private', 'refuses', 'closed', 'no_browser'];

export function canShowAnyway(why) {
  return !!why && !NO_USE.includes(why);
}

/** The address for the projector's frame: whatever came in, only a web page may run there. */
export function frameUrl(url) {
  return /^https?:\/\//i.test(url ?? '') ? url : 'about:blank';
}

/** What to say about an address that was refused: the server's code, or an error of another kind. */
export function errorText(t, message) {
  const key = `web_why_${message}`;
  return key in WEB_STRINGS.en ? t(key) : t('error_msg').replace('{msg}', message);
}

/** Can it be added? A page that doesn't answer now can (the hall may have no internet today). */
export function canAdd(found) {
  return !!found && !['address', 'own', 'private'].includes(found.why);
}

/** What to say about the page that was looked at: { key, tone: 'ok' | 'warn' }. */
export function verdict(found) {
  if (!found) return null;
  if (found.why) return { key: `web_why_${found.why}`, tone: 'warn' };
  if (found.status >= 400) return { key: 'web_found_refused', tone: 'warn' };
  return { key: found.embeds ? 'web_found_embeds' : 'web_found_window', tone: 'ok' };
}

/** The zooms there are, in percent (src/web_control.rs). */
export const ZOOMS = [100, 125, 150, 200];

/** Where in the picture the mouse is, from 0 to 1 each way; null beside it. (The picture keeps its
    shape inside the box of its <img>.) */
export function pointOnPicture(img, { clientX, clientY }) {
  const box = img.getBoundingClientRect();
  const scale = Math.min(box.width / img.naturalWidth, box.height / img.naturalHeight);
  const x = (clientX - box.left - box.width / 2) / (img.naturalWidth * scale) + 0.5;
  const y = (clientY - box.top - box.height / 2) / (img.naturalHeight * scale) + 0.5;
  return x >= 0 && x <= 1 && y >= 0 && y <= 1 ? { x, y } : null;
}

/** Should it get a window of its own? Only when the server saw that the site wants that. */
export function wantsWindow(found) {
  return found?.embeds === false;
}
