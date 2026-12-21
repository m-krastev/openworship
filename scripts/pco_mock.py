#!/usr/bin/env python3
"""Mock Planning Center Services v2 API (JSON:API shapes from the public docs at
https://api.planningcenteronline.com/services/v2/documentation/2018-11-01).

Run:  python3 -I scripts/pco_mock.py 4408   (then point openworship_pco.json base_url at
      http://127.0.0.1:4408/services/v2 with app_id "mock-app", secret "mock-secret")
Credentials: app id "mock-app", secret "mock-secret" (anything else -> 401).

Test switches:
  GET /__mock/ratelimit?secs=N&count=K  -> the next K API requests answer 429 with Retry-After: N
  GET /__mock/delay?ms=N                -> every API response is delayed N ms (slow network)
  GET /__mock/log                       -> list of API paths requested so far (to check caching)
  /songs?where[title]=ratelimit         -> always 429, Retry-After: 30
Plan item lists are served 4 items per page and song searches 25 per page, so links.next is used.
Plans: filter=future|past|before|after|after,before (with before=/after= YYYY-MM-DD; after is the
first day included, before the first day left out), order=sort_date|-sort_date, offset paging.
Service type 11 has a weekly Sunday plan going back two years (like the real account: December
2025 has the 7th, 14th, 21st and 28th, no 24th); "today" for the mock is 2026-12-21.
"""
import base64
import json
import sys
import time
import threading
from datetime import date, timedelta
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer
from urllib.parse import urlparse, parse_qs, urlencode

PORT = int(sys.argv[1]) if len(sys.argv) > 1 else 4408
HOST = f"http://127.0.0.1:{PORT}"
BASE = HOST + "/services/v2"
APP_ID, SECRET = "mock-app", "mock-secret"

state = {"rl_secs": 0, "rl_count": 0, "delay_ms": 0, "log": []}
lock = threading.Lock()

ORG = {"type": "Organization", "id": "1", "attributes": {"name": "Тестова църква"}}

SERVICE_TYPES = [
    {"type": "ServiceType", "id": "11", "attributes": {"name": "Неделно богослужение", "sequence": 0}},
    {"type": "ServiceType", "id": "12", "attributes": {"name": "Младежка среща", "sequence": 1}},
]


def plan(pid, title, dates, sort_date, items_count, series="", total_length=0):
    return {
        "type": "Plan", "id": pid,
        "attributes": {"title": title, "dates": dates, "short_dates": dates, "sort_date": sort_date,
                       "items_count": items_count, "series_title": series, "total_length": total_length},
        "relationships": {"service_type": {"data": {"type": "ServiceType", "id": "11"}}},
    }


MONTHS = ["", "януари", "февруари", "март", "април", "май", "юни", "юли", "август", "септември",
          "октомври", "ноември", "декември"]


def weekly_past(start, weeks, first_id):
    out = []
    for n in range(weeks):
        d = start - timedelta(days=7 * n)
        title = "ЦВЕТНИЦА" if (d.month, d.day) == (4, 5) else ("Рождество" if d.month == 12 and 22 <= d.day <= 28 else "")
        out.append(plan(str(first_id + n), title, f"{d.day} {MONTHS[d.month]} {d.year}", f"{d.isoformat()}T08:00:00Z",
                        3 + (n % 5), "Неделя" if n % 3 == 0 else ""))
    return out


PLANS = {
    "11": {
        "future": [plan("5000", "Коледен концерт", "21 декември 2026", "2026-12-21T18:00:00Z", 2),
                   plan("5001", "Рождество", "27 декември 2026", "2026-12-27T10:00:00Z", 11, "Адвент", 5400),
                   plan("5002", "", "3 януари 2027", "2027-01-03T10:00:00Z", 0)],
        "past": [plan("4999", "Адвент 3", "20 декември 2026", "2026-12-20T10:00:00Z", 6),
                 plan("4998", "Адвент 2", "13 декември 2026", "2026-12-13T10:00:00Z", 5)]
                + weekly_past(date(2026, 12, 6), 104, 4000),
    },
    "12": {"future": [], "past": [plan("6001", "Младежи", "19 декември 2026", "2026-12-19T18:00:00Z", 1)]},
}

