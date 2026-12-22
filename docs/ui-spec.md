# OpenWorship UI redesign spec

Status: draft for review (2026-12-22). Nothing here is built yet.

Covers the operator console (`/control`), the stage monitor (`/stage`), the phone remote (`/remote`), the projector's default look (`/display`), and settings. Behaviour stays as it is unless a line below says otherwise. OpenLP data is not touched by any of this.

Screenshots of the current UI are in `docs/ui-spec/current/`. They were taken at 1280x800, the church laptop's screen, with public-domain hymns and the 1940 Bible.

---

## 1. Who it is for

- **The operator:** a volunteer, often not technical, in a dim room. They are on the church's old laptop (ThinkPad X200s, 1280x800, Windows 10) and watch the band more than the screen.
- **During a service** they do three things, over and over:
  1. Next slide.
  2. Jump to a part of the song.
  3. Go to the next item.

  Everything else is preparation done before the service.
- **The language** is Bulgarian first, and every screen must also be complete in English.

The design must make the three service actions impossible to miss. It must push preparation out of the way while the service runs.

## 2. What is wrong now

Measured on `/control` at 1280x800 (Classic layout):

| Problem | Evidence |
|---|---|
| Chrome drowns the content | 81 controls on screen, **49 of them icon-only, 45 smaller than 32 px**. Library, Preview, Live and Service each have a toolbar of 7–9 grey icons with no labels. |
| No hierarchy | Four equal bordered columns. Live, the only thing that matters during a service, gets the same weight as Themes. |
| Five different "selected" looks | Library selected row is a grey fill. Preview selected row is a dark blue fill with a blue bar. Live selected row is a **solid saturated blue with bold text**, which also reflows the lines. The live service item is a dark red fill. The Show grid uses a blue outline plus a red dot. |
| Panels that are useless during a service take prime space | **Теми (0)** with "Няма теми в Data/themes/." and **Надписи** are always visible in the right column. |
| No type scale | 12 different text sizes between 11.5 and 14 px on one screen (13.12, 13.44, 13.6, 13.76, 14.08 …). Panel titles, list text and labels all look alike. |
| Cut-off and cryptic labels | The library scope select shows "Цялата песе" and the search box "Цялата пе". Bible "Превод" shows "Библия, ревизирано о". Show's size switch is the letters **М С Г**. "8s" sits in the Live toolbar with no label. |
| Inconsistent output controls | Show and Remote have labelled buttons (Покажи / Черно / Тема / Плот). Classic has the same four as unlabelled 16 px icons. |
| Thumbnails don't look like the screen | Show's slide grid draws black boxes with tiny white text, not the theme the projector uses. |
| Small bugs | Double-clicking a library song selects the text of the Preview header. Long author names are clipped without an ellipsis. |
| Developer wording | "Data/themes/", "OBS и Planning Center", the 8s loop select, unexplained coloured dots for item types in the service list. |

The stage monitor and the phone remote are in better shape. The remote is the best screen in the app today, and §6 keeps its structure.

## 3. Principles

1. **Live is the hero.** On every console layout, the slide on the projector and what comes next are the largest, clearest things on screen.
2. **Words before icons.** An action the operator needs during a service has a visible text label. Icon-only buttons are allowed only for universally known actions (×, search, ⋯), and each has a tooltip and an `aria-label`.
3. **One state language.** Hover, selected, preview, live and next look the same in every list, grid and page (§4.4).
4. **Preparation hides during the service.** Themes, overlays, loop timing and maintenance tools live in menus, popovers and collapsed sections, not in permanent panels.
5. **Calm in a dark room.** Dark neutral surfaces, one accent, red reserved for "on the projector". No glow, no blur, no gradients in the chrome. That also suits the X200s's weak GPU.
6. **Nothing is cut off in Bulgarian at 1280x800.** Bulgarian labels run about 30% longer than English, so the Bulgarian strings set the layout widths.

## 4. Visual system

Implemented as CSS custom properties in one file (`web/src/lib/tokens.css`), and used by every page: console, stage, remote, settings, editors.

### 4.1 Colour

