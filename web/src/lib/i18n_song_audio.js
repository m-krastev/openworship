// The "Audio" tab of the song editor (components/SongAudioTab.svelte), merged into the main
// dictionaries by i18n.js.
export const SONG_AUDIO_STRINGS = {
  en: {
    sa_tab: 'Audio',
    sa_hint: 'Plays while the song is live. The files are copied into OpenLP’s folder.',
    sa_from_disk: 'From this computer…',
    sa_from_library: 'From the Media tab…',
    sa_remote_hint: 'Files can be picked only on the computer running OpenWorship.',
    sa_empty: 'No audio linked to this song.',
    sa_library_empty: 'There is no audio in the Media tab.',
    sa_remove: 'Remove from the song',
    sa_missing: 'missing',
    sa_new: 'new',
    sa_missing_title: 'The file is not in its folder. Add it again and remove this one.',
    sa_openlp_one: 'OpenLP supports one file per song: it plays only the first, and asks for the others to be removed when the song is edited there.',
    sa_remove_hint: 'When you save, the song’s own copy of a removed file is deleted.',
    sa_some_failed: 'The song is saved, but not every audio file was added.',
    sa_failed: 'The song is saved, but its audio is not: {msg}',
    sa_why_missing: 'not found',
    sa_why_not_audio: 'not an audio file',
    sa_why_disk_full: 'the disk is full',
    sa_why_denied: 'no permission to read or copy it',
    sa_why_failed: 'could not be copied'
  },
  bg: {
    sa_tab: 'Аудио',
    sa_hint: 'Звучи, докато песента е на екрана. Файловете се копират в папката на OpenLP.',
    sa_from_disk: 'От този компютър…',
    sa_from_library: 'От раздел „Медия“…',
    sa_remote_hint: 'Файлове се избират само на компютъра, на който работи OpenWorship.',
    sa_empty: 'Към песента няма аудио.',
    sa_library_empty: 'В раздел „Медия“ няма аудио.',
    sa_remove: 'Премахни от песента',
    sa_missing: 'липсва',
    sa_new: 'нов',
    sa_missing_title: 'Файлът не е в папката си. Добавете го отново и премахнете този ред.',
    sa_openlp_one: 'OpenLP поддържа по един файл на песен: пуска само първия, а при редакция там иска другите да се премахнат.',
    sa_remove_hint: 'При запис копието на премахнатия файл към песента се изтрива.',
    sa_some_failed: 'Песента е записана, но не всички аудио файлове са добавени.',
    sa_failed: 'Песента е записана, но аудиото – не: {msg}',
    sa_why_missing: 'не е намерен',
    sa_why_not_audio: 'не е аудио файл',
    sa_why_disk_full: 'дискът е пълен',
    sa_why_denied: 'няма права за четене или копиране',
    sa_why_failed: 'не може да се копира'
  }
};
