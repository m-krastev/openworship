#!/usr/bin/env bash
# OpenLP 3 compatibility check on a copy of a real OpenLP Data folder.
#
#   scripts/openlp-compat/run.sh <OpenLP Data folder> [--openlp-src DIR] [--venv DIR] [--out DIR] [--port N] [--keep]
#
# The given folder is only read: it is copied to a scratch folder first, and OpenWorship runs on
# that copy (with HOME and its app-data folder pointed at the scratch folder too, so backups,
# caches and service files never land in the user's profile). Then:
#   1. snapshot the copy (snapshot.py dump),
#   2. start OpenWorship (debug build) on it and load + save every song, custom slide and theme
#      and save/reopen a service through its HTTP API (resave.py),
#   3. snapshot again and diff field by field (snapshot.py diff),
#   4. read the result back with OpenLP 3's own code (check_openlp.py), before and after
#      (and a sample of themes exported as .otz through OpenLP's own theme import), if
#      an OpenLP source tree and a Python with its dependencies are given; then every song is
#      also exported with OpenLP's OpenLyrics export, imported again with OpenWorship's import
#      wizard (API), and each imported song compared field by field with OpenLP's own import
#      of the same file.
#
# Setting up OpenLP's code (once; treat the download as untrusted, it is only ever run with
# python -I and never from inside its own folder):
#   git clone --depth 1 --branch 3.1.7 https://gitlab.com/openlp/openlp.git /private/tmp/claude-501/openlp-317/repo
#   uv venv --python 3.12 /private/tmp/claude-501/openlp-venv
#   VIRTUAL_ENV=/private/tmp/claude-501/openlp-venv uv pip install "sqlalchemy<2.1" alembic "lxml==5.3.0" PyQt5 PyQtWebEngine \
#       chardet platformdirs packaging beautifulsoup4 requests Mako QtAwesome
# (lxml 5.3.0 is what OpenLP 3.1.7 ships; libxml2's handling of blank text between chords
# changed in later versions.)
#
# Results go to --out (default: $TMPDIR/openworship-openlp-compat-<date>; they hold the
# church's lyrics, so keep them out of git): before/after snapshots, diff.txt, resave.json,
# service.osz, openlp-before.json, openlp-after.json. Exit status: 0 when the schema is
# unchanged and OpenLP reads everything back (problems already there before are listed in
# openlp-before.json and don't count).
set -euo pipefail

HERE="$(cd "$(dirname "$0")" && pwd)"
REPO="$(cd "$HERE/../.." && pwd)"
SRC_DATA=""
OPENLP_SRC=""
VENV=""
OUT=""
PORT=4405
KEEP=""
while [ $# -gt 0 ]; do
  case "$1" in
    --openlp-src) OPENLP_SRC="$2"; shift 2 ;;
    --venv) VENV="$2"; shift 2 ;;
    --out) OUT="$2"; shift 2 ;;
    --port) PORT="$2"; shift 2 ;;
    --keep) KEEP=1; shift ;;
    -*) echo "unknown option $1" >&2; exit 2 ;;
    *) SRC_DATA="$1"; shift ;;
  esac
done
[ -n "$SRC_DATA" ] && [ -d "$SRC_DATA" ] || { echo "usage: $0 <OpenLP Data folder> [--openlp-src DIR --venv DIR] [--out DIR]" >&2; exit 2; }
OUT="${OUT:-${TMPDIR:-/tmp}/openworship-openlp-compat-$(date +%Y-%m-%d)}"
mkdir -p "$OUT"
SCRATCH="$(mktemp -d "${TMPDIR:-/tmp}/ow-compat-XXXXXX")"
WORK="$SCRATCH/Data"
echo "Copying $SRC_DATA to $WORK"
cp -R "$SRC_DATA" "$WORK"
mkdir -p "$SCRATCH/home" "$SCRATCH/appdata"

PY="python3 -I"
$PY "$HERE/snapshot.py" dump "$WORK" "$OUT/before.json"