SONGS = {}
ARRANGEMENTS = {}  # song id -> list


def add_song(sid, title, author, ccli, copyright="", arrangements=()):
    SONGS[sid] = {"type": "Song", "id": sid,
                  "attributes": {"title": title, "author": author, "ccli_number": ccli, "copyright": copyright,
                                 "hidden": False, "themes": "", "admin": "", "notes": "",
                                 "last_scheduled_short_dates": "20 дек.", "created_at": "2025-01-01T00:00:00Z",
                                 "updated_at": "2026-12-01T00:00:00Z"}}
    ARRANGEMENTS[sid] = []
    for (aid, name, lyrics, chart, seq, key, length) in arrangements:
        ARRANGEMENTS[sid].append({
            "type": "Arrangement", "id": aid,
            "attributes": {"name": name, "lyrics": lyrics, "chord_chart": chart, "sequence": seq,
                           "sequence_short": [s[0] + s.split()[-1] if s.split()[-1].isdigit() else s[0] for s in seq],
                           "sequence_full": seq, "chord_chart_key": key, "length": length, "bpm": 72.0,
                           "has_chords": bool(chart), "has_chord_chart": bool(chart), "lyrics_enabled": True,
                           "archived_at": None, "updated_at": "2026-11-30T12:00:00Z", "notes": ""},
            "relationships": {"song": {"data": {"type": "Song", "id": sid}}},
        })


add_song("101", "БОГ ИЗПРАТИ СВОЯ СИН", "Народна", 1234567, "Обществено достояние", [
    ("201", "Default",
     "VERSE 1\nБог изпрати Своя Син,\nЕмануил дойде за нас.\n\nCHORUS\nСлава Богу в висините!\nМир на цялата земя!\n\nVERSE 2\nЧуй, вселената ехти\nи прославя своя Цар!",
     "", ["Verse 1", "Chorus", "Verse 2", "Chorus"], "D", 240),
])
add_song("102", "Бог на Авраам", "", None, "", [
    ("202", "Default", "Бог на Авраам,\nБог на Исаак\n\nИ на Яков Бог", "", [], "E", 180),
])
add_song("103", "Велик е нашият Бог", "Иван Петров & Мария Иванова", None, "© 2024 Тест", [
    ("203", "Default",
     "Куплет 1\nВелик е нашият Бог,\nсилен и свят.\n\nПрипев\nСвят, свят, свят\nе Господ Бог!\n\nКуплет 2\nТой царува вечно,\nТой е Цар.\n\nМост\nАлилуя, алилуя!",
     "", ["Verse 1", "Chorus", "Verse 2", "Chorus", "Bridge", "Chorus"], "G", 300),
    ("204", "Акустична",
     "Куплет 1\nВелик е нашият Бог,\nсилен и свят.\n\nПрипев\nСвят, свят, свят\nе Господ Бог!",
     "", ["Chorus", "Verse 1", "Chorus"], "E", 200),
])
add_song("104", "Amazing Grace", "John Newton", 22025, "Public Domain", [
    ("205", "Chord chart only", "",
     "VERSE 1\nG        G7       C       G\nAmazing grace how sweet the sound\nG                    D\nThat saved a wretch like me\n\nVERSE 2\n[G]'Twas grace that [C]taught my heart to fear",
     ["Verse 1", "Verse 2", "Verse 1"], "G", 210),
])
add_song("105", "ЦЕЛУВАЙ СИНА", "Неизвестен", 7654321, "", [
    ("206", "Default", "Целувай Сина\n\nСлава на Бога във висините", "", [], "Am", 260),
])
for n in range(1, 31):
    sid = str(300 + n)
    add_song(sid, f"Песен {n:02d}", "Автор Тестов", None, "", [
        (str(400 + n), "Default", f"Куплет 1\nТестов текст {n}", "", ["Verse 1"], "C", 120),
    ])


