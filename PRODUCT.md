# Product

<!-- impeccable:product-schema 1 -->

## Platform

web

## Users

Churches that project song lyrics, Bible passages and announcements during services, mostly with OpenLP today. The person at the console is usually a volunteer, often not technical, working in a dim room on whatever laptop the church has (the reference machine is a ThinkPad X200s: Core 2 Duo, 4 GB, 64-bit Windows 10, 1280x800). Musicians and the preacher read the stage monitor or a phone; one person may drive slides from a phone.

Bulgarian is the main language; English is the second. Seven more have files of their own (README, Languages).

## Product Purpose

OpenWorship replaces OpenLP's console while reading and writing OpenLP's own Data folder: songs, Bibles, themes, custom slides, media and service files stay where they are, and OpenLP can still open everything. Success: a church switches without migrating anything, and the service runs faster and more reliably on old hardware.

## Positioning

It works on the church's existing OpenLP data in place (a superset: OpenWorship's extras live in openworship_*.json sidecar files that OpenLP ignores). A rewrite in Rust and Svelte, served to a browser, so the projector, stage monitor, phone remote and OBS are pages any device on the church Wi-Fi can open.

## Operating Context

- Operator console at /control (Classic and Show layouts), projector at /display, stage monitor and chords at /stage (/chords opens it in chords mode), phone remote at /remote, OBS at /obs.
- Planning Center plans and OpenLP .osz service files.
- Distributed as a Windows installer (per user, no administrator password, optional desktop shortcut and start with Windows) and as a zip; updates replace the program and keep settings (%LOCALAPPDATA%\OpenWorship and OpenLP's Data folder).
- Unsigned builds: Windows SmartScreen asks once per version ("More info", then "Run anyway").

## Capabilities and Constraints

- Must stay lean on the reference laptop: no heavy pages, no web fonts the laptop must fetch.
- OpenLP must still read everything OpenWorship writes.
- Bundles mpv (video and audio) under its own licence.
- Open decision: the project's own licence (none chosen yet); do not state one.

## Brand Commitments

- Name: OpenWorship. No organisation byline on public pages.
- The app's own look: charcoal dark UI, blue accent, a red dot for what is live, section colours (verse blue, chorus amber, bridge violet), the system UI font.

## Evidence on Hand

- The app itself and its pages. No users, testimonials, benchmarks or download counts exist; never invent them.
- Screenshots under outputs/ contain real church songs and themes: do not publish them.

## Product Principles

1. The church's data stays the church's: open it in place, never lock it in.
2. A volunteer must never be stuck: plain words, visible keys, nothing hidden behind expertise.
3. Lean beats lavish: every feature has to run on the old laptop.
4. Bulgarian first, always complete in English too.
5. Progressive disclosure over closed boxes: 1-click defaults on the surface, per-item choices where you act, and safe local-only escape hatches in Settings for external tools (`yt-dlp`, `mpv`, browsers) so real-world edge cases never require a new release.
