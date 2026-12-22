<script>
  // Planning Center tab of the console library: browse plans and their items, search the
  // Planning Center song library, and put single items/songs in Preview, Live or the service.
  import { onMount, tick } from 'svelte';
  import { api } from '../lib/api.js';
  import { snapshot } from '../lib/ws.js';
  import { pco, fmtLength } from '../lib/pco.js';
  import { linkState, songLabel, bulkLinks, withLink } from '../lib/pcoLinks.js';
  import {
    planDay,
    todayYmd,
    isYmd,
    shiftMonth,
    nearestPlan,
    mergePlans,
    filterPlans,
    planDateLabel,
    dayLabel,
    monthLabel,
    planName,
    planNameParts
  } from '../lib/pcoBrowse.js';
  import Icon from './Icon.svelte';
  import Button from '../lib/ui/Button.svelte';
  import PcoLinkBox from './PcoLinkBox.svelte';
  import {
    mdiMagnify,
    mdiMonitor,
    mdiPlaylistPlay,
    mdiRefresh,
    mdiDatabaseImportOutline,
    mdiMusicNote,
    mdiTextBoxOutline,
    mdiFilmstrip,
    mdiCogOutline,
    mdiCheckCircleOutline,
    mdiLink,
    mdiLinkOff,
    mdiLinkPlus,
    mdiArrowLeft,
    mdiChevronLeft,
    mdiChevronRight,
    mdiPlaylistPlus,
    mdiDotsVertical,
    mdiCalendarClock,
    mdiCalendarCheckOutline
  } from '@mdi/js';

  let {
    t,
    startDrag = () => {},
    endDrag = () => {},
    onSongsChanged = () => {},
    onStatus = () => {},
    openSettings = () => {}
  } = $props();

  const LS = 'ow_pco_';
  const saved = (k, d) => {
    try {
      return localStorage.getItem(LS + k) ?? d;
    } catch {
      return d;
    }
  };
  const save = (k, v) => {
    try {
      localStorage.setItem(LS + k, v);
    } catch {
      /* private mode */
    }
  };

  let mode = $state(saved('mode', 'plans')); // plans | songs
  let preferLocal = $state(saved('prefer_local', '1') === '1');

  const savedJson = (k) => {
    try {
      return JSON.parse(saved(k, 'null'));
    } catch {
      return null;
    }
  };

  // --- Plans: the list of services (latest, or one month), or one service's items ---
  const PAST_PAGE = 15;
  let types = $state([]);
  let typeId = $state(saved('type', ''));
  let planView = $state(saved('view', 'list')); // list | plan
  let browse = $state(saved('browse', 'latest')); // latest | month
  let month = $state(saved('month', '') || todayYmd().slice(0, 7)); // YYYY-MM
  let goDay = $state(saved('go_day', '')); // the day jumped to (its nearest plan is picked)
  let upcomingPlans = $state([]);
  let pastPlans = $state([]);
  let pastNext = $state(null);
  let pastTotal = $state(null);
  let monthPlans = $state([]);
  let listFor = $state(''); // what the list holds: "type|latest" or "type|2025-12"
  let selPlanId = $state(saved('sel_plan', ''));
  let planFilter = $state('');
  let loadingList = $state(false);
  let loadingOlder = $state(false);
  let listErr = $state(null);
  /** The plan whose items are shown (kept whole, so its name shows without the list). */
  let openPlan = $state(savedJson('open_plan'));
  let planId = $derived(openPlan?.id || '');
  let menu = $state(null); // { x, y, plan }: a plan row's action menu
  let panelEl = $state(null);
  let items = $state([]);
  let itemsPlan = ''; // which plan `items` belongs to
  let selItemId = $state(null);
  /** item id -> true (use library song) / false (use Planning Center lyrics) */
  let localChoice = $state({});
  let loadingTypes = $state(false);
  let loadingItems = $state(false);
  let planErr = $state(null);

  // --- Songs ---
  let songQuery = $state('');
  let songField = $state(saved('song_field', 'title'));
  let songs = $state([]);
  let songsNext = $state(null);
  let songsTotal = $state(null);
  let loadingSongs = $state(false);
  let songErr = $state(null);
  let selSongId = $state(null);
  let arrangements = $state([]);
  let arrId = $state('');
  let loadingArr = $state(false);
  let songLocalChoice = $state({});

  let busy = $state(''); // what is being done right now ('' = idle)
  let status = $state(''); // last result line
  let statusErr = $state(false);
  let retryAt = $state(0); // rate limit: earliest time to ask again (ms)
  let now = $state(Date.now());

  let selItem = $derived(items.find((i) => i.id === selItemId) || null);
  let selSong = $derived(songs.find((s) => s.id === selSongId) || null);
  let selArr = $derived(arrangements.find((a) => a.id === arrId) || null);
  let locale = $derived(t('pcob_locale'));
  let listPlans = $derived(browse === 'month' ? monthPlans : [...upcomingPlans, ...pastPlans]);
  let shownPlans = $derived(filterPlans(listPlans, planFilter, (p) => planDateLabel(p, locale)));
  let shownUpcoming = $derived(browse === 'latest' ? shownPlans.filter((p) => !p.past) : []);
  let shownPast = $derived(browse === 'latest' ? shownPlans.filter((p) => p.past) : shownPlans);
  let selPlan = $derived(listPlans.find((p) => p.id === selPlanId) || null);
  let today = $state(todayYmd()); // refreshed on every load (a console can stay open for days)
  /** Jumped to a day: the plan nearest to it in the month shown. */
  let dayHit = $derived(
    browse === 'month' && goDay && goDay.slice(0, 7) === month && listFor === `${typeId}|${month}` ? nearestPlan(monthPlans, goDay) : null
  );
  let serviceCount = $derived(($snapshot?.service || []).length);
  let waitSecs = $derived(Math.max(0, Math.ceil((retryAt - now) / 1000)));

  // One ticking clock only while a rate-limit countdown is shown.
  $effect(() => {
    if (retryAt <= Date.now()) return;
    const id = setInterval(() => {
      now = Date.now();
      if (now >= retryAt) clearInterval(id);
    }, 1000);
    return () => clearInterval(id);
  });

  function errText(e) {
    if (!e) return '';
    const known = {
      not_configured: 'pco_err_not_configured',
      auth: 'pco_err_auth',
      forbidden: 'pco_err_forbidden',
      not_found: 'pco_err_not_found',
      rate_limited: 'pco_err_rate_limited',
      offline: 'pco_err_offline',
      timeout: 'pco_err_timeout',
      server: 'pco_err_server',
      app_offline: 'pco_err_app_offline'
    };
    const key = known[e.kind];
    if (!key) return e.message;
    return t(key).replace('{s}', String(e.retryAfter ?? ''));
  }

  function noteError(e) {
    if (e?.kind === 'rate_limited' && e.retryAfter) {
      retryAt = Date.now() + e.retryAfter * 1000;
      now = Date.now();
    }
    return { kind: e?.kind || 'http', text: errText(e), message: e?.message || '' };
  }

  // Responses can arrive out of order on a slow line: only the newest request may write.
  let seq = { types: 0, list: 0, items: 0, songs: 0, arr: 0 };

  async function loadTypes(fresh = false) {
    const my = ++seq.types;
    loadingTypes = true;
    listErr = null;
    try {
      const list = await pco.serviceTypes(fresh);
      if (my !== seq.types) return;
      types = list;
      if (!list.some((x) => x.id === typeId)) typeId = list[0]?.id || '';
      // The remembered open plan belongs to another (or a removed) service type.
      if (openPlan && openPlan.service_type_id && openPlan.service_type_id !== typeId) closePlan();
      if (typeId) {
        if (planView === 'plan' && openPlan) loadItems(fresh);
        await loadList(fresh, Number(saved('past_count', '0')) || 0);
      }
    } catch (e) {
      if (my === seq.types) listErr = noteError(e);
    } finally {
      if (my === seq.types) loadingTypes = false;
    }
  }

  /**
   * Load the list of services: the upcoming ones and the last PAST_PAGE (or `keep`, to show
   * as many as before a reload), or the plans of `month`.
   */
  async function loadList(fresh = false, keep = 0) {
    if (!typeId) return;
    save('type', typeId);
    const my = ++seq.list;
    today = todayYmd();
    const want = browse === 'month' ? `${typeId}|${month}` : `${typeId}|latest`;
    const restoring = listFor === '' ; // first load: put the list back where it was
    if (listFor !== want) {
      // Never leave another month's (or type's) plans on screen while this one loads.
      upcomingPlans = [];
      pastPlans = [];
      monthPlans = [];
      pastNext = null;
      pastTotal = null;
    }
    loadingList = true;
    listErr = null;
    try {
      if (browse === 'month') {
        const page = await pco.planPage(typeId, { month }, fresh);
        if (my !== seq.list) return;
        monthPlans = page.plans;
      } else {
        const limit = Math.min(100, Math.max(PAST_PAGE, keep || pastPlans.length));
        const [up, past] = await Promise.allSettled([
          pco.planPage(typeId, { range: 'upcoming', limit: 25 }, fresh),
          pco.planPage(typeId, { range: 'past', limit }, fresh)
        ]);
        if (my !== seq.list) return;
        if (up.status === 'rejected' && past.status === 'rejected') throw up.reason;
        // One half failing shouldn't hide the other.
        const failed = up.status === 'rejected' ? up.reason : past.status === 'rejected' ? past.reason : null;
        if (failed) setStatus(noteError(failed).text, true);
        upcomingPlans = up.status === 'fulfilled' ? up.value.plans : [];
        pastPlans = past.status === 'fulfilled' ? past.value.plans : [];
        pastNext = past.status === 'fulfilled' ? (past.value.next_offset ?? null) : null;
        pastTotal = past.status === 'fulfilled' ? (past.value.total ?? null) : null;
        save('past_count', String(pastPlans.length));
      }
      listFor = want;
      pickPlanInList(restoring);
    } catch (e) {
      if (my === seq.list) listErr = noteError(e);
    } finally {
      if (my === seq.list) loadingList = false;
    }
  }

  /** After a load, choose the highlighted plan and bring it into view. */
  async function pickPlanInList(restoring) {
    const list = listPlans;
    let pick = null;
    if (dayHit) pick = dayHit.plan;
    else if (list.some((p) => p.id === selPlanId)) pick = list.find((p) => p.id === selPlanId);
    else if (openPlan && list.some((p) => p.id === openPlan.id)) pick = list.find((p) => p.id === openPlan.id);
    else if (browse === 'month' && month === today.slice(0, 7)) pick = nearestPlan(list, today)?.plan;
    else pick = list.find((p) => !p.past) || list[0];
    selPlanId = pick?.id || '';
    if (selPlanId) save('sel_plan', selPlanId);
    await tick();
    if (restoring && scrollPos.list) {
      if (listEl) listEl.scrollTop = scrollPos.list;
    } else if (selPlanId) {
      document.getElementById(`pco-plan-${selPlanId}`)?.scrollIntoView({ block: dayHit ? 'center' : 'nearest' });
    }
  }

  async function loadOlder() {
    if (pastNext == null || loadingOlder || browse !== 'latest') return;
    const my = seq.list;
    loadingOlder = true;
    try {
      const page = await pco.planPage(typeId, { range: 'past', offset: pastNext, limit: PAST_PAGE });
      if (my !== seq.list) return;
      pastPlans = mergePlans(pastPlans, page.plans);
      pastNext = page.next_offset ?? null;
      pastTotal = page.total ?? pastTotal;
      save('past_count', String(pastPlans.length));
    } catch (e) {
      setStatus(noteError(e).text, true);
    } finally {
      loadingOlder = false;
    }
  }

  /** Show the plans of a month; with a day, pick the plan nearest to it. */
  function goMonth(ym, day = '') {
    browse = 'month';
    month = ym;
    goDay = day;
    save('browse', 'month');
    save('month', ym);
    save('go_day', day);
    scrollPos.list = 0;
    loadList();
  }

  function goToDay(ymd) {
    if (isYmd(ymd)) goMonth(ymd.slice(0, 7), ymd);
  }

  function goLatest() {
    browse = 'latest';
    goDay = '';
    save('browse', 'latest');
    save('go_day', '');
    scrollPos.list = 0;
    loadList();
  }

  function openPlanRow(p) {
    if (!p) return;
    menu = null;
    openPlan = { ...p, service_type_id: typeId };
    selPlanId = p.id;
    planView = 'plan';
    save('view', 'plan');
    save('open_plan', JSON.stringify(openPlan));
    save('sel_plan', p.id);
    if (itemsPlan !== `${typeId}/${p.id}`) scrollPos.items = 0;
    loadItems();
    tick().then(() => itemsEl?.focus());
  }

  function closePlan() {
    openPlan = null;
    planView = 'list';
    save('view', 'list');
    save('open_plan', 'null');
  }

  async function backToList() {
    planView = 'list';
    save('view', 'list');
    if (!listFor.startsWith(`${typeId}|`)) loadList();
    await tick();
    listEl?.focus();
    if (selPlanId) document.getElementById(`pco-plan-${selPlanId}`)?.scrollIntoView({ block: 'nearest' });
  }

  function onTypeChange(id) {
    typeId = id;
    closePlan();
    selPlanId = '';
    listFor = '';
    scrollPos.list = 0;
    loadList();
  }

  // Scroll positions of the two lists, kept while switching tabs and over a reload.
  let listEl = $state(null);
  let itemsEl = $state(null);
  const scrollPos = { list: Number(saved('scroll_list', '0')) || 0, items: Number(saved('scroll_items', '0')) || 0 };

  /** Attachment: remember a list's scroll position and put it back when the list is shown
   *  again (the panel is hidden, not destroyed, when another library tab is open). */
  const keepScroll = (key) => (node) => {
    let timer = null;
    let hidden = node.clientHeight === 0;
    const onScroll = () => {
      if (node.clientHeight === 0) return;
      scrollPos[key] = node.scrollTop;
      clearTimeout(timer);
      timer = setTimeout(() => save(`scroll_${key}`, String(Math.round(scrollPos[key]))), 300);
    };
    const ro = new ResizeObserver(() => {
      const now = node.clientHeight === 0;
      if (hidden && !now) node.scrollTop = scrollPos[key];
      hidden = now;
    });
    node.addEventListener('scroll', onScroll, { passive: true });
    ro.observe(node);
    if (scrollPos[key]) tick().then(() => (node.scrollTop = scrollPos[key]));
    return () => {
      node.removeEventListener('scroll', onScroll);
      ro.disconnect();
      clearTimeout(timer);
    };
  };

  async function loadItems(fresh = false) {
    if (!typeId || !planId) return;
    const forPlanId = planId;
    const my = ++seq.items;
    const forPlan = `${typeId}/${planId}`;
    // Never leave another plan's items on screen (and clickable) while this one loads.
    if (itemsPlan !== forPlan) {
      items = [];
      selItemId = null;
    }
    loadingItems = true;
    planErr = null;
    try {
      const list = await pco.planItems(typeId, forPlanId, fresh);
      if (my !== seq.items) return;
      items = list;
      itemsPlan = forPlan;
      if (!list.some((i) => i.id === selItemId)) {
        selItemId = list.find((i) => i.item_type !== 'header')?.id ?? null;
      }
    } catch (e) {
      if (my === seq.items) {
        items = [];
        itemsPlan = '';
        planErr = noteError(e);
      }
    } finally {
      if (my === seq.items) loadingItems = false;
    }
  }

  let searchTimer = null;
  let searchAbort = null;
  function onSongInput() {
    clearTimeout(searchTimer);
    // Wait for a pause in typing: every keystroke would be a request to Planning Center.
    searchTimer = setTimeout(() => searchSongs(), 450);
  }

  async function searchSongs(more = false, fresh = false) {
    clearTimeout(searchTimer);
    searchAbort?.abort();
    const ctrl = new AbortController();
    searchAbort = ctrl;
    const my = ++seq.songs;
    loadingSongs = true;
    songErr = null;
    save('song_field', songField);
    try {
      const offset = more ? songsNext || 0 : 0;
      const page = await pco.searchSongs(songQuery.trim(), songField, offset, fresh, ctrl.signal);
      if (my !== seq.songs) return;
      songs = more ? [...songs, ...page.songs] : page.songs;
      songsNext = page.next_offset ?? null;
      songsTotal = page.total ?? null;
      if (!songs.some((s) => s.id === selSongId)) selectSong(songs[0]?.id ?? null);
    } catch (e) {
      if (e.name === 'AbortError' || my !== seq.songs) return;
      songErr = noteError(e);
    } finally {
      if (my === seq.songs) loadingSongs = false;
    }
  }

  async function selectSong(id, fresh = false) {
    if (selSongId === id && arrangements.length && !fresh) return;
    selSongId = id;
    arrangements = [];
    arrId = '';
    if (!id) return;
    const my = ++seq.arr;
    loadingArr = true;
    try {
      const list = await pco.arrangements(id, fresh);
      if (my !== seq.arr) return;
      arrangements = list;
      arrId = list[0]?.id || '';
    } catch (e) {
      if (my === seq.arr) setStatus(noteError(e).text, true);
    } finally {
      if (my === seq.arr) loadingArr = false;
    }
  }

  function setStatus(text, isErr = false) {
    status = text;
    statusErr = isErr;
  }

  function useLocalForItem(it) {
    if (!it?.song?.local_match) return false;
    return localChoice[it.id] ?? preferLocal;
  }
  function useLocalForSong(s) {
    if (!s?.local_match) return false;
    return songLocalChoice[s.id] ?? preferLocal;
  }

  /** The service item for a plan row or a song (fetched on demand). */
  async function buildFor(kind, target) {
    if (kind === 'item') return pco.planItem(typeId, planId, target.id, useLocalForItem(target));
    const arr = target.id === selSongId ? arrId || null : null;
    return pco.songItem(target.id, arr, useLocalForSong(target));
  }

  async function act(action, kind, target) {
    if (!target || busy) return;
    if (kind === 'item' && target.item_type === 'header') return;
    busy = action;
    setStatus('');
    try {
      const item = await buildFor(kind, target);
      if (action === 'live') await api.setLive(item, 0);
      else if (action === 'service') {
        await api.serviceAdd(item);
        setStatus(t('pco_added').replace('{title}', item.title));
      } else await api.setPreview(item, 0);
    } catch (e) {
      setStatus(e.kind ? noteError(e).text : e.message, true);
    } finally {
      busy = '';
    }
  }

  /** "Sun, April 5, 2026 — ЦВЕТНИЦА · ВЕЛИКДЕН" */
  function planFullLabel(p) {
    if (!p) return '';
    const name = planName(p);
    const date = planDateLabel(p, locale);
    return name ? `${date} — ${name}` : date;
  }

  function itemsLabel(n) {
    if (!n) return t('pcob_items_none');
    return n === 1 ? t('pcob_items_one') : t('pcob_items').replace('{n}', String(n));
  }

  /** Add a whole plan to the service (or replace the service with it), like OpenLP's import. */
  async function addPlan(p, replace) {
    if (!p || busy) return;
    menu = null;
    // Replacing throws the current service away: ask first, unless there is nothing to lose.
    if (
      replace &&
      serviceCount > 0 &&
      !confirm(t('pcob_replace_confirm').replace('{n}', String(serviceCount)).replace('{plan}', planFullLabel(p)))
    )
      return;
    busy = p.id === planId && planView === 'plan' ? 'all' : 'plan';
    setStatus('');
    try {
      const res = await api.pcoSync(typeId, p.id, p.title || p.dates, p.dates, replace, preferLocal);
      onStatus(res.status);
      const r = res.report;
      const line = t('pco_synced')
        .replace('{total}', String(r.total_items))
        .replace('{songs}', String(r.matched_local_songs))
        .replace('{bibles}', String(r.matched_bibles))
        .replace('{pco}', String(r.imported_from_pco));
      setStatus(r.linked_songs ? `${line} · ${t('pcol_synced_linked').replace('{n}', String(r.linked_songs))}` : line);
    } catch (e) {
      setStatus(t('pco_sync_error').replace('{msg}', e.message), true);
    } finally {
      busy = '';
    }
  }

  function addAll(replace) {
    return addPlan(openPlan, replace);
  }

  function openMenu(e, p, fromButton = false) {
    e.preventDefault();
    e.stopPropagation();
    selPlanId = p.id;
    let x = e.clientX;
    let y = e.clientY;
    if (fromButton) {
      const r = e.currentTarget.getBoundingClientRect();
      x = r.right - 180;
      y = r.bottom + 2;
    }
    // Keep the menu over the library panel when it fits there (it's narrow), else on screen.
    const box = panelEl?.getBoundingClientRect();
    const right = box && box.width >= 200 ? box.right - 4 : window.innerWidth - 4;
    menu = { x: Math.max(4, Math.min(x, right - 186)), y: Math.max(4, Math.min(y, window.innerHeight - 130)), plan: p };
    tick().then(() => document.querySelector('.pco-menu button')?.focus());
  }

  function menuKey(e) {
    if (e.key === 'Escape') {
      e.stopPropagation();
      e.preventDefault();
      menu = null;
      listEl?.focus();
    } else if (e.key === 'ArrowDown' || e.key === 'ArrowUp') {
      e.stopPropagation();
      e.preventDefault();
      const btns = [...document.querySelectorAll('.pco-menu button:not(:disabled)')];
      const i = btns.indexOf(document.activeElement);
      btns[(i + (e.key === 'ArrowDown' ? 1 : btns.length - 1)) % btns.length]?.focus();
    }
  }

  async function importToLibrary() {
    const s = selSong;
    if (!s || busy) return;
    const have = (s.link && !s.link.broken && s.link) || s.local_match;
    if (have && !confirm(t('pco_import_dup_confirm').replace('{title}', have.title))) return;
    busy = 'import';
    setStatus('');
    try {
      const r = await pco.importSong(s.id, arrId || null);
      setStatus(t('pcol_import_linked').replace('{title}', r.title));
      onSongsChanged();
      // The song is in the library now, linked to this Planning Center song.
      showLink(s.id, { song_id: r.song_id, title: r.title, songbook: '', broken: false });
    } catch (e) {
      setStatus(e.kind ? noteError(e).text : e.message, true);
    } finally {
      busy = '';
    }
  }

  // --- Links to library songs ---
  let planBulk = $derived(bulkLinks(items.map((i) => i.song)));
  let songsBulk = $derived(bulkLinks(songs));

  /** Show a new link (or none) on every row of this Planning Center song, in both lists. */
  function showLink(pcoSongId, link) {
    items = items.map((it) => (it.song?.id === pcoSongId ? { ...it, song: withLink(it.song, pcoSongId, link) } : it));
    songs = songs.map((s) => withLink(s, pcoSongId, link));
  }

  async function linkSong(pcoSong, songId) {
    if (!pcoSong || busy) return;
    busy = 'link';
    setStatus('');
    try {
      const view = await pco.link(pcoSong.id, songId, pcoSong.title);
      showLink(pcoSong.id, view);
      setStatus(t('pcol_linked_one').replace('{pco}', pcoSong.title).replace('{title}', songLabel(view)));
    } catch (e) {
      setStatus(e.kind && e.kind !== 'http' ? noteError(e).text : e.message, true);
    } finally {
      busy = '';
    }
  }

  async function unlinkSong(pcoSong) {
    if (!pcoSong || busy) return;
    busy = 'link';
    setStatus('');
    try {
      await pco.unlink(pcoSong.id);
      showLink(pcoSong.id, null);
      setStatus(t('pcol_unlinked').replace('{pco}', pcoSong.title));
    } catch (e) {
      setStatus(e.kind && e.kind !== 'http' ? noteError(e).text : e.message, true);
    } finally {
      busy = '';
    }
  }

  async function linkAll(list) {
    if (!list.length || busy) return;
    busy = 'link';
    setStatus('');
    try {
      const views = await pco.linkMany(list);
      list.forEach((l, i) => views[i] && showLink(l.pco_song_id, views[i]));
      setStatus(t('pcol_linked_many').replace('{n}', String(views.length)));
    } catch (e) {
      setStatus(e.kind && e.kind !== 'http' ? noteError(e).text : e.message, true);
    } finally {
      busy = '';
    }
  }

  function linkIcon(song) {
    const st = linkState(song);
    if (st === 'linked') return mdiLink;
    if (st === 'broken') return mdiLinkOff;
    if (st === 'suggested' || st === 'possible') return mdiLinkPlus;
    return null;
  }

  function linkLine(song) {
    const st = linkState(song);
    if (st === 'linked') return t('pcol_linked_short').replace('{title}', songLabel(song.link));
    if (st === 'broken') return t('pcol_broken_short');
    if (st === 'suggested') return t('pcol_suggested_short').replace('{title}', songLabel(song.suggestions[0]));
    if (st === 'possible') return t('pcol_possible_short').replace('{title}', songLabel(song.suggestions[0]));
    return '';
  }

  function refresh() {
    if (mode === 'plans') {
      if (types.length === 0) loadTypes(true);
      else if (planView === 'plan') loadItems(true);
      else loadList(true);
    } else {
      searchSongs(false, true);
      if (selSongId) selectSong(selSongId, true);
    }
  }

  function setMode(m) {
    mode = m;
    save('mode', m);
    if (m === 'songs' && songs.length === 0 && !loadingSongs) searchSongs();
    if (m === 'plans' && types.length === 0 && !loadingTypes) loadTypes();
  }

  // Keyboard: arrows move, Enter = Preview, Shift+Enter = Live (like the Songs tab).
  function listKey(e, kind) {
    // These keys drive the projector at console level (next/previous slide, Enter = go live):
    // here they belong to this list only.
    if (['ArrowDown', 'ArrowUp', 'Enter', 'ArrowLeft', 'ArrowRight', 'Backspace'].includes(e.key)) e.stopPropagation();
    if (kind === 'item' && (e.key === 'ArrowLeft' || e.key === 'Backspace')) {
      e.preventDefault();
      backToList();
      return;
    }
    if (kind === 'plan' && (e.key === 'Enter' || e.key === 'ArrowRight')) {
      e.preventDefault();
      openPlanRow(selPlan && shownPlans.includes(selPlan) ? selPlan : shownPlans[0]);
      return;
    }
    if (kind === 'plan' && e.key === 'ContextMenu' && selPlan) {
      const el = document.getElementById(`pco-plan-${selPlan.id}`)?.querySelector('.row-act.more');
      if (el) openMenu({ preventDefault() {}, stopPropagation() {}, currentTarget: el }, selPlan, true);
      return;
    }
    const list = kind === 'item' ? items.filter((i) => i.item_type !== 'header') : kind === 'plan' ? [...shownUpcoming, ...shownPast] : songs;
    const cur = kind === 'item' ? selItemId : kind === 'plan' ? selPlanId : selSongId;
    const i = list.findIndex((x) => x.id === cur);
    let next = null;
    if (e.key === 'ArrowDown') next = list[Math.min(list.length - 1, i + 1)];
    else if (e.key === 'ArrowUp') next = list[Math.max(0, i - 1)];
    else if (e.key === 'Enter' && i >= 0) {
      e.preventDefault();
      act(e.shiftKey ? 'live' : 'preview', kind, list[i]);
      return;
    }
    if (next) {
      e.preventDefault();
      if (kind === 'item') selItemId = next.id;
      else if (kind === 'plan') {
        selPlanId = next.id;
        save('sel_plan', next.id);
      } else selectSong(next.id);
      document.getElementById(`pco-${kind}-${next.id}`)?.scrollIntoView({ block: 'nearest' });
    }
  }

  function itemIcon(it) {
    if (it.item_type === 'song') return mdiMusicNote;
    if (it.item_type === 'media') return mdiFilmstrip;
    return mdiTextBoxOutline;
  }

  function itemMeta(it) {
    const parts = [];
    if (it.item_type === 'song') {
      if (it.key_name) parts.push(it.key_name);
      if (it.arrangement?.name) parts.push(it.arrangement.name);
    } else if (it.item_type === 'media') {
      const key = `pco_media_${it.media_type}`;
      const label = it.media_type ? t(key) : '';
      parts.push(label && label !== key ? label : it.media_type || t('pco_media'));
    }
    if (it.description) parts.push(it.description);
    return parts.join(' · ');
  }

  let inPlanList = $derived(mode === 'plans' && planView === 'list');
  let canAct = $derived(
    !busy && (mode === 'plans' ? planView === 'plan' && !!selItem && selItem.item_type !== 'header' : !!selSong)
  );
  // In the list of services, "Add to service" adds the highlighted service whole.
  let canAdd = $derived(inPlanList ? !busy && !!selPlan : canAct);
  function actSelected(action) {
    if (inPlanList) {
      if (action === 'service') addPlan(selPlan, false);
    } else if (mode === 'plans') act(action, 'item', selItem);
    else act(action, 'song', selSong);
  }

  onMount(() => {
    if (mode === 'plans') loadTypes();
    else searchSongs();
  });
