// What the console says about a download from YouTube (src/youtube): the job as the server tells it.
import { YOUTUBE_STRINGS } from './i18n_youtube.js';

/** Those an operator puts right in Settings: yt-dlp is missing or too old. */
const FOR_SETTINGS = ['no_program', 'too_old', 'outdated', 'cannot_run', 'failed'];
export const needsSettings = (code) => FOR_SETTINGS.includes(code);

export const isRunning = (job) => ['looking', 'downloading', 'joining'].includes(job?.phase);

/** The sentence for one of the server's codes; anything else it says is "could not be downloaded". */
export function errorText(t, code) {
  const key = `yt_err_${code}`;
  return t(key in YOUTUBE_STRINGS.en ? key : 'yt_err_failed');
}

const mb = (bytes) => String(Math.round(bytes / 1e6));

/** Beside the bar: "12 of 45 MB". */
export function sizeText(t, job) {
  if (job.phase !== 'downloading' || !job.bytes) return '';
  return job.total ? t('yt_mb_of').replace('{n}', mb(job.bytes)).replace('{all}', mb(job.total)) : t('yt_mb').replace('{n}', mb(job.bytes));
}

/** For <progress>: undefined while nobody knows how much there is. */
export const fraction = (job) => (job.phase === 'downloading' && job.total ? Math.min(1, job.bytes / job.total) : undefined);
