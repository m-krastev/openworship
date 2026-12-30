// One picture for each kind of thing: the same in the service, in Show and on the phone.
import { mdiBookOpenPageVariantOutline, mdiFilmstrip, mdiImageOutline, mdiMusicNote, mdiPresentation, mdiTextBoxOutline, mdiWeb } from '@mdi/js';

const ICONS = {
  song: mdiMusicNote,
  bible: mdiBookOpenPageVariantOutline,
  custom: mdiTextBoxOutline,
  media: mdiFilmstrip,
  image: mdiImageOutline,
  presentation: mdiPresentation,
  web: mdiWeb
};

export const kindIcon = (kind) => ICONS[kind] ?? mdiTextBoxOutline;
