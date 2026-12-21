#!/usr/bin/env python3
"""Snapshot an OpenLP Data folder and compare two snapshots (standard library only).

    python3 -I snapshot.py dump <Data folder> <out.json>
    python3 -I snapshot.py diff <before.json> <after.json> [--report out.txt]

A snapshot holds, for every SQLite database (except the Bibles, which are hashed), its schema
SQL and every row of every table; for every other file its SHA-256, and for theme JSON files
the parsed fields. `diff` prints what changed: schema, rows added/removed, and field by field
changes (with a few examples), and exits 1 when any database schema changed.
"""
import hashlib
import json
import os
import sqlite3
import sys

# OpenWorship's own files: expected to change, not part of OpenLP's data.
OWN = ("openworship_",)


def sha(path):
    h = hashlib.sha256()
    with open(path, "rb") as f:
        for chunk in iter(lambda: f.read(1 << 20), b""):
            h.update(chunk)
    return h.hexdigest()


def jsonable(v):
    if isinstance(v, bytes):
        return {"__bytes__": hashlib.sha256(v).hexdigest(), "len": len(v)}
    return v


def dump_db(path, full):
    con = sqlite3.connect("file:" + path + "?mode=ro", uri=True)
    con.text_factory = lambda b: b.decode("utf-8", "surrogateescape")
    out = {"schema": [], "tables": {}}
    for typ, name, sql in con.execute("SELECT type, name, sql FROM sqlite_master WHERE name NOT LIKE 'sqlite_%' ORDER BY type, name"):
        out["schema"].append([typ, name, sql])
    out["integrity"] = con.execute("PRAGMA integrity_check").fetchone()[0]
    out["user_version"] = con.execute("PRAGMA user_version").fetchone()[0]
    for (name,) in con.execute("SELECT name FROM sqlite_master WHERE type='table' AND name NOT LIKE 'sqlite_%'").fetchall():
        cols = [r[1] for r in con.execute(f'PRAGMA table_info("{name}")')]
        if not full:
            out["tables"][name] = {"columns": cols, "count": con.execute(f'SELECT COUNT(*) FROM "{name}"').fetchone()[0]}
            continue
        rows = con.execute(f'SELECT rowid, * FROM "{name}" ORDER BY rowid').fetchall()
        out["tables"][name] = {"columns": cols, "rows": {str(r[0]): [jsonable(v) for v in r[1:]] for r in rows}}
    con.close()
    return out


def dump(data_dir, out_path):
    snap = {"dbs": {}, "files": {}, "themes": {}}
    for root, dirs, files in os.walk(data_dir):
        dirs.sort()
        for fn in sorted(files):
            p = os.path.join(root, fn)
            rel = os.path.relpath(p, data_dir)
            if fn.startswith(OWN) or rel.startswith(OWN):
                continue
            if fn.endswith(".sqlite"):
                full = not rel.startswith("bibles" + os.sep) and not rel.startswith("remotes")
                try:
                    snap["dbs"][rel] = dump_db(p, full)
                except sqlite3.DatabaseError as e:
                    snap["dbs"][rel] = {"error": str(e)}
                if not full:
                    snap["files"][rel] = sha(p)
            else:
                snap["files"][rel] = sha(p)
                if rel.startswith("themes" + os.sep) and fn.endswith(".json"):
                    try:
                        with open(p, encoding="utf-8") as f:
                            snap["themes"][rel] = json.load(f)
                    except (ValueError, UnicodeDecodeError) as e:
                        snap["themes"][rel] = {"__error__": str(e)}
    with open(out_path, "w", encoding="utf-8") as f:
        json.dump(snap, f, ensure_ascii=False)


def short(v, n=160):
    s = json.dumps(v, ensure_ascii=False)
    return s if len(s) <= n else s[:n] + f"... ({len(s)} chars)"


