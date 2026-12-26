# Changelog

What changed in each version, in Bulgarian and in English. The part about a version is also the text of its release on
GitHub; the program shows the first three points when it says that a new version is out.

## 0.5.0

Тук е и всичко, подготвено за 0.4.0, която не излезе отделно. This version also holds everything prepared for 0.4.0, which was not published by itself.

### Български

#### Най-важното

- **Уеб страници на проектора**: добавят се в службата по адрес. Тези в отделен прозорец се превъртат, щракат и увеличават от пулта.
- **Видео от YouTube**: поставяте връзка, видеото се изтегля в медийната библиотека и после върви без интернет.
- **Музика за преди и след службата**: плейлисти с разбъркване, повтаряне и плавно спиране.

#### Ново

**Служба**
- Отмяна и повтаряне на последните 50 промени в списъка на службата (Ctrl+U и Ctrl+Shift+U). Това, което е на живо, не се променя.
- Шаблони: Файл → Запази като шаблон… и Файл → Нова от шаблон. Песните се вземат такива, каквито са сега в библиотеката. Шаблоните влизат в резервните копия.

**Уеб страници** (раздел „Слайдове“)
- OpenWorship първо проверява адреса: дали страницата отговаря, как се казва и как може да се покаже.
- „В слайдовете“: съобщенията и надписите се виждат върху нея, но тя не се превърта.
- „В отделен прозорец“: за сайтове, които не позволяват да се показват в други страници. В панела „На живо“ има малка картина на страницата: щракате в нея, колелцето я превърта, а бутоните водят нагоре, надолу, назад, в началото, към първата страница и зареждат отново. На телефона има нагоре, надолу и назад.
- Мащаб 100, 125, 150 или 200 %, който се пази с елемента.
- „Черен екран“, „Само тема“, „Работен плот“, логото или друг елемент махат страницата от екрана.
- Ако страницата не отговаря, на проектора остава фонът, а пултът казва защо.
- Страницата не може да стигне до самия OpenWorship, нито от интернет до мрежата на църквата. Изтегляния и изскачащи прозорци са спрени.

**Видео от YouTube** (Медия → Видео)
- Изтегля се като H.264 до 1080p, което върви гладко и на стари компютри. Може и по-малка картина или само звукът.
- Прави го програмата yt-dlp. Тя не идва с OpenWorship: взема се с един бутон от Настройки → Интеграции и се проверява, преди да се пусне.
- Готовото видео се избира само ако междувременно не сте пипали раздел „Медия“; иначе се появява бутон „Покажи в библиотеката“.
- При неуспех връзката и качеството остават, а когато има смисъл, има и „Опитай пак“.
- За напреднали: качество по подразбиране и собствени опции на yt-dlp.
- Изтегляйте само това, което църквата има право да използва.

**Музика и видео**
- Плейлисти в Медия → Музика: подреждане, разбъркване, повтаряне, следващ и предишен запис, плавно спиране.
- Отделна сила на звука за музиката и за видеата.
- Настройки → Общи и екран → Видео и музика: начин на декодиране (има и по-стар начин за стари видеокарти), време за плавно спиране и собствени опции на mpv. Ако mpv не тръгне с тях, работи без тях и пултът го казва.
- Папките на OpenLP и малки картинки във видео библиотеката.
- Раздел за аудио в редактора на песни: добавяне, махане и подреждане на файловете към песента, записани както в OpenLP.

**Картини и презентации**
- Фонът зад текста на живо се сменя с десен бутон върху картина. Темата не се променя и фонът се връща със следващия елемент.
- Бележките на лектора от PowerPoint и Impress могат да се показват на сценичния монитор (Настройки → Песни и Библия; по подразбиране е изключено). Никога не излизат на проектора.

**За хората в залата**
- `/lyrics`: думите от екрана на телефона на всеки, с размер на текста и светъл или тъмен вид. Включва се от Настройки → Достъп от мрежата, където е и QR кодът. Първо задайте парола за пулта.

