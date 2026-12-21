# Round 4, agent 6: extras (footer alignment, favourites, team notes, even line wrapping)

Branch: `worktree-agent-a0d616d6b12c5cdaa`, based on `round4` (8dd1d69). Four feature commits,
then one commit with this report and the check script. Nothing was pushed.

| Commit | Feature |
| --- | --- |
| eec150f | Footer alignment from the theme (OpenLP 3.1 `display_*_align_footer`) |
| d800697 | Song favourites (star, filter, phones) |
| 439ecd3 | Team notes on slides (console, /stage, never the projector) |
| b631890 | Even out wrapped lines (`text-wrap: balance`), off by default |

**Nothing was compiled.** I didn't run cargo, `npm run build`, the server or a browser. Only
`cd web && npm test` ran: **107 tests, 107 pass** (89 before; 18 new across 5 new test files).

## 1. Footer alignment from the theme

OpenLP's encoding, checked in `~/project/openlp` (`core/lib/theme.py`, `core/display/html/display.js`):
- Horizontal: 0 left, 1 right, 2 centre, 3 justify. These are the same codes we already read for
  `display_horizontal_align`.
- Vertical: 0 top, 1 middle, 2 bottom.
- The footer box is `display:flex; flex-direction:column`, with `text-align`,
  `justify-content: flex-start|center|flex-end`, and `padding-bottom: font_main_size/8 px` when
  aligned to the bottom. OpenLP uses the main font size there too, and I copied that.
- When the fields are missing, OpenLP's `theme.json` defaults are 0/0 (left, top).

Real data (copy): 249 of 261 themes have neither field (OpenLP 3.0 themes). The other 12 have 0/0.
So almost every theme renders as before: left/top, which is what OpenLP 3.1 shows for them.

Files:
- `src/model.rs`: `OpenLpTheme.horizontal_align_footer` and `vertical_align_footer`, with
  `#[serde(default)]` so an older editor's request still parses.
- `src/db/themes.rs`:
  - reads the fields (clamped, default 0) and writes them under OpenLP's own names;
  - the existing "don't add default-valued fields to an existing theme" rule keeps OpenLP 3.0
    themes byte-clean until an alignment is actually changed;
  - new test `footer_alignment_is_read_and_round_tripped`.
- `web/src/lib/themeAlign.js` + test: code-to-CSS mapping and `footerAlignCss(theme)`.
- `web/src/components/SlideCanvas.svelte`: the footer style gets `...footerAlignCss(theme)`, and
  `.footer-box` becomes a flex column. Small local edit.
- `web/src/components/ThemeEditorModal.svelte`: two selects, "Footer horizontal align" and
  "Footer vertical align", in a row right under the main text alignment. New themes default to 0/0.
- `web/src/lib/i18n_extras.js` (new, registered in `i18n.js` like `i18n_show.js`) + test checking
  that en/bg keys match, that bg is Cyrillic, and that the strings are registered.

## 2. Song favourites

Data: `<Data>/openworship_favourites.json`, keyed by `songs.id`. Nothing is added to songs.sqlite.
```json
{ "version": 1, "songs": { "336": { "added": "2026-12-21 10:15:00" } } }
```

Storage and server:
- **Shared sidecar helper** `src/db/sidecar.rs`, used by favourites and notes:
  - writes a temp file, fsyncs it, renames it over the old one (retries briefly for Windows
    scanners), then fsyncs the directory on Unix;
  - an unparsable file is kept aside as `*.unreadable-<time>`;
  - a file that exists but can't be read right now is never overwritten: saving errors and it
    retries reading. This is the same policy as `pco_links.rs`.
  - Tests included.
- **Pruning:** at `Database::open`, favourites of songs that no longer exist are dropped, using
  `songs.song_briefs`. Nothing is pruned when the library index is empty or unreadable, so a
  missing songs.sqlite doesn't wipe stars.
  - `DELETE /api/songs/{id}` also drops the star.
