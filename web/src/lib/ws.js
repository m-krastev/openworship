import { writable } from 'svelte/store';
import { checkAccess } from './auth.js';
import { createWsClient } from './wsClient.js';

export const snapshot = writable(null);
export const connected = writable(false);

let defaultClient = null;

export function connectWs() {
  if (!defaultClient) {
    defaultClient = createWsClient({
      snapshot,
      connected,
      checkAccess,
    });
  }
  defaultClient.connect();
}