def item(iid, typ, title, seq, length=0, description="", html="", song=None, arr=None, key=None, key_name="",
         custom_seq=None, notes=(), media=(), position="during"):
    rel = {"plan": {"data": {"type": "Plan", "id": "5001"}}}
    if song:
        rel["song"] = {"data": {"type": "Song", "id": song}}
        rel["arrangement"] = {"data": {"type": "Arrangement", "id": arr}}
    if key:
        rel["key"] = {"data": {"type": "Key", "id": key}}
    rel["item_notes"] = {"data": [{"type": "ItemNote", "id": n} for n in notes]}
    rel["media"] = {"data": [{"type": "Media", "id": m} for m in media]}
    return {"type": "Item", "id": iid,
            "attributes": {"item_type": typ, "title": title, "sequence": seq, "length": length,
                           "description": description, "html_details": html, "key_name": key_name,
                           "custom_arrangement_sequence": custom_seq or [], "service_position": position},
            "relationships": rel}


PLAN_ITEMS = {
    "5001": [
        item("901", "header", "Преди службата", 1, position="pre"),
        item("902", "item", "Обявления", 2, 300, "Кратко", "<p>Коледна <strong>вечеря</strong> в 18:00<br>Носете <em>сладкиши</em> &amp; топли напитки</p>", position="pre"),
        item("903", "song", "Велик е нашият Бог", 3, 300, song="103", arr="203", key="k1", key_name="G",
             custom_seq=["Verse 1", "Chorus", "Verse 2", "Chorus", "Chorus"], notes=["n1", "n2"]),
        item("904", "song", "Бог изпрати Своя Син", 4, 240, song="101", arr="201", key_name="D"),
        item("905", "header", "Слово", 5),
        item("906", "item", "Йоан 3:16–18", 6, 60, "Чете Петър"),
        item("907", "media", "Видео обявления", 7, 95, media=["m1"]),
        item("908", "song", "Бог на Авраам", 8, 180, song="102", arr="202", key_name="E"),
        item("909", "item", "Молитва", 9, 120, notes=["n3"]),
        item("910", "song", "Amazing Grace", 10, 210, song="104", arr="205", key_name="G"),
        item("911", "song", "ЦЕЛУВАЙ СИНА", 11, 260, song="105", arr="206", key_name="Am", position="post"),
    ],
    "5002": [],
    "5000": [item("981", "song", "Бог изпрати Своя Син", 1, 240, song="101", arr="201", key_name="D"),
             item("982", "item", "Поздрав", 2, 60)],
    "4999": [item("951", "song", "Велик е нашият Бог", 1, 300, song="103", arr="204", key_name="E")],
    "4998": [item("961", "item", "Псалм 23", 1, 60)],
    "6001": [item("971", "song", "Amazing Grace", 1, 210, song="104", arr="205")],
}

INCLUDED_EXTRA = {
    ("Key", "k1"): {"type": "Key", "id": "k1", "attributes": {"name": "G", "starting_key": "G", "ending_key": "G"}},
    ("ItemNote", "n1"): {"type": "ItemNote", "id": "n1", "attributes": {"category_name": "Вокали", "content": "Всички пеят припева два пъти"}},
    ("ItemNote", "n2"): {"type": "ItemNote", "id": "n2", "attributes": {"category_name": "Осветление", "content": "Приглушено"}},
    ("ItemNote", "n3"): {"type": "ItemNote", "id": "n3", "attributes": {"category_name": "Бележка", "content": "Води пастор Иван"}},
    ("Media", "m1"): {"type": "Media", "id": "m1", "attributes": {"title": "Коледни обявления", "media_type": "video", "length": 95}},
}


