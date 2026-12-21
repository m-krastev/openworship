// The Settings dialog's draft (components/SettingsDialog.svelte). The draft is a copy of the
// settings taken when the dialog opens; every state update from the server brings a new settings
// object, and none of those may replace what the operator is editing.

/** A plain deep copy of settings (JSON data only). */
export function copySettings(settings) {
  return settings ? JSON.parse(JSON.stringify(settings)) : null;
}

const same = (a, b) => JSON.stringify(a) === JSON.stringify(b);

/**
 * What OK / Apply saves: the settings as they are now (`latest`, which may have changed while the
 * dialog was open: a shortcut, the projector screen, the OBS folder, another console), with the
 * fields the operator changed in the dialog (`draft` against `base`, the copy it started from).
 */
export function settingsToSave(base, draft, latest) {
  if (!latest) return draft;
  if (!base) return { ...latest, ...draft };
  const out = { ...latest };
  for (const key of Object.keys(draft)) {
    if (!same(draft[key], base[key])) out[key] = draft[key];
  }
  return out;
}
