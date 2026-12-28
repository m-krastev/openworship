#!/usr/bin/env python3
"""A stand-in for yt-dlp, for the tests (src/youtube/tests.rs, web/e2e/youtube.spec.js): it knows the
options OpenWorship uses and answers in the form yt-dlp's README describes, and never touches the
network. What it does depends on the video's id, below. The files it "downloads" are the test picture
and tone in ytdlp_mock/.

YTDLP_MOCK_LOG: a file that gets every call's arguments, one JSON list a line.
YTDLP_MOCK_VERSION: what --version says.
The operator's own options are known too, but for --impersonate: as in a version without it.
"""
import json
import os
import re
import subprocess
import sys
import time

FIXTURES = os.path.splitext(os.path.abspath(__file__))[0]
FLAGS = {'--ignore-config', '--no-plugin-dirs', '--no-remote-components', '--no-exec', '--no-playlist', '--no-update', '--no-js-runtimes', '--newline', '--progress', '-J', '--version'}
VALUES = {'--color', '--encoding', '--socket-timeout', '--retries', '--cache-dir', '--js-runtimes', '--fixup', '--max-filesize', '--load-info-json', '-f', '-o', '--progress-template'}
OPERATORS = {
    '--proxy', '--source-address', '--limit-rate', '--throttled-rate', '--fragment-retries', '--extractor-retries', '--retry-sleep', '--concurrent-fragments',
    '--http-chunk-size', '--sleep-requests', '--sleep-interval', '--max-sleep-interval', '--xff', '--geo-verification-proxy', '--user-agent',
    '--add-headers', '--extractor-args', '--cookies', '--cookies-from-browser',
}
VALUES |= OPERATORS
FLAGS |= {'--force-ipv4', '--force-ipv6', '--no-check-certificates', '--legacy-server-connect', '--verbose'}
ALWAYS = {'--ignore-config', '--no-plugin-dirs', '--no-remote-components', '--no-exec', '--no-playlist'}

ERRORS = {
    'private_vid': 'Private video. Sign in if you\'ve been granted access to this video',
    'removed_vid': 'Video unavailable. This video has been removed by the uploader',
    'agelimitvid': 'Sign in to confirm your age. This video may be inappropriate for some users.',
    'offline_vid': 'Unable to download API page: [Errno 11001] getaddrinfo failed (caused by TransportError(\'[Errno 11001] getaddrinfo failed\'))',
    'strange_vid': 'Something YouTube has never said before',
}


def fail(video, words):
    print(f'ERROR: [youtube] {video}: {words}', file=sys.stderr)
    sys.exit(1)


def video(fid, codec, w, h, size, **more):
    return {'format_id': fid, 'ext': 'mp4', 'protocol': 'https', 'vcodec': codec, 'acodec': 'none', 'width': w, 'height': h, 'tbr': h * 2.5, 'filesize': size, 'container': 'mp4_dash', **more}


def info(vid):
    size = lambda name: os.path.getsize(os.path.join(FIXTURES, name))
    h264 = [video('136', 'avc1.4d401f', 1280, 720, 9000), video('137', 'avc1.640028', 1920, 1080, size('137.mp4'))]
    others = [video('248', 'vp9', 1920, 1080, size('248.webm'), ext='webm', container='webm_dash'), video('399', 'av01.0.08M.08', 1920, 1080, size('399.mp4'))]
    old = [video('18', 'avc1.42001E', 640, 360, None, acodec='mp4a.40.2', container=None)]
    sound = [{'format_id': '140', 'ext': 'm4a', 'protocol': 'https', 'vcodec': 'none', 'acodec': 'mp4a.40.2', 'tbr': 129.5, 'filesize': size('140.m4a'), 'container': 'm4a_dash', 'language_preference': 10},
             {'format_id': '251', 'ext': 'webm', 'protocol': 'https', 'vcodec': 'none', 'acodec': 'opus', 'tbr': 24.5, 'filesize': size('251.webm'), 'container': 'webm_dash', 'language_preference': 10}]
    stream = [video('270', 'avc1.640028', 1920, 1080, None, protocol='m3u8_native')]
    formats = {'av1only_vid': others + sound, 'hlsonly_vid': others + sound + stream, 'small_video': old + others + sound}.get(vid, old + h264 + others + sound + stream)
    if vid == 'huge_video_':
        h264[1]['filesize'] = 5 << 30
    if vid in ('toolargevid', 'halfknownvd'):
        h264[1]['filesize'] = None
    return {
        'id': vid, 'title': 'Велик е Бог: Хваление / „На живо“?', 'live_status': 'is_live' if vid == 'live_video_' else 'not_live',
        'duration': 6, 'webpage_url': f'https://www.youtube.com/watch?v={vid}', 'extractor': 'youtube', 'formats': formats,
    }


