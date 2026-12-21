"""Read an OpenLP Data folder (and a service file) back with OpenLP 3's own code.

Run with the Python of a virtualenv that has OpenLP's dependencies (PyQt5, SQLAlchemy 2.0,
lxml, alembic, chardet, QtAwesome, ...), isolated, with OpenLP's source as an argument:

    QT_QPA_PLATFORM=offscreen <venv>/bin/python -I check_openlp.py <OpenLP source> <Data folder> [service.osz] [--report out.json]

The Data folder is never written: each database is first copied to a scratch folder, and
OpenLP's settings live in a scratch INI file. Checks, as OpenLP 3 does when it starts and
shows things:

* songs.sqlite / custom.sqlite: opened with OpenLP's DBManager (its init_schema and schema
  upgrade), schema compared with a database OpenLP creates itself (tables, columns, types,
  NOT NULL, primary keys, indexes);
* every song loaded with OpenLP's SQLAlchemy models (authors with their types, songbooks,
  topics, media files), its lyrics read with SongXML.get_verses as the song list's preview and
  the live screen do, its verse order checked, and the song exported with OpenLyrics.song_to_xml
  and read back with OpenLyrics.xml_to_song (what a service file carries);
* every custom slide loaded with OpenLP's model and read with CustomXML.get_verses;
* every theme folder loaded the way ThemeManager does (Theme.load_theme on <name>/<name>.json),
  its fields compared with OpenLP's default theme (names and types) and its background file;
* the service file: opened as ServiceManager.load_file does, every item read with
  ServiceItem.set_from_service, every song item's OpenLyrics text (xml_version) parsed by
  OpenLyrics.xml_to_song into a scratch copy of the song database.
"""
import json
import os
import shutil
import sys
import tempfile
import traceback
import zipfile

SRC = sys.argv[1]
DATA = sys.argv[2]
OSZ = sys.argv[3] if len(sys.argv) > 3 and not sys.argv[3].startswith("--") else None
REPORT = sys.argv[sys.argv.index("--report") + 1] if "--report" in sys.argv else None
# Write every song as OpenLP's OpenLyrics export (<dir>/<id>.xml), and what OpenLP's own
# OpenLyrics import makes of each file (<dir>/openlp-import.json), for the import comparison.
EXPORT_DIR = sys.argv[sys.argv.index("--export-openlyrics") + 1] if "--export-openlyrics" in sys.argv else None
# <file -> song id> of the songs OpenWorship imported from those files: compare them with
# OpenLP's own import of the same files.
COMPARE = sys.argv[sys.argv.index("--compare-import") + 1] if "--compare-import" in sys.argv else None
# A folder of .otz files (OpenWorship's theme export) to open with OpenLP's theme import.
OTZ_DIR = sys.argv[sys.argv.index("--otz-dir") + 1] if "--otz-dir" in sys.argv else None
sys.path.insert(0, SRC)
os.environ.setdefault("QT_QPA_PLATFORM", "offscreen")

SCRATCH = tempfile.mkdtemp(prefix="openlp-check-")

from PyQt5 import QtCore, QtWidgets  # noqa: E402

app = QtWidgets.QApplication([])
from openlp.core.common.registry import Registry  # noqa: E402
from openlp.core.common.settings import Settings  # noqa: E402

# OpenLP's settings in a scratch INI file, never the user's real ones.
Settings.setDefaultFormat(Settings.IniFormat)
Settings.set_filename(os.path.join(SCRATCH, "openlp.conf"))
Registry.create()
settings = Settings()
settings.setValue("advanced/data path", os.path.join(SCRATCH, "data"))
Registry().register("settings", settings)
Registry().register("application", app)
from openlp.core.display.screens import ScreenList  # noqa: E402
from openlp.core.state import State  # noqa: E402

State().load_settings()  # ServiceItem asks it whether media (background audio) is available


