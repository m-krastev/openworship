/**
 * Parse a ChordPro line like "[G]Хвалете с [Em]възторг" into segments
 * for rendering chords above lyrics on /stage.
 */
export function parseChordLine(line) {
  const segments = [];
  const regex = /\[([A-GH][A-Za-z0-9#b/+\-°Δ()]*)\]/g;
  let lastIndex = 0;
  let pendingChord = '';
  let match;

  while ((match = regex.exec(line)) !== null) {
    const textBefore = line.slice(lastIndex, match.index);
    if (textBefore.length > 0 || pendingChord) {
      segments.push({ chord: pendingChord, text: textBefore });
    }
    pendingChord = match[1];
    lastIndex = regex.lastIndex;
  }

  const tail = line.slice(lastIndex);
  if (tail.length > 0 || pendingChord) {
    segments.push({ chord: pendingChord, text: tail });
  }
  return segments;
}

export function sectionColor(sectionType) {
  switch (sectionType) {
    case 'verse':
      return '#2563eb';
    case 'chorus':
      return '#d97706';
    case 'bridge':
      return '#7c3aed';
    case 'pre_chorus':
      return '#0891b2';
    case 'bible':
      return '#059669';
    case 'custom':
      return '#4f46e5';
    default:
      return '#475569';
  }
}
