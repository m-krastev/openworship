// The media library's video thumbnails. The server makes each one when it is first asked for
// (src/video_thumbs.rs), which takes a moment: they are asked for one after another, and only
// those of the rows on screen. More at once would also take all the connections a browser opens
// to one server, and "Go Live" would wait behind them.

const RETRY_MS = 5000;

export class VideoThumbs {
  #wanted = new Map(); // version -> item on screen, the next one first
  #without = new Set();
  #busy = false;
  #held = false;
  #timer = null;

  /** `ready(version, address)`: a thumbnail can be shown. (The browser's own functions refuse to be
   * called as this object's: hence the wrappers.) */
  constructor(ready, { fetch = (url) => globalThis.fetch(url), setTimeout = (f, ms) => globalThis.setTimeout(f, ms), clearTimeout = (n) => globalThis.clearTimeout(n) } = {}) {
    this.ready = ready;
    this.fetch = fetch;
    this.setTimeout = setTimeout;
    this.clearTimeout = clearTimeout;
  }

  want(item) {
    if (this.#without.has(item.thumb)) return;
    this.#wanted.set(item.thumb, item);
    this.#next();
  }

  unwant(item) {
    this.#wanted.delete(item.thumb);
  }

  /** While a video plays the server makes none: don't ask. */
  hold(on) {
    this.#held = on;
    this.clearTimeout(this.#timer);
    this.#timer = null;
    if (!on) this.#next();
  }

  async #next() {
    if (this.#busy || this.#held || this.#timer || !this.#wanted.size) return;
    const [version, item] = this.#wanted.entries().next().value;
    this.#busy = true;
    const url = `/api/media/${item.id}/thumb?v=${version}`;
    const status = await this.fetch(url).then((r) => (r.ok ? r.blob().then(() => 200) : r.status), () => 0);
    this.#busy = false;
    const onScreen = this.#wanted.delete(version);
    if (status === 200) this.ready(version, url);
    // There is none, or this console may not ask (logged out): not again.
    else if (status >= 400 && status < 500) this.#without.add(version);
    else {
      // A video started, a program holds the file, or the server is away: again in a while, after
      // the others.
      if (onScreen) this.#wanted.set(version, item);
      if (this.#held) return;
      this.#timer = this.setTimeout(() => {
        this.#timer = null;
        this.#next();
      }, RETRY_MS);
      return;
    }
    this.#next();
  }
}

/** An attachment that says when an element comes into view (also inside a scrolled list) and leaves it. */
export function onScreen(enter, leave) {
  return (node) => {
    const io = new IntersectionObserver((entries) => (entries.at(-1).isIntersecting ? enter() : leave()));
    io.observe(node);
    return () => {
      io.disconnect();
      leave();
    };
  };
}
