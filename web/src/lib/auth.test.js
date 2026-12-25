import test from 'node:test';
import assert from 'node:assert/strict';
import { loginUrl, needsLogin, pageOf, portError, safeNext, waitSeconds } from './auth.js';

test('after login only paths on this server', () => {
  assert.equal(safeNext('/remote'), '/remote');
  assert.equal(safeNext('/remote?tab=service'), '/remote?tab=service');
  assert.equal(safeNext('//evil.example.com/x'), '/control');
  assert.equal(safeNext('/\\evil.example.com'), '/control');
  assert.equal(safeNext('https://evil.example.com'), '/control');
  assert.equal(safeNext('/login?next=/remote'), '/control');
  assert.equal(safeNext(null, '/remote'), '/remote');
  assert.equal(safeNext('/loginx'), '/loginx');
});

test('login address comes back to the page', () => {
  assert.equal(loginUrl({ pathname: '/remote', search: '?tab=live' }), '/login?next=%2Fremote%3Ftab%3Dlive');
  assert.equal(loginUrl({ pathname: '/', search: '' }), '/login?next=%2F');
});

test('which pages must log in', () => {
  const none = { access: 'none', allow_viewers: true };
  assert.equal(needsLogin(none, '/remote'), true);
  assert.equal(needsLogin(none, '/control'), true);
  assert.equal(needsLogin(none, '/'), true);
  assert.equal(needsLogin(none, '/display'), false);
  assert.equal(needsLogin(none, '/chords/'), false);
  assert.equal(needsLogin({ ...none, allow_viewers: false }, '/obs'), true);
  for (const access of ['local', 'open', 'device']) assert.equal(needsLogin({ access }, '/remote'), false);
  assert.equal(needsLogin(null, '/remote'), false, 'no answer: stay');
});

test('why a port was refused, and the one to use instead', () => {
  assert.deepEqual(portError('port_in_use 4318'), { code: 'port_in_use', suggest: 4318 });
  assert.deepEqual(portError('port_in_use'), { code: 'port_in_use', suggest: null });
  assert.deepEqual(portError('port_low'), { code: 'port_low', suggest: null });
  assert.deepEqual(portError('disk full 100'), { code: 'disk full 100', suggest: null });
});

test('page names and waits', () => {
  assert.equal(pageOf('/remote/'), 'remote');
  assert.equal(pageOf('/'), 'control');
  assert.equal(waitSeconds({ retry_after: 2.2 }), 3);
  assert.equal(waitSeconds({ retry_after: null }), 0);
  assert.equal(waitSeconds(null), 0);
});