| Token | Value | Use |
|---|---|---|
| `--bg` | `#111113` | App background, the gaps between regions |
| `--surface-1` | `#18181b` | Regions (service, library, slides, output) |
| `--surface-2` | `#212125` | Inputs, hovered rows, raised buttons |
| `--surface-3` | `#2a2a30` | Pressed buttons, the selected neutral row |
| `--line` | `#2c2c32` | 1 px hairlines between rows and regions |
| `--text-1` | `#ececee` | Primary text, lyrics |
| `--text-2` | `#a1a1aa` | Secondary text: authors, first lines, counts (≥ 4.5:1 on surface-1) |
| `--text-3` | `#71717a` | Placeholders, disabled, slide numbers (never essential info) |
| `--accent` | `#4f8cff` | Focus ring, preview/selection outline, the one primary button per region |
| `--accent-tint` | `rgba(79,140,255,.14)` | Selected row background |
| `--live` | `#ef4444` | On the projector: the live bar, live outline, live dot, the "НА ЕКРАНА" chip |
| `--live-tint` | `rgba(239,68,68,.12)` | Live row background |
| `--warn` | `#f59e0b` | The projector is black or showing only the theme or desktop (output not normal) |
| `--ok` | `#22c55e` | Connected (server, stage, phones) |

Section colours stay, toned down so they don't fight the live red. Each is used as a 16% tint fill behind a label, with the label in the full colour:

| Section | Colour |
|---|---|
| Verse (V) | `#6b9bff` |
| Chorus (C) | `#f0a83c` |
| Bridge (B) | `#b18cff` |
| Pre-chorus (P) | `#3cc6b4` |
| Intro, ending, other | `#a1a1aa` |

Bans: solid saturated fills on rows, coloured shadows and glows, gradients in the chrome, and colour as the only signal (every state also has a shape or label).

### 4.2 Type

- **Font:** `system-ui, "Segoe UI", sans-serif`. That is Segoe UI on the church laptop, with nothing to download.
- **One fixed px scale** replaces the twelve sizes in use today:

| Step | Size / line height | Weight | Use |
|---|---|---|---|
| xs | 12 / 16 | 500 | Keycaps, slide numbers, chips |
| sm | 13 / 18 | 400 | Secondary text, toolbar labels, menus |
| md | 14 / 20 | 400 | Default UI text, list titles |
| lyric | 15 / 21 | 400 | Lyrics in slide lists (never bold for state) |
| lg | 16 / 22 | 600 | Region titles ("Служба", the item title) |
| xl | 20 / 26 | 600 | Dialog titles |

- Region titles are sentence case at the lg step, never uppercase. Uppercase is allowed only for the xs chips ("НА ЕКРАНА", "СЛЕДВА").
- Numbers use `font-variant-numeric: tabular-nums`.

### 4.3 Space, shape, depth

- **Spacing:** steps of 4, 8, 12, 16, 24 and 32 px only.
- **Row heights:** 32 px compact (service list), 40 px default (library results, buttons), 44 px minimum on touch pages.
- **Radius:** 6 px for controls, 8 px for thumbnails and popovers, 12 px for dialogs.
- **Regions** have no borders and no boxes inside boxes. They sit on `--bg` with an 8 px gap, have a `--surface-1` fill, and a 40 px title row.
- **Shadow:** only menus, popovers and dialogs get one, `0 8px 24px rgba(0,0,0,.5)`.
- **Motion:** 120–160 ms ease-out for hover and state changes, and no motion at all for slide changes in the console. Respect `prefers-reduced-motion`.

### 4.4 State language (the same everywhere)

| State | Treatment |
|---|---|
| Hover | `--surface-2` background |
| Keyboard focus | 2 px `--accent` outline, 2 px offset |
| Selected (in a list or the library) | `--accent-tint` background, 2 px `--accent` bar on the left |
| In Preview | Same as selected, plus a "ПРЕГЛЕД" xs chip in Classic only |
| **Live** (row, slide, thumbnail, service item) | `--live-tint` background, 3 px `--live` bar on the left (rows) or a 2 px `--live` outline (thumbnails), and an "НА ЕКРАНА" xs chip on the service item. **Text weight does not change.** |
| Next | 1 px dashed `--text-3` outline and a "СЛЕДВА" xs chip |
| Disabled | `--text-3`, no hover, `cursor: default` |
| Output not normal (black, theme only, desktop) | The output monitor's frame and the pressed output button turn `--warn`, with the label "ЧЕРНО" / "САМО ФОН" / "ПЛОТ" over the monitor |

