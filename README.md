# OpenWorship

Fast, lightweight Rust + Svelte church presentation engine with zero-migration OpenLP SQLite compatibility (`songs.sqlite`, `bibles/*.sqlite`, `custom.sqlite`, `songusage.sqlite`).

## Views
- `/control` — Operator console (desktop or laptop; Tools → Phone remote shows a QR code for `/remote`)
- `/remote` — Phone console like OpenLP's remote: Live, Service (Edit: drag to reorder, remove), Search (songs, Bible, media, custom slides) and Alerts; the Show/Black/Theme/Desktop and slide/item buttons stay at the bottom on every tab
- `/display` — 4-Layer Projector Output (double-click for fullscreen; Smart Reflow + readability scrim + next-slide preloading)
- `/stage` — High-contrast Stage Monitor (Current + Next + Clock + Preacher Countdown + Private Messages + ChordPro toggle)
- `/obs` — Transparent lower third for an OBS Browser Source (see [OBS](#obs))
- `/lyrics` — For people in the hall, on their phones: the words on the screen with their footer, following along (text size, light/dark, whole song). Off by default; Settings → Network access switches it on and shows its address and QR code. No login needed, up to 300 phones, and it gets nothing but those words: no notes, service list, alerts or previews, and nothing while the screen is black, shows the desktop or has its text hidden. Set a password first, so that phones on the same Wi-Fi can't open the console

## Build & Run
```bash
# 1. Build embedded Svelte frontend
cd web && npm install && npm run build && cd ..

# 2. Build & run single binary
cargo run --release -- --data-dir "/path/to/openlp/Data" --port 4317
```
If `--data-dir` is omitted, OpenWorship auto-detects your local OpenLP `Data` folder.

### Starting like OpenLP
On start, OpenWorship opens its console in the default browser. On Windows the slides fill the second screen by
themselves (in Edge or Chrome), at start or as soon as a projector is connected; **View → Show display on screen**
chooses another one. On macOS and Linux choose the screen there once; from then on the projector window opens on it
by itself whenever it is connected (the browser asks once for permission to see the screens). Videos follow the same screen unless Settings → General →
Video screen says otherwise. Starting OpenWorship a second time just reopens its console. **File → Exit
OpenWorship** stops it and closes the projector window and mpv. On Windows an icon next to the clock shows that
OpenWorship is running: a click opens the console, a right click also offers Show, Black, Theme only and Desktop for
the projector, what each screen shows (the slides, the stage view, chords, one of your outputs or nothing), and to quit
(it asks first when something is on the projector or playing). On a Mac the same commands are under its icon in the menu bar, apart from the screens.

On Windows the slides stay on their screens: closed by accident, or after a crash of the browser, they come back by
themselves. Each screen runs a browser of its own; videos play on the first one with the slides. They are not in the taskbar or Alt+Tab, and **Desktop** shows the real desktop there.

- The port is 4317, or the one saved in Settings → Network access. When another program has it, OpenWorship uses the
  first free one of 4317 to 4337 and that page says which. `--port N` (or `OPENWORSHIP_PORT`) uses exactly port N, or
  stops with an error.
- `--no-open` (or `OPENWORSHIP_NO_OPEN=1`): don't open the browser at start.
- `--no-tray` (or `OPENWORSHIP_NO_TRAY=1`): no icon next to the clock (Windows) or in the menu bar (Mac).
- `OPENWORSHIP_DISPLAY_BROWSER=<path>`: the browser for the projector window (e.g. Edge when Chrome is also installed).
- Windows release builds run without a console window and log to `%LOCALAPPDATA%\OpenWorship\openworship.log`;
  a start-up error is shown in a message box.

### Packages with mpv bundled
Video and audio play through [mpv](https://mpv.io). OpenWorship never downloads it: the packaging scripts build
OpenWorship and put the official mpv release (pinned and checked against its SHA-256) next to it:

```bash
scripts/package-windows.sh                                # Windows, built on a Mac -> dist/openworship-windows-x86_64/ + .zip
powershell -ExecutionPolicy Bypass -File scripts\package.ps1   # Windows, built on Windows -> dist\openworship-windows-<arch>\
scripts/package.sh                                        # macOS -> dist/openworship-darwin-<arch>/
```

OpenWorship targets 64-bit Windows 10. The Windows package holds `openworship.exe`, `mpv.exe`, `vulkan-1.dll`,
`MPV-LICENSE.txt` and a `README-WINDOWS.txt` (English and Bulgarian); unzip the whole folder and start
`openworship.exe`.
- `scripts/package-windows.sh` cross-compiles with mingw-w64 (`brew install mingw-w64`,
  `rustup target add x86_64-pc-windows-gnu`, plus Node.js). It downloads mpv once into `vendor-cache/`
  (not in git), checks its SHA-256 on every run, and checks with objdump that `openworship.exe` needs no DLL
  that isn't in the package or in Windows (Rust links the MinGW runtime, libgcc and winpthread, statically).
- `scripts/package.ps1` needs Windows 10, Rust (MSVC toolchain) and Node.js, and makes a 64-bit package.
- The mpv version and checksums live in `scripts/deps.env`, read by all three scripts.

### macOS and Linux packages
- `scripts/build-macos-dmg.sh` (on a Mac) makes `dist/OpenWorship-macos-arm64.dmg`, or the Intel one with
  `OPENWORSHIP_TARGET=x86_64-apple-darwin`: the app with mpv inside, signed ad hoc only, so macOS asks before the first
  start. The app runs on macOS 12, the bundled mpv needs macOS 15.
- `scripts/build-linux-appimage.sh` (on x86_64 Linux) makes `dist/OpenWorship-linux-x86_64.AppImage`. It uses the
  system's mpv and `pdftoppm` (`apt install mpv poppler-utils`). appimagetool is pinned in `scripts/deps.env`.

### Windows installer and releases
`scripts/build-installer.sh` builds the package above and then the installer, `dist/OpenWorship-Setup.exe`, with
[NSIS](https://nsis.sourceforge.io) (`brew install makensis` or `apt-get install nsis`; `installer/openworship.nsi`).
It installs for the current user without an administrator password into `%LOCALAPPDATA%\Programs\OpenWorship`,
adds a Start menu entry, an optional desktop shortcut and an optional "Start with Windows" (the same Run value as
Settings → General → Start OpenWorship with Windows), and an uninstaller under Windows Settings → Apps. Running a newer
installer closes the running OpenWorship first (`openworship.exe --quit`) and keeps every setting.

While its console is open on this computer, OpenWorship asks GitHub once a day whether there is a newer release and says
so in the console's menu bar; Settings → About and Updates has a button to ask at once. It sends only its name and version, and never
downloads or installs anything: the notice opens the download page. Settings → General → Tell me when there is a new
version turns it off.

GitHub Actions (`.github/workflows/build.yml`) runs the tests and builds the installer and zip on every push to `main`.
To publish a release, set the version in `Cargo.toml`, commit, and push a matching tag:

```bash
git tag v0.1.0 && git push origin v0.1.0
```

The tag's workflow attaches `OpenWorship-Setup.exe` and `OpenWorship-windows-x64.zip` to a GitHub Release. The
download page in `site/` (deployed by `.github/workflows/pages.yml`) always links to the latest release.

OpenWorship looks for mpv in this order: `OPENWORSHIP_MPV`, next to its own program (inside the app bundle on macOS),
the app-data folder where older versions downloaded it (`OpenWorship/mpv`, still used if it is there), the usual
install folders, then `PATH`. When mpv is missing the Media tab says what doesn't work and which files the package
has next to `openworship.exe`. Linux uses the system mpv (`apt install mpv`). Videos open fullscreen on the projector
screen (or the one set in Settings → General → Video screen).

Settings → General → Audio output chooses the sound card mpv plays videos and song audio through (default: the
system's). Only the computer running OpenWorship can change it. It is sent to mpv as soon as mpv starts and before
every file it plays; if the chosen output is unplugged (a USB interface), mpv plays through the system default and
the console says so until it is plugged in again.

Under it, **Videos and music** has:
- **Video decoding**: Automatic, the graphics chip for older computers (DXVA2, Windows only; for an old Intel GMA 4500 that has
  it but no Direct3D 11 decoding), or the processor only. `OPENWORSHIP_MPV_HWDEC=<mpv's name>` wins over it.
- **Fade-out time**: how long the consoles' Fade out takes, 0 to 10 seconds.
- **Advanced settings → Extra mpv options**, such as `--af=loudnorm` (one loudness for all), `--deinterlace`, `--sub-font-size=50` or
  `--profile=fast`. Taken are options for picture, sound, subtitles and reading files, by their whole names (the list is
  in [mpv_options.rs](src/mpv_options.rs)); what runs scripts, reads or writes files or is OpenWorship's business is
  refused. mpv tries them when they are saved. They stay on the OpenWorship computer, and only its own console shows them.
  When mpv doesn't start with them in a service, it is started without them and the console says so.

A change counts from the next file on. Music (what plays as sound only: playlists, audio files, a song's own audio) and
videos have a volume each, so turning the music down before the service doesn't make the next video quiet. The slider is
for what plays, and its name says which. Both are 100% when OpenWorship starts.

**Audio only** and **Loop** in the Media tab go with the file into Preview, Live and the service, and into saved services
and templates (OpenLP opens those files and passes over the two). Icons beside the title show them; right-click the item
in the service to change them, also while it plays. Of an item with Audio only nothing is shown on the projector.

When a file is gone or mpv can't play it, the Media tab and the player say so with its name until something else plays; a
playlist goes on to the next track and says which it skipped.

### Videos from YouTube
Media → Video → YouTube… takes a link and downloads that video into the media library, where it is a file like any
other: it plays without the internet and goes into services. It is taken as H.264 up to 1080p with AAC sound, which
old computers play smoothly; where YouTube has only AV1 or VP9 the console says so and downloads nothing. Settings →
Integrations → YouTube has the other formats: VP9 (a `.webm` with Opus sound), AV1, or whichever has the largest picture,
up to 2160p. Where a video doesn't have that format, another is taken. Beside the link
is the choice of a smaller picture, or of the sound alone (an `.m4a`, for playlists and a song's audio). The files are
in the app-data folder (`OpenWorship/videos`) and are not part of the backups; a saved service carries the ones in it.
Download only what your church may use: YouTube's terms and the video's rights are yours to keep.

The work is done by [yt-dlp](https://github.com/yt-dlp/yt-dlp), which OpenWorship doesn't bring along: Settings →
Integrations → YouTube gets it, or a newer one, with one button (about 26 MB on Windows) and only when that button is
pressed on this computer. It comes from yt-dlp's own release on GitHub together with
[QuickJS-NG](https://github.com/quickjs-ng/quickjs), which it needs for YouTube; each file is checked against its
published SHA-256 before it is started, and kept in `OpenWorship/youtube`. A yt-dlp next to OpenWorship's program or on
the `PATH` is used too (`OPENWORSHIP_YTDLP` names one). YouTube changes often: when downloads stop working, press Update.

YouTube keeps picture and sound apart. OpenWorship puts them into one file itself, without changing either; an `ffmpeg`
that is installed is tried when it can't. Other devices may download only after logging in with the network password, and never get programs.

Under it are the format, the quality the choice starts from (a video that is in the library already stays as it is), a
speed limit, and the browser whose sign-in is used for videos that ask for one; and, under Advanced settings, IPv4 only, a
proxy, and a field for yt-dlp's own options, as on a command line. All this stays on this computer: only the console here
shows it. Taken are the options for how yt-dlp connects and what it tells YouTube, by their whole names; what runs programs, chooses files or
changes them is refused, and so are passwords:

- speed: `--limit-rate` (`-r`), `--throttled-rate`, `--concurrent-fragments` (`-N`), `--http-chunk-size`, `--buffer-size`,
  `--resize-buffer`
- trying again and waiting: `--retries` (`-R`), `--fragment-retries`, `--extractor-retries`, `--file-access-retries`,
  `--retry-sleep`, `--socket-timeout`, `--sleep-requests`, `--sleep-interval`, `--max-sleep-interval`
- connecting: `--proxy`, `--source-address`, `--force-ipv4` (`-4`), `--force-ipv6` (`-6`), `--impersonate`,
  `--no-check-certificates`, `--legacy-server-connect`, `--prefer-insecure`, `--compat-options` with `no-certifi` or
  `prefer-legacy-http-handler`
- where you seem to be: `--xff`, `--geo-bypass`, `--geo-verification-proxy`
- what YouTube is told: `--extractor-args`, `--user-agent`, `--referer`, `--add-headers`, `--cookies`,
  `--cookies-from-browser`, `--mark-watched`
- `--verbose` (`-v`)

No accounts or cookies are used, so private and age-restricted videos don't work, unless you choose a browser there or
add `--cookies`. YouTube may restrict an account that is used like this: better not the church's main one.

## OBS

Two ways to put the live words into a live stream. Both follow the projector: nothing is shown
when the screen is blanked (Black, Theme, Desktop or hidden text), and pictures, presentations
and videos show no text.

**Browser source** (works from any computer on the network). In OBS add a *Browser* source with
the address `http://127.0.0.1:4317/obs` (OBS on this computer) or `http://<this computer's IP>:4317/obs`
(OBS on another computer; Settings → OBS shows both with a Copy button), width 1920, height 1080.
The page is transparent: white words with a dark outline, at the bottom, centred. Options go after
the address, e.g. `/obs?box=1&pos=top`:

| Option | Effect |
| --- | --- |
| `box=1` | a solid dark band behind the words instead of the outline |
| `pos=top`, `pos=middle` | position (default `bottom`) |
| `align=left`, `align=right` | alignment (default centred) |
| `size=6` | text height in % of the picture height (default 5.2) |
| `ref=0` | hide the scripture reference above Bible verses |
| `lines=2` | at most that many lines: longer slides are joined and made smaller, no words are dropped |

A slide that is too long for 45% of the picture (90% with `pos=middle`) is made smaller. OpenLP's
formatting tags (colours, bold, italics, superscript verse numbers) and Settings → All caps are kept.
For other looks use the source's *Custom CSS* box; the page has these classes:
`.ow-obs` (the whole page; also `.ow-obs--top/--middle/--bottom`, `--left/--right/--center`,
`--box` or `--outline`, `--bible`, `--caps`), `.ow-obs-band` (the block of text), `.ow-obs-text`
(the words) and `.ow-obs-ref` (the reference). The defaults have no specificity, so a plain rule wins:

```css
.ow-obs { --ow-size: 6vh; --ow-font: Georgia, serif; }   /* also --ow-color, --ow-outline-color, --ow-box-bg */
.ow-obs-text { color: #ffe066; }
.ow-obs-ref { color: #7dd3fc; }
```

**Text files** (OBS on the same computer only). Settings → OBS → *Write the live text to files for
OBS* (off by default) keeps these files up to date in a folder, shown there with a Copy button
(default `%LOCALAPPDATA%\OpenWorship\obs` on Windows, `~/Library/Application Support/OpenWorship/obs`
on macOS, `~/.local/share/OpenWorship/obs` on Linux; *Choose folder…* works only on the computer
running OpenWorship, never from a phone or another computer):

| File | Contains |
| --- | --- |
| `current.txt` | the live slide's text (tags and chords removed, line breaks kept); empty when blanked |
| `next.txt` | the next slide of the live item (empty after the last slide) |
| `title.txt` | the live item's title |
| `reference.txt` | the scripture reference of a Bible slide (e.g. `Йоан 3:16`); empty for songs and when blanked |
| `footer.txt` | the slide's footer (authors, copyright, CCLI number; or reference and Bible version); empty when blanked |

In OBS add a *Text (GDI+)* source (or *Text (FreeType 2)*), tick *Read from file* and choose
`current.txt`; style it in OBS (font, outline, size). The files are UTF-8 without a BOM, which both
OBS text sources read correctly, Cyrillic included. OBS checks a file once a second, so the text
follows a slide change about a second later; each file is replaced in one step, so OBS never reads
half of one. When OpenWorship quits normally or the setting is switched off, the files are emptied.

Which one: the browser source looks right without any setup, keeps the slides' formatting tags and
also works when OBS runs on another computer (e.g. a streaming PC). The text files are for OBS on
the same computer when you want OBS's own text styling, several sources (title, reference, lyrics)
placed separately, or a PC where the browser source is too heavy.

## Keyboard shortcuts (`/control`)
**Settings → Configure Shortcuts…** changes them, like OpenLP's dialog of the same name: actions are grouped by
category, each has a primary and an alternate key; click a key box and press the new key. A key already in use
gives a warning naming the other action (with "Use it here instead" to move it). Each changed action has a
restore button, and **Restore Defaults** resets them all. Changes apply on OK, are saved with the other settings
(`shortcuts` in `openworship_settings.json`) and reach every open console at once.

Shortcuts never fire while typing in a field, and single keys never fire with Cmd/Ctrl/Alt held, so copy/paste
can't change the projector. Letter keys are matched by position when the layout types a non-Latin letter, so `C`,
`B`, `L`, `D`, `X` and `Ctrl+S`/`Ctrl+Z`… also work with the Bulgarian (Cyrillic) layouts. The defaults:

- `↓` `PageDown`, `→` `Space` — Next slide (with seamless Bible verse stepping) · `↑` `PageUp`, `←` — Previous slide
  (`PageUp`/`PageDown` are what USB presentation clickers send; `F5`/`Shift+F5` from a clicker never reload the console)
- `Shift` + any of those arrows/page keys — Next / previous service item (goes live)
- `Enter` — Send Preview to Live
- `1`–`9` — Jump to Verse 1–9 · `C` — Chorus · `B` — Bridge
- `.` or `X` — Show black (`.` is the clicker blank key) · `L` — Show theme · `D` — Show desktop (each toggles)
- `Delete` — Remove the selected service item
- `F7` — Alerts · `Ctrl/Cmd + K` — Quick search · `Ctrl/Cmd + Z` — Live undo · `R` — Back to the service after an interruption
- `Ctrl/Cmd + U` / `Ctrl/Cmd + Shift + U` — Undo / redo in the service list (never changes what is live)
- `Ctrl/Cmd + S` — Save service (.osz) · `Ctrl/Cmd + O` — Open service · `Ctrl/Cmd + P` — Print service · `Ctrl/Cmd + ,` — Settings
- `Esc` closes menus; editors close with Cancel and ask before discarding changes. With nothing open, `Esc` can be
  given to an action (OpenLP uses it for Show Desktop).

## Languages

The console, the phone remote, the stage view and the login page speak English, Bulgarian, German, Spanish, French,
Polish, Brazilian Portuguese, Romanian and Russian. A new install starts in the system's language when it is one of
these, else in English; **Settings → General → Language** changes it. **Program text size** and **Program font**, below it, are for small screens: each computer has its
own, and the slides stay as they are.

English and Bulgarian are complete. **The other seven have not been read by native speakers yet.** They use OpenLP's words
where OpenLP has them; what a language lacks is shown in English. To correct a text or add a missing one, change the
language's file in [`web/src/lib/locales/`](web/src/lib/locales) on GitHub (the pencil button there makes a pull request),
or open an issue that says what is wrong and what it should be:

- each line is `"key": "text"`; change only the text, and keep `{n}`, `{title}` and the like as they are;
- keep short texts short: they sit on buttons made for the English and Bulgarian ones;
- `node scripts/check-locales.mjs pl` lists what the Polish file lacks, has too much, or gets wrong;
- the few texts of the menu at the clock and of the file dialogs are in [`src/texts.json`](src/texts.json).

## OpenLP compatibility
- **Songs**: search by entire song, title, lyrics, author, songbook (`Песнарка 12` or `12`), topic, CCLI, copyright, theme.
  Saving keeps author roles, songbooks, topics, verse `lang` and OpenLP's exact lyrics XML (an unchanged save is byte-identical).
- **Song Maintenance** (Tools → Song Maintenance…, or the wrench in the Songs toolbar): authors (first, last and display name),
  topics and song books (name, publisher) with how many songs use each. Add, edit, and delete entries no song uses.
  If an edit makes an entry identical to an existing one, OpenWorship offers to merge them like OpenLP: the songs move
  to the existing entry (author roles and song book numbers are kept) and the edited one is removed.
- **Find Duplicate Songs** (Tools): OpenLP's duplicate search (its `songcompare` lyrics comparison, same results),
  run on the server with a progress bar, then each group of likely duplicates side by side to remove songs or keep
  them all. Deleting a song removes its author/topic/song book links and audio entries in `songs.sqlite`; the audio
  files themselves stay on disk (OpenLP deletes them), so restoring a backup of the songs brings the song back whole.
- **Bibles**: OpenLP references (`Йоан 3:16-18,20`, `Йоан 3:36-4:2`, `Псалм 23-24`, `Ис 9:6`) or word search in one box,
  with the usual abbreviations of German, Spanish, French, Polish, Portuguese, Romanian and Russian too, and the comma
  between chapter and verse (`Joh 3,16`, `Ин 3:16`, `1 Kor 13,4-7`, `Sal 23`),
  a Second version shown side by side, and "Keep results" (OpenLP's lock) to build a list from several searches. OpenLP web Bibles
  (BibleGateway, BibleServer, Crosswalk) download a missing chapter the first time it's used and save it into the
  Bible file, like OpenLP. Settings → Bibles can instead re-download each chapter once per start-up (for revised
  text) or turn downloading off.
- **Service files**: Save/Open OpenLP 3 `.osz` (songs, Bibles, custom slides, images, presentations, videos and audio; songs re-link to the local library like OpenLP does, and a song that isn't in the library is added to it from the OpenLyrics copy inside the service, as OpenLP does by default; turn this off in Settings ▸ Songs ▸ "Import missing songs from service files". Opening the same service again never adds a song twice). Song audio travels inside the file the way OpenLP packs it; audio from someone else's service is kept in the user's app-data folder (`OpenWorship/service-audio`), never in OpenLP's Data folder. Videos and audio items travel inside the file too, as OpenLP's media items (a service file can be up to 4 GB); opened on another computer they are kept in `OpenWorship/service-files`, and on the computer where the same file still is, that one is used and nothing is copied. An item whose file is gone is left out and named. OpenLP's device and network streams aren't supported.
- **Undo in the service** (`Ctrl/Cmd + U`): the last 50 changes to the service list (adding, removing, moving, themes, notes, auto play, New
  Service, opening a file, Planning Center), from any console or phone. It never touches what is live; Live has its own undo.
- **Undo of Live** (`Ctrl/Cmd + Z`): what was live before, whole: the slide, its place in the service, Black, slides that
  change by themselves, and a video or audio from where it was.
- **After an interruption**: when something from outside the service goes live in the middle of it (a passage somebody asks
  for), a button above Next leads back to the slide where the service was left (`R`).
- **Service templates** (File → Save as Template…, New from Template; on the OpenWorship computer only): ordinary `.osz` files
  in the Data folder (`openworship_service_templates`), so the daily backups hold them (restored with the settings). A new
  service from one takes its songs as they are in the library now (else as stored), and is unsaved.
- **Song import** (File → Import → Songs…): OpenLP's Song Import Wizard. Pick a format, choose files or a folder
  (the system dialog on the OpenWorship computer, or upload from a phone/tablet), check the preview, import. Formats:
  OpenLyrics / OpenLP-exported `.xml`, another OpenLP `songs.sqlite`, CCLI SongSelect (`.usr`, `.txt`), ChordPro,
  plain text / Word `.docx` / LibreOffice `.odt`, OpenSong, EasyWorship 6/7 (song data folder and `.ewsx` schedules)
  and ProPresenter 4–6. Songs that are probably already in the library (same title and nearly the same lyrics) are
  flagged and skipped unless you choose "Import anyway"; files that can't be read are listed with the reason.
  Songs are written to `songs.sqlite` the way OpenLP's importers write them (lyrics XML, verse order, authors with
  roles, topics, songbooks, search fields, "Author Unknown" when there's no author), so OpenLP shows them as its own.
  Older non-Unicode files are read as Cyrillic (CP-1251) by default in the Bulgarian and Russian interface and as Central
  European (CP-1250) in the Polish and Romanian one; the wizard lets you pick another code page.
- **Bible import** (File → Import → Bible…): OpenLP `.sqlite`, OSIS, Zefania and OpenSong XML, and CSV
  (`book,chapter,verse,text`; book names in English, Bulgarian or one of the other languages OpenLP knows), written as an OpenLP 3 Bible database. Web Bibles are added there too.
- **Song export** (File → Export Songs…, or a song's right-click menu): OpenLyrics or ChordPro; chord sheets print with transposing.
- **Song usage report** (Tools): what was sung in a period, for CCLI, from OpenLP's `songusage.sqlite`; printing and CSV. Old
  records can be deleted on the OpenWorship computer only.
- **Macros** (Tools → Stage Monitor, Timers & Macros… → Manage Macros…): buttons that do several steps at once. **Recent Services** are in the File menu.
- **Themes**: OpenLP 3 JSON themes; saving keeps every field OpenWorship doesn't edit; rename follows songs/custom slides/settings.
  **Import / Export Theme** (Settings → Themes…: the toolbar over the list, or a right-click) reads and writes OpenLP `.otz` files.
  Export writes the zip OpenLP 3 writes (the theme folder, stored, as `<name>/<file>`); Ctrl/Shift-click selects
  several themes and each downloads as its own `.otz`. Import takes several files at once (the system file dialog on
  the computer running OpenWorship, the browser's chooser elsewhere), OpenLP 3 (`.json`) and OpenLP 2 (`.xml`, converted
  like OpenLP does) themes. A theme that already exists is asked about: Replace, Import as new (another name) or Skip;
  a replaced theme is moved to `openworship_replaced_themes/` in the Data folder, not deleted. Imported themes go into
  OpenLP's `themes/` folder with a preview and thumbnail (the background; OpenLP adds sample text when it redraws one),
  and the background path is pointed at the new folder. Zips that try to write outside the theme folder are refused.
- **Alerts**: OpenLP's saved alerts (`alerts.sqlite`), `<>` parameter, location, colours and auto-hide timeout.
- **Song audio**: a song's linked audio in OpenLP (e.g. an instrumental track) plays when the song goes live and stops when another item does; play/pause/stop in the Live panel and on the phone; Settings → General → start it paused, like OpenLP.
  The song editor's Audio tab lists the files in play order: add from this computer or from the Media tab, remove, move up
  or down; a file that is gone is marked. As in OpenLP, saving copies a file into `songs/audio/<song id>` and removing it
  deletes that copy, but nothing outside that folder and never over a file of the same name. OpenLP itself takes one file per song.
- **Media**: OpenLP's media library (`media.sqlite`) played through mpv; Add files… opens the system file dialog and
  adds to the same library, YouTube… downloads a video into it; media service items play when sent live, fullscreen on
  the video screen. Files are kept in
  OpenLP's own folders, as in Images: add, rename and remove them, drag files into them, and search in all of them (by
  a folder's name too). Videos have a small picture in the list. mpv makes it the first time the video is on
  screen in the list, one at a time and never while a video plays, and it is kept in the user's cache folder
  (`OpenWorship/video-pictures`).
- **Print Service**: File → Print Service… (`Ctrl+P`) opens OpenLP's
  print dialog with a live A4 preview: title, service note text, slide text (song sections tagged V1, C1…, a section
  sung again shows only its tag), chords, page break before each text item, authors/copyright/CCLI, item notes and
  the play length of media items (asked from mpv, or ffprobe, only while the dialog is open). Print uses the browser's
  print dialog, which also offers "Save as PDF"; Copy as Text and Copy as HTML put the sheet on the clipboard. The
  options are remembered in the settings; printing or copying the words logs the songs as "printed" in song usage,
  like OpenLP. **Slides** instead of Text prints the slides as the projector shows them (theme, pictures, the same line
  breaks), 1, 2 or 4 on an A4 page, with the item's, the team's and the speaker's notes beside them if wanted. One
  song's or custom slide's own slides: its right-click menu → Print Slides….
- **Song editor**: verse by verse, or the whole song as one **Text** with headings (`[Verse 1]`, `[Припев 1]`). Headings
  are understood in all nine languages, as `Chorus:`, `[C1]` or OpenLP's `---[Verse:1]---`; a pasted text without any is
  divided at its empty lines, and a stanza that comes again becomes the chorus, with the verse order set. Buttons above
  the words (and `Ctrl+B`, `Ctrl+I`, `Ctrl+U`) write OpenLP's formatting tags, there and in custom slides.
- **Planning Center**: File → Import from Planning Center… imports a whole plan like OpenLP's plugin. Once connected
  (Tools → Planning Center Services…, Application ID + Secret of a Personal Access Token), a Planning Center tab
  appears in the library: pick a service type and plan (upcoming first, then the last 10 past ones), see its songs
  (arrangement, key), headers, media and other items with lengths and notes, and preview, send live, add or drag
  any one of them, or add/replace the whole plan. Its Song library side searches Planning Center songs by title,
  author or CCLI number and opens any arrangement's lyrics directly, in the arrangement's section order (or the
  plan's own order for that song). A Planning Center song that matches a library song (same CCLI number, else same
  title) uses the library song, with its theme, audio and formatting, unless you untick it; songs can be imported
  into `songs.sqlite` as ordinary OpenLP songs. Responses are cached for a minute; offline, a wrong secret and
  Planning Center's rate limit (Retry-After) are explained in the panel.
- **Images**: the Images tab lists OpenLP's own image library (`images/images.sqlite`, folders and all) with small
  thumbnails. Add new image(s) opens the system file dialog and writes rows exactly as OpenLP 3.1 does, so OpenLP sees
  them too; folders can be added, renamed, removed (with everything in them, after asking) and pictures dragged into
  them. Select several pictures (Ctrl/Shift-click) or a folder and Preview / Go Live / Add to Service: they become
  one item with a slide per picture. Pictures are shown whole on the image background colour (Settings → Images;
  OpenLP's "blank theme" is black) or on a chosen theme's background. The projector and previews get a copy scaled
  to their size once and cached (`OpenWorship/pictures` in the user's cache folder); the original is never sent.
  Images items go into `.osz` files the way OpenLP packs them (picture + OpenLP thumbnail), and pictures from someone
  else's service are kept in the user's app-data folder (`OpenWorship/service-files`). The phone's Search tab finds
  pictures and folders too.
- **Presentations**: the Presentations tab lists OpenLP's `presentations/presentations.sqlite` (folders as in Images;
  files that are on another computer show greyed, with OpenLP's own thumbnail). Each document is drawn once into
  pictures, one per page, and then works exactly like an image item (page thumbnails, Preview, Live, auto play,
  scaled copies for the projector). Pages are kept in the user's cache folder (`OpenWorship/presentations/<sha256>`),
  so a document is never drawn twice and a changed file is drawn again.
  - PDF: drawn with each operating system's built-in PDF renderer — `Windows.Data.Pdf` on Windows 10+,
    `CoreGraphics` on macOS, and system `pdftoppm` (`poppler-utils`) on Linux. No PDF library is bundled.
  - PowerPoint (`.pptx`, `.ppt`, `.pps`, `.ppsx`, `.pptm`) and Impress (`.odp`): converted to PDF first, by Microsoft
    PowerPoint on Windows if it is installed (driven invisibly, as OpenLP drives it), else by LibreOffice
    (`soffice --headless --convert-to pdf`, Windows/macOS/Linux; `OPENWORSHIP_SOFFICE` points at it). With neither
    installed only PDFs work. Slides play as still pages: no animations or embedded videos (OpenLP instead runs
    PowerPoint/Impress live).
  - Speaker notes of `.pptx`, `.pptm`, `.ppsx` and `.odp` files can be shown large on `/stage` (Settings → Songs and
    Bibles, off by default). They are never on the projector, in OBS or on `/chords`, and another device gets them only
    after logging in with the password. If hidden slides make it unclear which notes belong to a page, none are shown.
  - `.osz`: presentations are saved as OpenLP presentation items (the document plus OpenLP's 360-pixel page
    thumbnails), so OpenLP opens them with its own PDF / PowerPoint / Impress support; presentations in OpenLP's
    service files are drawn the same way when opened here.
- **Web pages**: the Custom Slides tab ▸ Web page… adds one to the service by its address (a donations page, a
  live map). OpenWorship first looks at the page: whether it answers, what it is called and how it can be shown.
  - *In the slides*: the page is part of the projector page, so alerts and overlays stay visible over it. It can't use the
    camera, microphone or location, open windows or leave its place, and mouse and keyboard don't reach it.
  - *In its own window*: for sites that don't let themselves be shown inside other pages. The projector's browser opens the
    page over the slides, with alerts and overlays hidden behind it. Black, Theme, Desktop, Clear All, another item, the logo
    or quitting OpenWorship closes it. After Black, Theme, Desktop or the logo it opens again where it was: the page you had
    gone to, scrolled as far.
  - While such a window is live, the Live panel shows a small picture of the page: a click in it is a click on the page, and
    the mouse wheel scrolls it. Buttons go up and down by most of a screen, to the top, back, to the item's first page, load the
    page again and zoom. The phone remote has up, down and back. Links that ask for a new window open in the same one;
    downloads, messages and typing are not possible, and no link leads to OpenWorship itself or, from a page on the internet,
    into your network.
  - In Preview you see the page itself and can scroll, click and zoom in it with the same buttons before anybody else sees
    it. Going live in its own window, it opens where you brought it; if it is live already, press Go Live again to bring it
    there too. An item in the slides opens at its own address. The picture in Preview has a blue frame, the one of the
    projector a red one. For this a second browser runs without a window and without sound, only while a web page is in
    Preview and a console shows it. It has cookies of its own, so a page may ask about them once more on the projector.
  - Live, only a page in its own window can be scrolled and clicked. In the slides it stands still; a button in the Live panel
    moves it to its own window.
  - Zoom (100, 125, 150 or 200 %) is chosen with the page and works both ways: the text of an ordinary site is too small for
    the back rows.
  - A page loads when it goes live and is gone as soon as it isn't. If it doesn't answer, the projector keeps the
    background and the Live panel says why, with buttons to try again or show it anyway.
  - The phone and the stage view show its title and address instead of the page, and so does the console where it has no
    picture of it (in the slides, or without Chrome, Edge or Chromium); OBS, the
    named outputs and the text files show nothing.
  - From another device only addresses on the internet can be added. A saved `.osz` keeps the page; OpenLP opens it as a
    text slide with the title and address.
- **Replace the live background** (OpenLP's Replace Background): while a song, a Bible passage or a custom slide is
  live, right-click a picture in Media → Images → "Use as live background". It shows behind the text on the
  projector at once and the theme isn't changed. As in OpenLP it stays for the slides of that item and goes when
  another one goes live or gets another theme; the Live panel says so and has a Reset button. Tools →
  Stage Monitor, Timers & Macros → Dim darkens it. Outputs with a theme or a background of their own, `/obs` and `/stage` don't get it. Pictures only,
  no videos (a theme can have a video background).
- **Words for one service**: right-click a slide in Preview, Live or the Show grid → Edit Slide, or an item in the
  service → Edit Words: all its slides, which can also change places, be repeated
  or left out. What is on the screen changes at once; the library keeps its own words. A pencil marks such an item, a saved
  service keeps them, and Restore Original takes them back. To change a song for good, edit it in the library.
- **Auto play slides**: Live has OpenLP's Play Slides in Loop, with the delay between slides (1–180 s) while it runs. Like OpenLP, a service item can carry its own auto play (right-click → Auto play slides: Loop / Once /
  Delay); it starts when the item goes live, any other item going live stops it, and it is saved in `.osz` files.
- **Display**: View → Show display on screen… opens `/display` fullscreen on the chosen monitor (Edge/Chrome in kiosk mode).

Not yet: presentation speaker notes and slide titles, Keynote and
XPS/EPUB documents, OpenLP 2.x XML themes already in the themes folder (OpenLP converts those itself at start-up;
`.otz` imports are converted), OpenLP 2 (`.osd`) service files.

## Licence

OpenWorship is free software under the GNU General Public License, version 3 or (at your option) any later version:
see [`LICENSE`](LICENSE). The bundled mpv is a separate program under its own licence.
