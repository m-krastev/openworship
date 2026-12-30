# OpenWorship Design System

<!-- impeccable:design-schema 1 -->

## Surface & Mode

- **Mode:** Operate (dim-room broadcast & worship console).
- **Primary surfaces:** `/control` (operator console), `/stage` & `/chords` (stage monitor), `/remote` (phone remote), settings and modal editors. *(The public download page `site/index.html` is a separate Persuade surface with its own brief in `.impeccable/surfaces/site-index-html.md`.)*
- **Hardware floor:** ThinkPad X200s (Core 2 Duo, 4 GB RAM, Intel GMA 4500MHD, 1280×800 TN panel viewed off-axis, Windows 10).
- **Language:** Bulgarian first (labels run ~30% longer than English and set layout widths); English second.
- **Names:** a new label uses OpenLP's current English term when OpenLP has the same thing (look it up in its source or `resources/i18n`), so people who come from it find their way, unless ours is clearly plainer ("Next Service Item", "Set as Default Theme"). OpenLP's Bulgarian is followed case by case: it has gaps and mistakes. One thing has one name everywhere, on the phone and in the tray too. Commands say what to do ("Изтрий"); window titles name the action ("Импортиране на Библия"). American spelling in English, but "favourite", as in OpenLP.

## Visual World

A calm, dark-room broadcast desk where the live slide is the unmistakable focal point and the chrome recedes.

- **No decoration:** zero `backdrop-filter: blur`, zero colored glows, zero gradients in the chrome, zero web fonts to download.
- **Tally-red discipline:** `--live` (`#ef4444`) is reserved strictly for "currently on the projector" (live slide outline, live service row, dot by "Live"), on the phone too, and for destructive actions. Black, Theme and Desktop turn it amber. The normal state, "Show", has no colour.
- **No one-sided accent bars on rounded boxes:** use full borders, subtle tints, and leading tally dots or chips instead.
- **No layout shift on state change:** selecting or going live never changes font weight (no bolding lyrics on active rows).
- **The words on the screen are the lyrics':** the chrome is icons first, each with a `title`, so that the songs stay the text one reads: the library's tabs, the song bar, Classic's toolbars. Words where there is room and hurry: Show's Show / Black / Theme / Desktop and Go Live, and which panel is Preview and which is Live. Go Live is the one filled blue button of Preview in both layouts.
- **Lists are read across:** every second row has `--row-alt`, the only stripe there is (songs, service, slides, verses, media, tables in dialogs). Hairlines only between rows of several lines. Never filled bars as panel headers: a panel is an outline, its header is told apart by one hairline.
- **A section is found by its colour:** the cards in Show have a 4 px strip under the picture in the colour of the verse, chorus or bridge, as well as the chip: one looks for the chorus, not for "C1". It is not a state: what is live is marked by the red outline alone.
- **Each panel says its name first**, small and grey, then what is in it: `Preview · Amazing Grace`, `● Live · …`.
- **Quiet when all is well:** nothing says "connected" or "saved". Without a connection the menu bar's end has an amber broken link, and only then.
- **Columns are the operator's:** in both layouts the gap between two columns is a bar to drag (`ColumnBar.svelte`; arrow keys, a double click for the usual width), remembered per device. The narrowest widths are in the grid (`classicColumns` in `lib/showLayout.js`, `ShowWorkspace.svelte`), so that no toolbar is ever cut: a toolbar with a new button may need them larger (`e2e/columns.spec.js`).
- **Not twice:** what the menu bar has gets no button too. The right-click menu may repeat a button that is needed in the middle of a service (the song bar: new, edit, delete, preview, Go Live, Add to Service).

## Tokens (`web/src/lib/tokens.css`)

### Colour

