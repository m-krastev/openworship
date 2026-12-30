# Changelog

The part about a version is also the text of its release on GitHub. The program shows its first three points when a new
version is out.

## 0.6.0 (not released)

- Added a Text view in the song editor: the whole song as one text, with headings like `[Verse 1]`; a pasted song is divided into verses, chorus and verse order by itself
- Added formatting buttons above the words of songs and custom slides, with Ctrl+B, Ctrl+I and Ctrl+U: bold, italic, underline, superscript, subscript, colours, your own tags, and Clear Formatting
- Added printing the slides as they look on the screen, or saving them as a PDF: 1, 2 or 4 on a page, with the notes beside them if you like (File > Print Service)
- Added "Print Slides…" to the right-click menus of songs, custom slides and service items, for one item only
- Added "Large Text on Cards" for the Show layout (View menu): the words in large letters instead of the slide's picture
- Added MIDI to every download: pads, keyboards and foot switches can change slides (Settings > Integrations); it is off until you switch it on
- Added a button in the song editor that splits a slide in two at the cursor
- Added the order on the screen to the song editor, with the verses that the verse order leaves out and a button to add them
- Added columns of any width, in Classic and in Show: drag the bar between two panels, double-click it for the usual width
- Changed the look of the whole program: one set of spacings, text sizes, colours and icons everywhere, larger text in lists, and fewer lines
- Changed Preview and Live to say which is which, with Go Live as the one blue button in Preview
- Changed the dots in the service to icons that show what each item is: a song, a Bible passage, a custom slide, media
- Changed the song list: its Song Maintenance button is gone, it is in Tools > Songs
- Changed Help > About to Settings > About and Updates, and the View menu to say just Classic and Show
- Changed the green "OpenWorship" light in the menu bar to a broken link that appears only when the connection is lost
- Changed the phone's current slide to red, as in the program: red is what is on the screen

## 0.5.4 (2026-12-29)

- Added editing words for one service only: right-click a slide in Preview or Live, or a song in the service; the library stays as it is
- Fixed the slide cards breaking lines at other words and looking darker than the screen: they are now the real slide, only smaller
- Added a text size and a font for the program itself, any font of the computer, for small screens (Settings > General); each computer has its own, and the slides stay as they are
- Added a choice of video format for YouTube: H.264, VP9, AV1 or the largest picture, up to 2160p
- Added more YouTube settings: speed limit, sign-in from a browser, IPv4 only and proxy
- Added moving, repeating and leaving out slides of a song for one service, and a way back to the library's words
- Added a warning when somebody else has changed the same song's words meanwhile: load the new words, or save anyway and keep both changes
- Changed the buttons under Preview and Live: Edit Song and Edit Slide are gone; songs are edited in the library
- Changed the service's two bars to one without a title, with a star when it isn't saved: file actions are in the File menu, notes and themes of items in the right-click menu, undo and redo are Ctrl+U and Ctrl+Shift+U
- Added icons to the right-click menus, with shorter names and the automatic slides in a submenu
- Changed the titles of windows to a few words, with explanations behind an info button
- Changed Preview's buttons to only the previous and the next slide, as in OpenLP
- Changed the slides that change by themselves to one button; the seconds show only while it is on
- Changed Classic's Show, Black, Theme and Desktop buttons to the same order as in the Show layout
- Changed the card size to one button that goes through small, medium and large
- Changed the default Bible translation to always name one: "Automatic" is gone
- Fixed the last song's words or picture showing for a moment after Black, another song and Show, also when Black came in the middle of a transition
- Fixed Undo, the way back after an interruption, and the screen itself moving to another verse when a song's verses change places
- Fixed slide transitions going the wrong way or ending late when stepping back and forth quickly
- Fixed the direction of a transition for Bible verses before the first, slides that start over, and songs from the library
- Fixed "Fade out then in" hiding the old words almost at once
- Fixed a theme picture that can't be loaded turning the background black instead of the theme's colour
- Fixed bracketed words such as `[Chorus]` and `[Amen]` missing from the screen, and more kinds of chords showing on it
- Changed moving service items on the phone: only after Edit, and only once the finger has moved a little
- Fixed the phone's list getting stuck or scrolling without end while an item was dragged
- Fixed Undo waiting up to 10 seconds with a song whose first audio track can't be played
- Fixed music started by hand stopping at the next song after an Undo
- Fixed the web page in Preview starting again at the top when it was zoomed while something else changed
- Improved memory use: a web page that is on the screen is no longer kept open in Preview too when nobody uses it there; Resume Preview brings it back
- Improved the pictures prepared ahead: also those from earlier versions and re-imported themes, at most 500 MB of them
- Fixed another item getting selected in the service after pressing Undo twice quickly
- Fixed Undo bringing back an old web address, theme name or Bible layout
- Fixed the wrong service item going live, moving or being removed when a phone or another console had just changed the order
- Fixed the selected service item changing when somebody else moves or removes items
- Fixed notes and themes going to another item when the service was reordered while their window was open
- Added "Save & Show" on the save button when saving changes what is on the screen
- Fixed old words or a second footer showing on transparent and coloured outputs after Black or Clear in the middle of a transition
- Changed Classic's Theme and Desktop buttons to amber while they are on, as in the Show layout
- Fixed the phone removing another item than the one tapped right after an item was dragged
- Fixed a double click on a slide under a service item showing the item's first slide on the way
- Fixed a clicker's keys changing a drop-down list that was used last instead of the slide
- Fixed the phone's drag hanging on when its list changed or the page was left
- Fixed a picture that can't be loaded being asked for again and again
- Fixed YouTube downloads naming the wrong reason when a video has no sound or no file to download
- Fixed the program no longer answering when Previous Slide was pressed just after items were removed from the service on another device
- Fixed overlays, alerts and the logo staying visible under Black and Desktop on a transparent output
- Fixed text and pictures placed on a slide changing at once while the words fade: they now fade too
- Fixed a song's audio stopping when its first file can't be played: the next one is heard
- Fixed nothing happening when a theme that can't be read is opened for editing: the reason is shown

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
