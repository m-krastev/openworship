// Named outputs (src/outputs.rs): how a /display/<id> page draws what the server sent it, the
// outputs' addresses, and new outputs from presets.
import { validColor } from './layoutItems.js';

export const MAIN = 'main';
export const ASPECTS = { '16:9': [16, 9], '16:10': [16, 10], '4:3': [4, 3] };

/** The address of an output's page: the projector stays plain /display. */
export function outputPath(id) {
  return !id || id === MAIN ? '/display' : `/display/${encodeURIComponent(id)}`;
}

/** The output a page's address names: "/display/lobby" -> "lobby"; plain /display -> null. */
export function outputFromPath(pathname) {
  const m = /^\/display\/([a-z0-9][a-z0-9-]{0,23})\/*$/.exec(pathname || '');
  return m ? m[1] : null;
}

/**
 * How the display page draws an output (null or the projector at its defaults: exactly as
 * before outputs existed).
 * -> { background, pageStyle, frameStyle, aspect, lowerThird, key, footer, transparent, title }
 */
export function outputLook(out) {
  const o = out || {};
  const lower = o.mode === 'lower_third';
  const color = o.background === 'color' && validColor(o.background_color) ? o.background_color : null;
  // A lower third has no theme picture behind it: "theme" there means transparent.
  const transparent = o.background === 'transparent' || (lower && !color);
  const aspect = ASPECTS[o.aspect] || null;
  const lt = o.lower_third || {};
  const lowerThird = lower
    ? {
        pos: ['bottom', 'top', 'middle'].includes(lt.pos) ? lt.pos : 'bottom',
        align: ['center', 'left', 'right'].includes(lt.align) ? lt.align : 'center',
        size: Number(lt.size) > 0 ? Math.min(25, Number(lt.size)) : null,
        box: !!lt.box,
        ref: lt.ref !== false,
        lines: Math.max(0, Math.min(12, Math.round(Number(lt.lines) || 0)))
      }
    : null;
  return {
    background: transparent ? 'transparent' : color,
    pageStyle: transparent ? 'background: transparent;' : color ? `background: ${color};` : '',
    frameStyle: aspect
      ? `width: min(100vw, calc(100vh * ${aspect[0]} / ${aspect[1]})); height: min(100vh, calc(100vw * ${aspect[1]} / ${aspect[0]}));`
      : '',
    aspect: aspect ? o.aspect : null,
    lowerThird,
    key: JSON.stringify(lowerThird),
    footer: o.footer !== false,
    transparent,
    title: o.id && o.id !== MAIN ? `${o.name || o.id} · OpenWorship` : null
  };
}

/** "1920x1080" -> [1920, 1080], or null. */
export function parseResolution(text) {
  const m = /^\s*(\d{3,4})\s*[x×]\s*(\d{3,4})\s*$/i.exec(String(text ?? ''));
  return m ? [Number(m[1]), Number(m[2])] : null;
}

/** An id for a new output from its name: "Фоайе TV" -> "output-2" style when not Latin. */
export function idFromName(name, taken = []) {
  const base =
    String(name || '')
      .toLowerCase()
      .normalize('NFKD')
      .replace(/[^a-z0-9]+/g, '-')
      .replace(/^-+|-+$/g, '')
      .slice(0, 20) || 'output';
  let id = base === MAIN ? 'main-2' : base;
  for (let n = 2; taken.includes(id); n++) id = `${base}-${n}`;
  return id;
}

/** Ready-made outputs: the operator picks one and adjusts it. */
export const OUTPUT_PRESETS = ['stream', 'chroma', 'lobby', 'second'];

export function outputPreset(kind) {
  const base = {
    theme: null,
    aspect: 'auto',
    resolution: '1920x1080',
    mode: 'full',
    background: 'theme',
    background_color: '#00b140',
    slides: true,
    footer: true,
    alerts: true,
    overlays: true,
    lower_third: { pos: 'bottom', align: 'center', size: 0, box: false, ref: true, lines: 0 }
  };
  switch (kind) {
    case 'stream':
      // OBS Browser source: the words as a lower third on a transparent page.
      return { ...base, mode: 'lower_third', background: 'transparent', footer: false, alerts: false, lower_third: { ...base.lower_third, lines: 2 } };
    case 'chroma':
      // A video mixer without alpha: the same on a green to key out.
      return { ...base, mode: 'lower_third', background: 'color', footer: false, alerts: false, lower_third: { ...base.lower_third, box: true, lines: 2 } };
    case 'lobby':
      // A hall or lobby TV: the overlays (announcements, nursery calls) on the default theme.
      return { ...base, slides: false, footer: false };
    default:
      // Another screen: the projector's picture, its own theme.
      return base;
  }
}
