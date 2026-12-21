// Strings for mpv and PDFium (shipped in the OpenWorship package) and the audio output choice in
// Settings → General, merged into the main dictionaries by i18n.js.
export const MEDIA_STRINGS = {
  en: {
    mpv_missing_help:
      'Videos and song audio cannot play: mpv was not found. The OpenWorship package includes it next to openworship.exe ({files}). Reinstall OpenWorship, or unpack the whole package again, so those files are in the same folder as openworship.exe.',
    pres_pdf_missing_help:
      'PDF presentations cannot be shown: PDF support (PDFium, which draws their pages) was not found. The OpenWorship package includes it next to openworship.exe ({files}). Reinstall OpenWorship, or unpack the whole package again, so that file is in the same folder as openworship.exe.',
    settings_audio_output: 'Audio output',
    audio_device_hint:
      'Where videos and song audio are heard. Choose the sound card or USB audio interface that goes to the sound desk. The system default follows the Windows sound settings.',
    audio_device_auto: 'System default',
    audio_device_not_connected: '{name} (not connected)',
    audio_device_missing_status:
      'The chosen audio output ({name}) is not connected: sound plays through the system default until it is plugged in again.',
    audio_device_refresh: 'Look again',
    audio_device_change: 'Change…',
    audio_device_loading: 'Looking for audio outputs…',
    audio_device_local_only: 'Only the computer running OpenWorship can choose its audio output.',
    audio_device_current: 'Chosen: {name}',
    audio_device_no_mpv: 'Choosing an audio output needs mpv, which was not found (see the Media tab).'
  },
  bg: {
    mpv_missing_help:
      'Видеата и аудиото към песните не могат да се пускат: mpv не е намерен. Пакетът на OpenWorship го съдържа до openworship.exe ({files}). Инсталирайте OpenWorship отново или разархивирайте целия пакет пак, така че тези файлове да са в една папка с openworship.exe.',
    pres_pdf_missing_help:
      'PDF презентациите не могат да се показват: поддръжката на PDF (PDFium, която изчертава страниците) не е намерена. Пакетът на OpenWorship я съдържа до openworship.exe ({files}). Инсталирайте OpenWorship отново или разархивирайте целия пакет пак, така че този файл да е в една папка с openworship.exe.',
    settings_audio_output: 'Аудио изход',
    audio_device_hint:
      'Къде се чуват видеата и аудиото към песните. Изберете звуковата карта или USB аудио интерфейса, който отива към пулта. Системният изход следва звуковите настройки на Windows.',
    audio_device_auto: 'Системният по подразбиране',
    audio_device_not_connected: '{name} (не е свързан)',
    audio_device_missing_status:
      'Избраният аудио изход ({name}) не е свързан: звукът върви през системния изход по подразбиране, докато не бъде свързан отново.',
    audio_device_refresh: 'Провери отново',
    audio_device_change: 'Промени…',
    audio_device_loading: 'Търсят се аудио изходи…',
    audio_device_local_only: 'Само компютърът, на който работи OpenWorship, може да избира своя аудио изход.',
    audio_device_current: 'Избран: {name}',
    audio_device_no_mpv: 'За избор на аудио изход е нужен mpv, който не е намерен (вижте раздел Медия).'
  }
};
