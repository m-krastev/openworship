// The console's languages. English and Bulgarian are written next to the code (lib/i18n*.js); the
// others are one file each in lib/locales/, downloaded only by a page that is shown in that language.
// A text they don't have is shown in English.
import { createSubscriber } from 'svelte/reactivity';

/** Every language by its own name, as Settings and the login page list them. `tag` is for dates. */
export const LANGUAGES = [
  { id: 'en', name: 'English', tag: 'en-GB' },
  { id: 'bg', name: 'Български', tag: 'bg-BG' },
  { id: 'de', name: 'Deutsch', tag: 'de-DE' },
  { id: 'es', name: 'Español', tag: 'es-ES' },
  { id: 'fr', name: 'Français', tag: 'fr-FR' },
  { id: 'pl', name: 'Polski', tag: 'pl-PL' },
  { id: 'pt-BR', name: 'Português (Brasil)', tag: 'pt-BR' },
  { id: 'ro', name: 'Română', tag: 'ro-RO' },
  { id: 'ru', name: 'Русский', tag: 'ru-RU' }
];

const FILES = {
  de: () => import('./locales/de.json'),
  es: () => import('./locales/es.json'),
  fr: () => import('./locales/fr.json'),
  pl: () => import('./locales/pl.json'),
  'pt-BR': () => import('./locales/pt-BR.json'),
  ro: () => import('./locales/ro.json'),
  ru: () => import('./locales/ru.json')
};

const texts = {};
const loading = {};
const waiting = new Set();
// Texts drawn in English while their language was still on its way are drawn again when it is here.
const redrawLater = createSubscriber((update) => {
  waiting.add(update);
  return () => waiting.delete(update);
});

/** Get a language's texts; resolves when they are there (or can't be had: then it stays English). */
export function loadLocale(lang) {
  if (!Object.hasOwn(FILES, lang)) return Promise.resolve();
  loading[lang] ??= FILES[lang]()
    .then((m) => {
      texts[lang] = m.default;
      for (const update of waiting) update();
    })
    .catch(() => delete loading[lang]);
  return loading[lang];
}

/** A text of a language that has its own file, or undefined. */
export function localeText(lang, key) {
  const dict = texts[lang];
  if (dict) return dict[key];
  if (Object.hasOwn(FILES, lang)) {
    redrawLater();
    void loadLocale(lang);
  }
  return undefined;
}

export const languageTag = (lang) => LANGUAGES.find((l) => l.id === lang)?.tag ?? 'en-GB';

/** The key of the form a language uses for this number: "many__few" for 2-4 in Polish. */
export const pluralKey = (lang, n, key) => `${key}__${new Intl.PluralRules(languageTag(lang)).select(n)}`;

/** The code page old song files in this language are most likely in (as src/songimport/api.rs). */
export const codepageFor = (lang) => ({ bg: 'cp1251', ru: 'cp1251', pl: 'cp1250', ro: 'cp1250' })[lang] ?? 'cp1252';

/** The console's language when this page was made (the server writes it into index.html). */
export function startLanguage() {
  const written = typeof document === 'undefined' ? '' : document.querySelector('meta[name="ow-language"]')?.content;
  return written || 'en';
}

/** Tell the browser the page's language. In English it stays Bulgarian (as in index.html): then songs in
    Bulgarian keep their own letter shapes, and English letters look the same in both. */
export const pageLanguage = (lang) => (lang === 'en' ? 'bg' : lang);
