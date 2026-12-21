<script>
  // Planning Center tab of the console library: browse plans and their items, search the
  // Planning Center song library, and put single items/songs in Preview, Live or the service.
  import { onMount } from 'svelte';
  import { api } from '../lib/api.js';
  import { pco, fmtLength } from '../lib/pco.js';
  import { linkState, songLabel, bulkLinks, withLink } from '../lib/pcoLinks.js';
  import Icon from './Icon.svelte';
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
    mdiLinkPlus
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

  // --- Plans ---
  let types = $state([]);
  let typeId = $state(saved('type', ''));
  let plans = $state([]);
  let planId = $state('');
  let items = $state([]);
  let itemsPlan = ''; // which plan `items` belongs to
  let selItemId = $state(null);
  /** item id -> true (use library song) / false (use Planning Center lyrics) */
  let localChoice = $state({});
  let loadingTypes = $state(false);
  let loadingPlans = $state(false);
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
  let plan = $derived(plans.find((p) => p.id === planId) || null);
  let upcoming = $derived(plans.filter((p) => !p.past));
  let past = $derived(plans.filter((p) => p.past));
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
  let seq = { types: 0, plans: 0, items: 0, songs: 0, arr: 0 };

  async function loadTypes(fresh = false) {
    const my = ++seq.types;
    loadingTypes = true;
    planErr = null;
    try {
      const list = await pco.serviceTypes(fresh);
      if (my !== seq.types) return;
      types = list;
      if (!list.some((x) => x.id === typeId)) typeId = list[0]?.id || '';
      if (typeId) await loadPlans(fresh);
    } catch (e) {
      if (my === seq.types) planErr = noteError(e);
    } finally {
      if (my === seq.types) loadingTypes = false;
    }
  }

  async function loadPlans(fresh = false) {
    if (!typeId) return;
    save('type', typeId);
    const my = ++seq.plans;
    loadingPlans = true;
    planErr = null;
    try {
      const list = await pco.plans(typeId, fresh);
      if (my !== seq.plans) return;
      plans = list;
      // Like OpenLP: pick the nearest upcoming plan (else the most recent one).
      if (!list.some((p) => p.id === planId)) {
        planId = (list.find((p) => !p.past) || list[0])?.id || '';
      }
      if (planId) await loadItems(fresh);
      else items = [];
    } catch (e) {
      if (my === seq.plans) planErr = noteError(e);
    } finally {
      if (my === seq.plans) loadingPlans = false;
    }
  }

  async function loadItems(fresh = false) {
    if (!typeId || !planId) return;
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
      const list = await pco.planItems(typeId, planId, fresh);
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

  async function addAll(replace) {
    if (!plan || busy) return;
    if (replace && !confirm(t('pco_replace_confirm'))) return;
    busy = 'all';
    setStatus('');
    try {
      const res = await api.pcoSync(typeId, plan.id, plan.title || plan.dates, plan.dates, replace, preferLocal);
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
      else loadPlans(true);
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
    if (['ArrowDown', 'ArrowUp', 'Enter'].includes(e.key)) e.stopPropagation();
    const list = kind === 'item' ? items.filter((i) => i.item_type !== 'header') : songs;
    const cur = kind === 'item' ? selItemId : selSongId;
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
      else selectSong(next.id);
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

  function planLabel(p) {
    const title = p.title || p.series_title;
    return title ? `${p.dates} — ${title}` : p.dates;
  }

  let canAct = $derived(
    !busy && (mode === 'plans' ? !!selItem && selItem.item_type !== 'header' : !!selSong)
  );
  function actSelected(action) {
    if (mode === 'plans') act(action, 'item', selItem);
    else act(action, 'song', selSong);
  }

  onMount(() => {
    if (mode === 'plans') loadTypes();
    else searchSongs();
  });
</script>

<div class="pco-panel">
  <div class="lib-toolbar">
    <button class="icon-btn" title={t('preview')} disabled={!canAct} onclick={() => actSelected('preview')}>
      <Icon path={mdiMagnify} size={16} />
    </button>
    <button class="icon-btn" title={t('send_live')} disabled={!canAct} onclick={() => actSelected('live')}>
      <Icon path={mdiMonitor} size={16} />
    </button>
    <button class="icon-btn" title={t('add_to_service')} disabled={!canAct} onclick={() => actSelected('service')}>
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

  {#if mode === 'plans'}
    <div class="pad col">
      <select class="input" value={typeId} onchange={(e) => { typeId = e.currentTarget.value; planId = ''; loadPlans(); }} disabled={loadingTypes} title={t('pco_service_type')}>
        {#if loadingTypes && types.length === 0}<option value="">{t('pco_loading')}</option>{/if}
        {#each types as st (st.id)}<option value={st.id}>{st.name}</option>{/each}
      </select>
      <select class="input" value={planId} onchange={(e) => { planId = e.currentTarget.value; selItemId = null; loadItems(); }} disabled={loadingPlans || plans.length === 0} title={t('pco_plan')}>
        {#if loadingPlans && plans.length === 0}<option value="">{t('pco_loading')}</option>{/if}
        {#if !loadingPlans && plans.length === 0 && !planErr}<option value="">{t('pco_no_plans')}</option>{/if}
        {#if upcoming.length}
          <optgroup label={t('pco_upcoming')}>
            {#each upcoming as p (p.id)}<option value={p.id}>{planLabel(p)}</option>{/each}
          </optgroup>
        {/if}
        {#if past.length}
          <optgroup label={t('pco_past')}>
            {#each past as p (p.id)}<option value={p.id}>{planLabel(p)}</option>{/each}
          </optgroup>
        {/if}
      </select>
    </div>

    <!-- svelte-ignore a11y_no_noninteractive_tabindex -->
    <div class="rows" tabindex="0" role="listbox" aria-label={t('pco_plan')} onkeydown={(e) => listKey(e, 'item')}>
      {#if planErr}
        <div class="err">
          <div>{planErr.text}</div>
          {#if planErr.kind === 'auth' || planErr.kind === 'not_configured' || planErr.kind === 'forbidden'}
            <button class="btn" onclick={openSettings}>{t('pco_check_settings')}</button>
          {:else}
            <button class="btn" disabled={waitSecs > 0} onclick={() => loadTypes(true)}>
              {waitSecs > 0 ? t('pco_retry_in').replace('{s}', String(waitSecs)) : t('pco_retry')}
            </button>
          {/if}
        </div>
      {:else if (loadingItems || loadingPlans || loadingTypes) && items.length === 0}
        <div class="empty">{t('pco_loading')}</div>
      {:else if plan && items.length === 0}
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
      <button class="btn" disabled={!plan || !!busy || items.length === 0} onclick={() => addAll(false)} title={t('pco_add_all_hint')}>
        {busy === 'all' ? t('pco_working') : t('pco_add_all')}
      </button>
      <button class="btn subtle" disabled={!plan || !!busy || items.length === 0} onclick={() => addAll(true)}>{t('pco_replace_service')}</button>
      {#if planBulk.length}
        <button class="btn" disabled={!!busy} onclick={() => linkAll(planBulk)} title={t('pcol_link_all_hint')}>
          <Icon path={mdiLinkPlus} size={14} />{t('pcol_link_all').replace('{n}', String(planBulk.length))}
        </button>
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
            <button class="btn" onclick={openSettings}>{t('pco_check_settings')}</button>
          {:else}
            <button class="btn" disabled={waitSecs > 0} onclick={() => searchSongs(false, true)}>
              {waitSecs > 0 ? t('pco_retry_in').replace('{s}', String(waitSecs)) : t('pco_retry')}
            </button>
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
        <button class="btn more" disabled={loadingSongs} onclick={() => searchSongs(true)}>
          {loadingSongs ? t('pco_loading') : t('pco_load_more').replace('{n}', String(songs.length)).replace('{total}', String(songsTotal ?? '?'))}
        </button>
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
          <button class="btn" disabled={!!busy || loadingArr} onclick={importToLibrary}>
            {busy === 'import' ? t('pco_working') : t('pco_import_song')}
          </button>
        {/if}
      </div>
    {/if}
    {#if songsBulk.length}
      <div class="pad row foot">
        <button class="btn" disabled={!!busy} onclick={() => linkAll(songsBulk)} title={t('pcol_link_all_hint')}>
          <Icon path={mdiLinkPlus} size={14} />{t('pcol_link_all').replace('{n}', String(songsBulk.length))}
        </button>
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
    border-radius: 5px;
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
    color: #fff;
  }
  .icon-btn:disabled {
    opacity: 0.35;
    cursor: not-allowed;
  }
  .seg {
    display: flex;
    margin: 6px 8px 0;
    border: 1px solid var(--border);
    border-radius: 7px;
    overflow: hidden;
  }
  .seg button {
    flex: 1;
    background: transparent;
    border: none;
    padding: 4px 6px;
    font-size: 0.8rem;
    color: var(--muted);
  }
  .seg button.on {
    background: var(--accent);
    color: #fff;
    font-weight: 600;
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
    border-radius: 7px;
    padding: 6px 8px;
    font-size: 0.84rem;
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
  .btn {
    background: var(--panel-2);
    border: 1px solid var(--border);
    padding: 5px 10px;
    border-radius: 7px;
    font-size: 0.8rem;
    font-weight: 600;
  }
  .btn:hover:not(:disabled) {
    background: #232d42;
    border-color: #3a4a6b;
  }
  .btn:disabled {
    opacity: 0.45;
    cursor: not-allowed;
  }
  .btn.subtle {
    color: var(--muted);
  }
  .btn.more {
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
    border-bottom: 1px solid #161c29;
    padding: 4px 10px;
    text-align: left;
    font-size: 0.84rem;
    color: var(--text);
  }
  .rows > .row:where(:nth-of-type(even)) {
    background: rgba(255, 255, 255, 0.035);
  }
  .rows > .row:hover {
    background: rgba(255, 255, 255, 0.07);
  }
  .rows > .row.selected {
    background: #2563eb;
    color: #fff;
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
    color: #dbe6ff;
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
    font-weight: 600;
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
    font-size: 0.76rem;
    font-variant-numeric: tabular-nums;
  }
  .line2 {
    color: var(--muted);
    font-size: 0.75rem;
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }
  .hdr {
    padding: 7px 10px 3px;
    font-size: 0.7rem;
    font-weight: 700;
    letter-spacing: 0.05em;
    text-transform: uppercase;
    color: var(--muted);
    border-bottom: 1px solid var(--border);
  }
  .empty {
    padding: 18px;
    text-align: center;
    color: var(--muted);
    font-size: 0.84rem;
  }
  .loading-bar {
    padding: 4px 10px;
    font-size: 0.75rem;
    color: var(--muted);
  }
  .err {
    margin: 10px;
    padding: 8px 10px;
    border: 1px solid #7f1d1d;
    background: rgba(239, 68, 68, 0.1);
    border-radius: 7px;
    font-size: 0.82rem;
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
    font-size: 0.8rem;
    max-height: 40%;
    overflow-y: auto;
  }
  .dline {
    display: flex;
    gap: 8px;
    flex-wrap: wrap;
  }
  .seqline {
    font-size: 0.75rem;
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
    border: 1px solid #065f46;
    background: rgba(16, 185, 129, 0.08);
    border-radius: 6px;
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
    font-size: 0.8rem;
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
    font-size: 0.78rem;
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
  .foot .btn {
    display: inline-flex;
    align-items: center;
    gap: 4px;
  }
</style>