class PageSplitter:
    """Stands in for OpenLP's renderer, which fits text to the theme on a real screen: here
    each optional split is a page. Enough to build a service item's slides."""

    def format_slide(self, text, item):
        return [p.strip("\n") for p in text.split("[---]")]


Registry().register("renderer", PageSplitter())

ScreenList.create(app)  # Theme() sizes its default text areas from the screen

from sqlalchemy import create_engine, inspect  # noqa: E402
from openlp.core.db.manager import DBManager  # noqa: E402
from openlp.core.lib.serviceitem import ServiceItem  # noqa: E402
from openlp.core.lib.theme import Theme  # noqa: E402
from openlp.core.common.json import OpenLPJSONDecoder  # noqa: E402
from openlp.plugins.songs.lib import VerseType, upgrade as songs_upgrade  # noqa: E402
from openlp.plugins.songs.lib import db as songs_db  # noqa: E402
from openlp.plugins.songs.lib.openlyricsxml import OpenLyrics, SongXML  # noqa: E402
from openlp.plugins.custom.lib import db as custom_db  # noqa: E402
from openlp.plugins.custom.lib.customxmlhandler import CustomXML  # noqa: E402

report = {"openlp_source": SRC, "data": DATA, "problems": [], "counts": {}}


def problem(kind, what, detail):
    report["problems"].append({"kind": kind, "what": what, "detail": detail})


def scratch_copy(rel):
    src = os.path.join(DATA, rel)
    dst = os.path.join(SCRATCH, rel.replace(os.sep, "_"))
    shutil.copyfile(src, dst)
    return dst


def schema_of(url):
    eng = create_engine(url)
    ins = inspect(eng)
    out = {}
    for t in ins.get_table_names():
        cols = {c["name"]: (str(c["type"]).upper(), bool(c["nullable"]), c.get("primary_key", 0)) for c in ins.get_columns(t)}
        pk = tuple(ins.get_pk_constraint(t).get("constrained_columns") or ())
        idx = sorted((i["name"], tuple(i["column_names"]), bool(i["unique"])) for i in ins.get_indexes(t))
        fks = sorted((tuple(f["constrained_columns"]), f["referred_table"], tuple(f["referred_columns"])) for f in ins.get_foreign_keys(t))
        out[t] = {"columns": cols, "pk": pk, "indexes": idx, "fks": fks}
    eng.dispose()
    return out


def compare_schema(name, init_schema, db_path, base=None):
    fresh = os.path.join(SCRATCH, f"fresh-{name}.sqlite")
    if base is not None:
        # init_schema of Media / Presentations ignores its URL (it opens the data folder's).
        eng = create_engine(f"sqlite:///{fresh}")
        base.metadata.create_all(eng)
        eng.dispose()
    else:
        init_schema(f"sqlite:///{fresh}")
    want, have = schema_of(f"sqlite:///{fresh}"), schema_of(f"sqlite:///{db_path}")
    for t, w in want.items():
        h = have.get(t)
        if h is None:
            problem("schema", f"{name}.{t}", "table missing")
            continue
        for c, spec in w["columns"].items():
            if c not in h["columns"]:
                problem("schema", f"{name}.{t}.{c}", "column missing")
            elif h["columns"][c][:2] != spec[:2]:
                problem("schema", f"{name}.{t}.{c}", f"OpenLP: {spec[:2]}, file: {h['columns'][c][:2]}")
        for c in h["columns"]:
            if c not in w["columns"]:
                problem("schema", f"{name}.{t}.{c}", "extra column OpenLP doesn't have")
        for k in ("pk", "fks"):
            if w[k] != h[k]:
                problem("schema", f"{name}.{t}", f"{k}: OpenLP {w[k]}, file {h[k]}")
        wi = {i[1:] for i in w["indexes"]}
        hi = {i[1:] for i in h["indexes"]}
        if wi - hi:
            problem("schema", f"{name}.{t}", f"indexes missing: {sorted(wi - hi)}")
    extra = sorted(set(have) - set(want) - {"metadata"})
    if extra:
        problem("schema", name, f"tables OpenLP doesn't have: {extra}")
    return {t: sorted(v["columns"]) for t, v in have.items()}