def diff(before_path, after_path, report):
    with open(before_path, encoding="utf-8") as f:
        a = json.load(f)
    with open(after_path, encoding="utf-8") as f:
        b = json.load(f)
    lines = []
    schema_changed = False
    for rel in sorted(set(a["dbs"]) | set(b["dbs"])):
        da, db = a["dbs"].get(rel), b["dbs"].get(rel)
        if da is None or db is None:
            lines.append(f"{rel}: {'added' if da is None else 'removed'}")
            continue
        if "error" in da or "error" in db:
            lines.append(f"{rel}: unreadable before={da.get('error')} after={db.get('error')}")
            continue
        if db.get("integrity") != "ok":
            lines.append(f"{rel}: INTEGRITY CHECK FAILED: {db.get('integrity')}")
        if da["schema"] != db["schema"]:
            schema_changed = True
            sa = {tuple(x[:2]): x[2] for x in da["schema"]}
            sb = {tuple(x[:2]): x[2] for x in db["schema"]}
            for k in sorted(set(sa) | set(sb)):
                if sa.get(k) != sb.get(k):
                    lines.append(f"{rel}: SCHEMA {k[0]} {k[1]}:\n    before: {sa.get(k)}\n    after:  {sb.get(k)}")
        for t in sorted(set(da["tables"]) | set(db["tables"])):
            ta, tb = da["tables"].get(t), db["tables"].get(t)
            if ta is None or tb is None:
                continue
            if "rows" not in ta:
                if ta.get("count") != tb.get("count"):
                    lines.append(f"{rel} {t}: row count {ta.get('count')} -> {tb.get('count')}")
                continue
            ra, rb = ta["rows"], tb["rows"]
            added = [k for k in rb if k not in ra]
            removed = [k for k in ra if k not in rb]
            if (added or removed) and "id" not in ta["columns"]:
                # Link tables (authors_songs, ...): rows have no id, compare their contents.
                from collections import Counter
                ca = Counter(json.dumps(v, ensure_ascii=False) for v in ra.values())
                cb = Counter(json.dumps(v, ensure_ascii=False) for v in rb.values())
                if ca == cb:
                    lines.append(f"{rel} {t}: {len(removed)} rows rewritten with the same contents (new rowids)")
                    continue
                gone, new = ca - cb, cb - ca
                lines.append(f"{rel} {t}: contents changed: {sum(gone.values())} rows gone, {sum(new.values())} new")
                for v in list(gone)[:3]:
                    lines.append(f"    gone: {short(json.loads(v))}")
                for v in list(new)[:3]:
                    lines.append(f"    new:  {short(json.loads(v))}")
                continue
            if added:
                lines.append(f"{rel} {t}: {len(added)} rows added (e.g. rowid {added[:5]})")
            if removed:
                lines.append(f"{rel} {t}: {len(removed)} rows REMOVED (e.g. rowid {removed[:5]})")
            cols = tb["columns"]
            changed = {}
            for k in ra:
                if k in rb and ra[k] != rb[k]:
                    for i, c in enumerate(cols):
                        va = ra[k][i] if i < len(ra[k]) else None
                        vb = rb[k][i] if i < len(rb[k]) else None
                        if va != vb:
                            changed.setdefault(c, []).append((k, va, vb))
            for c, ch in changed.items():
                lines.append(f"{rel} {t}.{c}: {len(ch)} of {len(ra)} rows changed")
                for k, va, vb in ch[:3]:
                    lines.append(f"    rowid {k}:\n      before: {short(va)}\n      after:  {short(vb)}")
    fa, fb = a["files"], b["files"]
    for rel in sorted(set(fa) | set(fb)):
        if fa.get(rel) != fb.get(rel) and rel not in a["dbs"]:
            state = "added" if rel not in fa else "REMOVED" if rel not in fb else "changed"
            lines.append(f"file {state}: {rel}")
    for rel in sorted(set(a["themes"]) & set(b["themes"])):
        ja, jb = a["themes"][rel], b["themes"][rel]
        if ja != jb:
            keys = sorted(set(ja) | set(jb))
            ch = [k for k in keys if ja.get(k, "<missing>") != jb.get(k, "<missing>")]
            lines.append(f"theme {rel}: {len(ch)} fields changed")
            for k in ch[:8]:
                lines.append(f"    {k}: {short(ja.get(k, '<missing>'), 80)} -> {short(jb.get(k, '<missing>'), 80)}")
    text = "\n".join(lines) if lines else "No differences."
    print(text)
    if report:
        with open(report, "w", encoding="utf-8") as f:
            f.write(text + "\n")
    return 1 if schema_changed else 0


if __name__ == "__main__":
    if len(sys.argv) >= 4 and sys.argv[1] == "dump":
        dump(sys.argv[2], sys.argv[3])
    elif len(sys.argv) >= 4 and sys.argv[1] == "diff":
        rep = sys.argv[sys.argv.index("--report") + 1] if "--report" in sys.argv else None
        sys.exit(diff(sys.argv[2], sys.argv[3], rep))
    else:
        print(__doc__)
        sys.exit(2)
