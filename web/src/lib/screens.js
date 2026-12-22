/** Is this console open on the computer that runs OpenWorship? */
export const isLocalConsole = ['127.0.0.1', 'localhost', '[::1]', '::1'].includes(globalThis.location?.hostname);

/**
 * The monitors as the program sees them (src/screens.rs): on Windows, with nothing to allow in the
 * browser. Elsewhere, and on another device, none: then the browser is asked.
 */
export async function programScreens(word) {
  if (!isLocalConsole) return [];
  const list = await fetch('/api/display/screens')
    .then((r) => (r.ok ? r.json() : []))
    .catch(() => []);
  return list.map((sc, i) => ({ ...sc, label: `${word} ${i + 1}${sc.label ? ` · ${sc.label}` : ''}` }));
}