**Езици**
- Освен на български и английски, програмата вече е и на немски, испански, френски, полски, бразилски португалски, румънски и руски. При нова инсталация тръгва на езика на системата. Тези седем превода още не са прегледани от хора, за които езикът е роден.
- Библейските препратки се разбират и със съкращенията на тези езици, и със запетая: `Joh 3,16`.

**Нови версии**
- Пултът казва, когато излезе нова версия. Пита GitHub най-много веднъж на ден, не изтегля и не инсталира нищо. Изключва се от Настройки → Общи и екран.

#### Променено

- **Имената са като в OpenLP**, на двата езика. Например: „Прожектирай“, „Картини“, „Съобщения“, „Импортирай“; на английски Go Live, Show Black, Show Theme, Songbooks.
- **Темите са само в Настройки → Теми…** Списъкът до службата вече го няма, също и при хората, на които беше останал от по-стара версия.
- Сценичният монитор показва часа и надписите си на езика на програмата.
- OpenWorship вече е с лиценз GPL, версия 3 или по-нова, както OpenLP.

#### Премахнато

- **Лекият прозорец за прожекцията** от 0.3.2 (Windows). Слайдовете винаги се показват в Edge или Chrome. Ако сте го включили, не е нужно да правите нищо; инсталаторът маха и файла му.

#### Известни ограничения

- Уеб страниците в отделен прозорец и новите настройки за видео още не са изпробвани достатъчно на Windows. Пробвайте ги преди служба.
- Отворен падащ списък в уеб страница се вижда на проектора, но не и в малката картина в пулта. В страниците не може да се пише от пулта.
- YouTube често се променя. Ако изтеглянето спре да работи, обновете yt-dlp от Настройки → Интеграции. Видео само като AV1 или VP9 не се изтегля.

Обновяване: пуснете новия инсталатор върху старата версия. Песните и настройките остават.

### English

#### Highlights

- **Web pages on the projector**: add them to the service by address. Those in a window of their own can be scrolled, clicked and zoomed from the console.
- **Videos from YouTube**: paste a link, and the video is downloaded into the media library and then plays without the internet.
- **Music for before and after the service**: playlists with shuffle, repeat and a fade-out.

#### Added

**Service**
- Undo and redo for the last 50 changes to the service list (Ctrl+U and Ctrl+Shift+U). What is live never changes.
- Templates: File → Save as Template… and File → New from Template. Songs are taken as they are in the library now. Templates are part of the backups.

**Web pages** (Custom Slides tab)
- OpenWorship looks at the address first: whether the page answers, what it is called and how it can be shown.
- "In the slides": alerts and overlays stay visible over the page, but it can't be scrolled.
- "In its own window": for sites that don't let themselves be shown inside other pages. The Live panel has a small picture of the page: click in it, scroll it with the wheel, and use the buttons for up, down, back, top, first page and reload. The phone has up, down and back.
- Zoom of 100, 125, 150 or 200 %, kept with the item.
- Black, Theme, Desktop, the logo or another item takes the page off the screen.
- If the page doesn't answer, the projector keeps the background and the console says why.
- A page can't reach OpenWorship itself, nor get from the internet into the church's network. Downloads and pop-up windows are blocked.

**Videos from YouTube** (Media → Video)
- Taken as H.264 up to 1080p, which plays smoothly on old computers too. A smaller picture or only the sound can be chosen.
- The work is done by yt-dlp. It doesn't come with OpenWorship: one button in Settings → Integrations gets it, and it is checked before it is started.
- The finished video is selected only if you haven't touched the Media tab meanwhile; otherwise there is a "Show in the library" button.
- After a failure the link and the quality stay, with "Try again" where that may help.
- For advanced use: a default quality and yt-dlp's own options.
- Download only what your church may use.

**Music and videos**
- Playlists in Media → Music: ordering, shuffle, repeat, next and previous track, fade-out.
- Separate volumes for music and for videos.
- Settings → General and display → Videos and music: how videos are decoded (with an older way for old graphics chips), the fade-out time and mpv's own options. If mpv doesn't start with them, it runs without them and the console says so.
- OpenLP's folders and small pictures in the video library.
- An Audio tab in the song editor: add, remove and order a song's files, saved as OpenLP does.

