# Changelog

The part about a version is also the text of its release on GitHub. The program shows its first three points when a new
version is out.

## 0.5.3 (2026-12-27)

- Added eight slide transitions besides the fade: fade out then in, slide, float, wipe, zoom in, zoom out, convex and concave (Settings > General)
- Added the direction of a transition: left, right, up or down
- Added the transition time: Fast, Normal, Slow, or any number of milliseconds
- Added a sample in Settings that plays the chosen transition
- Improved the fade: the old words fade out while the new ones fade in, instead of vanishing at once
- Improved the change of song: the new background fades in over the old one
- Changed going back a slide to play the transition the other way round

## 0.5.2 (2026-12-27)

- Fixed Go Live and other buttons not answering for a while on slow computers after switching to the Show layout
- Fixed the screen staying without a background for a second or two when another song goes live
- Fixed chords such as `[(C/D)]` showing among the words
- Changed the phone page to show all the words of each slide
- Added moving service items on the phone by dragging them
- Improved backgrounds: the service's pictures are prepared ahead, and the next one is loaded before it is needed
- Changed pulling down on the phone page to show only a refresh icon, without a box over the page
- Changed the console's icons for Theme and for the next and previous slide to those of the phone page
- Fixed menus closing by themselves when the slides scroll

## 0.5.1 (2026-12-27)

- Fixed Undo (`Ctrl+Z`) leaving a video or audio playing that was started by mistake
- Added a way back to the song after an interruption, such as a Bible passage: one button, or `R`
- Changed the Next card in Show to always match the Next key; the next service item is shown apart, with its key
- Fixed Undo skipping an item of the service afterwards, keeping slides changing by themselves, and leaving the screen black after Clear All
- Improved Undo: a video or audio it brings back goes on from where it was
- Added the page itself to Preview: scroll, click and zoom a web page before it goes live, where it opens at the same place
- Improved the slide cards: larger words, and the first line under each card
- Improved the Show layout: Undo has a label, buttons show their keys, and slides that change by themselves are in a menu
- Added a note on the Live picture when the screen is black, and when the sound goes on
- Improved the preview in Show: it says that nothing there is on the screen yet

## 0.5.0 (2026-12-27)

### Features

- Added web pages as service items; one in its own window can be scrolled, clicked and zoomed from the console
- Added YouTube downloads to the Media tab (via yt-dlp), with a choice of quality or sound only
- Added music playlists with shuffle, repeat and fade-out
- Added undo and redo for the last 50 changes to the service (`Ctrl+U`, `Ctrl+Shift+U`)
- Added service templates: File → Save as Template… and New from Template
- Added replacing the background of the live item: right-click a picture in Images
- Added speaker notes from PowerPoint and Impress files on the stage monitor (off by default)
- Added `/lyrics`, the words on the screen for phones in the hall (off by default)
- Added German, Spanish, French, Polish, Brazilian Portuguese, Romanian and Russian; not yet checked by native speakers
- Added Bible references in those languages, also with a comma (`Joh 3,16`)
- Added an Audio tab to the song editor for a song's linked files
- Added OpenLP's folders and thumbnails to the video library
- Added a notice when a new version is out, with a switch in Settings → General and display
- Added settings for video decoding, fade-out time and extra mpv and yt-dlp options

### Other changes

- Changed labels to OpenLP's terms in English and Bulgarian, such as Go Live, Show Black and Songbooks
- Changed music and videos to have separate volumes
- Changed Audio only and Loop to stay with a video in Preview, the service and saved files; right-click it in the service to change them
- Improved the player: it names files that are missing or can't be played, and its buttons are on only while something plays
- Changed the stage monitor's clock and labels to follow the program's language
- Changed the licence to GPL 3 or later, as OpenLP's
- Fixed the first video sometimes not starting on a busy Mac or Linux computer
- Removed the themes list beside the service; themes are in Settings → Themes…
- Removed the light projector window (Windows); the slides always open in the browser

## 0.3.4 (2026-12-25)

- Fixed saved services repeating the first slide of a verse that was split over several slides
- Fixed the wrong song opening from a saved service when two songs share a title

## 0.3.3 (2026-12-25)

- Changed videos to go through Preview and Live like songs, and to stop when something else goes live
- Changed Black, Theme and Desktop to cover a playing video
- Changed settings to save themselves, with each address listed once with a QR code
- Added starting on the next free port when OpenWorship's port is taken, and choosing the port in Settings
- Added a check that only one copy of OpenWorship runs
- Improved the questions before deleting: they are in the program's language and name what will be deleted

## 0.3.2 (2026-12-25)

- Added a light projector window for old Windows computers (off by default)
- Changed the menus to be shorter; outputs, themes and language moved to Settings
- Changed services to be saved only as `.osz`; old JSON files still open

## 0.3.1 (2026-12-25)

- Fixed 0.3.0 not starting on some Windows computers

## 0.3.0 (2026-12-24)

- Added Bible import from OpenLP, OSIS, Zefania, OpenSong and CSV, and adding web Bibles
- Added macros: one button for several steps
- Added Recent Services to the File menu
- Added videos and audio to saved `.osz` files
- Added song export as OpenLyrics or ChordPro, and printed chord sheets with transposing
- Added a song usage report for CCLI, with printing and CSV

## 0.2.2 (2026-12-24)

- Improved reconnecting of phones and screens, also after sleep
- Added logs of the last three runs
- Fixed settings being lost when their file could not be written; the next change tries again

## 0.2.1 (2026-12-24)

- Added a player to the Live panel: timeline, pause, stop, loop and volume
- Changed videos to stop when the next item goes live; music plays on
- Fixed the console not noticing that a video had ended
- Fixed a song with two audio files losing the second one

## 0.2.0 (2026-12-23)

- Added opening the slides on the second screen automatically (Windows)
- Added an icon next to the clock (menu bar on a Mac) to open the console, blank the screen and choose what each screen shows
- Added outputs with their own look for a livestream, a lobby TV or another screen
- Added integrations: Stream Deck and Companion, OBS scenes and OpenLP remote apps (off by default)
- Added the first packages for macOS and Linux
- Added a low-power mode for old computers
- Changed videos to play over the slides instead of in a separate window
- Changed PDF presentations to be drawn by the system; PDFium is no longer needed

## 0.1.0 (2026-12-22)

- First release