### 4.5 Components

- **Buttons:**
  - Four kinds:
    - primary: one per region, accent fill;
    - secondary: surface-2 fill;
    - ghost: text only, used in toolbars;
    - danger: a red outline, used only in dialogs.
  - Height 32 or 40 px. A label is required, with an optional 16 px icon before it.
- **Keycaps:** an xs label in a 1 px `--line` box, radius 4. Shown on the output buttons, the section buttons and in menus.
- **Toolbars:**
  - At most 3 visible actions, each with its label. Everything else goes in a **⋯** menu, which lists each action with its key.
  - Selection actions (delete, move, edit) are also in the row's context menu and on the keyboard, so they don't need toolbar buttons.
- **Search field:**
  - One field with the scope as a small menu inside it on the right (Цялата песен ▾).
  - The field is at least 220 px wide, and the scope never truncates: it can shorten to an icon with a tooltip.
- **Segmented control:** for 2–4 choices with words, never single letters. Show's М/С/Г becomes **Малки / Средни / Големи** or a zoom slider.
- **Chips:** section tags (V1, C1) and states (НА ЕКРАНА, СЛЕДВА), xs size, radius 4.
- **Empty state:** one sentence in plain words plus one button that fixes it. For example, "Няма теми. [Нова тема] [Внеси .otz от OpenLP]". Never a file path.
- **Ellipsis:** any text that can overflow gets `text-overflow: ellipsis` and its full value in a `title`.

## 5. The console (`/control`)

### 5.1 Default layout (replaces Show and Classic; see decision D1)

At 1280x800:

```
┌────────────────────────────────────────────────────────────────────────────────────────┐
│ Файл  Изглед  Инструменти  Настройки  Помощ        Неделна служба *     ● Проектор  ● 2 телефона │ 40
├───────────────────────┬──────────────────────────────────────────┬─────────────────────┤
│ Служба          + ⋯   │ It Is Well with My Soul   Тема ▾  Редактирай│ ┌─────────────────┐ │
│ ♪ Holy, Holy, Holy    │ ┌────────┐┌────────┐┌────────┐┌────────┐ │ │  output monitor │ │
│ ✝ Псалми 23:1-6       │ │ V1     ││ C1     ││▌V2 live││ C1 next│ │ │  16:9, 300 px   │ │
│ ♪ Amazing Grace       │ └────────┘└────────┘└────────┘└────────┘ │ └─────────────────┘ │
│▌♪ It Is Well…НА ЕКРАНА│ ┌────────┐┌────────┐                     │ Следва: C1 It is …  │
│                       │ │ V3     ││ C1     │                     │ ┌────────┬────────┐ │
│───────────────────────│ └────────┘└────────┘                     │ │Покажи ↵│Черно  .│ │
│ Добави                │                                          │ ├────────┼────────┤ │
│ [Търси песен, стих… ▾]│                                          │ │Само фон│Плот   D│ │
│ Песни Библия Слайдове │                                          │ └────────┴────────┘ │
│ Медия                 │                                          │ [ ◀ Назад ][Напред ▶]│
│ Amazing Grace         │                                          │ ▸ Надписи           │
│  Amazing grace! How…  │                                          │ ▸ Автоматично       │
│ …                     ├──────────────────────────────────────────┤                     │
│                       │ [V1 1] [C1 C] [V2 2] [V3 3]              │                     │
└───────────────────────┴──────────────────────────────────────────┴─────────────────────┘
  280 px                  flex (≈ 640 px)                            320 px
```

**Left column (280 px): the service, then what to add**
- **Служба**, on top. It takes the height it needs, up to 45%, and scrolls beyond that.
  - Rows are 32 px: a type icon (♪ song, book for Bible, slide, image, video, file) in `--text-2`, then the title, then the slide count in `--text-3` shown on hover.
  - The live item and the next item follow §4.4.
  - Reorder by drag, or Alt+↑/↓. Delete key removes an item, with an Undo toast.
  - The header has **+** (add a custom slide or file) and **⋯** (new, open, save, print, export .osz).
