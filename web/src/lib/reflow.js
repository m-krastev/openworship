/**
 * Compute an optimal responsive font size (in vw/vh-aware clamp) for /display
 * based on text length and line count so slides never overflow or clip.
 */
export function computeDisplayFontVw(text) {
  if (!text) return 4.2;
  const lines = text.split('\n').filter((l) => l.trim().length > 0);
  const lineCount = Math.max(lines.length, 1);
  const longestLine = Math.max(...lines.map((l) => l.length), 1);
  const totalChars = text.length;

  let size = 4.6;
  if (lineCount >= 7 || totalChars > 340) size = 2.6;
  else if (lineCount >= 5 || totalChars > 240) size = 3.1;
  else if (lineCount >= 4 || totalChars > 160) size = 3.7;
  else if (longestLine > 48) size = 3.5;

  return Math.max(2.2, Math.min(4.8, size));
}

/**
 * Smart Reflow for /obs lower-thirds:
 * Keep at most 2 crisp lines, splitting long single-line Bible verses cleanly at clause/punctuation boundaries.
 */
export function formatLowerThirdLines(text) {
  if (!text) return [];
  const rawLines = text
    .split('\n')
    .map((l) => l.trim())
    .filter(Boolean);

  if (rawLines.length >= 2) {
    return rawLines.slice(0, 2);
  }

  const single = rawLines[0] || '';
  if (single.length <= 72) return [single];

  // Try splitting near the middle on punctuation or space
  const mid = Math.floor(single.length / 2);
  let splitIdx = -1;
  for (let offset = 0; offset <= 24; offset++) {
    const right = mid + offset;
    const left = mid - offset;
    if (right < single.length && /[,;:.!?—–]/.test(single[right])) {
      splitIdx = right + 1;
      break;
    }
    if (left > 10 && /[,;:.!?—–]/.test(single[left])) {
      splitIdx = left + 1;
      break;
    }
  }
  if (splitIdx === -1) {
    splitIdx = single.lastIndexOf(' ', mid);
    if (splitIdx < 10) splitIdx = single.indexOf(' ', mid);
  }
  if (splitIdx > 0 && splitIdx < single.length) {
    return [single.slice(0, splitIdx).trim(), single.slice(splitIdx).trim()];
  }
  return [single];
}
