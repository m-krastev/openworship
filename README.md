# OpenWorship

Fast, lightweight Rust + Svelte church presentation engine with zero-migration OpenLP SQLite compatibility (`songs.sqlite`, `bibles/*.sqlite`, `custom.sqlite`, `songusage.sqlite`).

## Views
- `/control` — Operator console (desktop or laptop; Tools → Phone remote shows a QR code for `/remote`)
- `/remote` — Phone console like OpenLP's remote: Live, Service (reorder/remove), Search (songs, Bible, media, custom slides) and Alerts; the Show/Black/Theme/Desktop and slide/item buttons stay at the bottom on every tab
- `/display` — 4-Layer Projector Output (double-click for fullscreen; Smart Reflow + readability scrim + next-slide preloading)
- `/stage` — High-contrast Stage Monitor (Current + Next + Clock + Preacher Countdown + Private Messages + ChordPro toggle)
- `/obs` — Transparent 2-Line Lower-Thirds for OBS Browser Source

## Build & Run
```bash
# 1. Build embedded Svelte frontend
cd web && npm install && npm run build && cd ..

# 2. Build & run single binary
cargo run --release -- --data-dir "/path/to/openlp/Data" --port 4317
```
If `--data-dir` is omitted, OpenWorship auto-detects your local OpenLP `Data` folder.

### Starting like OpenLP
On start, OpenWorship opens its console in the default browser. Choose **View → Show display on screen** once;
from then on the projector window opens on that monitor by itself whenever it is connected (Chrome or Edge; the
browser asks once for permission to see the screens). Videos follow the same screen unless Settings → General →
Video screen says otherwise. Starting OpenWorship a second time just reopens its console. **File → Quit
OpenWorship** stops it and closes the projector window and mpv.

- `--no-open` (or `OPENWORSHIP_NO_OPEN=1`): don't open the browser at start.
- `OPENWORSHIP_DISPLAY_BROWSER=<path>`: the browser for the projector window (e.g. Edge when Chrome is also installed).
- Windows release builds run without a console window and log to `%LOCALAPPDATA%\OpenWorship\openworship.log`;
  a start-up error is shown in a message box.

