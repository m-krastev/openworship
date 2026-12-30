// What the projector shows: the slide, or something in its place. Everywhere in this order.
import { mdiLaptop, mdiPaletteOutline, mdiProjectorScreenOffOutline, mdiProjectorScreenOutline } from '@mdi/js';

/** `key`: the shortcut's action; `says`: the tooltip; `word`: under a large button. */
export const MASKS = [
  { mode: 'normal', icon: mdiProjectorScreenOutline, says: 'show_slide', word: 'mask_show' },
  { mode: 'black', icon: mdiProjectorScreenOffOutline, key: 'blank', says: 'blank_screen', word: 'mask_black' },
  { mode: 'theme', icon: mdiPaletteOutline, key: 'theme', says: 'blank_theme', word: 'mask_theme' },
  { mode: 'desktop', icon: mdiLaptop, key: 'desktop', says: 'show_desktop', word: 'mask_desktop' }
];