openlp_check() { # <label> <Data folder> [service.osz] [more options]
  local label="$1" data="$2" osz="${3:-}"
  shift 2; [ $# -gt 0 ] && shift
  QT_QPA_PLATFORM=offscreen "$VENV/bin/python" -I "$HERE/check_openlp.py" "$OPENLP_SRC" "$data" $osz "$@" \
    --report "$OUT/openlp-$label.json" 2>"$OUT/openlp-$label.log"
}
HAVE_OPENLP=""
if [ -n "$OPENLP_SRC" ] && [ -n "$VENV" ]; then
  HAVE_OPENLP=1
  echo "OpenLP 3 reading the copy before OpenWorship touches it (and exporting every song as OpenLyrics):"
  openlp_check before "$WORK" "" --export-openlyrics "$OUT/openlyrics" || true
fi

BIN="${OPENWORSHIP_BIN:-$REPO/target/debug/openworship}"
if [ -z "${OPENWORSHIP_BIN:-}" ]; then
  (cd "$REPO" && cargo build --quiet)
fi
HOME="$SCRATCH/home" OPENWORSHIP_APP_DATA_DIR="$SCRATCH/appdata" RUST_LOG="${RUST_LOG:-warn}" \
  "$BIN" --data-dir "$WORK" --host 127.0.0.1 --port "$PORT" --no-open >"$OUT/server.log" 2>&1 &
PID=$!
trap 'kill $PID 2>/dev/null || true' EXIT
for _ in $(seq 1 120); do
  curl -fsS "http://127.0.0.1:$PORT/api/info" >/dev/null 2>&1 && break
  kill -0 $PID 2>/dev/null || { echo "OpenWorship exited; see $OUT/server.log" >&2; exit 1; }
  sleep 0.5
done
echo "OpenWorship running (pid $PID); re-saving everything"
IMPORT_ARGS=()
[ -n "$HAVE_OPENLP" ] && [ -d "$OUT/openlyrics" ] && IMPORT_ARGS=(--import-openlyrics "$OUT/openlyrics")
$PY "$HERE/resave.py" "http://127.0.0.1:$PORT" "$OUT" "${IMPORT_ARGS[@]+"${IMPORT_ARGS[@]}"}"
kill $PID; wait $PID 2>/dev/null || true
trap - EXIT

$PY "$HERE/snapshot.py" dump "$WORK" "$OUT/after.json"
set +e
$PY "$HERE/snapshot.py" diff "$OUT/before.json" "$OUT/after.json" --report "$OUT/diff.txt"
DIFF_STATUS=$?
set -e

STATUS=$DIFF_STATUS
if [ -n "$HAVE_OPENLP" ]; then
  echo "OpenLP 3 reading the copy after OpenWorship saved everything, and the service file:"
  COMPARE_ARGS=()
  [ -f "$OUT/openworship-import.json" ] && COMPARE_ARGS=(--export-openlyrics "$OUT/openlyrics" --compare-import "$OUT/openworship-import.json")
  [ -d "$OUT/otz" ] && COMPARE_ARGS+=(--otz-dir "$OUT/otz")
  openlp_check after "$WORK" "$OUT/service.osz" "${COMPARE_ARGS[@]+"${COMPARE_ARGS[@]}"}" || true
  # New problems only: the ones OpenLP already had with the original data don't count.
  python3 -I - "$OUT/openlp-before.json" "$OUT/openlp-after.json" <<'PY' || STATUS=1
import json, sys
key = lambda p: (p["kind"], p["what"], p["detail"])
before = {key(p) for p in json.load(open(sys.argv[1]))["problems"]}
new = [p for p in json.load(open(sys.argv[2]))["problems"] if key(p) not in before]
print(f"{len(new)} new problem(s) after saving with OpenWorship")
for p in new[:50]:
    print(f"  [{p['kind']}] {p['what']}: {p['detail'][:300]}")
sys.exit(1 if new else 0)
PY
fi
if [ -n "$KEEP" ]; then echo "Work copy kept in $WORK"; else rm -rf "$SCRATCH"; fi
echo "Results in $OUT"
exit $STATUS