def check_songs():
    db_path = scratch_copy(os.path.join("songs", "songs.sqlite"))
    report["songs_schema"] = compare_schema("songs", songs_db.init_schema, db_path)
    manager = DBManager("songs", songs_db.init_schema, db_file_path=db_path, upgrade_mod=songs_upgrade)
    if manager.session is None:
        problem("songs", "songs.sqlite", "OpenLP's DBManager could not open it")
        return None
    songs = manager.get_all_objects(songs_db.Song)
    report["counts"]["songs"] = len(songs)
    openlyrics = OpenLyrics(manager)
    exported = 0
    for song in songs:
        what = f"song {song.id} {song.title!r}"
        try:
            # Every column and relation OpenLP's song list, editor and export touch.
            _ = (song.title, song.alternate_title, song.copyright, song.comments, song.ccli_number, song.theme_name,
                 song.search_title, song.search_lyrics, song.create_date, song.last_modified, song.temporary)
            if not song.title:
                problem("songs", what, "empty title")
            for a_s in song.authors_songs:
                if a_s.author is None:
                    problem("songs", what, "author link to a missing author")
                elif not a_s.author.display_name:
                    problem("songs", what, f"author {a_s.author.id} has no display name")
                if a_s.author_type is not None:
                    # The song editor and footer show the type through this (ValueError if unknown).
                    songs_db.AuthorType.get_translated_type(a_s.author_type)
            for e in song.songbook_entries:
                if e.songbook is None:
                    problem("songs", what, "songbook entry for a missing songbook")
            _ = [t.name for t in song.topics]
            _ = [(m.file_path, m.file_hash, m.type) for m in song.media_files]
            verses = SongXML().get_verses(song.lyrics)
            if not verses:
                problem("lyrics", what, f"SongXML.get_verses found no verse in {song.lyrics[:120]!r}")
            for attrib, text in verses:
                if not attrib.get("type") or not attrib.get("label"):
                    problem("lyrics", what, f"verse without type/label: {dict(attrib)}")
                elif VerseType.from_tag(attrib["type"], None) is None and VerseType.from_string(attrib["type"], None) is None:
                    problem("lyrics", what, f"verse type OpenLP doesn't know: {attrib['type']!r}")
            # The live screen's slide data (SongMediaItem.generate_slide_data) follows verse_order.
            if song.verse_order:
                keys = {(v[0]["type"][0].lower() + v[0]["label"]).lower() for v in verses if v[0].get("type")}
                for tok in song.verse_order.lower().split():
                    if not any(k.startswith(tok[0]) and (tok[1:] == "" or k[1:] == tok[1:]) for k in keys):
                        report.setdefault("verse_order_unmatched", []).append([song.id, tok])
            xml = openlyrics.song_to_xml(song)
            if xml:
                exported += 1
        except Exception as e:  # noqa: BLE001
            problem("songs", what, f"{type(e).__name__}: {e}\n{traceback.format_exc(limit=3)}")
    report["counts"]["songs_exported_openlyrics"] = exported
    return manager


def song_fields(song):
    """A song as OpenLP's models hold it, for comparing two imports of the same file."""
    verses = [[v[0].get("type"), v[0].get("label"), v[0].get("lang"), v[1]] for v in SongXML().get_verses(song.lyrics)]
    return {
        "title": song.title, "alternate_title": song.alternate_title or "", "search_title": song.search_title,
        "search_lyrics": song.search_lyrics, "verse_order": song.verse_order or "", "copyright": song.copyright or "",
        "comments": song.comments or "", "ccli_number": song.ccli_number or "", "verses": verses,
        "authors": sorted([a.author.display_name, a.author_type or ""] for a in song.authors_songs),
        "author_names": sorted([a.author.first_name or "", a.author.last_name or "", a.author.display_name] for a in song.authors_songs),
        "topics": sorted(t.name for t in song.topics),
        "songbooks": sorted([e.songbook.name, e.entry or ""] for e in song.songbook_entries),
        "temporary": bool(song.temporary),
    }