**Pictures and presentations**
- Right-click a picture to put it behind the live text. The theme isn't changed, and its background is back with the next item.
- Speaker notes from PowerPoint and Impress can be shown on the stage monitor (Settings → Songs and Bibles; off by default). They are never on the projector.

**For people in the hall**
- `/lyrics`: the words on the screen on everyone's phone, with a choice of text size and a light or dark look. Switch it on in Settings → Network access, where its QR code is too. Set a password for the console first.

**Languages**
- Besides Bulgarian and English, the program now speaks German, Spanish, French, Polish, Brazilian Portuguese, Romanian and Russian. A new install starts in the system's language. These seven have not been read by native speakers yet.
- Bible references are understood with the abbreviations of these languages, and with a comma: `Joh 3,16`.

**New versions**
- The console says when a new version is out. It asks GitHub at most once a day, and downloads or installs nothing. Settings → General and display turns it off.

#### Changed

- **Names are OpenLP's**, in both languages. For example Go Live, Show Black, Show Theme and Songbooks.
- **Themes are only in Settings → Themes…** The list beside the service is gone, also for those who still had it from an older version.
- The stage monitor shows its clock and labels in the program's language.
- OpenWorship is now under the GPL, version 3 or later, as OpenLP is.

#### Removed

- **The light projector window** of 0.3.2 (Windows). The slides are always shown in Edge or Chrome. If you had it on, there is nothing to do; the installer also removes its file.

#### Known limits

- Web pages in their own window and the new video settings have not been tried enough on Windows. Try them before a service.
- An open drop-down list in a web page shows on the projector but not in the console's small picture. You can't type into a page from the console.
- YouTube changes often. When downloads stop working, update yt-dlp in Settings → Integrations. Videos that exist only as AV1 or VP9 are not downloaded.

Updating: run the new installer over the old version. Songs and settings stay.

## 0.3.4 (2026-12-25)

### Български
- **Записаните служби се отварят с целия текст.** Куплет, разделен на няколко слайда, се връщаше само с първия си слайд, повторен.
- **Отваря се правилната песен.** Когато две песни имат едно и също заглавие, службата взема тази със записания текст.

### English
- **Saved services open with all their text.** A verse split over several slides came back as its first slide, repeated.
- **The right song opens.** When two songs share a title, the service takes the one with the saved words.

## 0.3.3 (2026-12-25)

### Български

- **Видеото се държи като песните.** От раздел „Медия“ то минава през Преглед и На живо и спира, когато пуснете нещо друго или натиснете „Изчисти всичко“. Черно, Тема и Плот вече го закриват. Ако екранът е на Черно, при пускане на видео се чува само звукът, докато не върнете картината.
- **Музиката** от раздел „Медия“ продължава да свири, докато сменяте песните.
- **Настройките се запазват сами**, без бутон „Запази“. Всеки адрес е само на едно място, с QR код за телефона.
- **Зает порт вече не пречи.** Ако друга програма ползва порта на OpenWorship, той тръгва на следващия свободен. Новият адрес е в Настройки → Достъп от мрежата; там можете и сами да изберете порт.
- **OpenWorship се отваря само веднъж**, дори да щракнете два пъти върху иконата.
- Въпросите преди изтриване са на езика на програмата и казват какво точно ще се изтрие.

Обновяване: пуснете новия инсталатор върху старата версия. Песните и настройките остават.

### English

- **Videos behave like songs.** From the Media tab they go through Preview and Live, and stop when something else goes live or you press Clear All. Black, Theme and Desktop now cover them. If the screen is on Black, a video you start is only heard until you bring the picture back.
- **Music** from the Media tab keeps playing while you change songs.
- **Settings save themselves**, with no Save button. Each address is listed once, with a QR code for the phone.
- **A taken port no longer gets in the way.** If another program uses OpenWorship's port, it starts on the next free one. The new address is in Settings → Network access, where you can also choose a port yourself.
- **OpenWorship opens only once**, even if you double-click the icon twice.
- Questions before deleting are in the program's language and say exactly what will be deleted.

Updating: run the new installer over the old version. Songs and settings stay.

## 0.3.2 (2026-12-25)

### Български

