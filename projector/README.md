# openworship-projector

A native projector window for OpenWorship. It shows what the browser display (`/display`) shows,
without a browser: one small program instead of an Edge/Chrome window. It's meant for old church
laptops (the target is a ThinkPad X200s: Core 2 Duo, 4 GB, Intel GMA 4500MHD, Windows 10), where
the browser projector alone uses about 276 MB.

It's optional. The browser display stays the default and the fallback.

The Windows package has it: switch on **Settings → General & Display → Light projector window**. The slides
change over at once, and back when it is switched off. If the window doesn't open, or closes three
times in a row, OpenWorship shows the slides in the browser until it is started again (the log says
why). Outputs, the stage view and chords always use the browser.

## Building it

Build it (it's a separate crate with its own `Cargo.lock`; `scripts/package-windows.sh` builds it too):

```sh
cd projector
cargo build --release                                  # this computer
cargo build --release --target x86_64-pc-windows-gnu   # Windows, from a Mac (mingw-w64)
```

Put `openworship-projector` (`openworship-projector.exe` on Windows) next to the `openworship`
program: then Settings offers the switch. `--native-projector`, or the environment variable
`OPENWORSHIP_NATIVE_PROJECTOR=1`, uses it whatever the settings say. "Show display on screen" (and the automatic opening at start) then starts the native window on
the chosen screen instead of the browser. If the program isn't there or can't start, the browser
opens as before. Quitting OpenWorship closes the window.

On Windows a shortcut can carry the option: Target `...\openworship.exe --native-projector`.

It can also run on its own, next to a running OpenWorship:

```
openworship-projector --port 4317                     fullscreen, on a second monitor if there is one
openworship-projector --monitor 2                     fullscreen on monitor 2
openworship-projector --x 1280 --y 0 --width 1024 --height 768
                                                      fullscreen on the monitor at that position
openworship-projector --windowed --x 100 --y 100 --width 1024 --height 768
                                                      a borderless window there instead
openworship-projector --render-png out.png --size 1024x768
                                                      draw what's live into a picture and quit
openworship-projector --verbose                       print how long each frame takes
```

Fonts in a `fonts` folder next to the program (or `--fonts DIR`) are used as well as the
system's, for themes that use a font Windows doesn't have.

## How it works

- `net.rs`: connects to `ws://127.0.0.1:<port>/ws?role=display` (so the console counts it as an
  open projector and it gets no team notes), reads the state snapshots, reconnects every 0.4 to 2
  seconds when the server goes away (keeping the last picture up).
- `scene.rs`: from each snapshot only what the projector draws (live slide, theme, mask, alert,
  logo, countdown, a few settings). A snapshot that doesn't change that (the operator's preview,
  the service list) draws nothing.
- `render.rs`, `text.rs`: the frame, drawn once per change on the CPU with tiny-skia and
  cosmic-text, in the same layers and at the same 1920x1080 coordinates as
  `web/src/components/SlideCanvas.svelte`, scaled to the screen and letterboxed in black.
  Pictures come from the server's scaled copies (`/api/themes/<name>/bg?w=`,
  `/api/pictures/file?w=`), are scaled once to their drawn size and cached (four at most).
- `main.rs`: a winit window with a softbuffer surface (GDI on Windows, no OpenGL). A new frame
  fades in over 180 ms (200 ms to and from black), redrawn every 16 ms during the fade, then the
  program sleeps until the next change. The countdown wakes it once a second. In low-power
  mode nothing fades. On a second screen under Windows it is a plain window over the whole monitor,
  not winit's fullscreen, which would press Alt and take the keyboard from the console.

No OpenGL on purpose: on Windows 10 the GMA 4500MHD runs either Intel's old Windows 7/8 driver
(OpenGL 2.1) or, without it, Microsoft's basic display driver (no usable OpenGL at all). GDI
works with both.

## What it draws, compared with the browser display

Same as the browser:

- song, Bible and custom slides: the theme's font, size, colour, bold, italics, line spacing,
  letter spacing, text box, horizontal (left, right, centre, justify) and vertical alignment,
  OpenLP's outline and shadow (the glyphs grown by the outline size, the shadow offset by its
  size, as display.js's text-shadows do), clipped to the box;
- OpenLP formatting tags: the colours, `{st}` bold, `{it}` italics, `{u}` underline, `{su}`/`{sb}`
  raised/lowered, `{uc}` capitals, `{br}`, `{p}`; custom tags by the colour, weight, slant,
  underline and capitals in their start HTML;
- "Display song lyrics in ALL CAPS" (songs only), "Even out wrapped lines" (each written line
  wrapped evenly, like Chromium's `text-wrap: balance`, up to six lines), slide number in the
  footer;
- a second Bible version in a second column;
- the footer with its own font, box and alignment, hidden the way the theme hides it;
- backgrounds: solid colour, the four gradient directions and circular, picture (cover); with no
  theme, OpenWorship's default gradient and the readability scrim;
- picture slides (Images, Presentations) fitted whole on the image background colour or the
  theme;
- blank to black, to theme, "desktop" (black, as in the browser), clear text;
- alerts (location, colours, size), logo text or logo picture, countdown with its label;
- Cyrillic (Arial has it; a font without it falls back per character).

Not yet:

- **video theme backgrounds**: the window shows the theme's background colour instead of
  playing the video. Media items are unaffected: mpv plays those in its own window on top, as
  with the browser display.
- overlays and items placed on slides (src/overlays.rs: tickers, clocks, pictures on a slide);
- custom tags with other CSS than colour/weight/slant/underline/capitals (sizes, highlights);
- fake bold or italics for a font that has no bold or italic face (the browser makes them up);
- justified text with "Even out wrapped lines" is justified to the balanced width, not to the
  whole box;
- the soft shadows of the logo text, countdown and theme-less text are an approximation (box
  blur) of the browser's blurred text-shadow.

## Measured (on a Mac, M-series, release build)

- one slide at 1024x768: 5 to 12 ms; the first slide with a new picture background ~25 ms
  (download, decode, scale);
- memory: 27 MB physical footprint at 1024x768 (peak 56 MB while decoding a background);
  `ps` RSS 89 MB on macOS includes shared system frameworks;
- idle: no CPU time at all over 30 s, no wake-ups;
- eight slide changes and a blank/unblank: 0.14 s CPU in all.

Not measured on the X200s or any Windows machine: see the round 5 report for what is unverified.

## Video on the X200s (mpv)

The server plays media with mpv (`src/mpv.rs`), unchanged. It asks for `--hwdec=auto-safe`; the
environment variable `OPENWORSHIP_MPV_HWDEC` replaces that value. For the GMA 4500MHD, which
decodes H.264 and MPEG-2 through DXVA2 but has no Direct3D 11 video decoding, the ones to try
are `dxva2-copy`, then `no` (software) to compare. mpv also reads `portable_config\mpv.conf`
next to `mpv.exe`; if its default video output (`vo=gpu`, Direct3D 11) doesn't work on that
driver, `vo=direct3d` there is the old Direct3D 9 output. Run
`mpv.exe --hwdec=dxva2-copy --msg-level=vd=v video.mp4` to see which decoder mpv picked.
None of this has been tried on the GMA yet.