def arrangement_by_id(aid):
    for arrs in ARRANGEMENTS.values():
        for a in arrs:
            if a["id"] == aid:
                return a
    return None


def included_for(items, include):
    out, seen = [], set()
    for it in items:
        for rel_name, rel in it["relationships"].items():
            if rel_name not in include:
                continue
            datas = rel["data"] if isinstance(rel["data"], list) else [rel["data"]]
            for d in datas:
                k = (d["type"], d["id"])
                if k in seen:
                    continue
                seen.add(k)
                res = None
                if d["type"] == "Song":
                    res = SONGS.get(d["id"])
                elif d["type"] == "Arrangement":
                    res = arrangement_by_id(d["id"])
                else:
                    res = INCLUDED_EXTRA.get(k)
                if res:
                    out.append(res)
    return out


def page(data, path, qs, per_page, extra_meta=None, included=None):
    offset = int(qs.get("offset", ["0"])[0] or 0)
    chunk = data[offset:offset + per_page]
    links = {"self": f"{HOST}{path}?" + urlencode({k: v[0] for k, v in qs.items()})}
    meta = {"total_count": len(data), "count": len(chunk), "can_order_by": [], "can_query_by": [],
            "can_include": [], "parent": {"id": "1", "type": "Organization"}}
    if offset + per_page < len(data):
        nq = {k: v[0] for k, v in qs.items()}
        nq["offset"] = str(offset + per_page)
        links["next"] = f"{HOST}{path}?" + urlencode(nq)
        meta["next"] = {"offset": offset + per_page}
    if extra_meta:
        meta.update(extra_meta)
    body = {"links": links, "data": chunk, "included": included(chunk) if included else [], "meta": meta}
    return body


def not_found():
    return 404, {"errors": [{"status": "404", "title": "Not Found", "detail": "The resource you requested could not be found"}]}


def route(path, qs):
    parts = [p for p in path.split("/") if p]
    # parts[0:2] == services, v2
    if parts[:2] != ["services", "v2"]:
        return not_found()
    rest = parts[2:]
    if not rest:
        return 200, {"data": ORG}
    if rest == ["service_types"]:
        return 200, page(SERVICE_TYPES, path, qs, 100)
    if len(rest) == 3 and rest[0] == "service_types" and rest[2] == "plans":
        st = PLANS.get(rest[1])
        if st is None:
            return not_found()
        flt = qs.get("filter", [""])[0]
        if flt == "future":
            lst = list(st["future"])
        elif flt == "past":
            lst = list(st["past"])
        else:
            lst = st["future"] + st["past"]
            filters = set(flt.split(",")) if flt else set()
            if not filters <= {"after", "before"}:
                return 400, {"errors": [{"status": "400", "title": "Bad Request", "detail": f"filter {flt}"}]}
            day = lambda p: p["attributes"]["sort_date"][:10]
            if "after" in filters:
                lst = [p for p in lst if day(p) >= qs.get("after", [""])[0]]
            if "before" in filters:
                lst = [p for p in lst if day(p) < qs.get("before", [""])[0]]
        order = qs.get("order", [""])[0]
        if order in ("sort_date", "-sort_date"):
            lst.sort(key=lambda p: p["attributes"]["sort_date"], reverse=order.startswith("-"))
        per = min(int(qs.get("per_page", ["25"])[0]), 100)
        return 200, page(lst, path, qs, per)
    if len(rest) == 5 and rest[0] == "service_types" and rest[2] == "plans" and rest[4] == "items":
        items = PLAN_ITEMS.get(rest[3])
        if items is None and any(p["id"] == rest[3] for p in PLANS["11"]["past"]):
            # The generated weekly plans: a song and a reading each.
            items = [item(f"{rest[3]}1", "song", "Бог изпрати Своя Син", 1, 240, song="101", arr="201", key_name="D"),
                     item(f"{rest[3]}2", "item", "Псалм 23", 2, 60)]
        if items is None:
            return not_found()
        include = set(qs.get("include", [""])[0].split(","))
        # Small pages on purpose, to exercise links.next.
        return 200, page(items, path, qs, 4, included=lambda chunk: included_for(chunk, include))
    if rest == ["songs"]:
        lst = sorted(SONGS.values(), key=lambda s: s["attributes"]["title"].lower())
        for field in ("title", "author", "ccli_number"):
            v = qs.get(f"where[{field}]", [None])[0]
            if v is None:
                continue
            if field == "title" and v == "ratelimit":
                return 429, {"errors": [{"status": "429", "title": "Too Many Requests", "detail": "Rate limit exceeded"}]}, 30
            if field == "ccli_number":
                lst = [s for s in lst if str(s["attributes"]["ccli_number"] or "") == v]
            else:
                lst = [s for s in lst if v.lower() in (s["attributes"][field] or "").lower()]
        per = min(int(qs.get("per_page", ["25"])[0]), 25)
        return 200, page(lst, path, qs, per)
    if len(rest) == 2 and rest[0] == "songs":
        s = SONGS.get(rest[1])
        return (200, {"data": s}) if s else not_found()
    if len(rest) == 3 and rest[0] == "songs" and rest[2] == "arrangements":
        if rest[1] not in SONGS:
            return not_found()
        return 200, page(ARRANGEMENTS[rest[1]], path, qs, 100)
    if len(rest) == 4 and rest[0] == "songs" and rest[2] == "arrangements":
        a = arrangement_by_id(rest[3])
        return (200, {"data": a}) if a else not_found()
    return not_found()