def openlp_file_import(importer, path):
    """OpenLyricsImport.do_import (importers/openlyrics.py) for one file, without its wizard:
    parse without blank text, strip the whitespace around <lines> and <br/>, xml_to_song."""
    from lxml import etree
    from openlp.plugins.songs.lib.importers.openlyrics import OpenLyricsImport
    parser = etree.XMLParser(remove_blank_text=True, remove_pis=True)
    with open(path, "rb") as f:
        root = etree.parse(f, parser).getroot()
    for elem in root.iter("{*}lines"):
        OpenLyricsImport._strip_whitespace(None, elem)
        for subelem in elem.iter("{*}br"):
            OpenLyricsImport._strip_whitespace(None, subelem, subelem.getnext())
    return importer.xml_to_song(etree.tostring(root).decode())


def export_openlyrics(manager):
    """Every song through OpenLP's OpenLyrics export (File > Export), then through OpenLP's own
    OpenLyrics file import (File > Import) into a copy of the same song database, so authors,
    topics and songbooks are found by name as they are for OpenWorship's import."""
    os.makedirs(EXPORT_DIR, exist_ok=True)
    copy = os.path.join(SCRATCH, "openlp-import.sqlite")
    shutil.copyfile(os.path.join(DATA, "songs", "songs.sqlite"), copy)
    target = DBManager("songs", songs_db.init_schema, db_file_path=copy, upgrade_mod=songs_upgrade)
    importer = OpenLyrics(target)
    out = {}
    for song in manager.get_all_objects(songs_db.Song):
        xml = OpenLyrics(manager).song_to_xml(song)
        xml = xml.decode("utf-8") if isinstance(xml, bytes) else xml
        name = f"{song.id}.xml"
        path = os.path.join(EXPORT_DIR, name)
        with open(path, "w", encoding="utf-8") as f:
            f.write(xml)
        try:
            out[name] = song_fields(openlp_file_import(importer, path))
        except Exception as e:  # noqa: BLE001
            problem("openlyrics", name, f"OpenLP's own import failed: {type(e).__name__}: {e}")
    with open(os.path.join(EXPORT_DIR, "openlp-import.json"), "w", encoding="utf-8") as f:
        json.dump(out, f, ensure_ascii=False)
    report["counts"]["openlyrics_exported"] = len(out)


def compare_import(manager):
    """OpenWorship's import of each exported file against OpenLP's import of the same file."""
    with open(COMPARE, encoding="utf-8") as f:
        imported = json.load(f)
    with open(os.path.join(EXPORT_DIR, "openlp-import.json"), encoding="utf-8") as f:
        expected = json.load(f)
    same = 0
    differ = {}
    for name, sid in imported.items():
        song = manager.get_object(songs_db.Song, sid)
        if song is None:
            problem("import", name, f"song {sid} not found")
            continue
        got, want = song_fields(song), expected.get(name)
        if want is None:
            continue
        diffs = [k for k in want if got.get(k) != want[k]]
        if diffs:
            for k in diffs:
                differ.setdefault(k, []).append([name, want[k], got.get(k)])
        else:
            same += 1
    report["counts"]["import_same_as_openlp"] = same
    report["counts"]["import_compared"] = len(imported)
    report["import_differences"] = {k: {"count": len(v), "examples": v[:3]} for k, v in differ.items()}
    for k, v in differ.items():
        problem("import", k, f"{len(v)} songs differ from OpenLP's own import, e.g. {v[0][0]}: OpenLP {str(v[0][1])[:160]!r} OpenWorship {str(v[0][2])[:160]!r}")


