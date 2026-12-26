// The player bar in the Live panel (components/PlayerBar.svelte): what mpv plays and where it is.
// The server sends a time and the moment it was true (MpvStatus in src/model.rs); the console
// counts on from there, so nothing is sent every second.
import { formatSecs } from './timers.js';
import { mediaLabel } from './items.js';

const AUDIO = /\.(mp3|wav|ogg|oga|flac|m4a|aac|wma|opus)$/i;

export const isAudioFile = (path) => AUDIO.test(path || '');

/** A media item that is only heard: an audio file, or a video with "Audio only". */
export const soundOnly = (item) => item?.kind === 'media' && (!!item.play?.audio_only || isAudioFile(item.media_path));

/** Seconds into the file at `nowMs` (the server's clock). */
export function playerPosition(mpv, nowMs) {
  if (!mpv?.playing) return 0;
  const moved = mpv.paused || !mpv.position_at ? 0 : Math.max(0, nowMs - mpv.position_at) / 1000;
  const pos = Math.max(0, (mpv.position || 0) + moved);
  return mpv.duration > 0 ? Math.min(pos, mpv.duration) : pos;
}

/** Music (what plays as sound only) and videos have a volume each: the one for the slider. */
export function volumeOf(mpv, music) {
  const kind = music ? 'music' : 'video';
  return { kind, label: `volume_${kind}`, value: Math.round(mpv?.[`${kind}_volume`] ?? 100) };
}

/** "01:15 / 04:30", or only the time while the length isn't known. */
export function playerTime(position, duration) {
  return duration > 0 ? `${formatSecs(position)} / ${formatSecs(duration)}` : formatSecs(position);
}

/**
 * What the bar is about, or null when there is nothing to show: whatever is playing, else the
 * live item's own video or audio, which can be started (again).
 *   { name, title, song, audio, replay, playlist }
 * `playlist`: the music playlist that plays (PlaylistStatus in src/model.rs), if it is one.
 */
export function playerSubject(mpv, liveItem) {
  const playlist = (mpv?.playing && mpv.playlist) || null;
  if (playlist) return { name: playlist.title, title: playlist.title, more: 0, song: false, audio: true, replay: false, playlist };
  const tracks = liveItem?.background_audio || [];
  const own = liveItem?.kind === 'media' ? liveItem.media_path : null;
  const file = (mpv?.playing && mpv.file) || own || tracks[0];
  if (!file) return null;
  const song = tracks.length > 0 && (!mpv?.playing || tracks.includes(mpv.file));
  return {
    name: mediaLabel(file, song || file === own ? liveItem.title : ''),
    title: song ? tracks.join('\n') : file,
    more: song ? tracks.length - 1 : 0,
    song,
    audio: song || isAudioFile(file) || (mpv?.playing ? !!mpv.audio_only : soundOnly(liveItem)),
    replay: song || !!own
  };
}
