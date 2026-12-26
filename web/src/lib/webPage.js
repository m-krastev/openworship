// Web pages as service items: what the console makes of the server's look at an address
// (src/webpage.rs).

/** Reasons that no "Show anyway" can help with. */
const NO_USE = ['address', 'own', 'private', 'refuses', 'closed', 'no_browser'];

export function canShowAnyway(why) {
  return !!why && !NO_USE.includes(why);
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

/** Should it get a window of its own? Only when the server saw that the site wants that. */
export function wantsWindow(found) {
  return found?.embeds === false;
}
