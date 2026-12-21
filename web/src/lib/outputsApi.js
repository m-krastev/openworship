// Named outputs and which outputs each overlay shows on (src/outputs_api.rs).
import { goToLogin } from './auth.js';

async function req(url, opts = {}) {
  const res = await fetch(url, { headers: { 'Content-Type': 'application/json' }, ...opts });
  if (!res.ok) {
    const msg = await res.text().catch(() => res.statusText);
    if (res.status === 401 && msg.includes('login_required')) goToLogin();
    throw new Error(msg || `HTTP ${res.status}`);
  }
  return res.json();
}

/** Sent on the window when outputs change, so other panels reload their list. */
export const OUTPUTS_CHANGED = 'ow-outputs-changed';
const changed = (v) => {
  window.dispatchEvent(new CustomEvent(OUTPUTS_CHANGED));
  return v;
};

export const outputsApi = {
  /** -> { outputs: [output], prop_targets: { [overlay id]: [output id] } } */
  list: () => req('/api/outputs'),
  save: (o) => req(`/api/outputs/${encodeURIComponent(o.id)}`, { method: 'PUT', body: JSON.stringify(o) }).then(changed),
  remove: (id) => req(`/api/outputs/${encodeURIComponent(id)}`, { method: 'DELETE' }).then(changed),
  /** ids: output ids; [] = every output. -> { outputs, prop_targets } */
  setTargets: (overlayId, ids) =>
    req(`/api/overlays/${encodeURIComponent(overlayId)}/outputs`, { method: 'PUT', body: JSON.stringify({ outputs: ids }) }).then(changed)
};
