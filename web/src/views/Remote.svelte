<script>
  // Phone console (/remote): run the service from a phone held in one hand. Tabs like OpenLP's
  // remote (Live, Service, Search, Alerts); the display and slide controls stay at the bottom on
  // every tab, so slides can be changed while searching. Things go live directly: a phone has no
  // room for a separate preview.
  import { onDestroy, onMount, tick } from 'svelte';
  import { snapshot, connected } from '../lib/ws.js';
  import { api } from '../lib/api.js';
  import { tr } from '../lib/i18n.js';
  import { startLanguage } from '../lib/locales.js';
  import { looksLikeReference } from '../lib/bibleReference.js';
  import { stripOpenLpTags } from '../lib/formatTags.js';
  import { mediaItem } from '../lib/items.js';
  import MediaMarks from '../components/MediaMarks.svelte';
  import SlideCanvas from '../components/SlideCanvas.svelte';
  import { inTurn } from '../lib/pictures.js';
  import Icon from '../components/Icon.svelte';
  import { ask } from '../lib/ask.js';
  import Ask from '../lib/ui/Ask.svelte';
  import { kindIcon } from '../lib/kindIcon.js';
  import * as icons from '../lib/icons.js';
  import { mdiDragHorizontalVariant, mdiRefresh, mdiStar, mdiStarOutline } from '@mdi/js';
  import { aside, landing, moved, within } from '../lib/reorder.js';
  import { favouriteSet, filterFavourites, toggledValue } from '../lib/favourites.js';

  let settings = $derived($snapshot?.settings);
  let lang = $derived(settings?.language || startLanguage());
  const t = (key) => tr(lang, key);

  let layers = $derived($snapshot?.layers);
  let liveItem = $derived(layers?.slide?.item ?? null);
  let liveIdx = $derived(layers?.slide?.slide_index ?? 0);
  let liveSlide = $derived(liveItem?.slides?.[liveIdx] ?? null);
  let slideCount = $derived(liveItem?.slides?.length ?? 0);
  let mask = $derived(layers?.mask || 'normal');
  let service = $derived($snapshot?.service ?? []);
  let activeService = $derived($snapshot?.active_service_index ?? null);
  let mpv = $derived($snapshot?.mpv);
  let activeAlert = $derived(layers?.props?.alert_text || null);
  let songAudio = $derived(liveItem?.background_audio ?? []);
  // Live came from the service (not from a search): only then is "item n of m" true.
  let liveInService = $derived(activeService != null && !!liveItem && service[activeService]?.id === liveItem.id);

  let tab = $state(sessionStorage.getItem('ow-remote-tab') || 'live');
  // Per phone: the slide list alone leaves more room on a small screen.
  let showPreview = $state(localStorage.getItem('ow.remote.preview') !== 'off');
  function togglePreview() {
    showPreview = !showPreview;
    if (showPreview) localStorage.removeItem('ow.remote.preview');
    else localStorage.setItem('ow.remote.preview', 'off');
  }
  $effect(() => sessionStorage.setItem('ow-remote-tab', tab));
  let searchKind = $state(sessionStorage.getItem('ow-remote-search') || 'songs');
  $effect(() => sessionStorage.setItem('ow-remote-search', searchKind));

  // The on-screen keyboard needs the room: hide the control bar while typing.
  let typing = $state(false);
  function onFocusIn(e) {
    typing = e.target?.matches?.('input, textarea') ?? false;
  }
  function onFocusOut() {
    typing = false;
  }

  let toast = $state('');
  let toastTimer;
  function say(msg) {
    toast = msg;
    clearTimeout(toastTimer);
    toastTimer = setTimeout(() => (toast = ''), 2200);
  }
  async function run(fn, okMsg = '') {
    try {
      await fn();
      if (okMsg) say(okMsg);
    } catch (e) {
      say(`${t('remote_failed')}: ${e.message}`);
    }
  }
  async function goLive(item) {
    await api.setLive(item, 0);
    tab = 'live';
  }

  // ---------- Slide and service navigation (always visible) ----------
  const next = () => run(() => api.liveNext());
  const prev = () => run(() => api.livePrev());
  const first = () => run(() => api.liveSelectSlide(0));
  const last = () => run(() => api.liveSelectSlide(Math.max(0, slideCount - 1)));
  const setMask = (m) => run(() => api.setMask(mask === m && m !== 'normal' ? 'normal' : m));
  function serviceStep(delta) {
    if (service.length === 0) return;
    const from = activeService ?? (delta > 0 ? -1 : service.length);
    const to = Math.min(service.length - 1, Math.max(0, from + delta));
    if (to === activeService) return;
    run(() => api.serviceSelect(service[to].id, true));
  }
  let canPrevItem = $derived(service.length > 0 && (activeService ?? 1) > 0);
  let canNextItem = $derived(service.length > 0 && (activeService ?? -1) < service.length - 1);

  // ---------- Live ----------
  let slideListEl = $state(null);
  $effect(() => {
    liveIdx;
    liveItem?.id;
    if (tab !== 'live' || !slideListEl) return;
    tick().then(() => slideListEl?.querySelector('.slide.current')?.scrollIntoView({ block: 'nearest', behavior: 'smooth' }));
  });

  // ---------- Service ----------
  let editing = $state(false);
  // While editing, dragged by its handle: a thumb that scrolls the list moves nothing.
  const DRAG_FROM = 10; // pixels: a tap or a rest on the handle is no drag
  let mainEl = $state(null);
  let listEl = $state(null);
  let held = $state(null); // { id, from, pointer, y }: the handle under the finger
  let drag = $state(null); // { id, from, to, dy, height, heights, y, top, at }
  let dropped = $state(null); // { was, from, to }, until the server has moved it
  const ids = (list) => list.map((i) => i.id).join();
  let rows = $derived(dropped && dropped.was === ids(service) ? moved(service, dropped.from, dropped.to) : service);
  function dragStart(e, idx) {
    if (e.button || held || dropped) return;
    try {
      e.currentTarget.setPointerCapture(e.pointerId);
    } catch {
      return; // the finger is up again already
    }
    held = { id: service[idx].id, from: idx, was: ids(service), pointer: e.pointerId, y: e.clientY };
  }
  function dragMove(e) {
    if (e.pointerId !== held?.pointer) return;
    if (!drag) {
      if (Math.abs(e.clientY - held.y) < DRAG_FROM) return;
      const gap = 6;
      const heights = [...listEl.children].map((el) => el.offsetHeight + gap);
      drag = { id: held.id, from: held.from, to: held.from, dy: 0, height: heights[held.from], heights, y: held.y, top: mainEl.scrollTop, at: e.clientY };
      scrolling = requestAnimationFrame(dragScroll);
    }
    dragTo(e.clientY);
  }
  function dragTo(y) {
    drag.at = y;
    drag.dy = within(drag.heights, drag.from, y - drag.y + mainEl.scrollTop - drag.top);
    drag.to = landing(drag.heights, drag.from, drag.dy);
  }
  /** Near an edge the list scrolls under the finger, as far as there are rows. */
  function dragScroll() {
    if (!drag) return;
    const box = mainEl.getBoundingClientRect();
    const near = drag.at < box.top + 48 ? -7 : drag.at > box.bottom - 48 ? 7 : 0;
    if (near) {
      mainEl.scrollTop += near;
      dragTo(drag.at);
    }
    scrolling = requestAnimationFrame(dragScroll);
  }
  let scrolling = 0;
  function letGo() {
    cancelAnimationFrame(scrolling);
    held = null;
    drag = null;
  }
  async function dragEnd(e) {
    if (e.pointerId !== held?.pointer) return;
    const { id, from, to } = drag ?? {};
    letGo();
    if (to === from) return;
    // It lies where it was dropped until the server says so too.
    dropped = { was: ids(service), from, to };
    await run(() => api.serviceMove(id, to));
    dropped = null;
  }
  const dragCancel = (e) => e.pointerId === held?.pointer && letGo();
  // Somebody changed the service at the console meanwhile, or the list is gone: it stays as it is.
  $effect(() => {
    if (held && (tab !== 'service' || !editing || ids(service) !== held.was)) letGo();
  });
  onDestroy(letGo);
  function dragKey(e, idx) {
    const to = idx + ({ ArrowUp: -1, ArrowDown: 1 }[e.key] ?? 0);
    if (to === idx || !rows[to]) return;
    e.preventDefault();
    run(() => api.serviceMove(rows[idx].id, to)); // (as it is shown: the last drop may still be on its way)
  }

  // Pulling the page down loads it again. The browser's own way covers the title with a box; it is
  // off here (overscroll-behavior below), and only an icon comes down.
  const PULL = 80;
  let pull = $state(0);
  let pullFrom = null;
  function pullStart(e) {
    pullFrom = e.touches.length === 1 && mainEl.scrollTop <= 0 && !held ? { x: e.touches[0].clientX, y: e.touches[0].clientY } : null;
  }
  function pullMove(e) {
    if (!pullFrom || held) return;
    const dy = e.touches[0].clientY - pullFrom.y;
    // Up, or sideways: a scroll or a swipe, not a pull.
    if (!pull && (dy < 0 || Math.abs(e.touches[0].clientX - pullFrom.x) > Math.abs(dy))) pullFrom = null;
    else pull = Math.max(0, Math.min(PULL * 1.25, dy * 0.5));
  }
  function pullEnd() {
    if (pull >= PULL) location.reload();
    else pull = 0;
    pullFrom = null;
  }
  /** By the item: the list may show a drop that the server hasn't heard of yet. */
  async function remove({ id, title }) {
    if (!(await ask(t('remote_remove_confirm').replace('{title}', title ?? ''), t('remote_remove')))) return;
    run(() => api.serviceRemove(id));
  }

  // ---------- Search: songs ----------
  let songQuery = $state('');
  let songs = $state([]);
  let songTimer;
  // Favourites: the star on each song (logged-in phones may star, like any change), and a
  // filter. With the filter on, the whole library is searched so no favourite is cut off.
  let favSet = $derived(favouriteSet($snapshot?.favourite_songs));
  let favOnly = $state(sessionStorage.getItem('ow-remote-favs') === '1');
  let shownSongs = $derived(filterFavourites(songs, favSet, favOnly));
  async function searchSongs() {
    songs = await api.searchSongs(songQuery.trim(), favOnly ? 10000 : 60).catch(() => []);
  }
  function toggleFavOnly() {
    favOnly = !favOnly;
    sessionStorage.setItem('ow-remote-favs', favOnly ? '1' : '0');
    searchSongs();
  }
  const songStar = (s) => run(() => api.setFavourite(s.id, toggledValue(favSet, s.id)));
  function onSongInput() {
    clearTimeout(songTimer);
    songTimer = setTimeout(searchSongs, 250);
  }
  const songLive = (s) => run(async () => goLive(await api.getSong(s.id)));
  const songAdd = (s) => run(async () => api.serviceAdd(await api.getSong(s.id)), t('remote_added'));

  // ---------- Search: Bible ----------
  let bibles = $state([]);
  let bibleId = $state('');
  let bibleQuery = $state('');
  let passage = $state(null);
  let hits = $state([]);
  let bibleStatus = $state('');
  let bibleBusy = $state(false);
  async function bibleSearch() {
    const q = bibleQuery.trim();
    if (!bibleId || !q) return;
    bibleBusy = true;
    bibleStatus = '';
    passage = null;
    hits = [];
    try {
      const p = looksLikeReference(q) ? await api.lookupBibleRef(bibleId, q).catch(() => null) : null;
      if (p?.slides?.length) passage = p;
      else {
        hits = await api.searchBibleText(bibleId, q, 60).catch(() => []);
        if (hits.length === 0) bibleStatus = t('bible_no_results');
      }
    } finally {
      bibleBusy = false;
    }
  }
  const verseItem = (h) =>
    api.biblePassage(h.bible_meta.bible_id, [[h.bible_meta.book_id, h.bible_meta.chapter, h.bible_meta.verse]]);
  const passageLive = (p) => run(() => goLive(p));
  const passageAdd = (p) => run(() => api.serviceAdd(p), t('remote_added'));
  const hitLive = (h) => run(async () => goLive(await verseItem(h)));
  const hitAdd = (h) => run(async () => api.serviceAdd(await verseItem(h)), t('remote_added'));

  // ---------- Search: media ----------
  let media = $state([]);
  let mediaLoaded = $state(false);
  let mediaQuery = $state('');
  let filteredMedia = $derived.by(() => {
    const q = mediaQuery.trim().toLowerCase();
    return q ? media.filter((m) => `${m.folder || ''} ${m.name}`.toLowerCase().includes(q)) : media;
  });
  $effect(() => {
    if (tab === 'search' && searchKind === 'media' && !mediaLoaded) {
      mediaLoaded = true;
      api.mediaLibrary().then((l) => (media = l)).catch(() => {});
    }
  });
  const mediaLive = (m) => run(() => goLive(mediaItem(m.path)));
  const mediaAdd = (m) => run(() => api.serviceAdd(mediaItem(m.path)), t('remote_added'));

  // ---------- Search: images (OpenLP's Images library; a folder goes live as one item) ----------
  let imgTree = $state({ folders: [], items: [] });
  let imagesLoaded = $state(false);
  let imageQuery = $state('');
  $effect(() => {
    if (tab === 'search' && searchKind === 'images' && !imagesLoaded) {
      imagesLoaded = true;
      api.libTree('images').then((l) => (imgTree = l)).catch(() => {});
    }
  });
  let imageRows = $derived.by(() => {
    const q = imageQuery.trim().toLowerCase();
    const folderName = (id) => imgTree.folders.find((f) => f.id === id)?.name || '';
    const folders = imgTree.folders
      .filter((f) => !q || f.name.toLowerCase().includes(q))
      .map((f) => ({ key: `f${f.id}`, folder: true, id: f.id, name: f.name, sub: String(imgTree.items.filter((i) => i.folder_id === f.id).length), exists: true }));
    const items = imgTree.items
      .filter((i) => !q || `${folderName(i.folder_id)} ${i.name}`.toLowerCase().includes(q))
      .map((i) => ({ key: `i${i.id}`, folder: false, id: i.id, name: i.name, sub: folderName(i.folder_id), exists: i.exists }));
    return [...folders, ...items];
  });
  async function imageItem(r) {
    return (await api.libItem('images', r.folder ? [] : [r.id], r.folder ? [r.id] : [])).item;
  }
  const imageLive = (r) => run(async () => goLive(await imageItem(r)));
  const imageAdd = (r) => run(async () => api.serviceAdd(await imageItem(r)), t('remote_added'));

  // ---------- Search: custom slides ----------
  let customQuery = $state('');
  let customs = $state([]);
  let customsLoaded = $state(false);
  let customTimer;
  async function searchCustom() {
    customs = await api.listCustom(customQuery.trim()).catch(() => []);
  }
  function onCustomInput() {
    clearTimeout(customTimer);
    customTimer = setTimeout(searchCustom, 250);
  }
  $effect(() => {
    if (tab === 'search' && searchKind === 'custom' && !customsLoaded) {
      customsLoaded = true;
      searchCustom();
    }
  });
  const customLive = (c) => run(async () => goLive(await api.getCustom(c.id)));
  const customAdd = (c) => run(async () => api.serviceAdd(await api.getCustom(c.id)), t('remote_added'));

  // ---------- Alerts (OpenLP alerts.sqlite) ----------
  let savedAlerts = $state([]);
  let alertText = $state('');
  let alertParam = $state('');
  let needsParam = $derived(alertText.includes('<>'));
  $effect(() => {
    if (tab === 'alerts') api.listAlerts().then((l) => (savedAlerts = l)).catch(() => {});
  });
  function showAlert(text = alertText) {
    const raw = text.trim();
    if (!raw) return;
    if (raw.includes('<>') && !alertParam.trim()) {
      alertText = raw;
      say(t('alert_param_needed'));
      return;
    }
    run(() => api.showAlert(raw.replaceAll('<>', alertParam.trim())), t('remote_alert_shown'));
  }
  function pickAlert(a) {
    alertText = a.text;
    alertParam = '';
    if (!a.text.includes('<>')) showAlert(a.text);
  }

  onMount(async () => {
    searchSongs();
    bibles = await api.listBibles().catch(() => []);
    const saved = await api.getSettings().catch(() => null);
    bibleId = bibles.some((b) => b.id === saved?.default_bible_id) ? saved.default_bible_id : (bibles[0]?.id ?? '');
  });

  const plain = (s) => stripOpenLpTags(s || '');