- **Лек прозорец за прожекцията** за стари компютри с Windows: показва слайдовете без Edge или Chrome. По подразбиране е изключен; включва се от Настройки → Настройки на OpenWorship… → Общи и екран. Нов е, затова го пробвайте преди служба. Видео фоновете и надписите върху слайдовете не се виждат в него. Ако не проработи, слайдовете се показват в браузъра.
- **По-кратки менюта.** Някои неща са на ново място:
  - страниците за сцената, акордите и OBS: Настройки → Изходи;
  - темите, с внасянето и експортирането им: Настройки → Теми… (до службата остават, докато Изглед → Теми е включено);
  - езикът: Настройки → Общи и екран;
  - Planning Center: Файл → Внасяне;
  - поддръжката на песните, дублираните песни и отчетът: Инструменти → Песни;
  - макросите: Инструменти → Сцена, таймери и макроси…
- **Службите се запазват само като `.osz`**, форматът на OpenLP. Старите JSON файлове още се отварят.

Обновяване: пуснете новия инсталатор върху старата версия. Песните и настройките остават.

### English

- **Light projector window** for old Windows computers: shows the slides without Edge or Chrome. Off by default; switch it on in Settings → Configure OpenWorship… → General & Display. It is new, so try it before a service. Video backgrounds and overlays on the slides don't show in it. If it doesn't work, the browser shows the slides.
- **Shorter menus.** Some things have moved:
  - the stage, chords and OBS pages: Settings → Outputs;
  - the themes, with importing and exporting them: Settings → Themes… (they stay next to the service for as long as View → Themes is on);
  - the language: Settings → General & Display;
  - Planning Center: File → Import;
  - song maintenance, duplicates and the usage report: Tools → Songs;
  - macros: Tools → Stage Monitor, Timers & Macros…
- **Services are saved only as `.osz`**, OpenLP's format. Old JSON files still open.

Updating: run the new installer over the old version. Songs and settings stay.

## 0.3.1 (2026-12-25)

### Български

- **Поправка за Windows**: 0.3.0 не се стартираше на някои компютри. Всичко ново от 0.3.0 е и тук.

Обновяване: пуснете новия инсталатор върху старата версия. Песните и настройките остават.

### English

- **Fix for Windows**: 0.3.0 did not start on some computers. Everything new in 0.3.0 is here too.

Updating: run the new installer over the old version. Songs and settings stay.

## 0.3.0 (2026-12-24)

### Български

- **Внасяне на Библия** (Файл → Внасяне → Библия…): от OpenLP, OSIS, Zefania, OpenSong или CSV. Тук се добавят и уеб Библии, без да е нужен OpenLP.
- **Макроси** (Инструменти → Управление на макроси…): направете свой бутон, който изпълнява няколко стъпки наведнъж.
- **Скорошни служби** във Файл: последно отваряните служби с едно натискане.
- **Видео и звук във файла на службата**: `.osz` ги носи със себе си, както при OpenLP.
- **Експортиране на песни** като OpenLyrics или ChordPro и **печат на лист с акорди** с транспониране.
- **Отчет за изпяти песни** за CCLI, с печат и CSV.

Обновяване: пуснете новия инсталатор върху старата версия. Песните и настройките остават.

### English

- **Bible import** (File → Import → Bible…): from OpenLP, OSIS, Zefania, OpenSong or CSV. Web Bibles can be added here too, without needing OpenLP.
- **Macros** (Tools → Manage Macros…): make a button of your own that does several things at once.
- **Recent Services** in the File menu: the services opened last, one click away.
- **Videos and audio in the service file**: an `.osz` carries them along, as OpenLP's does.
- **Song export** as OpenLyrics or ChordPro, and **printed chord sheets** with transposing.
- **Song usage report** for CCLI, with printing and CSV.

Updating: run the new installer over the old version. Songs and settings stay.

## 0.2.2 (2026-12-24)

### Български

- **По-надеждна връзка** с телефоните и екраните: прекъсната връзка се забелязва и се възстановява по-бързо, също и след като устройството е заспало.
- **Дневниците се пазят**: последните три стартирания остават записани, за да може да се види какво е станало, ако програмата спре неочаквано.
- Ако настройките не могат да се запишат (например файлът е зает), програмата опитва отново при следващата промяна.