- **Routes** (`src/api_extras.rs`, merged in `api.rs`):
  - `GET /api/favourites` returns `{song_ids}`.
  - `PUT /api/favourites/{id}` takes `{favourite: bool}`. It returns 404 when starring a song that
    isn't in the library.
  - These need no special auth code. The global guard (`auth_api::guard`) already lets only
    loopback and logged-in devices make changes, and `/api/*` isn't on the viewer allow-list.
    The tests show a logged-out phone gets 401, and a logged-in phone and the local console get 200.
- **Snapshot:** `AppSnapshot.favourite_songs: Vec<i64>`, so the console and phones update live.
  A change calls `broadcast_now()`.
- **Backups:** `openworship_favourites.json` is added to `SONG_FILES` (backup and restore
  classification). It is reloaded after a restore of Songs.
  - The backup help strings in `i18n_backups.js` now mention favourites and team notes.

UI:
- **Console Songs tab** (`Control.svelte`):
  - a star at the left of each row: filled amber for favourites; for other songs a faint outline
    appears on hover or selection. Clicking it toggles.
  - "Add to favourites" / "Remove from favourites" in the song context menu, after "Add to
    service".
  - a star toggle next to the search box, "Show only favourite songs", remembered in
    localStorage, with an empty-state hint.
  - Enter, the arrow keys and the selection-pruning effect now work on the filtered list.
- **/remote** (`Remote.svelte`):
  - a star button on each song row and a filter toggle next to the search;
  - with the filter on, it searches with limit 10000 so no favourite is cut off.
- **Decision: favourites are marked, not moved first.** Enter sends the *first* result, and an
  operator who types "79" or a title expects that song on top, not a favourite that only half
  matches. Reordering would change what Enter sends live. The filter covers "just my favourites".

## 3. Team notes on slides

Data: `<Data>/openworship_slide_notes.json`
```json
{ "version": 1,
  "songs":  { "336": { "c1": "Band repeats the chorus twice" } },
  "custom": { "5":   { "0": "Lights down" } },
  "items":  { "6f1c…": { "2": "Pastor reads this one" } } }
```

How a slide's note is keyed (`slide_notes::key_for`, mirrored in `web/src/lib/slideNotes.js`):
- a library song uses song id + lower-case `openlp_key`, so the note shows on every occurrence of
  that verse in every arrangement and service;
- a custom slide uses custom id + slide index;
- everything else uses the service item id + slide index. That covers Bible passages, pictures,
  presentations, media, and songs/custom slides that came with a service file and aren't in the
  library.

Notes are cleaned to one line, at most 200 characters. An empty note removes it.

.osz (`src/osz.rs`):
- On export, each item's resolved notes go into its header under `openworship_slide_notes`
  (`{"slide index": note}`). This covers pictures/presentations too, through the
  `osz_pictures::export_item` branch.
- OpenLP's `ServiceItem.set_from_service` reads only the header keys it knows, so OpenLP opens
  the file unchanged. I checked that against `~/project/openlp/openlp/core/lib/serviceitem.py`.
  OpenLP drops the key if it re-saves the service.
- On import, notes are stored only for slides keyed by item. For library songs and custom slides,
  this library's own notes count; another church's notes don't silently land in our library.
- Media items are still not exported (unchanged), so their notes stay local.

Server:
- **Snapshot:** `AppSnapshot.team_notes: { preview: {idx: note}, live: {...}, service: [{...}, ...] }`,
  computed in `build_snapshot` from the in-memory store.
- **Route:** `PUT /api/slide-notes {where: preview|live|service, service_index?, slide_index, note}`
  returns `{note, scope}` and broadcasts. It needs the same login as any other change.
- **Pruning:**
  - At start, notes of deleted songs and custom slides are dropped. A library that can't be read
    or looks empty keeps its notes.
  - Item notes whose item is no longer in the service, Preview or Live are dropped, in
    `AppState::new`. A saved .osz has its own copy.
  - Deleting a song or custom slide here forgets its notes.
