#!/usr/bin/env python3
"""Load and save everything through a running OpenWorship's HTTP API, the way its console does
when an operator opens an editor and presses Save without changing anything (standard library
only).

    python3 -I resave.py <base URL, e.g. http://127.0.0.1:4405> <out folder> [--service-songs N]

* every song: GET /api/songs/{id}/edit, the song editor's own clean-up, PUT /api/songs/{id}
* every song's first slide: Quick Edit with the same text
* every custom slide: GET /api/custom/{id}, the custom editor's text round trip, PUT
* every theme: GET /api/themes/{name}, PUT /api/themes/{name}
* a service with songs, custom slides and Bible passages from every Bible: built through the
  API, saved with GET /api/service/export.osz (kept as <out>/service.osz) and opened again
  with POST /api/service/import-osz.

Writes <out>/resave.json: counts, failures, and what came back from the service round trip.
"""
import json
import re
import sys
import urllib.error
import urllib.parse
import urllib.request

BASE = sys.argv[1].rstrip("/") if len(sys.argv) > 1 else "http://127.0.0.1:4405"
OUT = sys.argv[2] if len(sys.argv) > 2 else "."
SERVICE_SONGS = int(sys.argv[sys.argv.index("--service-songs") + 1]) if "--service-songs" in sys.argv else 40
# A folder of OpenLyrics files (OpenLP's own export): import them with the song import wizard's
# API (preview, then commit), and write <out>/openworship-import.json: file name -> new song id.
IMPORT_DIR = sys.argv[sys.argv.index("--import-openlyrics") + 1] if "--import-openlyrics" in sys.argv else None


def call(method, path, body=None, raw=None, ctype="application/json"):
    data = raw if raw is not None else (json.dumps(body).encode("utf-8") if body is not None else None)
    req = urllib.request.Request(BASE + path, data=data, method=method)
    if data is not None:
        req.add_header("Content-Type", ctype)
    with urllib.request.urlopen(req, timeout=300) as r:
        payload = r.read()
        if r.headers.get("Content-Type", "").startswith("application/json"):
            return json.loads(payload)
        return payload


def q(s):
    return urllib.parse.quote(s, safe="")


report = {"songs": {"saved": 0, "failed": []}, "quick_edit": {"saved": 0, "skipped": 0, "failed": []},
          "custom": {"saved": 0, "skipped": [], "failed": []}, "themes": {"saved": 0, "failed": []}, "service": {}}

# Songs, as SongEditorModal.svelte loads and saves them.
songs = call("GET", "/api/songs?q=&limit=10000")
song_ids = sorted(s["id"] for s in songs)
for sid in song_ids:
    try:
        data = call("GET", f"/api/songs/{sid}/edit")
        authors = [{"name": n, "type": (data.get("author_types") or [])[i] if i < len(data.get("author_types") or []) else ""}
                   for i, n in enumerate(data.get("authors") or [])]
        draft = dict(data)
        for k in ("alternate_title", "copyright", "ccli_number", "theme_name", "comments"):
            draft[k] = data.get(k) or ""
        draft["songbooks"] = data.get("songbooks") or []
        draft["topics"] = data.get("topics") or []
        rows = [a for a in authors if a["name"].strip()]
        payload = dict(draft)
        payload["authors"] = [a["name"].strip() for a in rows]
        payload["author_types"] = [a["type"] or "" for a in rows]
        payload["songbooks"] = [b for b in draft["songbooks"] if b["name"].strip()]
        call("PUT", f"/api/songs/{sid}", payload)
        report["songs"]["saved"] += 1
    except (urllib.error.URLError, ValueError, KeyError) as e:
        report["songs"]["failed"].append([sid, str(e)])

# Quick Edit of each song's first slide with its own text (live screen's "edit this slide").
for sid in song_ids:
    try:
        item = call("GET", f"/api/songs/{sid}")
        slide = next((s for s in item["slides"] if s.get("openlp_key")), None)
        if slide is None:
            report["quick_edit"]["skipped"] += 1
            continue
        call("POST", f"/api/songs/{sid}/quick-edit",
             {"openlp_key": slide["openlp_key"], "raw_text": slide["raw_text"], "original_raw_text": slide["raw_text"]})
        report["quick_edit"]["saved"] += 1
    except (urllib.error.URLError, ValueError, KeyError) as e:
        report["quick_edit"]["failed"].append([sid, str(e)])


# Custom slides, as the console's custom editor does (web/src/lib/console/custom.svelte.js, edit / saveDraft).
def custom_text_to_slides(text):
    return [x.strip() for x in re.split(r"\n\s*(?:\[===\]\s*\n|\n)", text) if x.strip()]


for c in call("GET", "/api/custom?q="):
    cid = c["id"]
    try:
        item = call("GET", f"/api/custom/{cid}")
        text = "\n\n".join(s["raw_text"] for s in item["slides"])
        slides = custom_text_to_slides(text)
        if not item["title"].strip() or not slides:
            report["custom"]["skipped"].append([cid, "the editor refuses to save it (no title or no slide text)"])
            continue
        if len(slides) != len(item["slides"]):
            report["custom"].setdefault("slide_count_changed", []).append([cid, len(item["slides"]), len(slides)])
        call("PUT", f"/api/custom/{cid}", {"title": item["title"].strip(), "slides": slides,
                                           "credits": item.get("subtitle") or "", "theme_name": item.get("theme_name") or ""})
        report["custom"]["saved"] += 1
    except (urllib.error.URLError, ValueError, KeyError) as e:
        report["custom"]["failed"].append([cid, str(e)])