def download(about, ids, output, template):
    vid = about['id']
    if vid == 'forbid_vid_':
        fail(vid, 'unable to download video data: HTTP Error 403: Forbidden')
    if vid == 'diskfullvid':
        fail(vid, 'unable to write data: [Errno 28] No space left on device')
    if vid == 'slow_video_':
        # As the real program: a starter with the one that works as its child.
        subprocess.Popen([sys.executable, '-c', 'import time\nwhile True:\n open("../beat", "w").write(str(time.time())); time.sleep(.05)'])
    if vid == 'toolargevid':
        # The real one's words and way out (yt_dlp/downloader/http.py): no file, and all is well.
        print('\r[download] File is larger than max-filesize (5368709120 bytes > 4294967296 bytes). Aborting.')
        return
    for fid in ids:
        fmt = next(f for f in about['formats'] if f['format_id'] == fid)
        name = output.replace('%(format_id)s', fid).replace('%(ext)s', fmt['ext'])
        if fid == '18':
            data = b'old and small'
        else:
            # What is in it doesn't matter here: the smaller one is the same picture.
            data = open(os.path.join(FIXTURES, f"{fid.replace('136', '137')}.{fmt['ext']}"), 'rb').read()
        if vid == 'refused_vid':
            data = data.replace(b'mfhd', b'mfhx')
        print(f'[download] Destination: {name}')
        steps = {'slow_video_': 200, 'steady_vid_': 25, 'shorter_vid': 12}.get(vid, 4)
        with open(name + '.part', 'wb') as f:
            for i in range(steps):
                f.write(data[len(data) * i // steps:len(data) * (i + 1) // steps])
                progress = {'status': 'downloading', 'downloaded_bytes': len(data) * (i + 1) // steps, 'total_bytes': len(data)}
                if vid == 'halfknownvd' and fid == '140':
                    del progress['total_bytes']
                fields = {**{f'progress.{k}': v for k, v in progress.items()}, 'info.format_id': fid}
                print(re.sub(r'%\(([a-z_.]+)\)s', lambda m: str(fields.get(m[1], 'NA')), template), flush=True)
                time.sleep(0.1 if steps > 4 else 0.02)
        os.replace(name + '.part', name)


def main(args):
    if os.environ.get('YTDLP_MOCK_LOG'):
        with open(os.environ['YTDLP_MOCK_LOG'], 'a') as f:
            f.write(json.dumps(args) + '\n')
    urls = []
    if '--' in args:
        at = args.index('--')
        args, urls = args[:at], args[at + 1:]
    given = {}
    rest = iter(args)
    for a in rest:
        name, eq, value = a.partition('=')
        if name in VALUES:
            given[name] = value if eq else next(rest)
        elif a in FLAGS:
            given[a] = True
        else:
            sys.exit(f'yt-dlp: error: no such option: {name}')
    if '--version' in given:
        print(os.environ.get('YTDLP_MOCK_VERSION', '2026.12.12'))
        return
    if not ALWAYS <= given.keys():
        sys.exit(f'the stand-in misses {ALWAYS - given.keys()}')
    if not re.fullmatch(r'\d+(\.\d+)?[KMG]?', given.get('--limit-rate', '1')):
        sys.exit(f'yt-dlp: error: invalid rate limit "{given["--limit-rate"]}" given')
    if '--verbose' in given:
        print(f'[debug] Command-line config: {args}', file=sys.stderr)
    if '-J' in given:
        found = re.fullmatch(r'https://www\.youtube\.com/watch\?v=([\w-]{11})', urls[0])
        vid = found[1]
        print('WARNING: [youtube] The tests\' own words of warning', file=sys.stderr)
        if '--proxy' in given:
            fail(vid, f"Unable to download API page: ('Unable to connect to proxy', {given['--proxy']}) (caused by ProxyError())")
        if vid in ERRORS:
            fail(vid, ERRORS[vid])
        time.sleep(0.2)
        print(json.dumps(info(vid)))
        return
    with open(given['--load-info-json']) as f:
        about = json.load(f)
    template = given['--progress-template'].removeprefix('download:')
    download(about, given['-f'].split(','), given['-o'], template)


main(sys.argv[1:])
