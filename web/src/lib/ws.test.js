import test from 'node:test';
import assert from 'node:assert/strict';
import { BACKOFF_STEPS, createWsClient, nextBackoffMs } from './wsClient.js';

function makeStore(initial) {
  let value = initial;
  const history = [];
  return {
    get value() {
      return value;
    },
    history,
    set(v) {
      value = v;
      history.push(v);
    },
  };
}

function makeFakeEnv(staleTimeoutMs = 45_000) {
  const sockets = [];
  const timers = new Map();
  let nextTimerId = 1;
  const docListeners = new Map();
  const winListeners = new Map();
  let accessChecks = 0;
  let clock = 1_000_000;

  class FakeWebSocket {
    static CONNECTING = 0;
    static OPEN = 1;
    static CLOSING = 2;
    static CLOSED = 3;

    constructor(url) {
      this.url = url;
      this.readyState = FakeWebSocket.CONNECTING;
      this.closedCalls = 0;
      sockets.push(this);
    }

    open() {
      this.readyState = FakeWebSocket.OPEN;
      this.onopen?.();
    }

    receive(payload) {
      const data = typeof payload === 'string' ? payload : JSON.stringify(payload);
      this.onmessage?.({ data });
    }

    close() {
      this.closedCalls += 1;
      if (this.readyState === FakeWebSocket.CLOSED) return;
      this.readyState = FakeWebSocket.CLOSED;
      this.onclose?.();
    }
  }

  const snapshot = makeStore(null);
  const connected = makeStore(false);
  const doc = {
    visibilityState: 'visible',
    addEventListener(type, fn) {
      docListeners.set(type, fn);
    },
  };
  const win = {
    addEventListener(type, fn) {
      winListeners.set(type, fn);
    },
  };

  const client = createWsClient({
    WebSocket: FakeWebSocket,
    location: { protocol: 'http:', host: '127.0.0.1:4317', pathname: '/control' },
    document: doc,
    window: win,
    setTimeout(fn, delay) {
      const id = nextTimerId++;
      timers.set(id, { fn, delay });
      return id;
    },
    clearTimeout(id) {
      timers.delete(id);
    },
    checkAccess() {
      accessChecks += 1;
    },
    snapshot,
    connected,
    staleTimeoutMs,
    now: () => clock,
  });

  function fireAllTimers() {
    const entries = [...timers.entries()];
    timers.clear();
    for (const [, t] of entries) t.fn();
  }

  function pendingDelays() {
    return [...timers.values()].map((t) => t.delay);
  }

  return {
    client,
    sleep(ms) {
      clock += ms;
    },
    sockets,
    timers,
    snapshot,
    connected,
    doc,
    fireVisibility(state) {
      doc.visibilityState = state;
      docListeners.get('visibilitychange')?.();
    },
    fireOnline() {
      winListeners.get('online')?.();
    },
    fireAllTimers,
    pendingDelays,
    get accessChecks() {
      return accessChecks;
    },
  };
}

test('exponential backoff steps cap at 5000ms and reset on open', () => {
  assert.deepEqual(
    [0, 1, 2, 3, 4, 5, 6].map(nextBackoffMs),
    [400, 800, 1600, 3000, 5000, 5000, 5000],
  );

  const env = makeFakeEnv();
  env.client.connect();
  assert.equal(env.sockets.length, 1);

  const observed = [];
  for (let i = 0; i < BACKOFF_STEPS.length + 2; i++) {
    env.sockets.at(-1).close();
    observed.push(env.pendingDelays()[0]);
    env.fireAllTimers();
  }
  assert.deepEqual(observed, [400, 800, 1600, 3000, 5000, 5000, 5000]);

  // Successful open resets backoff back to 400ms.
  env.sockets.at(-1).open();
  assert.equal(env.connected.value, true);
  env.sockets.at(-1).close();
  assert.equal(env.connected.value, false);
  assert.deepEqual(env.pendingDelays(), [400]);
});

