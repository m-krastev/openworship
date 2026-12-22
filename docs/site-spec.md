# OpenWorship Website Redesign Spec (`site/index.html`)

Status: draft for review (2026-12-22). Replaces the current parchment/hymnal landing page (`site/index.html`).

Scope: the public download & product site at `openworship.hopeforthebalkans.org` (single static HTML file + minimal assets on GitHub Pages, zero build step, zero web fonts to download). Bulgarian first (`bg`), full English parity (`en`).

---

## 1. What Is Wrong With the Current Site

Audited from the live capture of `site/index.html`:

| Problem | Evidence |
|---|---|
| **Positioned as an OpenLP clone, not its own product** | Eyebrow (*„За църкви, които ползват OpenLP“*), headline, and body copy all frame OpenWorship as a sidegrade/patch for OpenLP rather than a standalone, modern worship presenter. |
| **Visual schizophrenia** | A cream-parchment / wine-red / gold-diamond 19th-century hymnal theme (`#f4ede1`, `#7a2b24`, PT Serif) wrapping a pitch-black modern broadcast console screenshot. The page looks like a church bulletin glued around a dark video editor. |
| **Outdated, broken hero screenshot** | `console-bg.webp` shows the old Classic UI with clipped Bulgarian controls (`Цялата п`), 49 tiny grey icons, and a solid-blue bold live row. The floating phone mockup (`stage-bg.webp`) covers the bottom-right live preview. |
| **Centered wall of text** | Below the hero image, the entire page is a single 660 px serif column with no visual proof of the multi-screen workflow (Projector, Stage/Chords, Phone Remote, OBS). |
| **SmartScreen anxiety dominates the page** | ~35% of the vertical height is giant numbered instructions explaining how to click past Edge warnings and the blue Windows SmartScreen popup. Before the visitor even trusts the app, it feels sketchy. |
| **Windows-only download** | Hardcoded `Изтегли за Windows` (`OpenWorship-Setup.exe`). Visitors on macOS or Linux see a Windows button with no OS detection, no platform switcher, and no install instructions for their OS. |
| **Zero interactivity** | The strongest differentiator of OpenWorship (instant slide switching, section keys `1 / C / 2 / B`, zero-lag stage sync) is only described in prose instead of felt in the first 3 seconds. |

---

## 2. Positioning & Visual World

**Mode:** Persuade (any church — whether starting fresh or moving from OpenLP, EasyWorship, ProPresenter, or FreeShow — immediately sees a fast, calm, volunteer-proof worship presenter and downloads the build for their OS).

**Core Positioning:**
- **Lead with OpenWorship's own value:** Fast, lightweight, intuitive worship projection that any volunteer can learn in 2 minutes, runs smoothly on any laptop (new or 15 years old), and powers every screen on the church Wi-Fi (Projector, Stage + Chords, Phone Remote, OBS) from one small app.
- **OpenLP & ecosystem compatibility as a superpower, not the identity:** Instead of *"For OpenLP users"*, put *"Already using OpenLP, Planning Center, EasyWorship, or ProPresenter?"* as a strong trust section — OpenLP libraries open in place with zero migration, and songs/services import from every major worship tool.

**Visual World:** **The app's own dark broadcast console** (aligned 1:1 with `docs/ui-spec.md` §4 and `PRODUCT.md` Brand Commitments). No parchment, no serif ornaments, no fake stock laptops, no invented stats or testimonials.

### 2.1 Colour Tokens (shared with `docs/ui-spec.md`)

| Token | Value | Use |
|---|---|---|
| `--bg` | `#0e0e11` | Page ground |
| `--surface-1` | `#16161a` | Cards, console frame, OS install box |
| `--surface-2` | `#202026` | Interactive controls, secondary buttons, hover |
| `--surface-3` | `#2a2a32` | Pressed states, active tabs |
| `--line` | `#2a2a32` | 1 px structural hairlines |
| `--line-strong` | `#3a3a44` | Focused / framed console edges |
| `--text-1` | `#f0f0f3` | Headings, primary copy |
| `--text-2` | `#a1a1aa` | Body copy, subtitles (≥ 6:1 on `--bg`) |
| `--text-3` | `#71717a` | Metadata, footnotes, keycaps |
| `--accent` | `#4f8cff` | Primary download CTA, focus rings, active tab indicator |
| `--accent-hover` | `#3b7bf6` | Primary CTA hover |
| `--live` | `#ef4444` | Live dot & live-slide border (used strictly for "on projector") |
| `--warn` | `#f59e0b` | Blank-screen state in the interactive demo, SmartScreen/Gatekeeper notice |

