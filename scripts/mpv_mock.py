#!/usr/bin/env python3
"""A stand-in for mpv in the tests (src/mpv_tests.rs): it answers on the control socket, and writes
down how it was started and what it was told, one JSON list a line.

    mpv_mock.py LOG [mpv's options]

--sub-font=ends: it ends at once. --sub-font=mute: it opens the socket and ends when it is asked
something. --sub-font=crashes: it ends when it gets a file. A file with "broken" in its name can't
be played: it goes on to the next one.
"""
import json
import os
import socket
import sys
import threading

log, args = open(sys.argv[1], "a", encoding="utf-8"), sys.argv[2:]
lock = threading.Lock()


def note(what):
    with lock:
        log.write(json.dumps(what, ensure_ascii=False) + "\n")
        log.flush()


if "--version" in args:
    sys.exit(0)
note(["started", *[a for a in args if a.startswith(("--sub-", "--hwdec", "--af"))]])
if "--sub-font=ends" in args:
    sys.exit(1)

path = next(a.split("=", 1)[1] for a in args if a.startswith("--input-ipc-server="))
server = socket.socket(socket.AF_UNIX)
server.bind(path)
server.listen(20)
connections = []
entry = 0
first = 0  # the entry its list begins with
playing = None  # the entry it plays


def tell(event):
    for c in connections:
        try:
            c.sendall((json.dumps(event) + "\n").encode())
        except OSError:
            pass


def serve(c):
    global entry, first, playing
    for line in c.makefile(encoding="utf-8"):
        asked = json.loads(line)
        command = asked["command"]
        if "--sub-font=mute" in args or "--sub-font=crashes" in args and command[0] == "loadfile":
            os._exit(3)
        if command[0] == "observe_property":
            connections.append(c)
            continue
        note(command)
        data = None
        if command[0] == "loadfile":
            entry += 1
            data = {"playlist_entry_id": entry}
        if command == ["get_property", "playlist-playing-pos"]:
            data = -1 if playing is None else playing - first
        c.sendall((json.dumps({"request_id": asked.get("request_id"), "error": "success", "data": data}) + "\n").encode())
        if command[0] == "loadfile" and command[2] == "replace":
            first = playing = entry
            tell({"event": "start-file", "playlist_entry_id": entry})
            if "broken" in command[1]:
                playing = None
                tell({"event": "end-file", "reason": "error", "playlist_entry_id": entry, "file_error": "loading failed"})
                tell({"event": "idle"})
        elif command[0] == "loadfile" and command[2] == "append" and playing is None:
            playing = entry
            tell({"event": "start-file", "playlist_entry_id": entry})
        if command[0] == "stop":
            playing = None
            tell({"event": "idle"})
        if command[0] == "quit":
            os._exit(0)


while True:
    connection, _ = server.accept()
    threading.Thread(target=serve, args=(connection,), daemon=True).start()