- **Добави**, below:
  - One search field over everything (the same as Ctrl+K), with a segmented filter: **Песни · Библия · Слайдове · Медия**.
  - Song results are two lines: the title in md, then the first line in sm `--text-2`.
  - Bible: typing a reference ("Йоан 3:16") shows the passage at once as one result. The second translation is a menu inside the result, not two selects above it.
  - Clicks keep today's behaviour, which depends on the settings for click and double-click. New: Enter adds the result right after the live item, and Space previews it.

**Centre (flex): the slides of the selected item**
- **Header:** the item title (lg), its type and slide count in `--text-2`, a **Тема ▾** popover (this replaces the Themes panel for per-item themes), **Редактирай**, and a list/grid switch.
- **Grid:**
  - Thumbnails are drawn with the item's own theme: background colour or gradient, font and alignment. A theme's background image is used only if the setting **Миниатюри с фон** is on; it is off by default to stay light on the X200s.
  - The section chip sits at the top left, the number at the bottom right in `--text-3`.
  - Live, next and selected follow §4.4.
  - Size: Малки / Средни / Големи.
- **List:**
  - Rows show the section chip and the lyrics at the lyric step.
  - The live row gets the red bar and tint, with no bold and no solid fill.
- **Footer:** the section bar, as it is now: one button per section, with its keycap, and the closest-previous jump rule.
- **Clicks:** a click on a slide sends it live, or previews it if the operator chose that in settings. A double click always sends it live.

**Right column (320 px): the output**
- **Output monitor:** a 16:9 rendering of exactly what the projector shows, 300 px wide. Its frame is `--live` when it shows slides, and `--warn` with a label when black, theme only or desktop.
- **Next:** one line, "Следва: C1 It is well with my soul", or "Следва: Amazing Grace" at the end of an item.
- **Output buttons:** 2x2, labelled, 40 px, each with its keycap: **Покажи ↵ · Черно . · Само фон L · Плот D**. These replace the four tiny icons.
- **Back / Next:** two wide 44 px buttons, with Next as the primary.
- **Collapsed sections, closed by default:**
  - **Надписи** (overlays), the current Overlays panel.
  - **Автоматично** (auto-advance), with the loop on/off and seconds. This moves the "8s" select out of the toolbar.
  - Undo of the last live change goes to the ⋯ menu, with Ctrl+Z.

**Gone from the permanent view**
- The Themes panel. It becomes the Тема ▾ popover, plus a **Теми** dialog under Инструменти.
- All the region toolbars. Their actions move into the headers' 1–3 labelled buttons, ⋯ menus, context menus and keys.
- The separate Preview column (see D1).

### 5.2 Classic layout (only if D1 keeps it)

Keep the OpenLP structure (Library | Preview | Live | Service), but:
- use the same tokens, state language and components;
- give Live 1.3× the width of Preview;
- put the output monitor and the 2x2 output buttons under Live, in place of the icon row;
- move Themes and Overlays into collapsed sections under the Service list, closed by default.

### 5.3 Window sizes

- **1280x800:** as drawn.
- **1366x768:** the same layout, with the service capped at 40%.
- **Below 1200 px wide:** the left column becomes a drawer, toggled with a **Служба** button.
- **1920x1080:** the centre grows; the side columns stay the same width.

## 6. Other pages

### 6.1 Stage (`/stage`, `/chords`)

- The background is pure black, so it is not a light source on stage.
- **Top strip (32 px):**
  - Left: the song title, the section chip and "3 / 6".
  - Right: the clock (when on), then a **⋯** menu holding Авто / Текст / Акорди, Следване, transpose and font size. The mode buttons leave the main view.
- **The two text areas:**
  - The current text fills the space (the existing fit-to-box code).
  - The next text is at 55% size in `--text-2`, below a 1 px line, with a small label "Следва · C1".
  - The boxes with blue borders and the "СЕГА НА ЕКРАН" label go: position says which is which.
- **When the projector is black or theme only:** an xs `--warn` chip "ЕКРАНЪТ Е ЧЕРЕН" shows in the strip, and the text stays visible for the band.
- **Team notes** show as a strip in `--warn` tint at the top, as they do today.

### 6.2 Phone remote (`/remote`)

Keep the structure. Changes:
- "Работен плот" becomes **Плот**, because it wraps.
- Remove the disabled sixth transport button.
- Make **Напред** a full-width 56 px primary button at the bottom, within thumb reach, with **Назад** and the item jumps above it.
- Add the section buttons (V1 C1 V2 …) as a scrollable row above the transport.
- Apply the same tokens and state language. The current slide row gets the red bar, not a blue fill.