- **Backups:** `openworship_slide_notes.json` is in `SONG_FILES` and is reloaded after a Songs
  restore. Custom-slide notes are therefore restored with the Songs part, not with Custom.

UI:
- **Console:**
  - The note shows under the slide text in the Preview and Live lists (an amber pill, full thin
    border, no side accent).
  - It shows as one ellipsised line under grid cards: Preview, Live, and the Show layout's service
    and "live, not in service" grids. This uses a new `notes` prop on `SlideGrid`.
  - `SlideGrid.oncardmenu` now passes `(e, slide, index)`.
- **Context menu:** right-click on a Preview slide, which used to open Quick Edit directly, now
  opens a small menu:
  - "Quick edit this slide…" (song verses in Preview, as before);
  - "Note for the team…".
  - Live list and grid rows and Show-layout cards get the same menu with only the note entry.
  - **Merge note for the overlay/"Edit layout…" agent:** this is a new `ctxMenu.kind === 'slide'`
    block just before `{:else if ctxMenu.kind === 'theme'}` in `Control.svelte`. Add "Edit
    layout…" as another button in that block. The handlers are `previewSlideMenu(e, sl, idx)`
    and `liveSlideMenu(e, sl, idx)`.
- **Note dialog:** an inline modal like the service-note one. Enter saves, Escape cancels; both
  are stopped so the console's Escape shortcut (Show Desktop) doesn't fire. It has a Remove
  button, and a line saying how far the note reaches: this verse in every arrangement, this
  custom slide, or this service item only.
- **/stage:** the note shows under the current slide. In the chord sheet it shows in each block
  (or repeat row) that has one.
- **/display and /obs:** `SlideCanvas` never draws notes.
  - The snapshot sent to those sockets still contains `team_notes` (everyone gets the same
    snapshot). /stage is a viewer page that must show them anyway, so I didn't add per-role
    filtering.

## 4. Even out wrapped lines

