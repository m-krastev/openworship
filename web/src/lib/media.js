// mpv and PDFium come in the OpenWorship package, next to openworship.exe (OpenWorship never
// downloads them), and Settings → General chooses the audio output mpv plays through. The API
// calls and the small pieces of logic the console's Media tab, the Presentations tab and the
// Settings dialog share.

async function req(url, opts = {}) {
  const res = await fetch(url, { headers: { 'Content-Type': 'application/json' }, ...opts });
  if (!res.ok) {
    const msg = await res.text().catch(() => res.statusText);
    throw new Error(msg || res.statusText);
  }
  return res.status === 204 ? null : res.json();
}

export const mediaApi = {
  /** `{ available, selected, selected_description, missing, devices, error }`; only answers
   * the computer running OpenWorship (it starts mpv to ask it). */
  audioDevices: () => req('/api/mpv/audio-devices'),
  setAudioDevice: (name, description) =>
    req('/api/mpv/audio-device', { method: 'POST', body: JSON.stringify({ name, description }) })
};

/** mpv's name for the system's default output. */
export const AUTO_DEVICE = 'auto';

/** The pages the console may choose this computer's audio output from. */
export function isThisComputer(hostname) {
  return ['127.0.0.1', 'localhost', '[::1]', '::1'].includes(hostname);
}

/**
 * The audio output list: the system default first, then mpv's outputs (`devices`, as the
 * server lists them, or null while not known). A chosen output that isn't in a known list
 * (unplugged) stays in it, marked, so the operator sees what was chosen.
 * Each option: `{ value, label, description, missing }`.
 */
export function deviceOptions(devices, selected, selectedDescription, t) {
  const out = [{ value: AUTO_DEVICE, label: t('audio_device_auto'), description: '', missing: false }];
  for (const d of devices || []) {
    if (!d?.name || d.name === AUTO_DEVICE || out.some((o) => o.value === d.name)) continue;
    const description = (d.description || '').trim();
    out.push({ value: d.name, label: description || d.name, description, missing: false });
  }
  // Two outputs with the same description ("Speakers" on two cards): tell them apart.
  const count = new Map();
  for (const o of out) count.set(o.label, (count.get(o.label) || 0) + 1);
  for (const o of out) {
    if (o.value !== AUTO_DEVICE && count.get(o.label) > 1) o.label = `${o.label} (${o.value})`;
  }
  if (selected && selected !== AUTO_DEVICE && !out.some((o) => o.value === selected)) {
    const name = (selectedDescription || '').trim() || selected;
    const known = Array.isArray(devices);
    out.push({
      value: selected,
      label: known ? t('audio_device_not_connected').replace('{name}', name) : name,
      description: (selectedDescription || '').trim(),
      missing: known
    });
  }
  return out;
}

/** The warning when the chosen output is unplugged (`missing`: its description), or ''. */
export function missingDeviceText(t, missing) {
  return missing ? t('audio_device_missing_status').replace('{name}', missing) : '';
}

/**
 * "X was not found; the package includes it next to openworship.exe ({files})": `key` is the
 * message, `files` what the server says the package holds (Windows names when it doesn't say).
 */
export function bundledMissingText(t, key, files, fallback) {
  return t(key).replaceAll('{files}', (files || '').trim() || fallback);
}

export const MPV_FILES = 'mpv.exe, vulkan-1.dll';
export const PDFIUM_FILES = 'pdfium.dll';
