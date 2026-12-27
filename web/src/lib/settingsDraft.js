// The Settings dialog's draft (components/SettingsDialog.svelte): a copy of the settings that the
// fields change. Every change is saved as soon as it is made; what is still being typed stays in
// the draft, and no state update from the server may replace it.

/** A plain deep copy of settings (JSON data only). */
export function copySettings(settings) {
  return settings ? JSON.parse(JSON.stringify(settings)) : null;
}

const same = (a, b) => JSON.stringify(a) === JSON.stringify(b);

/** The fields the operator changed in the dialog (`draft` against `base`, the copy it started
    from): only these are saved, so whatever changed meanwhile elsewhere stays. */
export function changedSettings(base, draft) {
  return Object.fromEntries(Object.entries(draft).filter(([key, value]) => !same(value, base?.[key])));
}

/** The draft after the server has new settings (`now`): fields the operator hasn't changed since
    `base` follow it, the others keep the operator's value. */
export function followSettings(base, draft, now) {
  const out = copySettings(now);
  for (const key of Object.keys(draft)) {
    if (!same(draft[key], base?.[key])) out[key] = draft[key];
  }
  return out;
}

const LIMITS = { default_loop_interval_secs: [1, 180], fade_out_secs: [0, 10], transition_ms: [50, 3000], display_width: [320, 32767], display_height: [240, 32767] };

/** Numbers as the server takes them: whole and within their limits; an emptied field goes back to
    what it was. */
export function wholeNumbers(base, draft) {
  const out = { ...draft };
  for (const key of Object.keys(base)) {
    if (typeof base[key] !== 'number' || Number.isInteger(base[key]) === false || draft[key] === base[key]) continue;
    const n = draft[key] === '' || draft[key] == null ? NaN : Math.round(Number(draft[key]));
    const [min, max] = LIMITS[key] ?? [-32768, 1e9];
    out[key] = Number.isFinite(n) ? Math.max(min, Math.min(max, n)) : base[key];
  }
  return out;
}