**Signature motif:** the four toned-down song-section colours from the app — Verse `#6b9bff`, Chorus `#f0a83c`, Bridge `#b18cff`, Pre-chorus `#3cc6b4` — used as subtle 16%-tint chips in the interactive hero console and as a thin 3 px segmented accent bar under the hero stage.

### 2.2 Typography

- **Font stack:** `system-ui, -apple-system, "Segoe UI", Roboto, sans-serif` (zero network font downloads, crisp Cyrillic on Windows, macOS, Linux, and mobile).
- **Monospace (paths, `.osz`, URLs, keycaps):** `ui-monospace, "Cascadia Mono", "SF Mono", Consolas, monospace`.
- **Scale:**
  - Hero `h1`: `clamp(34px, 4.4vw, 52px)`, weight `700`, line-height `1.08`, tracking `-0.025em`.
  - Section `h2`: `clamp(24px, 2.8vw, 32px)`, weight `650`, line-height `1.18`, tracking `-0.015em`.
  - Lead / body: `17px` lead, `15px` body, line-height `1.6`.
  - UI labels / badges / keycaps: `13px` / `12px`, `font-variant-numeric: tabular-nums`.

### 2.3 Motion & Weight Budget

- Single self-contained `site/index.html` (≤ 35 KB uncompressed HTML+CSS+JS).
- No JS frameworks, no CSS frameworks, no web fonts, no blur filters (`backdrop-filter`) that choke old GPUs.
- Subtle 140 ms `ease-out` transitions on buttons/tabs, respecting `prefers-reduced-motion`.

---

## 3. OS Detection & Cross-Platform Downloads

### 3.1 Automatic OS & Architecture Detection

On page load (before interactive paint, zero layout shift):
1. Detect platform using `navigator.userAgentData?.platform` (and `getHighEntropyValues(['architecture'])` where supported) with fallback to `navigator.platform` + `navigator.userAgent`.
2. Classify into one of 5 targets:
   - `win-x64` — **Windows** (64-bit, default fallback if unknown)
   - `mac-arm64` — **macOS (Apple Silicon)**
   - `mac-x64` — **macOS (Intel)**
   - `linux-x64` — **Linux (x86_64)**
   - `mobile` — **iOS / Android** (shows a concise note: *"На телефон OpenWorship се отваря директно в браузъра като дистанционно или сценичен монитор — изтеглете програмата на компютъра в църквата"* + Windows/macOS/Linux download switcher).

### 3.2 Primary CTA + Platform Switcher

- **Primary button** dynamically matches the detected OS:
  - Windows: `Изтегли за Windows` / `Download for Windows` (`OpenWorship-Setup.exe`, secondary link: `ZIP без инсталиране` / `Portable ZIP`)
  - macOS (Apple Silicon): `Изтегли за macOS (Apple Silicon)` (`OpenWorship-macos-arm64.dmg`, secondary link: `Intel Mac`)
  - macOS (Intel): `Изтегли за macOS (Intel)` (`OpenWorship-macos-x64.dmg`, secondary link: `Apple Silicon`)
  - Linux: `Изтегли за Linux (AppImage)` (`OpenWorship-linux-x86_64.AppImage`)
- Directly beneath the primary button:
  - Live metadata line: `Версия 0.x.y · Безплатно · [Размер на файла от GitHub API]`
  - Inline switcher link: `Всички платформи (Windows · macOS · Linux) ▾` which smoothly scrolls to / expands the **Downloads & Install** matrix.

### 3.3 Release Asset Resolution & Graceful Fallback