class H(BaseHTTPRequestHandler):
    def log_message(self, fmt, *args):
        sys.stderr.write("mock: " + (fmt % args) + "\n")

    def send(self, status, body, retry_after=None):
        raw = json.dumps(body, ensure_ascii=False).encode("utf-8")
        self.send_response(status)
        self.send_header("Content-Type", "application/json; charset=utf-8")
        self.send_header("Content-Length", str(len(raw)))
        self.send_header("X-PCO-API-Request-Rate-Limit", "100")
        self.send_header("X-PCO-API-Request-Rate-Period", "20")
        if retry_after is not None:
            self.send_header("Retry-After", str(retry_after))
        self.end_headers()
        self.wfile.write(raw)

    def do_GET(self):
        u = urlparse(self.path)
        qs = parse_qs(u.query, keep_blank_values=True)
        if u.path.startswith("/__mock/"):
            with lock:
                if u.path == "/__mock/ratelimit":
                    state["rl_secs"] = int(qs.get("secs", ["30"])[0])
                    state["rl_count"] = int(qs.get("count", ["1"])[0])
                elif u.path == "/__mock/delay":
                    state["delay_ms"] = int(qs.get("ms", ["0"])[0])
                elif u.path == "/__mock/reset":
                    state["log"].clear()
                return self.send(200, {"ok": True, "state": state})
        with lock:
            state["log"].append(self.path)
            delay = state["delay_ms"]
            rl = state["rl_count"] > 0
            if rl:
                state["rl_count"] -= 1
                secs = state["rl_secs"]
        if delay:
            time.sleep(delay / 1000)
        auth = self.headers.get("Authorization", "")
        ok = auth == "Basic " + base64.b64encode(f"{APP_ID}:{SECRET}".encode()).decode()
        if not ok:
            return self.send(401, {"errors": [{"status": "401", "title": "Unauthorized", "detail": "Invalid application id or secret"}]})
        if rl:
            return self.send(429, {"errors": [{"status": "429", "title": "Too Many Requests", "detail": "Rate limit exceeded"}]}, secs)
        res = route(u.path, qs)
        self.send(res[0], res[1], res[2] if len(res) > 2 else None)


if __name__ == "__main__":
    ThreadingHTTPServer(("127.0.0.1", PORT), H).serve_forever()
