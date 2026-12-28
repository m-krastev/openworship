// How a slide's words look: the theme's text box, footer, font, outline and shadow, as inline CSS on
// a 1920x1080 slide (OpenLP's geometry). For the projector and its small pictures (SlideCanvas), and
// for the console's cards (SlideGrid): the lines break at the same words everywhere.
import { cssColor } from './slideGrid.js';
import { footerAlignCss } from './themeAlign.js';

/** Drawn for every step of the outline, as OpenLP's _buildTextOutline and _buildTextShadow do
    (openlp/core/display/html/display.js); `light`: only its rim, which looks the same on a card and
    is quick to draw a few hundred times. */
export function textShadow({ outline, outlineSize, outlineColor, shadow, shadowSize, shadowColor }, light = false) {
  const shadows = [];
  const o = outline ? Math.min(Math.max(0, outlineSize || 0), 8) : 0;
  const around = (offset, color) => {
    for (let i = -o; i <= o; i += light && o ? o : 1) {
      for (let j = -o; j <= o; j += light && o ? o : 1) {
        if (offset || i || j) shadows.push(`${cssColor(color)} ${i + offset}pt ${j + offset}pt 0pt`);
      }
    }
  };
  if (o) around(0, outlineColor);
  if (shadow && shadowSize > 0) around(shadowSize, shadowColor);
  return shadows.join(', ');
}

const css = (parts) => parts.filter(Boolean).join('; ');
const family = (name) => `"${String(name ?? '').replace(/["\\;]/g, '')}", Arial, sans-serif`;

export function mainBoxStyle(theme, { caps = false, light = false } = {}) {
  const shadow = theme
    ? textShadow(
        {
          outline: theme.font_main_outline,
          outlineSize: theme.font_main_outline_size,
          outlineColor: theme.font_main_outline_color,
          shadow: theme.font_main_shadow,
          shadowSize: theme.font_main_shadow_size,
          shadowColor: theme.font_main_shadow_color
        },
        light
      )
    : light
      ? '0 4px 0 rgba(0,0,0,0.9)'
      : '0 4px 18px rgba(0,0,0,0.9), 0 2px 4px rgba(0,0,0,0.95)';
  return css([
    `left: ${theme ? theme.font_main_x : 80}px`,
    `top: ${theme ? theme.font_main_y : 60}px`,
    `width: ${theme?.font_main_width > 0 ? theme.font_main_width : 1760}px`,
    `height: ${theme?.font_main_height > 0 ? theme.font_main_height : 920}px`,
    `justify-content: ${(theme && { 0: 'flex-start', 2: 'flex-end' }[theme.vertical_align]) || 'center'}`,
    `text-align: ${(theme && { 0: 'left', 1: 'right', 3: 'justify' }[theme.horizontal_align]) || 'center'}`,
    `font-family: ${theme ? family(theme.font_main_name) : 'Arial, sans-serif'}`,
    `font-size: ${theme ? theme.font_main_size : 54}pt`,
    `color: ${cssColor(theme?.font_main_color, '#ffffff')}`,
    `font-weight: ${!theme || theme.font_main_bold ? 700 : 400}`,
    `font-style: ${theme?.font_main_italics ? 'italic' : 'normal'}`,
    `line-height: ${theme ? 100 + (theme.font_main_line_adjustment || 0) : 120}%`,
    `letter-spacing: ${theme ? theme.font_main_letter_adjustment || 0 : 0}px`,
    shadow && `text-shadow: ${shadow}`,
    caps && 'text-transform: uppercase'
  ]);
}

/** As in OpenLP: a theme hides the footer with a size, width or height of 0, or by placing it off the slide. */
export function footerShown(theme, text) {
  if (!text) return false;
  if (!theme) return true;
  if (theme.font_footer_size <= 0) return false;
  if (theme.font_footer_override && (theme.font_footer_height <= 0 || theme.font_footer_width <= 0)) return false;
  return !(theme.font_footer_y >= 1080 || theme.font_footer_y + Math.max(theme.font_footer_height, 1) <= 0);
}

export function footerBoxStyle(theme, { light = false } = {}) {
  if (!theme) {
    return 'left: 40px; top: 1000px; width: 1840px; height: 60px; font-size: 16pt; color: rgba(255,255,255,0.75); text-align: center;';
  }
  // (On a card it is a pixel or two high: none is seen, and it is drawn a few hundred times.)
  const shadow = light ? '' : textShadow(
    {
      outline: theme.font_footer_outline,
      outlineSize: theme.font_footer_outline_size,
      outlineColor: theme.font_footer_outline_color,
      shadow: theme.font_footer_shadow,
      shadowSize: theme.font_footer_shadow_size,
      shadowColor: theme.font_footer_shadow_color
    }
  );
  return css([
    `left: ${theme.font_footer_x}px`,
    `top: ${theme.font_footer_y}px`,
    `width: ${theme.font_footer_width > 0 ? theme.font_footer_width : 1900}px`,
    `height: ${theme.font_footer_height > 0 ? theme.font_footer_height : 80}px`,
    `font-family: ${family(theme.font_footer_name)}`,
    `font-size: ${theme.font_footer_size}pt`,
    `color: ${cssColor(theme.font_footer_color, '#ffffff')}`,
    `font-weight: ${theme.font_footer_bold ? 700 : 400}`,
    `font-style: ${theme.font_footer_italics ? 'italic' : 'normal'}`,
    ...footerAlignCss(theme),
    shadow && `text-shadow: ${shadow}`
  ]);
}