- On load, fetch `https://api.github.com/repos/m-krastev/openworship/releases/latest` (cached in `sessionStorage` for 10 min to avoid rate limits).
- Inspect `rel.assets[]` by filename so the page **never serves a broken 404 link**:
  - If the detected OS asset exists in `rel.assets`, bind its `browser_download_url` and show its exact size in MB.
  - If an OS asset is **not yet published** in the latest release (e.g. before macOS/Linux CI jobs are added), the primary button gracefully falls back to **Windows** (with a clear inline note: *"macOS/Linux пакетите са в подготовка — вижте инструкциите за компилиране в GitHub или изтеглете версията за Windows"*).

### 3.4 Required CI Release Assets (`.github/workflows/build.yml` follow-up)

To make every OS button download a real artifact, extend `build.yml` to publish fixed asset names on `v*` tags:
- `OpenWorship-Setup.exe` (Windows x64 NSIS installer)
- `OpenWorship-windows-x64.zip` (Windows x64 portable zip + optional native projector)
- `OpenWorship-macos-arm64.dmg` (macOS Apple Silicon)
- `OpenWorship-macos-x64.dmg` (macOS Intel)
- `OpenWorship-linux-x86_64.AppImage` (Linux x86_64 portable AppImage)
- `SHA256SUMS.txt` (checksums for all artifacts)

---

## 4. Page Architecture & Sections

Max container width: `1140px` (`padding: 0 24px`). Generous vertical rhythm (`72px–96px` between sections).

### 4.1 Sticky Minimal Top Bar (`56px`)
- **Left:** Clean geometric OpenWorship mark (charcoal rounded square + subtle light beam/cross, matching the app icon) + `OpenWorship`.
- **Centre/Right nav (desktop):** `Екрани` (Screens) · `Възможности` (Features) · `Прехвърляне` (Import) · `Инсталиране` (Install) · `GitHub` · **БГ | EN** pill switch.
- No marketing clutter, no "Sign up", no second CTA competing with the hero.

### 4.2 Hero — Asymmetric 2-Column Split (First Viewport at 1280×800)

```
┌────────────────────────────────────────────────────────────────────────────┐
│ [■] OpenWorship         Екрани  Възможности  Прехвърляне  Инсталиране  БГ|EN │
├────────────────────────────────────┬───────────────────────────────────────┤
│ БЕЗПЛАТНА ПРОЖЕКЦИЯ ЗА ЦЪРКВИ      │ ┌───────────────────────────────────┐ │
│                                    │ │ ● НА ЕКРАНА  Благодат чудна  2/5  │ │
│ Бърза, лека и ясна                 │ │                                   │ │
│ прожекция за неделя.               │ │      Благодат чудна,              │ │
│                                    │ │      колко сладък е гласът,       │ │
│ Песни, Библии, акорди за сцената,  │ │      който спаси такъв            │ │
│ дистанционно от телефон и OBS —    │ │      грешник като мен.            │ │
│ в една лека програма, която върви  │ │                                   │ │
│ плавно на всеки лаптоп.            │ │────────────────── Следва: C1 ─────│ │
│                                    │ │ [V1 1] [C1 C] [V2 2] [B1 B] [●Ч]  │ │
│ [ ↓ Изтегли за macOS (Apple Sil.) ]│ └───────────────────────────────────┘ │
│ Версия 0.1.0 · 14 MB · Безплатно   │  Натисни V1/C1/V2/B1 или клавиш 1, C, │
│ Windows · Intel Mac · Linux ▾      │  2, B — така работи на живо.          │
└────────────────────────────────────┴───────────────────────────────────────┘
```

- **Left column (5/12):**
  1. Eyebrow in `--accent` (`БЕЗПЛАТНА ПРОЖЕКЦИЯ ЗА ЦЪРКВИ` / `FREE WORSHIP PROJECTION`).
  2. Crisp 2-line `h1`: **„Бърза, лека и ясна прожекция за неделя.“** / **“Fast, effortless worship projection for Sunday.”**
  3. 2-sentence lead focused on the product itself: songs, Bibles, stage monitor with chords, phone remote, and OBS lower-thirds — in one lightweight app built in Rust that any volunteer can run on any church laptop.
  4. **OS-aware primary Download button** + metadata line + platform switcher link.
