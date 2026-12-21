# 12 — Planning Center credentials shared with OpenLP's settings

Branch: `worktree-agent-a827a9d2e7d3dc3e4` (off `round4`, not merged, not pushed).

## What OpenLP stores, and where

OpenLP 3 keeps two plain string settings, `planningcenter/application_id` and `planningcenter/secret`, both defaulting to `''`:
- defaults: [openlp/core/common/settings.py](https://gitlab.com/openlp/openlp/-/blob/master/openlp/core/common/settings.py)
- read and written by the settings tab: [openlp/plugins/planningcenter/lib/planningcentertab.py](https://gitlab.com/openlp/openlp/-/blob/master/openlp/plugins/planningcenter/lib/planningcentertab.py) (`load`/`save`), and used by [planningcenterplugin.py](https://gitlab.com/openlp/openlp/-/blob/master/openlp/plugins/planningcenter/planningcenterplugin.py)

They go through Qt's QSettings with organisation `OpenLP` and application `OpenLP` ([openlp/core/app.py](https://gitlab.com/openlp/openlp/-/blob/master/openlp/core/app.py)):

| Setup | Where | Handled |
|---|---|---|
| Windows, installed | Registry `HKEY_CURRENT_USER\Software\OpenLP\OpenLP\planningcenter`, values `application_id` and `secret`, REG_SZ. OpenLP's own registry migration code in settings.py uses `SOFTWARE\OpenLP\OpenLP` under HKCU. | Read + write (windows-sys, already in the dependency tree) |
| Portable OpenLP (`--portable`) | INI `<portable folder>\Data\OpenLP.ini` (`setup_portable_settings` in app.py). The data folder is that same `Data` folder, so `OpenLP.ini` next to the songs means portable OpenLP. | Read + write |
| Linux | QSettings' native format is INI: `~/.config/OpenLP/OpenLP.conf` (`~/.config/openlp/openlp.conf` is also checked) | Read + write, only if the file exists |
| macOS | Binary plist managed by cfprefsd (`org.openlp.OpenLP`) | Skipped on purpose: writing behind cfprefsd is unreliable and needs a plist library. The override below still works there. |

How QSettings encodes the values (the code follows this):
- **Windows:** a string is stored as REG_SZ (REG_BINARY only if it holds a NUL). A string that starts with `@` is stored as `@@…`.
- **INI files:** Qt quotes a value that contains `,`, `;` or `=`, or that starts or ends with a space. It backslash-escapes `"`, `\` and control characters, and writes `\xNN` for other characters. When reading, an unquoted `;` starts a comment and an unquoted `,` makes the value a list.
- **What OpenWorship writes:** non-ASCII characters as `\x` escapes, which both Qt 5 (OpenLP 3.1) and Qt 6 (OpenLP 3.2+) read.

The real data copy holds settings backups (`<date>.conf`, which OpenLP writes when it upgrades). They confirm the section and key names: one has `[planningcenter]` with `application_id`, `secret` and `status`. I looked only at key names and value lengths. The Windows backups use CRLF line endings.

## Precedence

This order is documented in a comment on `PcoClient::with_openlp` in `src/pco.rs`:

1. OpenLP's settings, when both values are filled in.
2. `openworship_pco.json` in the data folder. This covers older installs, computers without OpenLP, and cases where OpenLP's settings couldn't be written.
3. The `PCO_APP_ID` / `PCO_SECRET` environment variables (for testing).

How connecting and disconnecting behave:
- **Connect** writes both 1 and 2. If OpenLP's settings can't be written, the sidecar is still saved and the status carries `openlp_error`. The UI adds a note about it to the connect message.
- **Disconnect** empties both OpenLP values (OpenLP does the same when they are cleared) and removes the sidecar. Nothing is written if OpenLP had no credentials.
- **Changes made in OpenLP while OpenWorship runs:** `/api/pco/status` re-reads OpenLP's settings, so the new credentials are used the next time the console asks for the status.

What gets written in an INI file:
- Only `application_id` and `secret` in the `[planningcenter]` section change. Everything else stays byte for byte, including CRLF line endings, a BOM, `key = value` spacing, other sections and the `status` variant.
- A missing key is added after the section's last entry. A missing section is added at the end of the file.
- The write is atomic (`atomic::write_private`). The file's Unix permissions are restored afterwards, and a symlink is written through rather than replaced.

Overrides:
- `OPENWORSHIP_OPENLP_SETTINGS=<ini file>` uses that file instead. Setting it to `off` turns sharing off.
- On Windows, `OPENWORSHIP_OPENLP_REGISTRY_KEY=<key under HKCU>` replaces `Software\OpenLP\OpenLP`.
- Test builds never read the real registry or the home folder.

## Files changed

- `src/openlp_settings.rs` (new): finds OpenLP's settings; Qt-compatible INI reader, editor and escaper; Windows registry access; tests.
- `src/pco.rs`: the precedence above; connect and disconnect also write OpenLP's settings; new status fields `shared_with_openlp` and `openlp_error`; tests.
- `src/main.rs`: module declaration.
- `Cargo.toml` / `Cargo.lock`: `windows-sys` 0.61, Windows only, with features Win32_Foundation, Win32_Security and Win32_System_Registry. It was already in the lock file through other crates; this adds one line to the lock file.
- `web/src/components/SettingsDialog.svelte`: one hint line ("shared with OpenLP"), plus the write-failure note added to the existing connect and disconnect messages. This is deliberately small (+10/−2) because the dialog was redesigned in the main tree.
- `web/src/views/Control.svelte` (the PCO modal): the same hint and note.
- `web/src/lib/i18n.js`: `pco_shared_openlp` and `pco_openlp_write_failed`, in en and bg.

## Tests

- **`cargo test --release`:** 288 passed, 0 failed, 5 ignored. There are 11 new tests:
  - INI reading: other sections, CRLF, BOM, comments, quoted values, lists, `@Invalid()`, `@@`, and a quoted value across a line break.
  - Qt escape round trips, including non-ASCII, emoji, control characters and the rule that a hex digit after an escape is escaped too.
  - Byte-exact updates, adding missing keys and sections, and duplicate sections.
  - INI file write, read and clear; permissions kept; detection of a portable `OpenLP.ini`.
  - PcoClient: precedence, picking up changes made in OpenLP, connect and disconnect through to the INI file, and a failed OpenLP write that still saves the sidecar.
  - A Windows-only registry round trip in a throwaway `HKCU\Software\OpenWorshipTest-<uuid>` key.
- **`cargo check --release --target x86_64-pc-windows-gnu`:** passes, and the Windows test binary builds (`cargo test --no-run`).
- **web:** `npm test` passes 179 of 179, and `npm run build` passes.
- **End to end with the release binary, on temp files only:**
  - Setup: a temp data folder, and `OPENWORSHIP_OPENLP_SETTINGS` pointing at a temp `OpenLP.conf` with CRLF line endings and fake values. `PCO_BASE_URL` pointed at a dead local port, so nothing reached Planning Center.
  - The status picked up OpenLP's credentials.
  - POST `/api/pco/config` changed exactly the two lines and kept CRLF and the 644 file mode.
  - DELETE emptied both values and removed the sidecar.

## Not verified

- **Registry code on real Windows:** it has not run anywhere, because Wine isn't installed here; it only compiles. To check it on the Windows PC, run `cargo test registry_write_read_clear`.
- **OpenLP reading the values:** I haven't seen OpenLP itself read what OpenWorship writes, on Windows, portable or Linux. To check: connect in OpenWorship, then open OpenLP > Settings > Planning Center.
- **OpenLP must have run once:** on Windows, OpenWorship finds OpenLP's settings only if `HKCU\Software\OpenLP\OpenLP` exists, which happens after OpenLP's first start. OpenLP's Planning Center plugin may also be inactive; the user enables it in OpenLP's plugin list.
- **OpenLP's settings dialog open at the same time:** if OpenWorship changes the credentials while that dialog is open, saving the dialog writes OpenLP's old values back. OpenWorship then takes those on its next status check.
- **macOS:** credentials are not shared with OpenLP there (see the table above).
- **Connect followed by a failed Planning Center check:** the failure message is shown and the credentials stay saved, as before. Now OpenLP gets them too.
