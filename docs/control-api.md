# Controlling OpenWorship from a Stream Deck, Companion, MIDI or OSC

Everything here is optional and off until it is switched on in **Settings → Integrations**.
All of it does exactly what the console's own buttons and keys do: next slide, next item,
blank, the verse and chorus keys, alerts.

There are four ways in:

| Way | Good for | Needs |
| --- | --- | --- |
| [Companion's OpenLP module](#companions-openlp-module) | A Stream Deck through Bitfocus Companion, with button feedback (which item is live, blank or not) | "OpenLP remote API" switched on |
| [The control API](#the-control-api) (`/api/control/...`) | Companion's Generic HTTP module, Stream Deck HTTP plugins, scripts; the section keys and alerts | Nothing (it is always there) |
| [MIDI](#midi) | A pad controller, keyboard or foot switch | Nothing: off until switched on in Settings |
| [OSC](#osc) | TouchOSC, a sound or lighting desk, Companion's OSC module | A build with the `osc` feature |

And one thing that goes the other way: [OBS scene switching](#obs-scene-switching) tells OBS
which scene to show when a song, a Bible passage, a video or a blank screen goes live.

## Who may control

The same rules as the console (Settings → Network access):

- The computer running OpenWorship may always control.
- With **no network password**, every device on the church network may control (as phones
  with `/remote` can).
- With a **network password**, another computer needs a **key**: Settings → Integrations →
  *Key for a Stream Deck or Companion computer* → *Make a key*. The key is shown once; copy it.
  It is a logged-in device like a phone and is removed under Network access like one.
  Send it as the header `Authorization: Bearer <key>` (control API), or type it as the
  *password* of Companion's OpenLP connection. The network password itself also works there.
- Requests from another website's page are refused (Origin check), and so are host names
  other than this computer's (DNS rebinding), exactly as on the console's own port.
- Nothing changes on a `GET`: every action is a `POST`, so a link or a picture on some web page
  can't press a button.
- OSC has no password: only programs on this computer are listened to, plus the IP addresses
  listed in Settings. MIDI is a cable or USB device on this computer.

Integration settings (and keys) can be changed only on the computer running OpenWorship. They
are kept in `integrations.json` in OpenWorship's own app-data folder
(`%LOCALAPPDATA%\OpenWorship` on Windows), not in the OpenLP Data folder, because they hold the
OBS password.

## Companion's OpenLP module

Bitfocus Companion has an OpenLP module (`openlp-http`). OpenWorship answers it as OpenLP 3
does, on OpenLP's own port 4316:

1. In OpenWorship: Settings → Integrations → switch on **OpenLP remote API**. Leave the port at
   4316: Companion's module always uses 4316 for OpenLP 3. (So OpenLP itself must not be running
   on the same computer.)
2. In Companion: *Connections* → add **OpenLP** → *OpenLP version* **3.0** → *Target IP*: the
   OpenWorship computer's address (`127.0.0.1` when Companion runs on the same computer).
   With a network password set, put anything as *Username* and the key (or the network
   password) as *Password*.
3. Use the module's presets: next/previous slide, next/previous service item, service item 1–3
   with its title, slide buttons with their verse tags, Show / Blank / Theme / Desktop and the
   Show/Blank toggle. The red feedback shows the live item and slide.

What OpenWorship serves on that port (OpenLP's `/api/v2`, revision 7):

| OpenLP API | Does |
| --- | --- |
| `GET /api/v2/core/system` | `websocket_port` (the same port), `login_required` |
| `POST /api/v2/core/login` `{"username", "password"}` | `{"token"}` for the `Authorization` header |
| `POST /api/v2/core/display` `{"display": "show" \| "blank" \| "theme" \| "desktop" \| "hide"}` | Blank / unblank |
| `GET /api/v2/service/items` | The service: `id`, `title`, `plugin`, `selected` (live) |
| `POST /api/v2/service/show` `{"id"}` (or `/service/show/<id>`) | That item goes live (`id` from the list, or its place counted from 0) |
| `POST /api/v2/service/progress` `{"action": "next" \| "previous"}` | Next / previous item |
| `GET /api/v2/controller/live-items`, `/live-item` | The live item and its slides (`tag`, `text`, `html`, `selected`) |
| `POST /api/v2/controller/show` `{"id": n}` | Slide `n` (from 0) |
| `POST /api/v2/controller/progress` `{"action": "next" \| "previous"}` | Next / previous slide |
| `POST /api/v2/controller/clear/live` | Hide the text |
| `POST /api/v2/plugins/alerts` `{"text"}` | Show an alert |
| WebSocket `ws://<computer>:4316/` | OpenLP's state on every change: `{"results": {"item", "slide", "counter", "service", "blank", "theme", "display", "isSecure", ...}}` |

Searching the libraries, themes and the live picture (the rest of OpenLP's web remote) are not
there; OpenWorship's own `/remote` page does those.

## The control API

On OpenWorship's own port (4317 unless changed in Settings → Network access or taken by another program), always available:

```
POST /api/control/<action>
POST /api/control/<action>/<number or text>
POST /api/control            {"action": "<action>", ...}
GET  /api/control/state
```

| Action | What it does |
| --- | --- |
| `next-slide`, `prev-slide` | Next / previous slide of the live item (with the "at the end" setting, like the arrow keys) |
| `next-item`, `prev-item` | The next / previous service item goes live (Shift+Down / Shift+Up) |
| `item/3` | Service item 3 (counted from 1) goes live |
| `slide/2` | Slide 2 (counted from 1) of the live item |
| `section/C`, `section/V2`, `section/B` | The verse, chorus, bridge... keys: the nearest repetition of that section |
| `blank`, `theme`, `desktop` | Black screen / theme only / show the desktop (always sets it) |
| `show` | Show the slide again (unblank) |
| `toggle-blank`, `toggle-theme`, `toggle-desktop` | On, or back to the slide (the "." key) |
| `clear-text` | Hide the text, keep the background |
| `alert/Car%201234` or `alert` with `{"text": "Car 1234"}` | Show an alert (it clears itself after the alert time) |
| `clear-alert` | Remove the alert now |
| `go-live` | What is in Preview goes live |
| `undo` | Back to the slide shown before the last change |

The number or text can also be sent as `?n=3`, `?tag=C`, `?text=...` or in a JSON body
(`{"n": 3}`, `{"tag": "C"}`, `{"text": "..."}`). Unknown actions answer `400`.

Every action answers with the same small summary as `GET /api/control/state`, for button
feedback:

```
{
  "display": "show",            // show | blank | theme | desktop | text-hidden
  "blank": false,
  "live": { "n": 2, "title": "Исусе, Ти си мой Бог", "kind": "song",
            "slide": 3, "slides": 7, "tag": "C1" },
  "preview": { "title": "Йоан 3:16", "kind": "bible" },
  "service": [ { "n": 1, "title": "...", "kind": "song", "live": false }, ... ],
  "alert": null
}
```

`live.n` is the item's place in the service (null when it went live from the library);
`kind` is `song`, `bible`, `custom`, `video`, `image`, `presentation` or `web`.

Examples:

```sh
curl -X POST http://192.168.1.10:4317/api/control/next-slide
curl -X POST http://192.168.1.10:4317/api/control/section/C
curl -X POST -H "Authorization: Bearer <key>" http://192.168.1.10:4317/api/control/item/4
curl -X POST -H "Content-Type: application/json" -d '{"text":"Паркинг: кола CA 1234"}' \
     http://192.168.1.10:4317/api/control/alert
```

### Companion's Generic HTTP module

For the section keys (verse 1, chorus, bridge) and alerts, which the OpenLP module doesn't have:

1. *Connections* → add **Generic HTTP Requests**. *Base URL*: `http://<OpenWorship computer>:4317/api/control/`.
2. A button → *Press actions* → **POST** → *URI*: `section/C` (or `next-slide`, `item/3`,
   `toggle-blank`...). With a network password set, add the header
   `{"Authorization": "Bearer <key>"}` in the action's header field.
3. For feedback, newer versions of the module can keep the JSON answer in a variable;
   `display`, `live.tag` and `live.n` are the useful parts.

### Stream Deck without Companion

Stream Deck plugins that send HTTP requests (for example "API Ninja" / "Web Requests") work:
method POST, URL `http://<computer>:4317/api/control/<action>`, and the `Authorization` header
when a password is set. Elgato's own "Website" action only opens pages (GET), which change
nothing here.

## MIDI

Built in, and off until it is switched on. (On Linux, building needs `libasound2-dev`.)

Settings → Integrations → **MIDI triggers**: switch on, choose the input (empty = the first one
found), and write one mapping per line:

```
note 36 next-slide
note 37 prev-slide
note 38 toggle-blank
note 40 section V1
note 41 section C
note 42 ch10 next-item       # only on MIDI channel 10
cc 64 next-slide             # sustain pedal as a page turner
program 0 item 1             # program changes pick service items
program 1 item 2
note 50 alert Паркинг
```

- `note`: a Note On (velocity 0 counts as a Note Off and does nothing).
- `cc`: a Control Change with a value of 64 or more (a button press; the release does nothing).
- `program`: a Program Change.
- `ch1`…`ch16` limits a line to one channel; without it any channel matches.

A device plugged in after OpenWorship started is found by pressing **Look again** beside the MIDI
input (or switching MIDI off and on). Nothing polls for devices in the background.

## OSC

Needs OpenWorship built with the `osc` feature (`cargo build --release --features osc`).

Settings → Integrations → **OSC triggers**: switch on and choose the UDP port (8000).
Addresses are `/openworship/<action>`, with the same action names as the control API:

```
/openworship/next-slide
/openworship/prev-item
/openworship/item 3            (an int or float argument)
/openworship/item/3            (or in the address)
/openworship/section "C"
/openworship/alert "Car 1234"
/openworship/toggle-blank
```

Buttons on TouchOSC and the like send `1` when pressed and `0` when let go; a message whose
first argument is `0` does nothing (for actions without a number or text). Bundles are
understood.

Devices that can't choose their addresses get fixed ones, one per line in Settings:

```
/1/push1 next-slide
/1/push2 prev-slide
/1/push5 item 1
```

OSC has no password. With *Other computers allowed to send* empty, OpenWorship listens on
`127.0.0.1` only (Companion or a bridge on the same computer). List the IP addresses of the
sound desk or tablet to accept them too; everything else is ignored.

## OBS scene switching

OBS 28 and later have OBS WebSocket (version 5) built in.

1. In OBS: *Tools* → *WebSocket Server Settings* → tick *Enable WebSocket server*; note the
   port (4455) and the password (*Show Connect Info*).
2. In OpenWorship: Settings → Integrations → **Switch OBS scenes when something else goes live**.
   *OBS computer*: `127.0.0.1` when OBS runs on the same computer, otherwise its address.
   Type the port and password, press **Test connection**: the scene lists fill in.
3. Choose a scene for each kind: Song, Bible, Custom slide, Video, Pictures, Presentation, and
   Blank (black, theme or desktop screen, or nothing live). Leave one at "(leave as it is)" to
   not touch OBS for that kind. Save.

The scene changes only when the **kind** changes: the next slide or another song keeps the
scene, a Bible passage after a song switches it. So a scene the operator picks by hand in OBS
stays until the next change of kind. It is OBS's program scene that is switched.

The connection to OBS is made at the first switch and kept while OBS keeps it. When OBS isn't
running the next switch simply tries again; nothing retries in the background. The last scene
switched to, and the last problem (OBS not running, wrong password, no such scene), are shown
in Settings.

The words themselves go into OBS with the browser source (`/obs`) or the text files, see the
OBS part of the README.

## Low-power mode

Not an integration but in the same spirit: Settings → General → **Low-power mode** turns off
fades, animations, shadows under panels and blurred backgrounds on every page (console,
projector, stage, OBS, phone), for old graphics chips such as the GMA 4500MHD in a ThinkPad
X200s. The theme's outline and shadow on the slide text stay, and a scrolling ticker still
scrolls.
