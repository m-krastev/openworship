// Pictures from the server, a few at a time. A browser opens six connections to one server, for all
// its windows together, and the server may need seconds to scale a new photo down on an old laptop:
// a page of slides asking for all its pictures at once leaves none, and "Go Live" waits behind them.

const AT_ONCE = 2;
/** Loaded pictures kept in memory, decoded: the next time they are there at once. */
const KEPT = 4;

export class Pictures {
  #waiting = []; // { url, resolve }
  #asked = new Map(); // url -> promise, while it waits or loads
  #loading = 0;
  #kept = new Map(); // url -> the picture, the last used last

  constructor(load = loadImage) {
    this.load = load;
  }

  /** Is it here already, so that it can be drawn without waiting? */
  has(url) {
    return this.#kept.has(url);
  }

  /** `done(loaded)` when it is here or can't be. Returns how to give up. `how`: as for get(); what is
   * on the screen now, unless told otherwise. */
  want(url, done, how = { first: true, keep: true }) {
    let over = false;
    const ask = () =>
      this.get(url, how).then((ok) => {
        if (over) return;
        if (ok === null) ask(); // dropped by the same picture elsewhere
        else done(ok);
      });
    ask();
    return () => {
      over = true;
      this.drop(url);
    };
  }

  /** Resolves when the picture is loaded and decoded (true), can't be (false) or was dropped (null).
   * `first`: what is on the screen now, ahead of those for later. `keep`: for a whole screen. */
  get(url, { first = false, keep = false } = {}) {
    const kept = this.#kept.get(url);
    if (kept) {
      this.#keep(url, kept);
      return Promise.resolve(true);
    }
    const asked = this.#asked.get(url);
    if (asked) {
      const at = this.#waiting.findIndex((w) => w.url === url);
      if (at >= 0) this.#waiting[at].keep ||= keep;
      if (first && at > 0) this.#waiting.unshift(...this.#waiting.splice(at, 1));
      return asked;
    }
    const promise = new Promise((resolve) => this.#waiting[first ? 'unshift' : 'push']({ url, resolve, keep }));
    this.#asked.set(url, promise);
    this.#next();
    return promise;
  }

  /** No longer wanted (scrolled away): not asked for, unless it is loading already. */
  drop(url) {
    const at = this.#waiting.findIndex((w) => w.url === url);
    if (at < 0) return;
    const [{ resolve }] = this.#waiting.splice(at, 1);
    this.#asked.delete(url);
    resolve(null);
  }

  #keep(url, picture) {
    this.#kept.delete(url);
    this.#kept.set(url, picture);
    if (this.#kept.size > KEPT) this.#kept.delete(this.#kept.keys().next().value);
  }

  #next() {
    while (this.#loading < AT_ONCE && this.#waiting.length) {
      const { url, resolve, keep } = this.#waiting.shift();
      this.#loading += 1;
      this.load(url).then((image) => {
        this.#loading -= 1;
        this.#asked.delete(url);
        // (One that failed is asked for again the next time it is wanted.)
        if (keep && image) this.#keep(url, image);
        resolve(!!image);
        this.#next();
      });
    }
  }
}

/** The picture, or null. */
function loadImage(url) {
  const img = new Image();
  img.src = url;
  return img.decode().then(() => img, () => null);
}

export const pictures = new Pictures();

/** An attachment for an <img> in a list: its picture, when it comes into view. */
export function inTurn(url) {
  return (img) => {
    let gone = false;
    let inView = false;
    const ask = () =>
      pictures.get(url).then((ok) => {
        if (gone) return;
        if (ok) img.src = url;
        if (ok !== null) io.disconnect();
        else if (inView) ask(); // dropped by the same picture elsewhere
      });
    const io = new IntersectionObserver((entries) => {
      const now = entries.at(-1).isIntersecting;
      if (now === inView) return;
      inView = now;
      if (now) ask();
      else pictures.drop(url);
    });
    io.observe(img);
    return () => {
      gone = true;
      io.disconnect();
      pictures.drop(url);
    };
  };
}