### 6.3 Projector default look (`/display` with no OpenLP theme)

- A black background in place of the navy radial gradient.
- Text in Segoe UI Semibold, white, line height 1.2, centred, at most 80% of the width.
- **Изравнявай пренесените редове** (balance wrapped lines) on by default for new installs, so "should / come," orphans go away. Existing settings stay as they are.
- The footer is 2.2% of the screen height, at 60% white.
- This only affects items with no theme. OpenLP themes render exactly as now.

### 6.4 Settings

- Keep the left navigation. Add a search field at its top that filters the settings by label.
- Make each change apply at once. The footer becomes one **Затвори** button; Отказ and Приложи go away. Changes that need a restart get an inline note.
- Rename the sections in plain words, for example "OBS и Planning Center" becomes **Излъчване и планиране**. Put a hint line under each setting only where the label alone is not clear.

### 6.5 Song editor, Bible search, other dialogs

Same tokens and components. Dialogs get one primary button, Esc to close, and focus returns to where it was. The song editor is not covered in detail here; it gets a separate pass after the console.

## 7. Words

- Verbs on buttons (**Добави**, **Покажи**, **Редактирай**). Nouns only for places (**Служба**, **Библиотека**).
- No file paths, extensions or English terms in Bulgarian UI text. Where a term exists in OpenLP's Bulgarian translation, use it.
- Never letters as labels (М/С/Г, "8s").
- Every new string goes into `i18n.js` in both languages at the same time. A Playwright check fails on any missing key.

## 8. Performance budget (the X200s)

- No web fonts, no `backdrop-filter`, no `filter: blur`, no box-shadow on anything that scrolls.
- Thumbnails are DOM and CSS, not images, and only the visible ones render (virtualise above 60 slides).
- A slide change must update the console in under 50 ms on the X200s, as measured by the existing Show tests in a CPU-throttled Chrome (4x).
- The tokens file and component CSS add no more than 15 KB gzipped over today's bundle.

## 9. Acceptance checks

A Playwright suite (extending `scripts/show-layout/test-ui.mjs`) on a demo data folder of public-domain hymns, at 1280x800, 1366x768 and 1920x1080, in Bulgarian and in English:

1. At most 12 icon-only buttons on `/control`, each with `aria-label` and `title`. Today there are 49.
2. No visible text overflows its box without an ellipsis, and no select or input is narrower than its longest Bulgarian value.
3. Exactly one element is styled live per list or grid, and it matches §4.4. No row uses a solid accent fill.
4. Computed font sizes on `/control` all come from the 6 steps in §4.2.
5. Contrast: `--text-2` on every surface is at least 4.5:1, and every state outline at least 3:1.
6. Black, theme only and desktop each change the output monitor's frame and label.
7. Reference screenshots of each screen are saved under `outputs/` and attached to the PR, before and after.
8. One run on the real X200s: start a service, go through a whole song with the section keys, then black and unblack, with no visible lag.

## 10. Order of work

1. **Tokens and components:**
   - Add `tokens.css`, buttons, chips, the search field and the state language.
   - Swap them in across all pages without moving anything.
   - Alone, this fixes the five selected looks, the twelve sizes and the truncation.
2. **Console layout:**
   - Build the three-column layout (§5.1), the output column and the Тема ▾ popover.
   - Remove the toolbars into labelled header buttons and ⋯ menus.
3. **Stage and remote:** the changes in §6.1 and §6.2.
4. **Projector default and settings:** §6.3 and §6.4.
5. **Download page:** new screenshots of the new console with Amazing Grace, then rebuild the page around them.

Each step ships on its own and keeps all current tests green.

## 11. Decisions for you

- **D1: one layout or two?**
  - My recommendation: one layout (§5.1) as the default, with **Classic** kept under Изглед for people moving from OpenLP who want Preview and Live side by side.
  - The alternative is one layout only, which is leaner but drops the OpenLP look.
- **D2: live colour.** Red (`--live`) for "on the projector", as recording and broadcast tools do, and as the app's red dot already does. Or should live stay blue, as the selected slide is today?
- **D3: thumbnails with theme background images,** off by default for the X200s. On by default instead?
- **D4: balance wrapped lines on by default** for new installs?