def check_custom():
    db_path = scratch_copy(os.path.join("custom", "custom.sqlite"))
    report["custom_schema"] = compare_schema("custom", custom_db.init_schema, db_path)
    manager = DBManager("custom", custom_db.init_schema, db_file_path=db_path)
    slides = manager.get_all_objects(custom_db.CustomSlide)
    report["counts"]["custom_slides"] = len(slides)
    for c in slides:
        what = f"custom {c.id} {c.title!r}"
        try:
            _ = (c.title, c.credits, c.theme_name)
            verses = CustomXML(c.text).get_verses()
            if not verses:
                problem("custom", what, f"CustomXML found no slide in {c.text[:120]!r}")
        except Exception as e:  # noqa: BLE001
            problem("custom", what, f"{type(e).__name__}: {e}")


def check_themes():
    from pathlib import Path
    themes_dir = Path(DATA) / "themes"
    default = Theme()
    default_fields = {k: type(v) for k, v in default.__dict__.items()}
    n = 0
    for d in sorted(p for p in themes_dir.iterdir() if p.is_dir()):
        what = f"theme {d.name!r}"
        js = d / f"{d.name}.json"
        if not js.exists():
            if (d / f"{d.name}.xml").exists():
                report.setdefault("themes_xml_only", []).append(d.name)
            elif d.name in ("temp", "thumbnails"):
                pass  # OpenLP's own working folders
            else:
                problem("themes", what, "no <name>/<name>.json (OpenLP's ThemeManager won't list it)")
            continue
        n += 1
        try:
            raw = js.read_text(encoding="utf-8")
            theme = Theme()
            theme.load_theme(raw, themes_dir)
            data = json.loads(raw)
            if data.get("theme_name") != d.name:
                problem("themes", what, f"theme_name {data.get('theme_name')!r} differs from the folder name")
            for k, v in data.items():
                t = default_fields.get(k)
                if t is None:
                    report.setdefault("theme_unknown_fields", {}).setdefault(k, 0)
                    report["theme_unknown_fields"][k] += 1
                elif v is not None and t is not type(None) and not isinstance(v, t) and not (t is float and isinstance(v, int)) \
                        and not (t is int and isinstance(v, bool) is False and isinstance(v, float) and v.is_integer()) and k != "background_filename":
                    problem("themes", what, f"{k}: {type(v).__name__} {v!r}, OpenLP's default is {t.__name__}")
            missing = sorted(set(default_fields) - set(data) - {"background_filename", "background_source"})
            if missing:
                report.setdefault("theme_missing_fields", {})[d.name] = missing
            if theme.background_type == "image" or theme.background_type == "video":
                bg = theme.background_filename
                if bg and not Path(bg).exists():
                    problem("themes", what, f"background file missing: {bg}")
            _ = theme.export_theme(themes_dir)
        except Exception as e:  # noqa: BLE001
            problem("themes", what, f"{type(e).__name__}: {e}")
    report["counts"]["themes"] = n