# Themes.
themes = call("GET", "/api/themes")
for t in themes:
    name = t["name"]
    try:
        theme = call("GET", f"/api/themes/{q(name)}")
        call("PUT", f"/api/themes/{q(name)}", theme)
        report["themes"]["saved"] += 1
    except (urllib.error.URLError, ValueError, KeyError) as e:
        report["themes"]["failed"].append([name, str(e)])

# An alert, and a song shown live (recorded in songusage.sqlite when Song Usage is on).
alert = call("POST", "/api/alerts", {"text": "Колата с номер СА 1234 АВ да бъде преместена"})
call("POST", "/api/live", {"item": call("GET", f"/api/songs/{song_ids[0]}"), "slide_index": 0})
call("POST", "/api/live", {"item": call("GET", f"/api/songs/{song_ids[-1]}"), "slide_index": 0})

# A folder and a picture in the Images library (images.sqlite, OpenLP's Path JSON).
import base64
import os
png = os.path.abspath(os.path.join(OUT, "Снимка за проверка.png"))
with open(png, "wb") as f:
    f.write(base64.b64decode("iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mNk+M9QDwADhgGAWjR9awAAAABJRU5ErkJggg=="))
folder = call("POST", "/api/images/folders", {"name": "Проверка"})
call("POST", "/api/images/add", {"paths": [png], "folder_id": folder["id"]})

# Theme files (.otz) as OpenWorship exports them, for OpenLP's own theme import: up to six
# themes of each background type (an image or video background goes in the zip).
os.makedirs(os.path.join(OUT, "otz"), exist_ok=True)
by_type = {}
for t in sorted(themes, key=lambda t: t["name"]):
    by_type.setdefault(t.get("background_type"), []).append(t)
sample = [t for typ, ts in by_type.items() for t in ts[:6]]
for t in sample:
    data = call("GET", f"/api/themes/{q(t['name'])}/export.otz")
    with open(os.path.join(OUT, "otz", f"{len(os.listdir(os.path.join(OUT, 'otz')))}.otz"), "wb") as f:
        f.write(data)
report["themes"]["exported_otz"] = len(sample)

# A service: songs, custom slides, a Bible passage from every Bible.
call("POST", "/api/service/clear", {})
added = []
for sid in song_ids[:SERVICE_SONGS]:
    item = call("GET", f"/api/songs/{sid}")
    call("POST", "/api/service/add", item)
    added.append(("song", sid, item["title"], len(item["slides"])))
for c in call("GET", "/api/custom?q="):
    item = call("GET", f"/api/custom/{c['id']}")
    if item["slides"]:
        call("POST", "/api/service/add", item)
        added.append(("custom", c["id"], item["title"], len(item["slides"])))
for b in call("GET", "/api/bibles"):
    for ref in ("Йоан 3:16-18", "Псалм 23", "1 Кор 13:4-7", "John 3:16"):
        try:
            item = call("GET", f"/api/bibles/{q(b['id'])}/lookup?ref={q(ref)}")
        except urllib.error.HTTPError:
            continue
        call("POST", "/api/service/add", item)
        added.append(("bible", b["id"], item["title"], len(item["slides"])))
        break
osz = call("GET", "/api/service/export.osz")
with open(f"{OUT}/service.osz", "wb") as f:
    f.write(osz)
back = call("POST", "/api/service/import-osz", raw=osz, ctype="application/octet-stream")
items_back = call("GET", "/api/state").get("service") or []
report["service"] = {
    "added": len(added),
    "kinds": {k: sum(1 for a in added if a[0] == k) for k in ("song", "custom", "bible")},
    "osz_bytes": len(osz),
    "reopened_items": len(items_back),
    "reopened_skipped": back.get("skipped"),
    # Songs the service didn't match in the library and added again (should be none).
    "reopened_added_songs": back.get("added_songs"),
    "titles_differ": [[a[2], b.get("title")] for a, b in zip(added, items_back) if a[2] != b.get("title")],
    "slide_counts_differ": [
        [a[0], a[2], a[3], len(b.get("slides", []))]
        for a, b in zip(added, items_back) if a[3] != len(b.get("slides", []))
    ],
}

if IMPORT_DIR:
    preview = call("POST", "/api/songs/import/preview", {"format": "open_lyrics", "paths": [IMPORT_DIR]})
    files = [f for f in preview["files"] if f["file"].endswith(".xml")]
    songs, names = [], []
    for f in files:
        for p in f["songs"]:
            songs.append(p["song"])
            names.append(f["file"].replace("\\", "/").rsplit("/", 1)[-1])
    errors = [[f["file"], f["errors"]] for f in files if f["errors"]]
    res = call("POST", "/api/songs/import/commit", {"songs": songs})
    mapping = {n: r["id"] for n, r in zip(names, res["results"]) if "id" in r}
    with open(f"{OUT}/openworship-import.json", "w", encoding="utf-8") as f:
        json.dump(mapping, f)
    report["openlyrics_import"] = {"files": len(files), "songs": len(songs), "imported": res["imported"],
                                   "file_errors": errors, "failed": [r for r in res["results"] if "id" not in r]}

with open(f"{OUT}/resave.json", "w", encoding="utf-8") as f:
    json.dump(report, f, ensure_ascii=False, indent=1)
print(json.dumps({k: {kk: (len(vv) if isinstance(vv, list) else vv) for kk, vv in v.items()} for k, v in report.items()}, ensure_ascii=False))
