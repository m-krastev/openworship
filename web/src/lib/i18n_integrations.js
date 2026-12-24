// Strings for Settings > Integrations (Stream Deck / Companion, OpenLP API, OBS scenes, MIDI,
// OSC) and the Low-power switch, merged into the main dictionaries by i18n.js.
export const INTEGRATION_STRINGS = {
  en: {
    int_local_only: 'These settings can be changed only on the computer running OpenWorship.',
    int_save: 'Save integrations',
    int_saved: 'Saved.',
    int_status_on: 'On',
    int_status_off: 'Off',
    int_port: 'Port',

    int_deck_title: 'Stream Deck and Bitfocus Companion',
    int_deck_hint:
      'Buttons can send POST requests to {url}/next-slide, /prev-slide, /next-item, /prev-item, /item/3, /slide/2, /section/C, /blank, /theme, /desktop, /show, /toggle-blank, /alert and /clear-alert. The file docs/control-api.md lists them all.',
    int_openlp_api: 'OpenLP remote API (for Companion’s OpenLP module)',
    int_openlp_api_hint:
      'In Companion add the “OpenLP” connection, choose version 3.0 and type this computer’s address. Its buttons (next and previous slide or item, blank, theme, desktop, show) then work as with OpenLP. Uses port 4316, like OpenLP, so OpenLP must not be running at the same time.',
    int_openlp_listening: 'Listening on port {port}.',
    int_key_title: 'Key for a Stream Deck or Companion computer',
    int_key_hint:
      'With a network password set, other computers need a key: in Companion’s Generic HTTP connection add the header “Authorization: Bearer <key>”, or type the key as the password in the OpenLP connection. Each key is a device under Network access, where it can be removed.',
    int_key_make: 'Make a key',
    int_key_label: 'Name',
    int_key_label_ph: 'Companion in the sound booth',
    int_key_shown_once: 'Copy it now: it is shown only once.',

    int_obs_title: 'OBS scene switching (OBS WebSocket)',
    int_obs_enable: 'Switch OBS scenes when something else goes live',
    int_obs_hint:
      'In OBS open Tools → WebSocket Server Settings, tick “Enable WebSocket server” and copy the port and password here. The scene changes only when the kind of item changes (a song, a Bible passage, a blank screen…), so a scene chosen by hand in OBS stays until then. Leave a scene empty to keep OBS as it is.',
    int_obs_host: 'OBS computer',
    int_obs_password: 'Password',
    int_obs_password_saved: '(saved; type to change)',
    int_obs_password_clear: 'No password',
    int_obs_test: 'Test connection',
    int_obs_test_ok: 'Connected to OBS (WebSocket {version}): {n} scenes.',
    int_obs_test_fail: 'Could not connect: {msg}',
    int_obs_scene_song: 'Song',
    int_obs_scene_bible: 'Bible',
    int_obs_scene_custom: 'Custom slide',
    int_obs_scene_video: 'Video',
    int_obs_scene_image: 'Pictures',
    int_obs_scene_presentation: 'Presentation',
    int_obs_scene_blank: 'Blank, theme or desktop screen',
    int_obs_scene_none: '(leave as it is)',
    int_obs_current: 'Last switched to “{scene}”.',

    int_midi_title: 'MIDI triggers',
    int_midi_enable: 'Listen to a MIDI pad, keyboard or foot controller',
    int_midi_port: 'MIDI input',
    int_midi_port_any: '(the first one)',
    int_midi_refresh: 'Look again',
    int_midi_listening: 'Listening to {port}.',
    int_midi_map_hint:
      'One per line: note, cc or program, its number (0–127), optionally ch1–ch16, then the action. Examples: “note 36 next-slide”, “note 37 ch10 prev-slide”, “cc 64 toggle-blank”, “program 4 item 5”, “note 40 section C”.',
    int_not_built: 'This copy of OpenWorship was built without this (cargo feature “{feature}”).',

    int_osc_title: 'OSC triggers',
    int_osc_enable: 'Listen for OSC messages (UDP)',
    int_osc_hint:
      'Send /openworship/<action>, e.g. /openworship/next-slide, /openworship/item 3 or /openworship/section "C". A button that sends 0 when let go does nothing then.',
    int_osc_allow: 'Other computers allowed to send (IP addresses, comma separated)',
    int_osc_allow_hint: 'OSC has no password: with this empty only programs on this computer are listened to.',
    int_osc_map_hint: 'Fixed addresses, one per line: the address, then the action. Example: “/1/push1 next-slide”.',
    int_osc_listening: 'Listening on UDP port {port}.',

    int_map_error: 'Line {line}: {msg}',
    int_map_unknown_action: 'unknown action “{name}”',
    int_map_needs_arg: '“{name}” needs a number or text after it',
    int_map_bad: 'not understood',
    int_actions: 'Actions',

    settings_low_power: 'Low-power mode (old computers)',
    settings_low_power_hint:
      'No shadows, blur, fades or animations in the console and on the screens, so an old graphics chip keeps up. The scrolling ticker still scrolls.',
    settings_native_projector: 'Light projector window (old computers)',
    settings_native_projector_hint:
      'Shows the slides without Edge or Chrome, so an old computer has less to do. Themes with a video background show only their colour, and overlays (tickers, clocks, pictures over the slides) are not shown. If it can’t open, the browser shows the slides.',
    settings_native_projector_failed:
      'It didn’t work on this computer, so the browser is showing the slides. OpenWorship tries it again the next time it starts.'
  },
  bg: {
    int_local_only: 'Тези настройки може да се сменят само на компютъра, на който работи OpenWorship.',
    int_save: 'Запази интеграциите',
    int_saved: 'Запазено.',
    int_status_on: 'Включено',
    int_status_off: 'Изключено',
    int_port: 'Порт',

    int_deck_title: 'Stream Deck и Bitfocus Companion',
    int_deck_hint:
      'Бутоните може да пращат POST заявки към {url}/next-slide, /prev-slide, /next-item, /prev-item, /item/3, /slide/2, /section/C, /blank, /theme, /desktop, /show, /toggle-blank, /alert и /clear-alert. Файлът docs/control-api.md описва всички.',
    int_openlp_api: 'Отдалечено API на OpenLP (за модула OpenLP в Companion)',
    int_openlp_api_hint:
      'В Companion добавете връзка „OpenLP“, изберете версия 3.0 и въведете адреса на този компютър. Бутоните ѝ (следващ и предишен слайд или елемент, затъмняване, тема, работен плот, показване) работят като с OpenLP. Ползва порт 4316 като OpenLP, затова OpenLP не бива да работи по същото време.',
    int_openlp_listening: 'Слуша на порт {port}.',
    int_key_title: 'Ключ за компютър със Stream Deck или Companion',
    int_key_hint:
      'Когато има мрежова парола, другите компютри имат нужда от ключ: във връзката Generic HTTP на Companion добавете заглавката „Authorization: Bearer <ключ>“ или въведете ключа като парола във връзката OpenLP. Всеки ключ е устройство в „Мрежов достъп“, откъдето може да се премахне.',
    int_key_make: 'Създай ключ',
    int_key_label: 'Име',
    int_key_label_ph: 'Companion в озвучителната кабина',
    int_key_shown_once: 'Копирайте го сега: показва се само веднъж.',

    int_obs_title: 'Смяна на сцени в OBS (OBS WebSocket)',
    int_obs_enable: 'Сменяй сцената в OBS, когато на живо излезе нещо друго',
    int_obs_hint:
      'В OBS отворете Tools → WebSocket Server Settings, отметнете „Enable WebSocket server“ и препишете тук порта и паролата. Сцената се сменя само когато се смени видът на елемента (песен, библейски откъс, затъмнен екран…), така че сцена, избрана на ръка в OBS, остава дотогава. Оставете сцена празна, за да не се пипа OBS.',
    int_obs_host: 'Компютър с OBS',
    int_obs_password: 'Парола',
    int_obs_password_saved: '(запазена; въведете нова, за да я смените)',
    int_obs_password_clear: 'Без парола',
    int_obs_test: 'Провери връзката',
    int_obs_test_ok: 'Свързано с OBS (WebSocket {version}): {n} сцени.',
    int_obs_test_fail: 'Няма връзка: {msg}',
    int_obs_scene_song: 'Песен',
    int_obs_scene_bible: 'Библия',
    int_obs_scene_custom: 'Потребителски слайд',
    int_obs_scene_video: 'Видео',
    int_obs_scene_image: 'Изображения',
    int_obs_scene_presentation: 'Презентация',
    int_obs_scene_blank: 'Черен екран, тема или работен плот',
    int_obs_scene_none: '(без промяна)',
    int_obs_current: 'Последно сменено на „{scene}“.',

    int_midi_title: 'MIDI управление',
    int_midi_enable: 'Слушай MIDI пад, клавиатура или педал',
    int_midi_port: 'MIDI вход',
    int_midi_port_any: '(първият)',
    int_midi_refresh: 'Потърси отново',
    int_midi_listening: 'Слуша {port}.',
    int_midi_map_hint:
      'По едно на ред: note, cc или program, номерът (0–127), по желание ch1–ch16, после действието. Примери: „note 36 next-slide“, „note 37 ch10 prev-slide“, „cc 64 toggle-blank“, „program 4 item 5“, „note 40 section C“.',
    int_not_built: 'Това копие на OpenWorship е компилирано без тази възможност (cargo feature „{feature}“).',

    int_osc_title: 'OSC управление',
    int_osc_enable: 'Слушай OSC съобщения (UDP)',
    int_osc_hint:
      'Пращайте /openworship/<действие>, напр. /openworship/next-slide, /openworship/item 3 или /openworship/section "C". Бутон, който праща 0 при пускане, тогава не прави нищо.',
    int_osc_allow: 'Други компютри, на които е позволено да пращат (IP адреси, разделени със запетая)',
    int_osc_allow_hint: 'OSC няма парола: ако полето е празно, се слушат само програми на този компютър.',
    int_osc_map_hint: 'Фиксирани адреси, по един на ред: адресът, после действието. Пример: „/1/push1 next-slide“.',
    int_osc_listening: 'Слуша на UDP порт {port}.',

    int_map_error: 'Ред {line}: {msg}',
    int_map_unknown_action: 'непознато действие „{name}“',
    int_map_needs_arg: '„{name}“ има нужда от число или текст след него',
    int_map_bad: 'неразбираем ред',
    int_actions: 'Действия',

    settings_low_power: 'Икономичен режим (стари компютри)',
    settings_low_power_hint:
      'Без сенки, размазване, преливане и анимации в конзолата и по екраните, за да смогва старата видеокарта. Бягащият надпис продължава да се движи.',
    settings_native_projector: 'Лек прозорец за прожекцията (стари компютри)',
    settings_native_projector_hint:
      'Показва слайдовете без Edge или Chrome и така старият компютър се товари по-малко. Темите с видео фон показват само цвета си, а наслагванията (бягащ текст, часовник, картини върху слайда) не се виждат. Ако прозорецът не може да се отвори, слайдовете се показват в браузъра.',
    settings_native_projector_failed:
      'На този компютър той не проработи и сега слайдовете се показват в браузъра. OpenWorship ще опита отново при следващото си стартиране.'
  }
};