- **Right column (7/12) — Live Interactive Mini-Console:**
  - Built in pure HTML/CSS/JS (~40 lines of JS), styled with the exact `docs/ui-spec.md` tokens (`#16161a` frame, `#ef4444` live dot, pure black 16:9 slide stage, section chips).
  - Preloaded with a public-domain hymn (*Amazing Grace* in EN / *Благодат чудна* in BG — labelled as an example).
  - Clicking **V1 / C1 / V2 / B1** (or pressing `1`, `C`, `2`, `B` when not typing) switches the live slide instantly, updates the `2 / 5` counter and the `"Следва: ..."` strip, and clicking **Черно (`.`)** toggles blank mode with the `--warn` amber frame (`ЕКРАНЪТ Е ЧЕРЕН`) — demonstrating the exact operator experience in 2 seconds!
  - Below the frame: one quiet hint line (*„Опитайте: натиснете част от песента или клавиш 1, C, 2, B.“*).
  - *(Once `docs/ui-spec.md` is implemented, a full-width real console screenshot from the new UI can sit in Section 4.3 below — never the old cluttered Classic UI.)*

### 4.3 Section 2 — „Една програма. Всеки екран в църквата.“ (Multi-Screen Showcase)
- Interactive **4-tab switcher** (clean segmented bar, full labels, zero single-letter tabs):
  1. **Конзола (`/control`)** — Clean 3-column layout built for volunteers (plus optional Classic layout), instant song & Bible lookup, section keys, drag-and-drop service order.
  2. **Проектор (`/display`)** — Crisp typography, custom themes, dual Bible translations, smooth video/audio via `mpv`, and an optional lightweight native projector for older laptops.
  3. **Сцена и акорди (`/stage`)** — Pure black stage monitor on any tablet or TV, current + next slide, live chord transposition (English / German / Neo-Latin), private team notes.
  4. **Телефон и OBS (`/remote`, `/obs`)** — Drive slides from any phone on the church Wi-Fi with zero apps to install; transparent outlined lower-thirds & text-file export for OBS livestreams.
- Each tab displays a clean, realistic **visual preview card** (rendered UI mock or refreshed `ui-spec.md` capture) alongside 3 concise bullet points and the local URL badge (e.g. `http://church-pc:4316/stage`).

### 4.4 Section 3 — „Създаден за реална неделя“ (4-Card Proof Grid, 2×2)
No fluff, no fake stats, strictly factual capabilities from `PRODUCT.md`:
1. **Интуитивен за всеки доброволец** — Ясни бутони с текст, видими клавиши за куплет/припев и чист екран без скрити менюта.
2. **Лек за всеки компютър** — Написан на Rust, без Electron, Python или Qt. Стартира мигновено и работи гладко дори на стар църковен лаптоп.
3. **Песни, Библии и медия на едно място** — Търсене по препратка на български и английски, два превода един до друг, акорди с транспониране, изображения, PDF и видео.
4. **Спокойствие по време на служба** — Автоматични резервни копия, защита с парола за мрежата и бележки за екипа, които вижда само сцената.

### 4.5 Section 4 — „Идвате от друга програма? Без загуба на данни.“ (Migration & Compatibility Strip)
A clean, grounded horizontal band (not the hero, not the identity — a decisive trust builder):
- **OpenLP (директно на място):** Отваря съществуващата папка `Data/` без копиране и без миграция. Песните, Библиите, темите и `.osz` службите остават 100% четими и в OpenLP.
- **Импорт и синхронизация:** Поддържа **Planning Center**, **SongSelect**, **EasyWorship 6/7**, **ProPresenter 4–6**, **OpenLyrics**, **ChordPro**, **OpenSong**, `.osz` служби, `.otz` теми, PDF и PowerPoint.