Обновяване: пуснете новия инсталатор върху старата версия. Песните и настройките остават.

### English

- **A steadier connection** to phones and screens: a lost connection is noticed and restored sooner, also after a device has been asleep.
- **Logs are kept**: the last three runs stay on the computer, so it can be seen what happened if the program stops unexpectedly.
- If the settings can't be written (the file is in use, for example), the program tries again with the next change.

Updating: run the new installer over the old version. Songs and settings stay.

## 0.2.1 (2026-12-24)

### Български

- **Плейър в панела „На живо“** за видеата и аудиото към песните: линия на времето, която се влачи, изминало и общо време, пауза, стоп, повторение и сила на звука. Когато видеото свърши, може да се пусне отново.
- Видеото спира, когато на живо излезе следващият елемент (както в OpenLP). Музиката, пусната от раздел „Медия“, продължава.
- Програмата вече разбира кога видеото е свършило.
- Песен с два аудио файла вече не губи втория.

Обновяване: пуснете новия инсталатор върху старата версия. Песните и настройките остават.

### English

- **A player in the Live panel** for videos and song audio: a timeline to drag, the time and length, pause, stop, loop and volume. A video that ended can be played again.
- A video stops when the next item goes live (as in OpenLP). Music started from the Media tab plays on.
- The console now notices when a video has ended.
- A song with two audio files no longer loses the second one.

Updating: run the new installer over the old version. Songs and settings stay.

**Known limits**: the Live picture stays black while a video plays. "Black" does not cover a video that is playing; "Desktop" hides it.

## 0.2.0 (2026-12-23)

### Български

- **Слайдовете сами излизат на втория екран** (Windows) при пускане или щом се включи проектор. Прозорецът е на цял екран, не се вижда в лентата със задачи и Alt+Tab и се връща сам, ако бъде затворен.
- **Икона до часовника** (на Mac в лентата с менюта): отваря пулта и превключва слайдове / черен екран / само тема / десктоп. На Windows избира и какво показва всеки екран: слайдове, сцена, акорди, собствен изход или нищо.
- **Видеата** се пускат върху слайдовете, не в отделен прозорец.
- **Изходи**: отделен изглед за излъчване, телевизор във фоайето или втори екран (Настройки > Изходи).
- **Интеграции**: Stream Deck и Companion, сцени в OBS, приложения за OpenLP (изключени по подразбиране).
- **PDF презентациите** се изчертават от самия Windows (на Mac от macOS); PDFium вече не е нужен.
- **Първи пакети за macOS и Linux.** macOS 12 или по-нов (за видео: macOS 15); на Linux инсталирайте `mpv` и `poppler-utils`. Още са малко изпробвани.
- Обновен пулт, икономичен режим за стари компютри и много поправки при запис и внасяне на песни.

Обновяване: пуснете новия инсталатор върху старата версия. Песните и настройките остават.

### English

- **The slides open on the second screen by themselves** (Windows), at start or when a projector is connected. The window fills the screen, stays out of the taskbar and Alt+Tab, and comes back if it is closed.
- **An icon next to the clock** (in the menu bar on a Mac) opens the console and switches between slides, black, theme only and desktop. On Windows it also chooses what each screen shows: the slides, the stage view, chords, one of your outputs or nothing.
- **Videos** play over the slides, not in a separate window.
- **Outputs**: a separate look for a livestream, a lobby TV or another screen (Settings > Outputs).
- **Integrations**: Stream Deck and Companion, OBS scenes, OpenLP remote apps (all off by default).
- **PDF presentations** are drawn by Windows itself (by macOS on a Mac); PDFium is no longer needed.
- **First packages for macOS and Linux.** macOS 12 or later (macOS 15 for video); on Linux install `mpv` and `poppler-utils`. They have had little testing so far.
- A refreshed console, a low-power mode for old computers, and many fixes to saving and importing songs.

Updating: run the new installer over the old version. Songs and settings stay.

**Known limits**: "Black" does not cover a video that is playing; "Desktop" hides it.

## 0.1.0 (2026-12-22)

The first release. Първата версия.