| Token | Value | Role |
|---|---|---|
| `--bg` | `#111113` | App canvas and 8 px gaps between regions |
| `--surface-1` | `#18181b` | Primary regions (Service, Library, Slides, Output) |
| `--surface-2` | `#212125` | Inputs, raised secondary buttons, hovered rows |
| `--surface-3` | `#2a2a30` | Pressed buttons, neutral active controls |
| `--line` | `#2c2c32` | 1 px hairlines between rows, dividers, control borders |
| `--line-strong` | `#3f3f48` | Input/button borders visible on off-axis TN panels |
| `--text-1` | `#ececee` | Primary text, song lyrics, titles |
| `--text-2` | `#a1a1aa` | Secondary text: authors, first lines, labels (≥ 4.5:1 on `--surface-1`) |
| `--text-3` | `#7b7b86` | Placeholders, disabled text, slide numbers (non-essential metadata) |
| `--accent` | `#4f8cff` | Keyboard focus ring, selection outline, single primary button per region |
| `--accent-hover` | `#639bff` | Primary button hover |
| `--accent-tint` | `rgba(79, 140, 255, 0.14)` | Selected row / preview tint |
| `--live` | `#ef4444` | On the projector (tally red) |
| `--live-tint` | `rgba(239, 68, 68, 0.13)` | Live row / live thumbnail wash |
| `--warn` | `#f59e0b` | Non-normal output (Black / Theme only / Desktop) and team notes |
| `--warn-tint` | `rgba(245, 158, 11, 0.14)` | Warning banner / active blank button wash |
| `--ok` | `#22c55e` | Done; the phone's connection |
| `--ok-tint` | `rgba(34, 197, 94, 0.14)` | Positive confirmation wash |

### Song Section Tints

Used as a `16%` tint fill behind section chips (`V1`, `C1`, `B1`, `P1`) with full-colour text:

- `--sec-verse`: `#6b9bff` (`--sec-verse-tint`: `rgba(107, 155, 255, 0.16)`)
- `--sec-chorus`: `#f0a83c` (`--sec-chorus-tint`: `rgba(240, 168, 60, 0.16)`)
- `--sec-bridge`: `#b18cff` (`--sec-bridge-tint`: `rgba(177, 140, 255, 0.16)`)
- `--sec-pre`: `#3cc6b4` (`--sec-pre-tint`: `rgba(60, 198, 180, 0.16)`)
- `--sec-other`: `#a1a1aa` (`--sec-other-tint`: `rgba(161, 161, 170, 0.16)`)

### Interaction

Laid over whatever surface is under them, so that a state looks the same everywhere: `--row-alt` (white 3.5%, every second row), `--hover` (white 7%), `--pressed` (white 12%), `--disabled` (opacity 0.45), `--scrim` (behind dialogs). Words in a state's colour: `--live-text`, `--warn-text`, `--ok-text`, never the pure hue. On a filled accent: `--on-accent`.

### Typography

- **Family:** `system-ui, -apple-system, "Segoe UI", sans-serif` with `font-feature-settings: "locl" 0` (keeps standard Cyrillic shapes matching Windows/OpenLP).
- **Four sizes**, every line height on the 4 px grid (never fluid `clamp()`):

| Token | Size / line | For |
|---|---|---|
| `--text-xs` | 12 / 16 | Panel names, chips, keycaps, slide numbers, words under an icon |
| `--text-md` | 14 / 20 | Everything else: lists, buttons, fields, menus, slides in lists |
| `--text-lg` | 16 / 24 | Lyrics being written or read: the song editor, large-text cards, the phone |
| `--text-xl` | 20 / 28 | Dialog titles |

  `--text-2xl` (24 / 32) is the phone's, for a clock.
- **Two weights:** 400 to read, 600 for a name, a title and what must be found fast. Not 500: Segoe UI has none, so Windows draws it as 400. Sentence case, never capitals.
- **Chosen by the operator:** Settings > General takes a text size from 10 to 24 px (that of `--text-md`; the others follow by `--ui-scale`) and any font of the computer (`--font-ui`), per browser and in the console only (`lib/uiText.js`). So use the tokens, never a size in px, and leave room: `e2e/ui-text.spec.js` looks for cut-off text at 1280x800.
- **Numerals:** `font-variant-numeric: tabular-nums` on slide counts, timers, clocks, and shortcuts.

### Icons

Material Design Icons, outline, one colour (`currentColor`), at **16** (in a row or a button), **20** (alone, or over a word), **24** (the phone) or 32 (an empty list). Filled only when something is on (a starred song). One picture has one meaning:

| Icon | Means | Not |
|---|---|---|
| Monitor | Go Live | "Show" (that is a projector screen) |
| Eye | Preview | |
| Magnifying glass | Search | Preview |
| Projector screen / crossed out | Show / Black | |
| List with an arrow | Add to Service | |
| Chevron up / down | Previous / next slide, in both layouts | Moving an item (arrow up / down) |
| Note, book, text box, film… | The kind of an item (`lib/kindIcon.js`): the same in the service, Show and the phone | Coloured dots |