test('visibilitychange does not open duplicate socket while CONNECTING or OPEN', () => {
  const env = makeFakeEnv();
  env.client.connect();
  assert.equal(env.sockets.length, 1);

  // Socket is still CONNECTING: visibilitychange must not spawn a second socket.
  env.fireVisibility('visible');
  assert.equal(env.sockets.length, 1);

  // Socket is OPEN: visibilitychange must not spawn a second socket.
  env.sockets[0].open();
  env.fireVisibility('visible');
  assert.equal(env.sockets.length, 1);

  // Once closed (waiting on retry timer), visibilitychange reconnects immediately.
  env.sockets[0].close();
  assert.equal(env.pendingDelays().length, 1);
  env.fireVisibility('visible');
  assert.equal(env.sockets.length, 2);
});

test('online event triggers immediate reconnect and resets backoff without duplicating active sockets', () => {
  const env = makeFakeEnv();
  env.client.connect();

  // Fail twice so backoff has escalated.
  env.sockets.at(-1).close();
  env.fireAllTimers();
  env.sockets.at(-1).close();
  assert.deepEqual(env.pendingDelays(), [800]);

  // Network returns: immediate reconnect, and if that fails backoff starts at 400ms again.
  env.fireOnline();
  assert.equal(env.sockets.length, 3);
  env.sockets.at(-1).close();
  assert.deepEqual(env.pendingDelays(), [400]);

  // When already CONNECTING or OPEN, online does not open a duplicate socket.
  env.fireAllTimers();
  assert.equal(env.sockets.length, 4);
  env.fireOnline();
  assert.equal(env.sockets.length, 4);
  env.sockets.at(-1).open();
  env.fireOnline();
  assert.equal(env.sockets.length, 4);
});

test('server ping heartbeat keeps connection alive without polluting snapshot store', () => {
  const env = makeFakeEnv(45_000);
  env.client.connect();
  const sock = env.sockets[0];
  sock.open();

  // Stale timer is armed at 45s.
  assert.deepEqual(env.pendingDelays(), [45_000]);

  // Real snapshot reaches the store.
  sock.receive({ version: 1, layers: { mask: 'normal' } });
  assert.deepEqual(env.snapshot.value, { version: 1, layers: { mask: 'normal' } });
  assert.equal(env.snapshot.history.length, 1);

  // App-level ping resets the stale watchdog but does NOT update snapshot.
  sock.receive({ type: 'ping' });
  assert.equal(env.snapshot.history.length, 1);
  assert.deepEqual(env.pendingDelays(), [45_000]);

  // If the stale watchdog fires (no messages/pings for 45s), the socket is closed and reconnects.
  env.fireAllTimers();
  assert.equal(sock.closedCalls, 1);
  assert.equal(env.connected.value, false);
  assert.deepEqual(env.pendingDelays(), [400]);
  env.fireAllTimers();
  assert.equal(env.sockets.length, 2);
});

test('a page looked at again after sleep does not trust a connection that went quiet', () => {
  const env = makeFakeEnv();
  env.client.connect();
  env.sockets[0].open();
  env.sleep(19_000);
  env.fireVisibility('visible');
  assert.equal(env.sockets.length, 1, 'heard from the server lately');
  env.sleep(3_600_000);
  env.fireVisibility('visible');
  assert.equal(env.connected.value, false);
  assert.equal(env.sockets.length, 2, 'a new connection at once, without waiting for the watchdog');
  env.sockets[1].open();
  assert.equal(env.connected.value, true);
  // What the old one still says is ignored.
  env.sockets[0].receive({ version: 1 });
  assert.equal(env.snapshot.value, null);
});

test('a connection that never comes up is given up, also when the browser reports no close', () => {
  const env = makeFakeEnv();
  env.client.connect();
  env.sockets[0].close = function () { this.closedCalls += 1; };
  assert.deepEqual(env.pendingDelays(), [10_000]);
  env.fireAllTimers();
  assert.equal(env.sockets[0].closedCalls, 1);
  assert.deepEqual(env.pendingDelays(), [400]);
  env.fireAllTimers();
  assert.equal(env.sockets.length, 2);
});
