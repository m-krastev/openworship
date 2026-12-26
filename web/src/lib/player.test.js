import test from 'node:test';
import assert from 'node:assert/strict';
import { playerPosition, playerSubject, playerTime, soundOnly } from './player.js';
import { mediaLabel } from './items.js';

test('the time counts on from what the server sent', () => {
  const mpv = { playing: true, paused: false, position: 10, position_at: 1000, duration: 60 };
  assert.equal(playerPosition(mpv, 3500), 12.5);
  assert.equal(playerPosition(mpv, 0), 10, 'a clock that is behind');
  assert.equal(playerPosition(mpv, 900000), 60, 'not past the end');
  assert.equal(playerPosition({ ...mpv, paused: true }, 900000), 10);
  assert.equal(playerPosition({ ...mpv, playing: false }, 3500), 0);
  assert.equal(playerPosition(undefined, 1), 0);
});

test('the time as text', () => {
  assert.equal(playerTime(75.9, 270), '01:15 / 04:30');
  assert.equal(playerTime(75, 0), '01:15');
  assert.equal(playerTime(3725, 7200), '1:02:05 / 2:00:00');
});

test('a video: while it plays, and after it ended while it is live', () => {
  const item = { kind: 'media', media_path: 'C:\\Видео\\клип.mp4' };
  const on = playerSubject({ playing: true, file: item.media_path }, item);
  assert.deepEqual([on.name, on.song, on.audio, on.replay], ['клип.mp4', false, false, true]);
  assert.equal(playerSubject({ playing: false, file: item.media_path }, item).replay, true);
  // Only to be heard: it says so before, while and after it plays.
  const heard = { ...item, play: { audio_only: true } };
  assert.equal(playerSubject({ playing: false }, heard).audio, true);
  assert.equal(playerSubject({ playing: true, audio_only: true, file: item.media_path }, null).audio, true);
  assert.deepEqual([heard, item, { kind: 'song', play: heard.play }].map(soundOnly), [true, false, false]);
  // Started from the Media tab: there only while it plays.
  assert.equal(playerSubject({ playing: true, file: '/a/b.MP3' }, null).audio, true);
  assert.equal(playerSubject({ playing: false, file: '/a/b.mp3' }, null), null);
  assert.equal(playerSubject(undefined, { kind: 'song' }), null);
});

test("a song's own audio, and a video over a song", () => {
  const song = { kind: 'song', background_audio: ['/a/1.mp3', '/a/2.mp3'] };
  const s = playerSubject({ playing: true, file: '/a/2.mp3' }, song);
  assert.deepEqual([s.name, s.more, s.song, s.replay], ['2.mp3', 1, true, true]);
  assert.equal(playerSubject({ playing: false, file: '/x.mp4' }, song).name, '1.mp3');
  const v = playerSubject({ playing: true, file: '/x.mp4' }, song);
  assert.deepEqual([v.name, v.song, v.replay], ['x.mp4', false, false]);
});

test('a playlist goes by its track, also over a song with its own audio', () => {
  const playlist = { id: 'p', name: 'Преди службата', track: 't2', title: 'две.mp3', position: 2, count: 3 };
  const song = { kind: 'song', background_audio: ['/a/1.mp3'] };
  const s = playerSubject({ playing: true, file: '/m/две.mp3', playlist }, song);
  assert.deepEqual([s.name, s.song, s.audio, s.playlist], ['две.mp3', false, true, playlist]);
  // Over: the song's own audio is offered again.
  assert.equal(playerSubject({ playing: false, file: '/m/две.mp3' }, song).replay, true);
});

test('a video out of a service file goes by its title, not by its hash', () => {
  const file = `C:\\x\\${'ab12'.repeat(16)}.mp4`;
  assert.equal(mediaLabel(file, 'Поздрав.mp4'), 'Поздрав.mp4');
  assert.equal(mediaLabel('C:\\Видео\\клип.mp4', 'Друго'), 'клип.mp4');
  const item = { kind: 'media', title: 'Поздрав.mp4', media_path: file };
  assert.equal(playerSubject({ playing: true, file }, item).name, 'Поздрав.mp4');
});