def check_other_databases():
    """Alerts, song usage and the Images / Media / Presentations libraries, which OpenWorship
    also writes: schema compared with OpenLP's, every row loaded with OpenLP's models."""
    import importlib
    from openlp.plugins.images.lib import upgrade as images_upgrade
    from openlp.plugins.songusage.lib import upgrade as usage_upgrade
    for plugin, rel, upgrade_mod, classes in (
        ("alerts", "alerts/alerts.sqlite", None, ["AlertItem"]),
        ("songusage", "songusage/songusage.sqlite", usage_upgrade, ["SongUsageItem"]),
        ("images", "images/images.sqlite", images_upgrade, ["Folder", "Item"]),
        ("media", "media/media.sqlite", None, ["Folder", "Item"]),
        ("presentations", "presentations/presentations.sqlite", None, ["Folder", "Item"]),
    ):
        if not os.path.exists(os.path.join(DATA, rel)):
            continue
        what = rel
        try:
            mod = importlib.import_module(f"openlp.plugins.{plugin}.lib.db")
            db_path = scratch_copy(rel)
            if plugin in ("media", "presentations"):
                # Their init_schema opens <data folder>/<plugin>/<plugin>.sqlite whatever it is
                # given: put the copy there (the scratch data folder).
                section = os.path.join(SCRATCH, "data", plugin)
                os.makedirs(section, exist_ok=True)
                shutil.copyfile(db_path, os.path.join(section, f"{plugin}.sqlite"))
                db_path = os.path.join(section, f"{plugin}.sqlite")
            report.setdefault("other_schema", {})[plugin] = compare_schema(plugin, mod.init_schema, db_path, getattr(mod, "Base", None))
            manager = DBManager(plugin, mod.init_schema, db_file_path=db_path, upgrade_mod=upgrade_mod)
            if manager.session is None:
                problem("databases", what, "OpenLP's DBManager could not open it")
                continue
            for cls in classes:
                rows = manager.get_all_objects(getattr(mod, cls))
                report["counts"][f"{plugin}_{cls.lower()}"] = len(rows)
                for r in rows:
                    for col in r.__table__.columns.keys():
                        getattr(r, col)  # PathType columns decode their JSON here
        except Exception as e:  # noqa: BLE001
            problem("databases", what, f"{type(e).__name__}: {e}")


def check_otz():
    """Each .otz through OpenLP's ThemeManager.unzip_theme (Themes > Import), into a scratch
    themes folder, then loaded like any theme and compared with the theme in the Data folder."""
    from pathlib import Path
    import openlp.core.ui.thememanager as tm

    errors = []
    tm.critical_error_message_box = lambda *a, **k: errors.append(a)  # no dialog, just record

    class Manager:
        theme_path = Path(SCRATCH) / "otz-themes"
        log_debug = log_error = log_exception = staticmethod(lambda *a, **k: None)
        over_write_message_box = staticmethod(lambda name: True)

    Manager.theme_path.mkdir()
    n = 0
    for f in sorted(Path(OTZ_DIR).glob("*.otz")):
        before = len(errors)
        name = tm.ThemeManager.unzip_theme(Manager, f)
        if name is None or len(errors) > before:
            problem("otz", f.name, "OpenLP's theme import refused it")
            continue
        n += 1
        js = Manager.theme_path / name / f"{name}.json"
        if not js.exists():
            problem("otz", f.name, f"no {name}/{name}.json after OpenLP unpacked it")
            continue
        theme = Theme()
        theme.load_theme(js.read_text(encoding="utf-8"), Manager.theme_path)
        original = Path(DATA) / "themes" / name / f"{name}.json"
        if original.exists() and json.loads(original.read_text(encoding="utf-8")) != json.loads(js.read_text(encoding="utf-8")):
            problem("otz", f.name, f"theme {name!r} differs from the one in the Data folder")
        if theme.background_type in ("image", "video") and theme.background_filename and not Path(theme.background_filename).exists():
            problem("otz", f.name, f"background {theme.background_filename} not in the theme file")
    report["counts"]["otz_imported_by_openlp"] = n


