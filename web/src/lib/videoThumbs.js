// The media library's video thumbnails. The server makes each one when it is first asked for
// (src/video_thumbs.rs), which takes a moment: they are asked for one after another, and only
// those of the rows on screen. More at once would also take all the connections a browser opens
// to one server, and "Go Live" would wait behind them.

const RETRY_MS = 5000;

export class VideoThumbs {
  #wanted = new Map(); // version -> item, in the order they came on screen
  #without = new Set();
  #busy = false;
  #held = false;
  #timer = null;

  /** `ready(version, address)`: a thumbnail can be shown. */
  constructor(ready, { fetch = (url) => globalThis.fetch(url), setTimeout = globalThis.setTimeout } = {}) {
    this.ready = ready;
    this.fetch = fetch;
    this.setTimeout = setTimeout;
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
    if (!on) this.#next();
  }

  async #next() {
    if (this.#busy || this.#held || this.#timer || !this.#wanted.size) return;
    const [version, item] = this.#wanted.entries().next().value;
    this.#wanted.delete(version);
    this.#busy = true;
    const url = `/api/media/${item.id}/thumb?v=${version}`;
    const status = await this.fetch(url).then((r) => (r.ok ? r.blob().then(() => 200) : r.status), () => 0);
    this.#busy = false;
    if (status === 200) this.ready(version, url);
    else if (status === 404) this.#without.add(version);
    else {
      // A video started, or the server is away: the same one again in a while.
      this.#wanted.set(version, item);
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
