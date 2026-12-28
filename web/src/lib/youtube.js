// What the console says about a download from YouTube (src/youtube): the job as the server tells it.
import { YOUTUBE_STRINGS } from './i18n_youtube.js';

/** How the picture is compressed, as the server takes it (src/youtube/formats.rs). */
export const FORMATS = ['h264', 'vp9', 'av1', 'best'];

/** The picture's lines at most. YouTube has more than 1080 only in the newer formats. */
export const qualities = (format) => (!format || format === 'h264' ? [1080, 720, 480, 360] : [2160, 1440, 1080, 720, 480, 360]);

/** Megabytes a second; 0: as fast as it goes. */
export const RATES = [0, 1, 2, 5, 10];

/** The browsers whose sign-in yt-dlp can use, by its own names. */
export const BROWSERS = { firefox: 'Firefox', chrome: 'Chrome', edge: 'Edge', brave: 'Brave', opera: 'Opera', vivaldi: 'Vivaldi', safari: 'Safari' };

/** Those an operator puts right in Settings: yt-dlp is missing or too old. */
const FOR_SETTINGS = ['no_program', 'too_old', 'outdated', 'cannot_run', 'failed', 'option', 'cookies', 'no_h264'];
export const needsSettings = (code) => FOR_SETTINGS.includes(code);

/** Those that may be over the next time; the rest are about the video itself, or need Settings first. */
const PASSING = ['offline', 'slow', 'bot', 'disk_full', 'outdated', 'failed', 'option', 'cookies', 'not_added', 'not_saved'];
export const worthAgain = (code) => PASSING.includes(code);

export const isRunning = (job) => ['looking', 'downloading', 'joining'].includes(job?.phase);

/** The sentence for one of the server's codes; anything else it says is "could not be downloaded". */
export function errorText(t, code) {
  const key = `yt_err_${code}`;
  return t(key in YOUTUBE_STRINGS.en ? key : 'yt_err_failed');
}

/** The same with what yt-dlp had against one of the operator's own options, which only this computer is told. */
export const failedText = (t, { error, detail }) => errorText(t, error).replace('{why}', () => (error === 'option' && detail ? ` (${detail})` : ''));

/** Not yt-dlp's doing, or said already. */
const NOT_THE_OPTIONS = ['option', 'cookies', 'cannot_run', 'too_old', 'live', 'too_big', 'disk_full', 'not_saved', 'not_joined', 'not_added'];
/** The operator's own options are the first thing to suspect. */
export const maybeOptions = (job) => job?.phase === 'failed' && !!job.options && !NOT_THE_OPTIONS.includes(job.error);

const mb = (bytes) => String(Math.round(bytes / 1e6));

/** Beside the bar: "12 of 45 MB". */
export function sizeText(t, job) {
  if (job.phase !== 'downloading' || !job.bytes) return '';
  return job.total ? t('yt_mb_of').replace('{n}', mb(job.bytes)).replace('{all}', mb(job.total)) : t('yt_mb').replace('{n}', mb(job.bytes));
}

/** For <progress>: undefined while nobody knows how much there is. */
export const fraction = (job) => (job.phase === 'downloading' && job.total ? Math.min(1, job.bytes / job.total) : undefined);