### Spacing, Shape, Elevation, Motion

- **Spacing:** 4, 8, 12, 16, 24, 32, 48 (`--sp-1 -2 -3 -4 -6 -8 -12`) and nothing in between. 4 inside a control, 8 between controls and between panels, 12 at the side of a row, 16 inside a dialog, 24 between groups.
- **Heights:** 24 (`--h-xs`, small controls), 32 (`--h-sm`, controls), 40 (`--h-md`, headers and toolbars, so that they line up across the panels), 44 (`--h-lg`, under a finger). A one-line row is its text and 8. Around text they are `min-height`: a larger text makes the control grow instead of cutting it.
- **Radii:** 4 (`--r-sm`, controls and marks), 8 (`--r-md`, panels, menus, the phone's cards), 12 (`--r-lg`, dialogs), round (`--r-full`, switches and dots).
- **Shadow:** `--shadow-overlay`, **only** on what floats: menus, popovers, dialogs, toasts.
- **Checked:** `web/src/lib/designSystem.test.js` fails on a spacing, text size, weight, corner, colour or icon size that isn't from here. What is drawn as a slide (the projector, OBS, the stage page) is outside of it.
- **Motion:** `--t-fast: 140ms cubic-bezier(0.2, 0.8, 0.2, 1)` for hover/state transitions. Zero motion on slide transitions inside the console. Disabled under `prefers-reduced-motion: reduce`.

## State Language

| State | Visual treatment |
|---|---|
| Hover / pressed | `--hover` / `--pressed` over the surface |
| Focus (keyboard) | `2px solid var(--accent)`, `2px` offset |
| Selected / Preview | `--accent-tint` + a 1 px `--accent` outline, on all sides |
| **Live (on projector)** | `--live-tint` + a `--live` outline, on all sides; in Show also the "On screen" chip by the item. Font weight stays the same. |
| Output black / theme / desktop | The same marks in `--warn`, and the button that did it |
| Disabled | `opacity: var(--disabled)`, `cursor: not-allowed` |

## Controls & Escape Hatches (Progressive Disclosure)

Keep the default path 1-click and uncluttered without locking operators into a closed black box when real-world conditions vary:

- **The rule for everything new:** *"Every advanced feature must earn its place without making the basic Sunday workflow harder."*
- **Three layers for every feature:**
  1. **Sane zero-config default** — works immediately with no setup.
  2. **Per-action choices right where you act** — put the 1–2 choices that vary per item directly on the action instead of burying them in Settings (e.g., Video vs. Audio-only and quality override when downloading from YouTube; Zoom % and Live Reload for a web page).
  3. **Local-only Advanced / Extra options in Settings** — whenever OpenWorship wraps an external tool (`yt-dlp`, `mpv`, browsers) or hardware behaviour, expose its real knobs cleanly rather than hiding them in environment variables or hardcoded constants (e.g., `mpv` hardware decoding and extra flags, `yt-dlp` default quality and allowlisted flags, separate volume and fade defaults for background music vs. video).
- **Safe escape hatches:** free-form CLI option fields use an explicit allowlist of safe flags, validate on save with plain feedback naming any refused option, stay local-only (`local_only`) and out of LAN snapshots and logs, and are flagged in failure messages whenever non-empty. They never stop a service: a program that will not start with them is started without them, and the console says so.
- **Saving that the hall sees says so:** where saving changes what is on the screen now, the button is "Save & Show" (`save_show`); under Black it is "Save" again.
- **Words are written in one way:** a slide's words can have OpenLP's `{tags}` and nothing else; fonts, sizes and places belong to the theme. `FormatBar.svelte` is the only place with buttons for them, and it stands over the fields it works on.
- **Two views of the same thing never change it by looking:** the song editor's Verses and Text views edit the same verses. Text that nobody touched is saved as it was, down to its line breaks (`lib/songText.js`).
- **A slide looks the same everywhere:** the projector, the cards and the printed page take the text box from `lib/slideText.js`. "Large Text on Cards" is the one exception, and it is chosen.
- **An item, never its place:** the service can change on a phone while a menu or a dialog is open. Menus, dialogs and requests keep the item's id and look its row up when they act.

## Where the console's code lives

- `web/src/views/Control.svelte`: the frame. It makes the state and places the panels and dialogs.
- `web/src/lib/console/`: the state, one store per subject (`server` is the live snapshot; `songs`, `bibles`, `serviceList`, `dialogs`, `keys` and so on). A store reaches the others through `this.app`.
- `web/src/components/console/`: one file per panel, tab or dialog. Each gets its stores with `const { t, server, songs } = useConsole();`.
- `web/src/components/console/console.css`: the look the panels share. A component takes it in with `@import './console.css'` at the top of its `<style>`; the rules stay scoped to it and unused ones are left out (`web/svelte.config.js`). Rules for one component only go in that component.

## Shared Primitives (`web/src/lib/ui/`)

Built with Svelte 5 runes and native elements: no component library and no Tailwind. `bits-ui` was tried and removed: it added about 160 kB to the console, and its menu takes Page Up / Page Down, the keys a presentation clicker sends.

| Component | Backed by | Purpose |
|---|---|---|
| `Button.svelte` | Native `<button>` | 4 variants (`primary`, `secondary`, `ghost`, `danger`), 3 sizes (`sm`/`md`/`lg`), optional leading `Icon`, optional `Keycap`, loading/disabled states |
| `Keycap.svelte` | Native `<kbd>` | Consistent `12px` tabular shortcut badge (`↵`, `.`, `D`, `1`, `C`) |
| `Chip.svelte` | Native `<span>` | Section tags (`verse`, `chorus`, `bridge`, `pre`, `other`) and status chips (`live`, `next`, `warn`, `ok`, `neutral`) with optional tally dot |
| `Field.svelte` | Native `<input>` / `<select>` | Standardised text/search/select input with label, hint, error state, leading icon, and trailing slot |
| `Switch.svelte` | Native `<button role="switch">` | Toggle switch with label and optional description |
| `Segmented.svelte` | Native `<button>`s | 2–4 word-labelled choices (never single letters); used for library filters. Doesn't take the arrow keys, so they keep moving the slides |
| `FormatBar.svelte` | `Button`s + `Menu.svelte` | Formatting buttons over the text fields put inside it (bold, italic, underline, super- and subscript, colours and the operator's own tags, clear; `split` adds a slide split). Works on the field that had the cursor last, keeps its selection and the browser's own Ctrl+Z. Ctrl+B/I/U work only in those fields and never reach the console's keys |
| `Dialog.svelte` | Native `<div>` + `layer.js` | Modal with title and ×, body and footer. The title says one thing in a few words ("Edit Slide"); which song or slide it is about is the body's first line (`.dialog-subject`). Tab stays inside, Escape closes only the newest dialog, a click outside closes it only with `closeOnOutsideClick` |
| `Ask.svelte` | `Dialog.svelte` + `lib/ask.js` | Every yes/no question: `await ask(text, t('delete_song'))`, never the browser's `confirm()`. The button says what it does ("Delete song", not "OK"); a deletion is `danger` and the focus starts on "Cancel" |
| `Menu.svelte` | Native `<div role="menu">` | Action menu beside a button (`⋯`) or at the mouse (right-click), always drawn whole on screen. Filled with `MenuItem` (icon, keycap, tick, destructive) and `SubMenu`. In right-click menus every entry has the icon that its toolbar button has, and two or three words at most: a verb and what it acts on. Choices that belong together go in a `SubMenu`. Takes the arrow keys only while the focus is in it |
| `InfoButton.svelte` | `Popover.svelte` | An ⓘ with an explanation. In a dialog: `info={t('…')} infoLabel={t('info')}`; it stands beside the title. Warnings, errors and what to do next stay in sight |
| `Popover.svelte` | `Menu.svelte` | Non-blocking panel beside its button (e.g. per-item `Тема ▾` picker) |
| `EmptyState.svelte` | Native `<div>` | Plain-language single sentence + recovery action slot (never raw file paths) |
| `Toast.svelte` | Native `<div>` | Non-blocking bottom-center status/undo banner (`role="status"`) |

**Settings save themselves:** a switch, a choice or a finished field (Enter, or leaving it) is saved at once, and only that field is sent (`PATCH /api/settings`), so two consoles don't undo each other. There is no OK/Apply; a failed save is said in the footer. Section headings are sentence case. Hints say only what the label can't, in one short line; each address is listed in one place (Settings > Outputs; the phone remote with its QR code in Network access).

Import from `web/src/lib/ui/index.js`. Overlays are drawn where they are used, not moved to `document.body`, and carry `data-ow-overlay="true"` so global console shortcuts can tell that a dialog or menu is open.
