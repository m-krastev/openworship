// Strings merged into the main dictionaries by i18n.js:
// - names of the built-in macros and background presets in Tools > Stage · Layers · Macros (they
//   were English in the Bulgarian console too). Macros are named by their id; a macro without an
//   entry here shows its own name.
// - Delete Theme (OpenLP's theme manager has it).
export const CONSOLE_TOOLS_STRINGS = {
  en: {
    'macro_start-worship': 'Start Worship',
    'macro_sermon-mode': 'Sermon Mode',
    'macro_pre-service': 'Pre-Service',
    'macro_all-clear': 'Clear All',
    'bg_preset_Deep Navy': 'Deep Navy',
    'bg_preset_Warm Dusk': 'Warm Dusk',
    'bg_preset_Emerald Night': 'Emerald Night',
    'bg_preset_Pure Slate': 'Pure Slate',
    delete_theme: 'Delete Theme',
    confirm_delete_theme: 'Delete theme "{name}"? Its folder in Data/themes is removed (today\'s backup keeps a copy).',
    theme_in_use: 'Theme "{name}" can\'t be deleted: it is in use.',
    theme_in_use_default: 'It is the default theme.',
    theme_in_use_songs: 'Songs using it: {n}.',
    theme_in_use_custom: 'Custom slides using it: {n}.',
    theme_in_use_bibles: 'It is the Bible theme (Settings).',
    theme_in_use_images: 'It is the theme for pictures (Settings).'
  },
  bg: {
    'macro_start-worship': 'Начало на хваленето',
    'macro_sermon-mode': 'Проповед',
    'macro_pre-service': 'Преди службата',
    'macro_all-clear': 'Изчисти всичко',
    'bg_preset_Deep Navy': 'Тъмносин',
    'bg_preset_Warm Dusk': 'Топъл здрач',
    'bg_preset_Emerald Night': 'Изумрудена нощ',
    'bg_preset_Pure Slate': 'Тъмносив',
    delete_theme: 'Изтрий тема',
    confirm_delete_theme: 'Да се изтрие ли темата „{name}“? Папката ѝ в Data/themes се премахва (днешното резервно копие пази копие).',
    theme_in_use: 'Темата „{name}“ не може да се изтрие, защото се използва.',
    theme_in_use_default: 'Тя е темата по подразбиране.',
    theme_in_use_songs: 'Песни с тази тема: {n}.',
    theme_in_use_custom: 'Слайдове с тази тема: {n}.',
    theme_in_use_bibles: 'Тя е темата за Библията (Настройки).',
    theme_in_use_images: 'Тя е темата за изображенията (Настройки).'
  }
};