### 4.6 Section 5 — „Изтегляне и инсталиране“ (OS-Tabbed Download & Install Guide)
- **OS Tab Bar:** `Windows` · `macOS` · `Linux` — **auto-selected to the visitor's OS** on load.
- **Per-OS panel** (clean 2-column card: Left = direct download buttons + requirements; Right = 3 crisp install steps):
  - **Windows:**
    - Primary: `OpenWorship-Setup.exe` (Инсталатор, без парола на администратор) + Secondary: `OpenWorship-windows-x64.zip` (Portable ZIP).
    - Requirements: 64-bit Windows 10/11 (Edge included; optional native projector needs no browser).
    - **Collapsible `<details>` disclosure** (closed by default): *„Windows показа син екран (SmartScreen) или Edge блокира файла?“* — keeps the exact `Keep → Keep anyway` and `More info → Run anyway` steps accessible in 1 click without scaring visitors on first scroll.
  - **macOS:**
    - Primary: `OpenWorship-macos-arm64.dmg` (Apple Silicon) + Secondary: `OpenWorship-macos-x64.dmg` (Intel).
    - Requirements: macOS 12+ (Monterey or later).
    - **Collapsible `<details>` disclosure**: *„macOS казва, че приложението е от неидентифициран разработчик?“* — exact steps for System Settings → Privacy & Security → Open Anyway (or `xattr -cr`).
  - **Linux:**
    - Primary: `OpenWorship-linux-x86_64.AppImage` (Portable AppImage — `chmod +x` и стартирай, без инсталиране).
    - Requirements: 64-bit Linux (x86_64), optional system `mpv` (`apt install mpv`) for video/audio.
- Below the OS card: one subtle row linking to **Всички версии и SHA-256 суми в GitHub** + upgrade/uninstall one-liner.

### 4.7 Footer
- Single clean hairline row:
  - Left: `OpenWorship` · `Изходен код в GitHub` · `Всички версии`
  - Right: `Включва mpv и PDFium под техните лицензи.` (no unchosen project licence stated, per `PRODUCT.md`).

---

## 5. Responsive & Accessibility Requirements

- **Desktop (1280×800 & 1440×900):** Hero (headline + OS download CTA + interactive mini-console) fits **entirely above the fold** at 1280×800 without vertical scroll.
- **Mobile (375×812):** Hero stacks cleanly (headline → OS note/download → interactive mini-console); 4-screen tabs scroll horizontally without wrapping; all tap targets ≥ 44 px.
- **Keyboard & a11y:** Full keyboard navigation across tabs, OS switcher, and `<details>` disclosures; `:focus-visible` 2 px `--accent` outline; `aria-pressed` / `aria-selected` / `aria-live="polite"` on the interactive mini-console slide area; WCAG AA contrast (≥ 4.5:1) on every text token.
- **Bilingual parity:** Every visible string, `title`, `meta description`, `aria-label`, and interactive demo hymn exists in both `bg` and `en`. `?lang=en` / `?lang=bg` overrides `localStorage`, defaulting to `bg`.

---

## 6. Verification Checklist (Before Shipping)

1. Capture screenshots via headless Chromium at `1280×800`, `1440×900`, and `390×844` in both **BG** and **EN**.
2. Verify **above-the-fold hero fit** at `1280×800` in both languages (zero clipped text, CTA + interactive console fully visible).
3. Test OS detection overrides (`?os=win`, `?os=mac-arm64`, `?os=mac-x64`, `?os=linux`, `?os=mobile` query hook for QA) to verify every platform's primary CTA, metadata, fallback behavior, and auto-selected install tab.
4. Test with GitHub API offline/blocked: page renders cleanly with direct `releases/latest/download/...` fallback URLs and zero console errors.
5. Verify interactive mini-console: clicking `V1/C1/V2/B1`, pressing `1/C/2/B`, and toggling Black (`.`) updates slide text, counter, next-line, and amber warning frame cleanly.

---

## 7. Open Decisions Before Building

1. **Interactive hero console vs. static screenshot:** Spec puts the interactive HTML/CSS mini-console in the hero right away (fast, zero broken old-UI screenshots), and reserves full screenshots for Section 2 once `docs/ui-spec.md` is built. Good with that?
2. **macOS & Linux CI builds:** Should we add macOS (`macos-14` arm64 + `macos-13` x64) and Linux (`ubuntu-24.04`) jobs to `.github/workflows/build.yml` in the same round so those OS download buttons point to real release binaries immediately, or ship the site first with graceful fallback to GitHub/Windows until CI is updated?