</script>

<svelte:window
  onclick={() => (menu = null)}
  onresize={() => (menu = null)}
/>

<div class="pco-panel" bind:this={panelEl}>
  <div class="lib-toolbar">
    <button class="icon-btn" title={t('preview')} disabled={!canAct} onclick={() => actSelected('preview')}>
      <Icon path={mdiMagnify} size={16} />
    </button>
    <button class="icon-btn" title={t('send_live')} disabled={!canAct} onclick={() => actSelected('live')}>
      <Icon path={mdiMonitor} size={16} />
    </button>
    <button class="icon-btn" title={inPlanList ? t('pcob_add_selected') : t('add_to_service')} disabled={!canAdd} onclick={() => actSelected('service')}>
      <Icon path={mdiPlaylistPlay} size={17} />
    </button>
    {#if mode === 'songs'}
      <span class="tb-sep"></span>
      <button class="icon-btn" title={t('pco_import_song')} disabled={!selSong || !!busy} onclick={importToLibrary}>
        <Icon path={mdiDatabaseImportOutline} size={16} />
      </button>
    {/if}
    <span class="tb-grow"></span>
    <button class="icon-btn" title={t('pco_refresh')} disabled={waitSecs > 0} onclick={refresh}>
      <Icon path={mdiRefresh} size={16} />
    </button>
    <button class="icon-btn" title={t('pco_settings')} onclick={openSettings}>
      <Icon path={mdiCogOutline} size={16} />
    </button>
  </div>

  <div class="seg" role="tablist">
    <button role="tab" aria-selected={mode === 'plans'} class:on={mode === 'plans'} onclick={() => setMode('plans')}>{t('pco_plans')}</button>
    <button role="tab" aria-selected={mode === 'songs'} class:on={mode === 'songs'} onclick={() => setMode('songs')}>{t('pco_song_library')}</button>
  </div>

  {#if mode === 'plans' && planView === 'list'}
    <div class="pad col">
      <select class="input" value={typeId} onchange={(e) => onTypeChange(e.currentTarget.value)} disabled={loadingTypes} title={t('pco_service_type')}>
        {#if loadingTypes && types.length === 0}<option value="">{t('pco_loading')}</option>{/if}
        {#each types as st (st.id)}<option value={st.id}>{st.name}</option>{/each}
      </select>
      <div class="row">
        <input
          class="input date"
          type="date"
          value={browse === 'month' ? goDay : ''}
          onchange={(e) => goToDay(e.currentTarget.value)}
          onkeydown={(e) => {
            if (e.key === 'Enter') {
              e.preventDefault();
              e.stopPropagation();
              goToDay(e.currentTarget.value);
            }
          }}
          title={t('pcob_go_date_hint')}
          aria-label={t('pcob_go_date')}
        />
        <Button variant="secondary" size="sm" active={browse === 'latest'} class="btn latest" onclick={goLatest} title={t('pcob_latest_hint')}>{t('pcob_latest')}</Button>
      </div>
      <input
        class="input"
        type="search"
        placeholder={t('pcob_filter')}
        title={t('pcob_filter_hint')}
        bind:value={planFilter}
        onkeydown={(e) => {
          if (e.key === 'Enter') {
            e.preventDefault();
            e.stopPropagation();
            openPlanRow(selPlan && shownPlans.includes(selPlan) ? selPlan : shownPlans[0]);
          } else if (e.key === 'ArrowDown' || e.key === 'ArrowUp') listKey(e, 'plan');
        }}
      />
    </div>
    {#if browse === 'month'}
      <div class="monthbar">
        <button class="icon-btn" title={t('pcob_prev_month')} onclick={() => goMonth(shiftMonth(month, -1))}><Icon path={mdiChevronLeft} size={18} /></button>
        <span class="mname">{monthLabel(month, locale)}</span>
        <button class="icon-btn" title={t('pcob_next_month')} onclick={() => goMonth(shiftMonth(month, 1))}><Icon path={mdiChevronRight} size={18} /></button>
      </div>
    {/if}

    <!-- svelte-ignore a11y_no_noninteractive_tabindex -->
    <div class="rows" tabindex="0" role="listbox" aria-label={t('pcob_services')} bind:this={listEl} {@attach keepScroll('list')} onkeydown={(e) => listKey(e, 'plan')}>
      {#if listErr}
        <div class="err">
          <div>{listErr.text}</div>
          {#if listErr.kind === 'auth' || listErr.kind === 'not_configured' || listErr.kind === 'forbidden'}
            <Button variant="secondary" size="sm" class="btn" onclick={openSettings}>{t('pco_check_settings')}</Button>
          {:else}
            <Button variant="secondary" size="sm" class="btn" disabled={waitSecs > 0} onclick={() => (types.length ? loadList(true) : loadTypes(true))}>
              {waitSecs > 0 ? t('pco_retry_in').replace('{s}', String(waitSecs)) : t('pco_retry')}
            </Button>
          {/if}
        </div>
      {:else if (loadingList || loadingTypes) && listPlans.length === 0}
        <div class="empty">{t('pco_loading')}</div>
      {:else if listPlans.length === 0}
        <div class="empty">{browse === 'month' ? t('pcob_month_empty').replace('{month}', monthLabel(month, locale)) : t('pcob_none')}</div>
      {:else if shownPlans.length === 0}
        <div class="empty">{t('pcob_no_match').replace('{q}', planFilter.trim())}</div>
      {/if}
      {#if dayHit && !dayHit.exact && !listErr}
        <div class="notice">
          {t('pcob_no_plan_on').replace('{date}', dayLabel(goDay, locale)).replace('{near}', planDateLabel(dayHit.plan, locale))}
        </div>
      {/if}
      {#if shownUpcoming.length}
        <div class="hdr">{t('pco_upcoming')}</div>
      {/if}
      {#each [...shownUpcoming, ...shownPast] as p, i (p.id)}
        {#if browse === 'latest' && i === shownUpcoming.length && shownUpcoming.length}
          <div class="hdr">{t('pco_past')}</div>
        {/if}
        <!-- svelte-ignore a11y_click_events_have_key_events -->
        <div
          id="pco-plan-{p.id}"
          class="row prow"
          class:selected={selPlanId === p.id}
          class:opened={openPlan?.id === p.id}
          role="option"
          aria-selected={selPlanId === p.id}
          tabindex="-1"
          onclick={() => openPlanRow(p)}
          oncontextmenu={(e) => openMenu(e, p)}
          title={`${planFullLabel(p)}\n${p.dates} · ${itemsLabel(p.items_count)}`}
        >
          <span class="ico"><Icon path={p.past ? mdiCalendarCheckOutline : mdiCalendarClock} size={14} /></span>
          <span class="txt">
            <span class="line1">
              <span class="ttl">{planDateLabel(p, locale)}</span>
            </span>
            <span class="line2 pline"
              ><span class="pname">{planNameParts(p).title}</span
              >{#if planNameParts(p).series}<span class="pser">· {planNameParts(p).series}</span>{/if}<span class="cnt"
                >{#if planDay(p) === today}<span class="tag">{t('pcob_today_tag')}</span>{:else if !p.past && browse === 'month'}<span class="tag">{t('pcob_upcoming_tag')}</span>{/if}{itemsLabel(p.items_count)}</span
            ></span>
          </span>
          <button
            class="row-act"
            title={t('pcob_add_plan_hint')}
            aria-label={t('pcob_add_plan')}
            disabled={!!busy}
            onclick={(e) => {
              e.stopPropagation();
              addPlan(p, false);
            }}><Icon path={mdiPlaylistPlus} size={17} /></button>
          <button
            class="row-act more"
            title={t('pcob_more')}
            aria-label={t('pcob_more')}
            aria-haspopup="menu"
            onclick={(e) => openMenu(e, p, true)}><Icon path={mdiDotsVertical} size={16} /></button>
        </div>
      {/each}
      {#if loadingList && listPlans.length > 0}<div class="loading-bar">{t('pco_loading')}</div>{/if}
      {#if browse === 'latest' && pastNext != null && !listErr}
        <Button variant="secondary" size="sm" class="btn more" disabled={loadingOlder} onclick={loadOlder}>
          {loadingOlder
            ? t('pco_loading')
            : pastTotal != null
              ? t('pcob_load_older').replace('{n}', String(pastPlans.length)).replace('{total}', String(pastTotal))
              : t('pcob_load_older_short')}
        </Button>
      {:else if browse === 'latest' && pastPlans.length > 0 && !loadingList && !listErr}
        <div class="loading-bar">{t('pcob_no_older')}</div>
      {/if}
    </div>
  {:else if mode === 'plans'}
    <div class="planbar">
      <Button variant="secondary" size="sm" icon={mdiArrowLeft} class="btn back" onclick={backToList} title={t('pcob_back_hint')}>{t('pcob_back')}</Button>
      <span class="ptitle" title={openPlan ? `${planFullLabel(openPlan)}\n${openPlan.dates}` : ''}>
        <span class="pdate">{openPlan ? planDateLabel(openPlan, locale) : ''}</span>
        {#if openPlan && planName(openPlan)}<span class="pname">{planName(openPlan)}</span>{/if}
      </span>
    </div>

    <!-- svelte-ignore a11y_no_noninteractive_tabindex -->
    <div class="rows" tabindex="0" role="listbox" aria-label={t('pco_plan')} bind:this={itemsEl} {@attach keepScroll('items')} onkeydown={(e) => listKey(e, 'item')}>
      {#if planErr}
        <div class="err">
          <div>{planErr.text}</div>
          {#if planErr.kind === 'auth' || planErr.kind === 'not_configured' || planErr.kind === 'forbidden'}
            <Button variant="secondary" size="sm" class="btn" onclick={openSettings}>{t('pco_check_settings')}</Button>
          {:else}
            <Button variant="secondary" size="sm" class="btn" disabled={waitSecs > 0} onclick={() => (types.length ? loadItems(true) : loadTypes(true))}>
              {waitSecs > 0 ? t('pco_retry_in').replace('{s}', String(waitSecs)) : t('pco_retry')}
            </Button>
          {/if}
        </div>
      {:else if (loadingItems || loadingTypes) && items.length === 0}
        <div class="empty">{t('pco_loading')}</div>
      {:else if openPlan && items.length === 0}
        <div class="empty">{t('pco_plan_empty')}</div>
      {/if}
      {#each items as it (it.id)}
        {#if it.item_type === 'header'}
          <div class="hdr">{it.title}</div>
        {:else}
          <button
            id="pco-item-{it.id}"
            class="row"
            class:selected={selItemId === it.id}
            class:dim={it.service_position === 'pre' || it.service_position === 'post'}
            draggable="true"
            ondragstart={(e) => startDrag(e, { type: 'pco', label: it.title, resolve: () => buildFor('item', it) })}
            ondragend={endDrag}
            onclick={() => (selItemId = it.id)}
            ondblclick={() => act('preview', 'item', it)}
            title={[it.title, ...it.notes.map((n) => `${n.category ? n.category + ': ' : ''}${n.content}`)].join('\n')}
          >
            <span class="ico"><Icon path={itemIcon(it)} size={14} /></span>
            <span class="txt">
              <span class="line1">
                <span class="ttl">{it.title}</span>
                {#if it.song?.local_match && !it.song?.link}<span class="lib" title={t('pco_in_library')}><Icon path={mdiCheckCircleOutline} size={12} /></span>{/if}
                {#if it.length}<span class="len">{fmtLength(it.length)}</span>{/if}
              </span>
              {#if itemMeta(it) || it.notes.length}
                <span class="line2">{itemMeta(it)}{#if it.notes.length}{itemMeta(it) ? ' · ' : ''}✎ {it.notes.length}{/if}</span>
              {/if}
              {#if it.song && linkLine(it.song)}
                <span class="line2 linkline st-{linkState(it.song)}"><Icon path={linkIcon(it.song)} size={11} />{linkLine(it.song)}</span>
              {/if}
            </span>
          </button>
        {/if}
      {/each}
      {#if loadingItems && items.length > 0}<div class="loading-bar">{t('pco_loading')}</div>{/if}
    </div>

    {#if selItem}
      <div class="details">
        {#if selItem.item_type === 'song'}
          <div class="dline">
            {#if selItem.song?.author}<span>{selItem.song.author}</span>{/if}
            {#if selItem.song?.ccli_number}<span class="muted">CCLI {selItem.song.ccli_number}</span>{/if}
          </div>
          {#if (selItem.custom_sequence.length ? selItem.custom_sequence : selItem.arrangement?.sequence || []).length}
            <div class="dline muted seqline" title={t('pco_sequence')}>
              {(selItem.custom_sequence.length ? selItem.custom_sequence : selItem.arrangement.sequence).join(' → ')}
            </div>
          {/if}
          {#if selItem.song}
            <PcoLinkBox {t} song={selItem.song} disabled={!!busy} onlink={(id) => linkSong(selItem.song, id)} onunlink={() => unlinkSong(selItem.song)} />
          {/if}
          {#if selItem.song?.local_match && linkState(selItem.song) !== 'linked'}
            <label class="match" title={t('pco_use_library_hint')}>
              <input type="checkbox" checked={useLocalForItem(selItem)} onchange={(e) => (localChoice = { ...localChoice, [selItem.id]: e.currentTarget.checked })} />
              <span>{t(selItem.song.local_match.by === 'ccli' ? 'pco_match_ccli' : 'pco_match_title').replace('{title}', selItem.song.local_match.title)}</span>
            </label>
          {/if}
        {/if}
        {#each selItem.notes as n}
          <div class="dline note"><strong>{n.category || t('pco_note')}:</strong> {n.content}</div>
        {/each}
      </div>
    {/if}

    <div class="pad row foot">
      <Button variant="secondary" size="sm" class="btn" disabled={!openPlan || !!busy || items.length === 0} onclick={() => addAll(false)} title={t('pco_add_all_hint')}>
        {busy === 'all' ? t('pco_working') : t('pco_add_all')}
      </Button>
      <Button variant="ghost" size="sm" class="btn subtle" disabled={!openPlan || !!busy || items.length === 0} onclick={() => addAll(true)}>{t('pco_replace_service')}</Button>
      {#if planBulk.length}
        <Button variant="secondary" size="sm" icon={mdiLinkPlus} class="btn" disabled={!!busy} onclick={() => linkAll(planBulk)} title={t('pcol_link_all_hint')}>{t('pcol_link_all').replace('{n}', String(planBulk.length))}
        </Button>
      {/if}
    </div>
  {:else}
    <div class="pad row">
      <select class="input field" value={songField} onchange={(e) => { songField = e.currentTarget.value; searchSongs(); }} title={t('search_type')}>
        <option value="title">{t('song_search_title')}</option>
        <option value="author">{t('song_search_author')}</option>
        <option value="ccli">{t('song_search_ccli')}</option>
      </select>
      <input
        class="input"
        type="search"
        placeholder={t('pco_search_songs')}
        bind:value={songQuery}
        oninput={onSongInput}
        onkeydown={(e) => {
          if (e.key === 'Enter') {
            e.preventDefault();
            if (e.shiftKey && selSong) act('live', 'song', selSong);
            else searchSongs();
          } else if (e.key === 'ArrowDown' || e.key === 'ArrowUp') listKey(e, 'song');
        }}
      />
    </div>
    <!-- svelte-ignore a11y_no_noninteractive_tabindex -->
    <div class="rows" tabindex="0" role="listbox" aria-label={t('pco_song_library')} onkeydown={(e) => listKey(e, 'song')}>
      {#if songErr}
        <div class="err">
          <div>{songErr.text}</div>
          {#if songErr.kind === 'auth' || songErr.kind === 'not_configured' || songErr.kind === 'forbidden'}
            <Button variant="secondary" size="sm" class="btn" onclick={openSettings}>{t('pco_check_settings')}</Button>
          {:else}
            <Button variant="secondary" size="sm" class="btn" disabled={waitSecs > 0} onclick={() => searchSongs(false, true)}>
              {waitSecs > 0 ? t('pco_retry_in').replace('{s}', String(waitSecs)) : t('pco_retry')}
            </Button>
          {/if}
        </div>
      {:else if loadingSongs && songs.length === 0}
        <div class="empty">{t('pco_searching')}</div>
      {:else if songs.length === 0}
        <div class="empty">{t('pco_no_songs')}</div>
      {/if}
      {#each songs as s (s.id)}
        <button
          id="pco-song-{s.id}"
          class="row"
          class:selected={selSongId === s.id}
          draggable="true"
          ondragstart={(e) => startDrag(e, { type: 'pco', label: s.title, resolve: () => buildFor('song', s) })}
          ondragend={endDrag}
          onclick={() => selectSong(s.id)}
          ondblclick={() => act('preview', 'song', s)}
          title={s.author ? `${s.title} (${s.author})` : s.title}
        >
          <span class="ico"><Icon path={mdiMusicNote} size={14} /></span>
          <span class="txt">
            <span class="line1">
              <span class="ttl">{s.title}</span>
              {#if s.local_match && !s.link}<span class="lib" title={t('pco_in_library')}><Icon path={mdiCheckCircleOutline} size={12} /></span>{/if}
            </span>
            {#if s.author || s.ccli_number}
              <span class="line2">{s.author}{s.author && s.ccli_number ? ' · ' : ''}{s.ccli_number ? `CCLI ${s.ccli_number}` : ''}</span>
            {/if}
            {#if linkLine(s)}
              <span class="line2 linkline st-{linkState(s)}"><Icon path={linkIcon(s)} size={11} />{linkLine(s)}</span>
            {/if}
          </span>
        </button>
      {/each}
      {#if songsNext != null}
        <Button variant="secondary" size="sm" class="btn more" disabled={loadingSongs} onclick={() => searchSongs(true)}>
          {loadingSongs ? t('pco_loading') : t('pco_load_more').replace('{n}', String(songs.length)).replace('{total}', String(songsTotal ?? '?'))}
        </Button>
      {/if}
    </div>

    {#if selSong}
      <div class="details">
        <label class="arr-row">
          <span class="muted">{t('pco_arrangement')}</span>
          <select class="input" bind:value={arrId} disabled={loadingArr || arrangements.length === 0}>
            {#if loadingArr}<option value="">{t('pco_loading')}</option>{/if}
            {#if !loadingArr && arrangements.length === 0}<option value="">—</option>{/if}
            {#each arrangements as a (a.id)}
              <option value={a.id}>{a.name}{a.key ? ` (${a.key})` : ''}{a.has_lyrics ? '' : ` — ${t('pco_no_lyrics')}`}</option>
            {/each}
          </select>
        </label>
        {#if selArr?.sequence?.length}
          <div class="dline muted seqline" title={t('pco_sequence')}>{selArr.sequence.join(' → ')}</div>
        {/if}
        <PcoLinkBox {t} song={selSong} disabled={!!busy} onlink={(id) => linkSong(selSong, id)} onunlink={() => unlinkSong(selSong)} />
        {#if selSong.local_match && linkState(selSong) !== 'linked'}
          <label class="match" title={t('pco_use_library_hint')}>
            <input type="checkbox" checked={useLocalForSong(selSong)} onchange={(e) => (songLocalChoice = { ...songLocalChoice, [selSong.id]: e.currentTarget.checked })} />
            <span>{t(selSong.local_match.by === 'ccli' ? 'pco_match_ccli' : 'pco_match_title').replace('{title}', selSong.local_match.title)}</span>
          </label>
        {:else if linkState(selSong) !== 'linked' && !selSong.suggestions?.length}
          <Button variant="secondary" size="sm" class="btn" disabled={!!busy || loadingArr} onclick={importToLibrary}>
            {busy === 'import' ? t('pco_working') : t('pco_import_song')}
          </Button>
        {/if}
      </div>
    {/if}
    {#if songsBulk.length}
      <div class="pad row foot">
        <Button variant="secondary" size="sm" icon={mdiLinkPlus} class="btn" disabled={!!busy} onclick={() => linkAll(songsBulk)} title={t('pcol_link_all_hint')}>{t('pcol_link_all').replace('{n}', String(songsBulk.length))}
        </Button>
      </div>
    {/if}
  {/if}

  <div class="pad statusbar">
    <label class="check" title={t('pco_prefer_library_hint')}>
      <input type="checkbox" bind:checked={preferLocal} onchange={() => save('prefer_local', preferLocal ? '1' : '0')} />
      {t('pco_prefer_library')}
    </label>
    {#if busy && busy !== 'all' && busy !== 'import'}
      <div class="hint">{t('pco_working')}</div>
    {:else if status}
      <div class="hint" class:error={statusErr}>{status}</div>
    {/if}
  </div>
  {#if menu}
    <!-- svelte-ignore a11y_click_events_have_key_events -->
    <div class="pco-menu" role="menu" tabindex="-1" style="left: {menu.x}px; top: {menu.y}px;" onclick={(e) => e.stopPropagation()} onkeydown={menuKey}>
      <div class="mhead">{planFullLabel(menu.plan)}</div>
      <button role="menuitem" title={t('pcob_open_hint')} onclick={() => openPlanRow(menu.plan)}>{t('pcob_open')}</button>
      <button role="menuitem" title={t('pcob_add_plan_hint')} disabled={!!busy} onclick={() => addPlan(menu.plan, false)}>{t('pcob_add_plan')}</button>
      <button role="menuitem" title={t('pcob_replace_plan_hint')} disabled={!!busy} onclick={() => addPlan(menu.plan, true)}>{t('pcob_replace_plan')}…</button>
    </div>
  {/if}
</div>

<style>
  .pco-panel {
    display: flex;
    flex-direction: column;
    flex: 1;
    min-height: 0;
  }
  .lib-toolbar {
    display: flex;
    align-items: center;
    gap: 2px;
    padding: 4px 6px;
    background: var(--panel-2);
    border-bottom: 1px solid var(--border);
  }
  .tb-sep {
    width: 1px;
    height: 16px;
    background: var(--border);
    margin: 0 4px;
  }
  .tb-grow {
    flex: 1;
  }
  .icon-btn {
    background: transparent;
    border: 1px solid transparent;
    border-radius: var(--r-sm);
    width: 28px;
    height: 28px;
    color: var(--muted);
    flex-shrink: 0;
    display: inline-flex;
    align-items: center;
    justify-content: center;
    padding: 0;
  }
  .icon-btn:hover:not(:disabled) {
    background: var(--bg);
    border-color: var(--border);
    color: var(--text-1);
  }
  .icon-btn:disabled {
    opacity: 0.35;
    cursor: not-allowed;
  }
  .seg {
    display: flex;
    margin: 6px 8px 0;
    border: 1px solid var(--border);
    border-radius: var(--r-sm);
    overflow: hidden;
  }
  .seg button {
    flex: 1;
    background: transparent;
    border: none;
    padding: 4px 6px;
    font-size: var(--text-sm);
    color: var(--muted);
  }
  .seg button.on {
    background: var(--surface-3);
    color: var(--text-1);
  }
  .pad {
    padding: 6px 8px;
  }
  .col {
    display: flex;
    flex-direction: column;
    gap: 5px;
  }
  .row {
    display: flex;
    align-items: center;
    gap: 6px;
  }
  .input {
    width: 100%;
    min-width: 0;
    background: var(--bg);
    border: 1px solid var(--border);
    border-radius: var(--r-sm);
    padding: 6px 8px;
    font-size: var(--text-sm);
    outline: none;
  }
  .input:focus {
    border-color: var(--accent);
  }
  .input.field {
    width: auto;
    max-width: 96px;
    flex-shrink: 0;
  }
  .pco-panel :global(.btn.more) {
    margin: 6px 10px;
    width: calc(100% - 20px);
  }
  .rows {
    flex: 1;
    min-height: 60px;
    overflow-y: auto;
    padding: 2px 0;
    outline: none;
  }
  .rows:focus-visible {
    box-shadow: inset 0 0 0 1px var(--accent);
  }
  .rows > .row {
    width: 100%;
    align-items: flex-start;
    gap: 7px;
    background: transparent;
    border: none;
    border-bottom: 1px solid var(--line);
    padding: 4px 10px;
    text-align: left;
    font-size: var(--text-sm);
    color: var(--text);
  }
  .rows > .row:where(:nth-of-type(even)) {
    background: rgba(255, 255, 255, 0.035);
  }
  .rows > .row:hover {
    background: rgba(255, 255, 255, 0.07);
  }
  .rows > .row.selected {
    background: var(--accent-tint);
    box-shadow: inset 0 0 0 1px var(--accent-line);
  }
  .rows > .row.dim:not(.selected) .ttl {
    color: var(--muted);
  }
  .ico {
    color: var(--muted);
    padding-top: 2px;
  }
  .row.selected .ico,
  .row.selected .line2,
  .row.selected .len {
    color: var(--text-1);
  }
  .txt {
    display: flex;
    flex-direction: column;
    min-width: 0;
    flex: 1;
  }
  .line1 {
    display: flex;
    align-items: center;
    gap: 5px;
    min-width: 0;
  }
  .ttl {
    flex: 1;
    min-width: 0;
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }
  .row.selected .ttl {
  }
  .lib {
    color: var(--ok);
    display: inline-flex;
  }
  .row.selected .lib {
    color: #a7f3d0;
  }
  .len {
    color: var(--muted);
    font-size: var(--text-xs);
    font-variant-numeric: tabular-nums;
  }
  .line2 {
    color: var(--muted);
    font-size: var(--text-xs);
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }
  .hdr {
    padding: 7px 10px 3px;
    font-size: var(--text-xs);
    font-weight: 600;
    letter-spacing: 0.05em;
    text-transform: uppercase;
    color: var(--muted);
    border-bottom: 1px solid var(--border);
  }
  .empty {
    padding: 18px;
    text-align: center;
    color: var(--muted);
    font-size: var(--text-sm);
  }
  .loading-bar {
    padding: 4px 10px;
    font-size: var(--text-xs);
    color: var(--muted);
  }
  .err {
    margin: 10px;
    padding: 8px 10px;
    border: 1px solid var(--live-line);
    background: var(--live-tint);
    border-radius: var(--r-sm);
    font-size: var(--text-sm);
    display: flex;
    flex-direction: column;
    gap: 7px;
    align-items: flex-start;
  }
  .details {
    border-top: 1px solid var(--border);
    padding: 6px 10px;
    display: flex;
    flex-direction: column;
    gap: 4px;
    font-size: var(--text-sm);
    max-height: 40%;
    overflow-y: auto;
  }
  .dline {
    display: flex;
    gap: 8px;
    flex-wrap: wrap;
  }
  .seqline {
    font-size: var(--text-xs);
  }
  .note {
    display: block;
  }
  .muted {
    color: var(--muted);
  }
  .match {
    display: flex;
    align-items: flex-start;
    gap: 6px;
    cursor: pointer;
    padding: 5px 7px;
    border: 1px solid var(--ok-line);
    background: var(--ok-tint);
    border-radius: var(--r-sm);
  }
  .arr-row {
    display: grid;
    grid-template-columns: auto 1fr;
    align-items: center;
    gap: 6px;
  }
  .check {
    display: inline-flex;
    align-items: center;
    gap: 5px;
    font-size: var(--text-sm);
    color: var(--muted);
  }
  .foot {
    border-top: 1px solid var(--border);
    flex-wrap: wrap;
  }
  .statusbar {
    border-top: 1px solid var(--border);
    display: flex;
    flex-direction: column;
    gap: 3px;
  }
  .hint {
    font-size: var(--text-xs);
    color: var(--muted);
  }
  .hint.error {
    color: #fca5a5;
  }
  .linkline {
    display: inline-flex;
    align-items: center;
    gap: 3px;
  }
  .linkline :global(svg) {
    flex-shrink: 0;
  }
  .linkline.st-linked {
    color: #6ee7b7;
  }
  .linkline.st-broken {
    color: #fcd34d;
  }
  .row.selected .linkline.st-linked {
    color: #a7f3d0;
  }
  /* --- List of services --- */
  .input.date {
    flex: 1;
    padding: 4px 6px;
    color-scheme: dark;
  }
  .pco-panel :global(.btn.latest) {
    flex-shrink: 0;
    color: var(--muted);
  }
  .monthbar {
    display: flex;
    align-items: center;
    gap: 4px;
    padding: 0 6px 4px;
  }
  .mname {
    flex: 1;
    text-align: center;
    font-size: var(--text-sm);
    font-weight: 600;
  }
  .notice {
    margin: 6px 8px;
    padding: 6px 8px;
    border: 1px solid var(--line-strong);
    background: var(--accent-tint);
    border-radius: var(--r-sm);
    font-size: var(--text-xs);
  }
  .rows > .prow {
    cursor: pointer;
    align-items: center;
    padding-right: 4px;
  }
  .prow .ico {
    align-self: flex-start;
  }
  .prow.opened:not(.selected) .ttl {
    color: var(--accent-hover);
  }
  .tag {
    flex-shrink: 0;
    font-size: var(--text-xs);
    line-height: 1.3;
    margin-right: 5px;
    padding: 0 5px;
    border-radius: var(--r-md);
    border: 1px solid var(--line-strong);
    color: var(--accent-hover);
  }
  .row.selected .tag {
    border-color: var(--accent);
    color: var(--text-1);
  }
  .pline {
    display: flex;
    gap: 6px;
  }
  .pline {
    gap: 4px;
  }
  /* The title keeps its room; the series gives way first. */
  .pline .pname,
  .pline .pser {
    flex: 0 1 auto;
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
    color: var(--text);
  }
  .pline .pser {
    flex-shrink: 100;
    color: inherit;
  }
  .pline .cnt {
    flex-shrink: 0;
    margin-left: auto;
    padding-left: 4px;
    display: inline-flex;
    align-items: center;
  }
  .row.selected .pname {
    color: var(--text-1);
  }
  .row-act {
    flex-shrink: 0;
    background: transparent;
    border: 1px solid transparent;
    border-radius: var(--r-sm);
    width: 26px;
    height: 26px;
    padding: 0;
    display: inline-flex;
    align-items: center;
    justify-content: center;
    color: var(--muted);
  }
  .row-act:hover:not(:disabled) {
    background: var(--bg);
    border-color: var(--border);
    color: var(--text-1);
  }
  .row.selected .row-act {
    color: var(--text-1);
  }
  .row.selected .row-act:hover:not(:disabled) {
    background: rgba(0, 0, 0, 0.25);
    border-color: rgba(255, 255, 255, 0.35);
  }
  .row-act:disabled {
    opacity: 0.35;
    cursor: not-allowed;
  }
  /* --- One service open --- */
  .planbar {
    display: flex;
    align-items: center;
    gap: 8px;
    padding: 6px 8px;
    border-bottom: 1px solid var(--border);
  }
  .pco-panel :global(.btn.back) {
    display: inline-flex;
    align-items: center;
    gap: 3px;
    flex-shrink: 0;
    padding: 4px 8px 4px 6px;
  }
  .ptitle {
    display: flex;
    flex-direction: column;
    min-width: 0;
    line-height: 1.25;
  }
  .ptitle > span {
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }
  .pdate {
    font-size: var(--text-sm);
    font-weight: 600;
  }
  .ptitle .pname {
    font-size: var(--text-xs);
    color: var(--muted);
  }
  .pco-menu {
    position: fixed;
    z-index: 95;
    width: 186px;
    background: var(--surface-1);
    border: 1px solid var(--line-strong);
    border-radius: var(--r-sm);
    padding: 4px;
    box-shadow: var(--shadow-overlay);
    display: flex;
    flex-direction: column;
    outline: none;
  }
  .pco-menu .mhead {
    padding: 4px 10px 5px;
    font-size: var(--text-xs);
    color: var(--muted);
    border-bottom: 1px solid var(--line-strong);
    margin-bottom: 3px;
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }
  .pco-menu button {
    text-align: left;
    background: transparent;
    border: none;
    color: var(--text);
    padding: 6px 10px;
    border-radius: var(--r-xs);
    font-size: var(--text-sm);
  }
  .pco-menu button:hover:not(:disabled),
  .pco-menu button:focus-visible {
    background: var(--surface-3);
    color: var(--text-1);
    outline: none;
  }
  .pco-menu button:disabled {
    opacity: 0.4;
    cursor: not-allowed;
  }
</style>