def check_bibles():
    """Each Bible opened as OpenLP's BibleDB (its own models, schema upgrade), every verse
    loaded through them, with books, chapters and verse counts as its Bible panel reads them.
    OpenWorship writes here only when it downloads a web Bible's chapter."""
    from pathlib import Path
    from openlp.plugins.bibles.lib.db import BibleDB
    bibles_dir = Path(SCRATCH) / "data" / "bibles"
    bibles_dir.mkdir(parents=True, exist_ok=True)
    n = verses = 0
    for f in sorted((Path(DATA) / "bibles").glob("*.sqlite")):
        if f.name == "alternative_book_names.sqlite":
            continue
        what = f"bible {f.name!r}"
        try:
            shutil.copyfile(f, bibles_dir / f.name)
            bible = BibleDB(None, path=bibles_dir, file=Path(f.name))
            if bible.session is None:
                problem("bibles", what, "OpenLP's BibleDB could not open it")
                continue
            n += 1
            rows = bible.session.query(bible.Verse).all()
            verses += len(rows)
            for v in rows:
                if v.book is None or not isinstance(v.text, str) or v.chapter is None or v.verse is None:
                    problem("bibles", what, f"verse id {v.id}: book {v.book_id} {v.chapter}:{v.verse} text {type(v.text).__name__}")
                    break
            for book in bible.get_books():
                if bible.get_chapter_count(book) and not bible.get_verse_count(book.book_reference_id, 1) and \
                        not bible.session.query(bible.Verse).filter_by(book_id=book.id).count():
                    problem("bibles", what, f"book {book.name!r} has chapters but no verses")
            bible.session.close()
        except Exception as e:  # noqa: BLE001
            problem("bibles", what, f"{type(e).__name__}: {e}")
    report["counts"]["bibles"] = n
    report["counts"]["bible_verses"] = verses


def check_service(song_manager):
    from pathlib import Path
    service_dir = Path(SCRATCH) / "service"
    service_dir.mkdir()
    with zipfile.ZipFile(OSZ) as z:
        names = z.namelist()
        osj = next((n for n in names if n.endswith("osj")), None)
        if osj is None:
            problem("service", OSZ, "no .osj in the zip")
            return
        for n in names:
            if os.path.isabs(n) or ".." in Path(n).parts:
                problem("service", n, "unsafe zip entry name")
        z.extractall(service_dir)
        items = json.loads(z.read(osj).decode("utf-8"), cls=OpenLPJSONDecoder)
    report["counts"]["service_entries"] = len(items)
    if not items or "openlp_core" not in items[0]:
        problem("service", OSZ, "first entry is not openlp_core")
    version = items[0].get("openlp_core", {}).get("openlp-servicefile-version", 2) if items else 2
    openlyrics = OpenLyrics(song_manager) if song_manager else None
    loaded = 0
    for i, entry in enumerate(items[1:], 1):
        what = f"service item {i}"
        try:
            si = ServiceItem()
            si.set_from_service(entry, service_dir, version)
            what += f" {si.name} {si.title!r}"
            if si.service_item_type == 1 and not si.slides:
                problem("service", what, "no slides")
            xml = entry["serviceitem"]["header"].get("xml_version")
            if si.name == "songs" and xml and openlyrics:
                song = openlyrics.xml_to_song(xml, parse_and_temporary_save=True)
                if song is None or not song.title:
                    problem("service", what, "OpenLyrics.xml_to_song could not read the song")
            loaded += 1
        except Exception as e:  # noqa: BLE001
            problem("service", what, f"{type(e).__name__}: {e}\n{traceback.format_exc(limit=4)}")
    report["counts"]["service_items_loaded"] = loaded


songs_manager = check_songs()
if songs_manager and EXPORT_DIR and not COMPARE:
    export_openlyrics(songs_manager)
if songs_manager and COMPARE:
    compare_import(songs_manager)
check_custom()
check_themes()
if OTZ_DIR:
    check_otz()
check_bibles()
check_other_databases()
if OSZ:
    check_service(songs_manager)
shutil.rmtree(SCRATCH, ignore_errors=True)
summary = {"counts": report["counts"], "problems": len(report["problems"]),
           "by_kind": {k: sum(1 for p in report["problems"] if p["kind"] == k) for k in sorted({p["kind"] for p in report["problems"]})}}
print(json.dumps(summary, ensure_ascii=False, indent=1))
for p in report["problems"][:40]:
    print(f"  [{p['kind']}] {p['what']}: {p['detail'][:300]}")
if REPORT:
    with open(REPORT, "w", encoding="utf-8") as f:
        json.dump(report, f, ensure_ascii=False, indent=1, default=str)
sys.exit(1 if report["problems"] else 0)
