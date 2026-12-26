import { getContext, setContext } from 'svelte';
import { api } from '../api.js';
import { tr, trCount } from '../i18n.js';
import { SONG_LIST_LIMIT } from './songs.svelte.js';
import { Server } from './server.svelte.js';
import { Layout } from './layout.svelte.js';
import { Show } from './show.svelte.js';
import { Library } from './library.svelte.js';
import { Songs } from './songs.svelte.js';
import { Bibles } from './bibles.svelte.js';
import { Custom } from './custom.svelte.js';
import { WebPages } from './webPages.svelte.js';
import { Media } from './media.svelte.js';
import { Playlists } from './playlists.svelte.js';
import { Themes } from './themes.svelte.js';
import { ServiceList } from './serviceList.svelte.js';
import { ServiceFile } from './serviceFile.svelte.js';
import { Templates } from './templates.svelte.js';
import { Drag } from './drag.svelte.js';
import { Dialogs } from './dialogs.svelte.js';
import { Search } from './search.svelte.js';
import { Editors } from './editors.svelte.js';
import { Alerts } from './alerts.svelte.js';
import { Display } from './display.svelte.js';
import { Pco } from './pco.svelte.js';
import { Updates } from './updates.svelte.js';
import { YouTube } from './youtube.svelte.js';
import { Keys } from './keys.svelte.js';

/** The control console's state, split by subject: one store a file, each reaching the others through
 * `app`. Made once per console (createConsole), then found from any component inside it with
 * useConsole. */
class Console {
  #readQuestion;

  /** Text in the console's language. */
  t = (key) => tr(this.server.lang, key);
  count = (n, one, many) => trCount(this.server.lang, n, one, many);

  /** The question that is up (lib/ask.js), if any. */
  get question() {
    return this.#readQuestion();
  }

  constructor({ snapshot, question }) {
    this.#readQuestion = question;
    this.server = new Server(this, snapshot);
    this.layout = new Layout(this);
    this.show = new Show(this);
    this.library = new Library(this);
    this.songs = new Songs(this);
    this.bibles = new Bibles(this);
    this.custom = new Custom(this);
    this.webPages = new WebPages(this);
    this.media = new Media(this);
    this.playlists = new Playlists(this);
    this.themes = new Themes(this);
    this.serviceList = new ServiceList(this);
    this.serviceFile = new ServiceFile(this);
    this.templates = new Templates(this);
    this.drag = new Drag(this);
    this.dialogs = new Dialogs(this);
    this.search = new Search(this);
    this.editors = new Editors(this);
    this.alerts = new Alerts(this);
    this.display = new Display(this);
    this.pco = new Pco(this);
    this.updates = new Updates(this);
    this.youtube = new YouTube(this);
    this.keys = new Keys(this);
  }

  /** The library and the settings, read once when the console opens. */
  load = async () => {
    try {
      const [inf, sList, bList, cList, pStatus, tList] = await Promise.all([
        api.info(),
        api.searchSongs('', SONG_LIST_LIMIT),
        api.listBibles(),
        api.listCustom(''),
        api.pcoStatus().catch(() => null),
        api.listThemes().catch(() => [])
      ]);
      this.server.info = inf;
      this.songs.list = sList;
      this.bibles.list = bList;
      const savedSettings = await api.getSettings().catch(() => null);
      const preferred = savedSettings?.default_bible_id;
      this.bibles.selected = bList.some((b) => b.id === preferred) ? preferred : (bList[0]?.id ?? '');
      this.custom.list = cList;
      this.pco.status = pStatus;
      this.themes.list = tList;
      this.display.autoOpen(savedSettings);
    } catch (e) {
      console.error(e);
    }
  };
}

const KEY = Symbol('console');

/** Call it while the console's own component starts: the stores set up effects.
 * `snapshot` and `question` are functions, so what they read stays reactive. */
export function createConsole(sources) {
  return setContext(KEY, new Console(sources));
}

/** The stores, from a component inside the console: const { t, server, songs } = useConsole(); */
export function useConsole() {
  return getContext(KEY);
}