- **Setting:** `AppSettings.balance_lines` (serde default `false`; placed after
  `slide_transitions` to keep it away from the other agents' new settings fields). It has a
  checkbox and hint under Settings > General > Display text (`SettingsDialog.svelte`).
- **Rendering:** `SlideCanvas` gets a `balanceLines` prop, passed from `Display.svelte` and from
  the console's Preview/Live monitors (`Control.svelte`).
  - When it's on, `web/src/lib/balancedLines.js` renders each written line (`\n` or `{br}`) as its
    own `<div class="ow-line">`, and CSS gives `.main-text.balanced .ow-line` `text-wrap: balance`.
  - Why per line: Chromium balances a whole block of at most a few lines. A slide of 4 lines that
    each wrap would be over that limit, and `<br>` handling inside one block is
    engine-dependent. One block per line balances every line on its own and keeps explicit
    breaks exactly where they are.
  - Formatting tags that span a break (`{y}…\n…{/y}`) are closed at the line end and reopened on
    the next line, then rendered through the existing `renderOpenLpTags` (sanitizing unchanged).
  - Empty lines keep their height, and a trailing break adds no line. Tests cover nesting,
    `{bl}` vs `{b}`, custom tags, stray end tags and escaping.
  - When it's off, the old HTML path is used, unchanged.
- **Support:** `text-wrap: balance` shipped in Chromium 114 (mid-2023). Edge on Windows 10 is
  evergreen Chromium (currently far past 114), so it works on the church PC. Older engines ignore
  the property and wrap as before.
- **Bible pagination is unaffected:** balancing keeps the same number of lines, it only evens
  their widths.

## Tests added
- **JS (run, all pass):** `themeAlign.test.js`, `i18n_extras.test.js`, `favourites.test.js`,
  `slideNotes.test.js`, `balancedLines.test.js`.
- **Rust (written, not run):**
  - `db/themes.rs::footer_alignment_is_read_and_round_tripped`
  - `db/sidecar.rs` (3 tests)
  - `db/favourites.rs` (3)
  - `db/slide_notes.rs` (5)
  - `model.rs::even_line_wrapping_is_off_by_default_and_saved`
  - `backup/tests.rs::openworship_song_sidecars_are_backed_up_with_the_songs`
  - new `src/extras_tests.rs` (registered `#[cfg(test)]` in `main.rs`). These are HTTP tests:
    - favourites with a password / logged-in phone / loopback;
    - pruning at start;
    - notes following the verse;
    - custom-slide notes;
    - notes in the .osz round trip.

## Headless check (not run)
`scripts/extras/check.mjs` uses Playwright from the scratchpad and headless Chrome, against a
server on port 4505 with a **data copy**. It checks:
- the footer's computed alignment on /display;
- the star, the filter and unstarring from the context menu;
- a note set from the Preview context menu, landing on every slide of that verse, visible in the
  console and on /stage, absent from /display and /obs;
- `text-wrap: balance` on /display and in the console monitors when the setting is on, and the
  old markup when it is off;
- no page errors.

Screenshots go to the second argument's folder. A copy is in `outputs/2026-12-21_round4/evidence/extras/`.

## Unverified (nothing was compiled or run)
1. **Rust compiles at all.** New modules: `db/sidecar.rs`, `db/favourites.rs`,
   `db/slide_notes.rs`, `api_extras.rs`, `extras_tests.rs`; edits in `model.rs`, `state.rs`,
   `api.rs`, `osz.rs`, `db/mod.rs`, `db/themes.rs`, `backup/*`. Places that seemed most likely to
   fail when I wrote them:
   - partial moves out of `snap` in `api_extras::set_slide_note`'s match;
   - closure type inference for `favourites.prune(songs.count(), |ids| …)`;
   - `HashSet` `.into()` from arrays in the `slide_notes` tests;
   - `#[cfg(unix)]` on an `if let` statement inside a closure in `sidecar::save_atomic`.
2. **All Rust tests.**
   - `extras_tests.rs` assumes the minimal songs.sqlite schema from `lan_guard_tests`, and assumes
     song 336 with verse order `"v1 c1 v2 c1"` builds slides with keys `v1,c1,v2,c1`.
   - It assumes `/api/auth/login` works without a User-Agent header.
   - The osz test assumes a custom item with `source_id = None` and an unknown title imports as a
     text item.
   - The `slide_notes` unit tests build `Slide`/`ServiceItem` literals. If another agent adds
     fields to those structs, these tests need the new fields.
3. **Svelte compiles.** I re-read every edit and checked the block counts: `{#if}`/`{#each}`/
   `{#snippet}`/`{#key}` balance in Control, Remote, Stage, SlideGrid, SlideCanvas and
   ThemeEditorModal, with no duplicate declarations. Still, these are unbuilt:
   - the `svelte-ignore` comments;
   - the nested `<span onclick>` star inside the row `<button>`;
   - `autofocus` on the note input.
4. **Runtime behaviour.** Not checked:
   - the star's hover/visibility CSS;
   - the context menu now opening on every Preview right-click (before, only song verses opened
     Quick Edit and other slides got the browser menu);
   - stopping Enter/Escape propagation in the note dialog against the console's window keydown
     handler;
   - card heights with a note line in the Show layout (its block-height estimate doesn't include
     notes).
5. **Visual check of the footer** on real themes with 3.1 alignments, compared with OpenLP side
   by side.
6. **`text-wrap: balance` on the target ThinkPad's Edge,** and the cost of the per-line divs
   there (expected negligible).
7. **That OpenLP 3.1 really opens** an OpenWorship .osz with the extra
   `openworship_slide_notes` header key, and themes saved with the footer fields. This is
   reasoned from OpenLP's source, not tried.

## Not done / follow-ups
- Phones (/remote) show stars but not team notes. Notes are only edited from the console.
- No per-role stripping of `team_notes` from the snapshot that /display and /obs receive.
- `font_footer_wrap` (OpenLP 3.1 `white-space: nowrap` unless set) is still ignored; I kept this
  change to alignment only.