### Packages with mpv bundled
Video and audio play through [mpv](https://mpv.io). The packaging scripts build OpenWorship and put the official
mpv release, and PDFium for PDF presentations (both checked against their SHA-256), next to it:

```bash
scripts/package.sh                                        # macOS -> dist/openworship-darwin-<arch>/
powershell -ExecutionPolicy Bypass -File scripts\package.ps1   # Windows -> dist\openworship-windows-<arch>\
```

OpenWorship looks for mpv next to its own program first, then in the copy it downloads itself (Media tab →
Download mpv, kept in the user's app-data folder), then the usual install folders and `PATH`; `OPENWORSHIP_MPV`
overrides all of these. Linux uses the system mpv (`apt install mpv`). Videos open fullscreen on the projector screen (or the one set in
Settings → General → Video screen).

## Live Hotkeys (`/control`)
Single-key shortcuts never fire while typing in a field or with Cmd/Ctrl/Alt held, so copy/paste can't change the projector.

- `→` `↓` `PageDown` `Space` — Next slide (with seamless Bible verse stepping) · `←` `↑` `PageUp` — Previous slide
  (`PageUp`/`PageDown` are what USB presentation clickers send)
- `Shift` + any of those — Next / previous service item (goes live)
- `Enter` — Send Preview to Live
- `1`–`9` — Jump to Verse 1–9 · `C` — Chorus · `B` — Bridge
- `X` or `.` — Blank to black (`.` is the clicker blank key) · `L` — Blank to theme · `D` — Show desktop (hides the output)
- `Delete` — Remove the selected service item
- `F7` — Alerts · `Ctrl/Cmd + K` — Omni-search · `Ctrl/Cmd + Z` — Live undo
- `Ctrl/Cmd + S` — Save service (.osz) · `Ctrl/Cmd + O` — Open service · `Ctrl/Cmd + ,` — Settings
- `Esc` closes menus only; editors close with Cancel and ask before discarding changes.

## OpenLP compatibility
- **Songs**: search by entire song, title, lyrics, author, songbook (`Песнарка 12` or `12`), topic, CCLI, copyright, theme.
  Saving keeps author roles, songbooks, topics, verse `lang` and OpenLP's exact lyrics XML (an unchanged save is byte-identical).
- **Bibles**: OpenLP references (`Йоан 3:16-18,20`, `Йоан 3:36-4:2`, `Псалм 23-24`, `Ис 9:6`) or word search in one box,
  a Second version shown side by side, and "Keep results" (OpenLP's lock) to build a list from several searches. OpenLP web Bibles
  (BibleGateway, BibleServer, Crosswalk) download a missing chapter the first time it's used and save it into the
  Bible file, like OpenLP. Settings → Bibles can instead re-download each chapter once per start-up (for revised
  text) or turn downloading off.
- **Service files**: Save/Open OpenLP 3 `.osz` (songs, Bibles, custom slides, images, presentations; songs re-link to the local library like OpenLP does). Song audio travels inside the file the way OpenLP packs it; audio from someone else's service is kept in the user's app-data folder (`OpenWorship/service-audio`), never in OpenLP's Data folder.
- **Themes**: OpenLP 3 JSON themes; saving keeps every field OpenWorship doesn't edit; rename follows songs/custom slides/settings.
- **Alerts**: OpenLP's saved alerts (`alerts.sqlite`), `<>` parameter, location, colours and auto-hide timeout.
- **Song audio**: a song's linked audio in OpenLP (e.g. an instrumental track) plays when the song goes live and stops when another item does; play/pause/stop in the Live panel and on the phone; Settings → General → start it paused, like OpenLP.
- **Media**: OpenLP's media library (`media.sqlite`) played through mpv; Add files… opens the system file dialog and
  adds to the same library; media service items play when sent live, fullscreen on the video screen.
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
  - PDF: drawn with [PDFium](https://pdfium.googlesource.com/pdfium/) (Chrome's PDF engine, BSD licence, one ~8 MB
    library). The packaging scripts put it next to OpenWorship; otherwise the Presentations tab offers to download it
    (pinned release, checked by SHA-256, kept in the user's app-data folder `OpenWorship/pdfium`).
    `OPENWORSHIP_PDFIUM` points at another copy.
  - PowerPoint (`.pptx`, `.ppt`, `.pps`, `.ppsx`, `.pptm`) and Impress (`.odp`): converted to PDF first, by Microsoft
    PowerPoint on Windows if it is installed (driven invisibly, as OpenLP drives it), else by LibreOffice
    (`soffice --headless --convert-to pdf`, Windows/macOS/Linux; `OPENWORSHIP_SOFFICE` points at it). With neither
    installed only PDFs work. Slides play as still pages: no animations or embedded videos (OpenLP instead runs
    PowerPoint/Impress live).
  - `.osz`: presentations are saved as OpenLP presentation items (the document plus OpenLP's 360-pixel page
    thumbnails), so OpenLP opens them with its own PDF / PowerPoint / Impress support; presentations in OpenLP's
    service files are drawn the same way when opened here.
- **Auto play slides**: Live has OpenLP's Play Slides in Loop / Play Slides to End and the delay between slides
  (1–180 s). Like OpenLP, a service item can carry its own auto play (right-click → Auto play slides: Loop / Once /
  Delay); it starts when the item goes live, any other item going live stops it, and it is saved in `.osz` files.
- **Display**: View → Show display on screen… opens `/display` fullscreen on the chosen monitor (Edge/Chrome in kiosk mode).

Not yet: OpenLP's "Replace live background" with a picture, presentation speaker notes and slide titles, Keynote and
XPS/EPUB documents, OpenLP 2.x XML themes, OpenLP 2 (`.osd`) service files.