</script>

<div class="remote" onfocusin={onFocusIn} onfocusout={onFocusOut}>
  <header>
    <span class="dot" class:on={$connected} title={$connected ? t('remote_connected') : t('remote_offline')}></span>
    <strong class="title">{liveItem?.title || 'OpenWorship'}</strong>
    {#if activeAlert}<span class="badge alert">{t('remote_alert_on')}</span>{/if}
    {#if mask !== 'normal'}
      <span class="badge">{mask === 'black' ? t('remote_black') : mask === 'theme' ? t('remote_theme') : t('remote_desktop')}</span>
    {/if}
    {#if liveItem}
      <span class="position">{liveSlide?.tag ?? ''} · {liveIdx + 1}/{slideCount}{liveInService ? ` · ${t('remote_item_n').replace('{n}', String(activeService + 1)).replace('{total}', String(service.length))}` : ''}</span>
    {/if}
    {#if tab === 'live'}
      <button class="hdr-btn" aria-pressed={showPreview} aria-label={showPreview ? t('remote_preview_hide') : t('remote_preview_show')} title={showPreview ? t('remote_preview_hide') : t('remote_preview_show')} onclick={togglePreview}>
        <Icon path={showPreview ? icons.mdiImageOutline : icons.mdiImageOffOutline} size={20} />
      </button>
    {/if}
  </header>

  {#if pull > 0}
    <div class="pull" class:ready={pull >= PULL} style="transform: translateY({pull}px) rotate({pull * 3}deg); opacity: {Math.min(1, pull / PULL)};">
      <Icon path={mdiRefresh} size={32} />
    </div>
  {/if}

  <main bind:this={mainEl} ontouchstart={pullStart} ontouchmove={pullMove} ontouchend={pullEnd} ontouchcancel={() => (pull = 0)}>
    {#if tab === 'live'}
      {#if showPreview}
        <div class="preview">
          <SlideCanvas slide={liveSlide} page={liveItem?.web ? { url: liveItem.web.url, title: liveItem.title, shown: $snapshot?.web?.state === 'shown' } : null} theme={$snapshot?.live_theme ?? null} media={layers?.media} liveBackground={layers?.slide?.background} {mask} allCaps={settings?.all_caps ?? false} customFormatTags={settings?.custom_format_tags ?? []} imageBackground={settings?.image_background_color} />
        </div>
      {/if}
      {#if $snapshot?.web?.state === 'failed'}<p class="web-failed" role="status">{t('web_failed')} {t(`web_why_${$snapshot.web.why}`)}</p>{/if}
      {#if $snapshot?.web?.controls}
        <div class="web-controls" role="group" aria-label={t('web_title')}>
          {#each [['up', icons.mdiArrowUp], ['down', icons.mdiArrowDown], ['back', icons.mdiArrowLeft]] as [act, icon] (act)}
            <button class="pill" title={t(`web_${act}_hint`)} onclick={() => api.actOnWebPage('live', $snapshot.web.item_id, { do: act }).catch(() => {})}><Icon path={icon} size={20} />{t(`web_${act}`)}</button>
          {/each}
        </div>
      {/if}
      {#if liveItem}
        <div class="slides" class:off-air={mask !== 'normal'} bind:this={slideListEl}>
          {#each liveItem.slides as sl, i (sl.id + i)}
            <button class="slide" class:current={i === liveIdx} onclick={() => run(() => api.liveSelectSlide(i))}>
              <span class="tag">{sl.tag}</span>
              <span class="text">{plain(sl.text) || liveItem.title}</span>
            </button>
          {/each}
        </div>
      {:else}
        <p class="empty">{t('remote_nothing_live')}</p>
      {/if}
    {:else if tab === 'service'}
      <div class="bar">
        <span class="muted">{t('remote_service_count').replace('{n}', String(service.length))}</span>
        {#if service.length > 0}
          <button class="pill" class:on={editing} onclick={() => (editing = !editing)}>
            <Icon path={editing ? icons.mdiCheck : icons.mdiPlaylistEdit} size={20} />
            {editing ? t('remote_done') : t('remote_edit')}
          </button>
        {/if}
      </div>
      {#if service.length === 0}
        <p class="empty">{t('remote_service_empty')}</p>
      {/if}
      <div class="list" class:off-air={mask !== 'normal'} bind:this={listEl}>
        {#each rows as item, idx (item.id)}
          <div
            class="row"
            class:current={item.id === service[activeService]?.id}
            class:dragged={drag?.id === item.id}
            class:moving={drag && drag.id !== item.id}
            style={drag ? `transform: translateY(${drag.id === item.id ? drag.dy : aside(idx, drag.from, drag.to, drag.height)}px);` : ''}
          >
            <button class="row-hit" disabled={editing} onclick={() => run(() => api.serviceSelect(item.id, true).then(() => (tab = 'live')))}>
              <Icon path={kindIcon(item.kind)} size={20} />
              <span class="row-main">
                <span class="row-title">{item.title}</span>
                {#if item.subtitle}<span class="row-sub">{item.subtitle}</span>{/if}
              </span>
              <MediaMarks {item} {t} size={18} />
            </button>
            {#if editing}
              <button class="act danger" aria-label={t('remote_remove')} onclick={() => remove(item)}><Icon path={icons.mdiDeleteOutline} size={20} /></button>
            {/if}
            {#if editing && service.length > 1}
              <button
                class="act handle"
                aria-label={t('remote_move')}
                title={t('remote_move')}
                onpointerdown={(e) => dragStart(e, idx)}
                onpointermove={dragMove}
                onpointerup={dragEnd}
                onpointercancel={dragCancel}
                onlostpointercapture={dragCancel}
                onkeydown={(e) => dragKey(e, idx)}
              ><Icon path={mdiDragHorizontalVariant} size={24} /></button>
            {/if}
          </div>
        {/each}
      </div>
    {:else if tab === 'search'}
      <div class="seg">
        {#each [['songs', 'remote_kind_songs'], ['bible', 'remote_kind_bible'], ['media', 'remote_kind_media'], ['images', 'remote_kind_images'], ['custom', 'remote_kind_custom']] as [k, label]}
          <button class:on={searchKind === k} onclick={() => (searchKind = k)}>{t(label)}</button>
        {/each}
      </div>

      {#if searchKind === 'songs'}
        <div class="inline">
          <input class="search" type="search" placeholder={t('remote_search_songs')} bind:value={songQuery} oninput={onSongInput} enterkeyhint="search" />
          <button class="act fav-toggle" class:on={favOnly} aria-pressed={favOnly} aria-label={t('fav_filter')} title={t('fav_filter')} onclick={toggleFavOnly}>
            <Icon path={favOnly ? mdiStar : mdiStarOutline} size={24} />
          </button>
        </div>
        <div class="list">
          {#if favOnly && shownSongs.length === 0}
            <p class="empty">{songQuery.trim() ? t('fav_none_match') : t('fav_empty_phone')}</p>
          {/if}
          {#each shownSongs as s (s.id)}
            <div class="row">
              <button class="act star" class:on={favSet.has(s.id)} aria-pressed={favSet.has(s.id)} aria-label={favSet.has(s.id) ? t('fav_remove') : t('fav_add')} onclick={() => songStar(s)}>
                <Icon path={favSet.has(s.id) ? mdiStar : mdiStarOutline} size={20} />
              </button>
              <span class="row-main pad">
                <span class="row-title">{s.title}</span>
                {#if s.snippet}<span class="row-sub">{s.snippet}</span>{/if}
              </span>
              <button class="act" aria-label={t('remote_add')} onclick={() => songAdd(s)}><Icon path={icons.mdiPlusCircleOutline} size={24} /></button>
              <button class="act live" onclick={() => songLive(s)}>{t('remote_live')}</button>
            </div>
          {/each}
        </div>
      {:else if searchKind === 'bible'}
        <form class="bible-form" onsubmit={(e) => { e.preventDefault(); bibleSearch(); }}>
          <select bind:value={bibleId}>
            {#each bibles as b}
              <option value={b.id}>{b.name}{b.download_source ? ` (${t('bible_web_tag')})` : ''}</option>
            {/each}
          </select>
          <div class="inline">
            <input class="search" type="search" placeholder={t('remote_bible_placeholder')} bind:value={bibleQuery} enterkeyhint="search" />
            <button class="act live" type="submit" aria-label={t('remote_search')} disabled={bibleBusy}><Icon path={icons.mdiMagnify} size={20} /></button>
          </div>
        </form>
        {#if bibleStatus}<p class="empty">{bibleStatus}</p>{/if}
        {#if passage}
          <div class="card">
            <div class="card-head">
              <strong>{passage.title}</strong>
              <button class="act" aria-label={t('remote_add')} onclick={() => passageAdd(passage)}><Icon path={icons.mdiPlusCircleOutline} size={24} /></button>
              <button class="act live" onclick={() => passageLive(passage)}>{t('remote_live')}</button>
            </div>
            {#each passage.slides as sl}<p class="verse">{plain(sl.text)}</p>{/each}
          </div>
        {/if}
        <div class="list">
          {#each hits as h (h.id)}
            <div class="row">
              <span class="row-main pad">
                <span class="row-title">{h.verse_ref}</span>
                <span class="row-sub">{plain(h.text)}</span>
              </span>
              <button class="act" aria-label={t('remote_add')} onclick={() => hitAdd(h)}><Icon path={icons.mdiPlusCircleOutline} size={24} /></button>
              <button class="act live" onclick={() => hitLive(h)}>{t('remote_live')}</button>
            </div>
          {/each}
        </div>
      {:else if searchKind === 'media'}
        <input class="search" type="search" placeholder={t('remote_search_media')} bind:value={mediaQuery} enterkeyhint="search" />
        {#if mediaLoaded && media.length === 0}<p class="empty">{t('media_empty')}</p>{/if}
        <div class="list">
          {#each filteredMedia as m (m.id)}
            <div class="row" class:missing={!m.exists}>
              <Icon path={m.kind === 'audio' ? icons.mdiMusicNote : icons.mdiFilmstrip} size={20} />
              <span class="row-main">
                <span class="row-title">{m.name}</span>
                <span class="row-sub">{m.exists ? (m.folder || '') : t('remote_media_missing')}</span>
              </span>
              <button class="act" aria-label={t('remote_add')} disabled={!m.exists} onclick={() => mediaAdd(m)}><Icon path={icons.mdiPlusCircleOutline} size={24} /></button>
              <button class="act live" disabled={!m.exists} onclick={() => mediaLive(m)}>{t('remote_live')}</button>
            </div>
          {/each}
        </div>
      {:else if searchKind === 'images'}
        <input class="search" type="search" placeholder={t('remote_search_images')} bind:value={imageQuery} enterkeyhint="search" />
        {#if imagesLoaded && imageRows.length === 0 && !imageQuery}<p class="empty">{t('remote_images_empty')}</p>{/if}
        <div class="list">
          {#each imageRows as r (r.key)}
            <div class="row" class:missing={!r.exists}>
              {#if r.folder}
                <Icon path={icons.mdiFolderOutline} size={24} />
              {:else if r.exists}
                <img class="pic-thumb" {@attach inTurn(`/api/images/${r.id}/thumb?w=160`)} alt="" />
              {:else}
                <Icon path={icons.mdiImageOffOutline} size={24} />
              {/if}
              <span class="row-main">
                <span class="row-title">{r.name}</span>
                <span class="row-sub">{r.exists ? r.sub : t('remote_media_missing')}</span>
              </span>
              <button class="act" aria-label={t('remote_add')} disabled={!r.exists} onclick={() => imageAdd(r)}><Icon path={icons.mdiPlusCircleOutline} size={24} /></button>
              <button class="act live" disabled={!r.exists} onclick={() => imageLive(r)}>{t('remote_live')}</button>
            </div>
          {/each}
        </div>
      {:else}
        <input class="search" type="search" placeholder={t('remote_search_custom')} bind:value={customQuery} oninput={onCustomInput} enterkeyhint="search" />
        {#if customsLoaded && customs.length === 0}<p class="empty">{t('remote_custom_empty')}</p>{/if}
        <div class="list">
          {#each customs as c (c.id)}
            <div class="row">
              <span class="row-main pad"><span class="row-title">{c.title}</span></span>
              <button class="act" aria-label={t('remote_add')} onclick={() => customAdd(c)}><Icon path={icons.mdiPlusCircleOutline} size={24} /></button>
              <button class="act live" onclick={() => customLive(c)}>{t('remote_live')}</button>
            </div>
          {/each}
        </div>
      {/if}
    {:else if tab === 'alerts'}
      <form class="alert-form" onsubmit={(e) => { e.preventDefault(); showAlert(); }}>
        <input class="search" type="text" placeholder={t('remote_alert_placeholder')} bind:value={alertText} enterkeyhint="send" />
        {#if needsParam}
          <input class="search" type="text" placeholder={t('remote_alert_param')} bind:value={alertParam} enterkeyhint="send" />
        {/if}
        <div class="inline">
          <button class="wide primary" type="submit" disabled={!alertText.trim()}><Icon path={icons.mdiBullhornOutline} size={20} /> {t('remote_alert_show')}</button>
          <button class="wide" type="button" disabled={!activeAlert} onclick={() => run(() => api.showAlert(null))}>{t('remote_alert_clear')}</button>
        </div>
      </form>
      {#if activeAlert}<p class="muted">{t('remote_alert_now')}: «{activeAlert}»</p>{/if}
      {#if savedAlerts.length}
        <h4 class="muted">{t('remote_alerts_saved')}</h4>
        <div class="list">
          {#each savedAlerts as a (a.id)}
            <button class="row row-hit pad" onclick={() => pickAlert(a)}><span class="row-title">{a.text}</span></button>
          {/each}
        </div>
      {/if}
    {/if}
  </main>

  {#if !typing}
    <div class="controls">
      {#if mpv?.playing || songAudio.length}
        <div class="media-row">
          <Icon path={songAudio.length ? icons.mdiMusicNote : icons.mdiFilmstrip} size={20} />
          <span class="media-name">{((mpv?.playing && mpv?.file) || songAudio[0] || '').split(/[\\/]/).pop()}</span>
          {#if mpv?.playing}
            <button class="ctl" aria-label={mpv.paused ? t('player_continue') : t('remote_pause')} onclick={() => run(() => api.mpvTogglePause())}><Icon path={mpv.paused ? icons.mdiPlay : icons.mdiPause} size={24} /></button>
            <button class="ctl" aria-label={t('remote_stop')} onclick={() => run(() => api.mpvStop())}><Icon path={icons.mdiStop} size={24} /></button>
          {:else}
            <button class="ctl" aria-label={t('remote_play')} onclick={() => run(() => api.replayLiveMedia())}><Icon path={icons.mdiPlay} size={24} /></button>
          {/if}
        </div>
      {/if}
      <div class="masks">
        <button class:on={mask === 'normal'} onclick={() => setMask('normal')}><Icon path={icons.mdiProjectorScreenOutline} size={20} /><span>{t('remote_show')}</span></button>
        <button class:on={mask === 'black'} class="warn" onclick={() => setMask('black')}><Icon path={icons.mdiProjectorScreenOffOutline} size={20} /><span>{t('remote_black')}</span></button>
        <button class:on={mask === 'theme'} class="warn" onclick={() => setMask('theme')}><Icon path={icons.mdiPaletteOutline} size={20} /><span>{t('remote_theme')}</span></button>
        <button class:on={mask === 'desktop'} class="warn" onclick={() => setMask('desktop')}><Icon path={icons.mdiLaptop} size={20} /><span>{t('remote_desktop')}</span></button>
      </div>
      <div class="nav">
        <button class="ctl" aria-label={t('remote_prev_item')} title={t('remote_prev_item')} disabled={!canPrevItem} onclick={() => serviceStep(-1)}><Icon path={icons.mdiSkipPrevious} size={24} /></button>
        <button class="ctl" aria-label={t('remote_first')} title={t('remote_first')} disabled={!liveItem || liveIdx === 0} onclick={first}><Icon path={icons.mdiPageFirst} size={24} /></button>
        <button class="ctl" aria-label={t('remote_prev')} title={t('remote_prev')} disabled={!liveItem} onclick={prev}><Icon path={icons.mdiChevronLeft} size={32} /></button>
        <button class="ctl primary" aria-label={t('remote_next')} title={t('remote_next')} disabled={!liveItem} onclick={next}><Icon path={icons.mdiChevronRight} size={32} /></button>
        <button class="ctl" aria-label={t('remote_last')} title={t('remote_last')} disabled={!liveItem || liveIdx >= slideCount - 1} onclick={last}><Icon path={icons.mdiPageLast} size={24} /></button>
        <button class="ctl" aria-label={t('remote_next_item')} title={t('remote_next_item')} disabled={!canNextItem} onclick={() => serviceStep(1)}><Icon path={icons.mdiSkipNext} size={24} /></button>
      </div>
    </div>

  <nav class="tabs" aria-label={t('remote_tabs')}>
    <button class:on={tab === 'live'} aria-current={tab === 'live' ? 'page' : undefined} onclick={() => (tab = 'live')}><Icon path={icons.mdiMonitor} size={24} /><span>{t('remote_tab_live')}</span></button>
    <button class:on={tab === 'service'} aria-current={tab === 'service' ? 'page' : undefined} onclick={() => (tab = 'service')}><Icon path={icons.mdiPlaylistPlay} size={24} /><span>{t('remote_tab_service')}</span></button>
    <button class:on={tab === 'search'} aria-current={tab === 'search' ? 'page' : undefined} onclick={() => (tab = 'search')}><Icon path={icons.mdiMagnify} size={24} /><span>{t('remote_tab_search')}</span></button>
    <button class:on={tab === 'alerts'} aria-current={tab === 'alerts' ? 'page' : undefined} onclick={() => (tab = 'alerts')}><Icon path={icons.mdiBullhornOutline} size={24} /><span>{t('remote_tab_alerts')}</span></button>
  </nav>
  {/if}


  {#if toast}<div class="toast" role="status">{toast}</div>{/if}
  <Ask {lang} />
</div>

<style>
  .remote {
    position: fixed;
    inset: 0;
    display: flex;
    flex-direction: column;
    background: var(--bg);
    color: var(--text-1);
    touch-action: manipulation;
    -webkit-tap-highlight-color: transparent;
  }
  button {
    font: inherit;
    color: inherit;
  }
  button:disabled {
    opacity: 0.35;
  }
  header {
    display: flex;
    align-items: center;
    gap: var(--sp-2);
    padding: var(--sp-2) var(--sp-4);
    padding-top: max(var(--sp-2), env(safe-area-inset-top));
    border-bottom: 1px solid var(--line);
  }
  .title {
    flex: 1;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .dot {
    width: 8px;
    height: 8px;
    border-radius: 50%;
    background: var(--live);
    flex-shrink: 0;
  }
  .dot.on {
    background: var(--ok);
  }
  .badge {
    font-size: var(--text-xs);
    padding: var(--sp-1) var(--sp-2);
    border-radius: var(--r-full);
    background: var(--warn-solid);
    color: var(--text-1);
  }
  .badge.alert {
    background: var(--accent-tint);
  }
  :global(html:has(.remote)),
  :global(body:has(.remote)) {
    overscroll-behavior: none;
  }
  header,
  .controls,
  .tabs {
    touch-action: none;
  }
  .pull {
    position: absolute;
    top: env(safe-area-inset-top, 0px);
    left: calc(50% - 15px);
    z-index: 5;
    height: 32px;
    color: var(--text-2);
    pointer-events: none;
  }
  .pull.ready {
    color: var(--accent);
  }
  main {
    flex: 1;
    overflow-y: auto;
    overscroll-behavior: none;
    padding: var(--sp-2) var(--sp-3);
    display: flex;
    flex-direction: column;
    gap: var(--sp-2);
    min-height: 0;
  }
  .preview {
    position: relative;
    width: 100%;
    aspect-ratio: 16 / 9;
    border-radius: var(--r-md);
    overflow: hidden;
    flex-shrink: 0;
    border: 1px solid var(--line-strong);
  }
  .slides,
  .list {
    display: flex;
    flex-direction: column;
    gap: var(--sp-2);
  }
  .slide {
    display: flex;
    gap: var(--sp-2);
    align-items: flex-start;
    text-align: left;
    padding: var(--sp-3);
    min-height: 52px;
    background: var(--surface-1);
    border: 1px solid var(--line-strong);
    border-radius: var(--r-md);
  }
  /* On the projector: red, as in the console; amber while the hall doesn't see it. */
  .slide.current {
    border-color: var(--live);
    background: var(--live-tint);
  }
  .off-air .slide.current,
  .off-air .row.current {
    border-color: var(--warn);
    background: var(--warn-tint);
  }
  .tag {
    flex-shrink: 0;
    min-width: 34px;
    font-size: var(--text-xs);
    font-weight: 600;
    color: var(--text-2);
    padding-top: var(--sp-1);
  }
  .text {
    white-space: pre-line;
    overflow-wrap: anywhere;
    line-height: 1.35;
  }
  .bar {
    display: flex;
    align-items: center;
    justify-content: space-between;
  }
  .muted {
    color: var(--text-2);
    margin: 0;
    font-size: var(--text-md);
  }
  h4.muted {
    margin-top: var(--sp-2);
    font-weight: 600;
  }
  .pill {
    display: inline-flex;
    align-items: center;
    gap: var(--sp-2);
    height: 40px;
    padding: 0 var(--sp-3);
    background: var(--surface-1);
    border: 1px solid var(--line-strong);
    border-radius: var(--r-full);
  }
  .pill.on {
    border-color: var(--accent);
    color: var(--accent);
  }
  .row {
    display: flex;
    align-items: center;
    gap: var(--sp-2);
    padding: var(--sp-1) var(--sp-2) var(--sp-1) var(--sp-3);
    min-height: 58px;
    text-align: left;
    background: var(--surface-1);
    border: 1px solid var(--line-strong);
    border-radius: var(--r-md);
  }
  .row.current {
    border-color: var(--live);
    background: var(--live-tint);
  }
  .row.dragged {
    position: relative;
    z-index: 2;
    border-color: var(--accent);
    background: var(--surface-3);
    box-shadow: var(--shadow-overlay);
  }
  .row.moving {
    transition: transform 0.15s;
  }
  .act.handle {
    border-color: transparent;
    color: var(--text-2);
    touch-action: none;
    cursor: grab;
    user-select: none;
    -webkit-user-select: none;
    -webkit-touch-callout: none;
  }
  .row.missing {
    opacity: 0.55;
  }
  .row-hit {
    flex: 1;
    min-width: 0;
    display: flex;
    align-items: center;
    gap: var(--sp-2);
    background: transparent;
    border: none;
    padding: var(--sp-1) 0;
    text-align: left;
  }
  .row-hit:disabled {
    opacity: 1;
  }
  button.row.row-hit {
    padding: var(--sp-2) var(--sp-3);
    border: 1px solid var(--line-strong);
    background: var(--surface-1);
  }
  .row-main {
    flex: 1;
    min-width: 0;
    display: flex;
    flex-direction: column;
    gap: var(--sp-1);
  }
  .row-main.pad {
    padding: var(--sp-1) 0;
  }
  .row-title {
    font-weight: 600;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .row-sub {
    font-size: var(--text-md);
    color: var(--text-2);
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .act {
    flex-shrink: 0;
    min-width: 44px;
    height: 44px;
    display: grid;
    place-items: center;
    background: transparent;
    border: 1px solid var(--line-strong);
    border-radius: var(--r-md);
    padding: 0 var(--sp-3);
  }
  .act.live {
    background: var(--accent);
    border-color: var(--accent);
    color: var(--on-accent);
    font-weight: 600;
  }
  /* Song favourites: amber when starred. */
  .act.star {
    min-width: 40px;
    padding: 0 var(--sp-2);
    border-color: transparent;
    color: var(--text-2);
  }
  .act.star.on,
  .act.fav-toggle.on {
    color: var(--warn-text);
  }
  .act.fav-toggle {
    height: 48px;
  }
  .inline .search {
    flex: 1;
    min-width: 0;
  }
  .act.danger {
    color: var(--live-text);
    border-color: color-mix(in srgb, var(--live) 50%, var(--line-strong));
  }
  .pic-thumb {
    width: 64px;
    height: 40px;
    object-fit: contain;
    background: #000;
    border-radius: var(--r-sm);
    flex-shrink: 0;
  }
  .seg {
    display: grid;
    grid-auto-flow: column;
    grid-auto-columns: 1fr;
    background: var(--surface-1);
    border: 1px solid var(--line-strong);
    border-radius: var(--r-md);
    padding: var(--sp-1);
    gap: var(--sp-1);
    flex-shrink: 0;
  }
  .seg button {
    height: 40px;
    border: none;
    border-radius: var(--r-md);
    background: transparent;
    font-size: var(--text-md);
  }
  .seg button.on {
    background: var(--accent);
    color: var(--on-accent);
    font-weight: 600;
  }
  .search,
  select {
    width: 100%;
    height: 48px;
    padding: 0 var(--sp-3);
    font-size: var(--text-lg); /* 16px stops iOS zooming into the field */
    background: var(--surface-1);
    color: var(--text-1);
    border: 1px solid var(--line-strong);
    border-radius: var(--r-md);
    flex-shrink: 0;
  }
  .bible-form,
  .alert-form {
    display: flex;
    flex-direction: column;
    gap: var(--sp-2);
  }
  .inline {
    display: flex;
    gap: var(--sp-2);
  }
  .wide {
    flex: 1;
    height: 48px;
    display: inline-flex;
    align-items: center;
    justify-content: center;
    gap: var(--sp-2);
    background: var(--surface-1);
    border: 1px solid var(--line-strong);
    border-radius: var(--r-md);
    font-weight: 600;
  }
  .wide.primary {
    background: var(--accent);
    border-color: var(--accent);
    color: var(--on-accent);
  }
  .card {
    background: var(--surface-1);
    border: 1px solid var(--line-strong);
    border-radius: var(--r-md);
    padding: var(--sp-2) var(--sp-3);
  }
  .card-head {
    display: flex;
    align-items: center;
    gap: var(--sp-2);
    margin-bottom: var(--sp-2);
  }
  .card-head strong {
    flex: 1;
  }
  .verse {
    margin: var(--sp-2) 0;
    line-height: 1.4;
  }
  .web-controls {
    display: grid;
    grid-template-columns: repeat(3, 1fr);
    gap: var(--sp-2);
  }
  .web-controls .pill {
    justify-content: center;
    height: 44px;
    padding: 0 var(--sp-2);
  }
  .web-failed {
    margin: 0;
    padding: var(--sp-2) var(--sp-3);
    border: 1px solid var(--warn-line);
    border-radius: var(--r-sm);
    background: var(--warn-tint);
  }
  .empty {
    color: var(--text-2);
    text-align: center;
    padding: var(--sp-6) var(--sp-2);
    margin: 0;
  }
  .controls {
    padding: var(--sp-2) var(--sp-3);
    border-top: 1px solid var(--line);
    display: flex;
    flex-direction: column;
    gap: var(--sp-2);
    background: var(--bg);
  }
  .media-row {
    display: flex;
    align-items: center;
    gap: var(--sp-2);
    padding: 0 var(--sp-1);
  }
  .media-name {
    flex: 1;
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
    font-size: var(--text-md);
  }
  .masks {
    display: grid;
    grid-template-columns: repeat(4, 1fr);
    gap: var(--sp-2);
  }
  .masks button {
    height: 48px;
    display: flex;
    flex-direction: column;
    align-items: center;
    justify-content: center;
    gap: 0;
    font-size: var(--text-xs);
    background: var(--surface-1);
    border: 1px solid var(--line-strong);
    border-radius: var(--r-md);
  }
  .masks button.on {
    background: var(--surface-3);
    border-color: var(--text-3);
  }
  .masks button.warn.on {
    background: var(--warn-solid);
    border-color: var(--warn-line);
    color: var(--text-1);
  }
  .nav {
    display: grid;
    grid-template-columns: 1fr 1fr 1.7fr 1.7fr 1fr 1fr;
    gap: var(--sp-2);
  }
  .ctl {
    height: 56px;
    min-width: 44px;
    display: grid;
    place-items: center;
    background: var(--surface-1);
    border: 1px solid var(--line-strong);
    border-radius: var(--r-lg);
  }
  .media-row .ctl {
    height: 40px;
  }
  .ctl.primary {
    background: var(--accent);
    border-color: var(--accent);
    color: var(--on-accent);
  }
  .position {
    flex-shrink: 0;
    font-size: var(--text-md);
    color: var(--text-2);
    font-variant-numeric: tabular-nums;
  }
  .hdr-btn {
    flex-shrink: 0;
    width: 36px;
    height: 32px;
    margin: calc(-1 * var(--sp-1)) calc(-1 * var(--sp-2)) calc(-1 * var(--sp-1)) 0;
    display: grid;
    place-items: center;
    background: transparent;
    border: none;
    border-radius: var(--r-md);
    color: var(--text-2);
  }
  .hdr-btn[aria-pressed='false'] {
    color: var(--accent);
  }
  /* At the bottom, in thumb reach, like a phone app's tab bar. */
  .tabs {
    display: grid;
    grid-template-columns: repeat(4, 1fr);
    padding-bottom: env(safe-area-inset-bottom);
    border-top: 1px solid var(--line);
    background: var(--surface-1);
  }
  .tabs button {
    display: flex;
    flex-direction: column;
    align-items: center;
    justify-content: center;
    gap: var(--sp-1);
    height: 52px;
    background: transparent;
    border: none;
    color: var(--text-2);
    font-size: var(--text-xs);
  }
  .tabs button.on {
    color: var(--accent);
  }
  .toast {
    position: fixed;
    left: 50%;
    top: calc(100px + env(safe-area-inset-top));
    transform: translateX(-50%);
    background: var(--bg);
    border: 1px solid var(--line-strong);
    padding: var(--sp-2) var(--sp-4);
    border-radius: var(--r-md);
    max-width: 90vw;
    z-index: 10;
  }
</style>
