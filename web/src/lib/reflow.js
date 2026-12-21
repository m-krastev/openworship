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
