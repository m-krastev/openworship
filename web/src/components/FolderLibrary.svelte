<script>
  // OpenLP's Images, Presentations and Media library tabs: a tree of folders and files from
  // OpenLP's own database, with small cached thumbnails. Select one or more rows (Ctrl/Shift-click) and
  // Preview, Go Live or Add to Service; pictures selected together become one item with one
  // slide per picture, and a folder brings the pictures in it. Rows can be dragged to Preview,
  // Live or the service, or onto a folder to move them there. Videos and audio are played with
  // the controls under the list (MediaTab), so their toolbar has only what is about the list.
  import { onDestroy, onMount, tick, untrack } from 'svelte';
  import { api } from '../lib/api.js';
  import { inTurn } from '../lib/pictures.js';
  import Icon from './Icon.svelte';
  import { ask } from '../lib/ask.js';
  import * as icons from '../lib/icons.js';
  import { mediaItem } from '../lib/items.js';
  import { VideoThumbs, onScreen } from '../lib/videoThumbs.js';
  import Menu from '../lib/ui/Menu.svelte';
  import MenuItem from '../lib/ui/MenuItem.svelte';

  let {
    kind = 'images', // 'images' | 'presentations' | 'media'
    t = (k) => k,
    startDrag = () => {},
    endDrag = () => {},
    /** Optional block under the toolbar (e.g. PDF support status). */
    header = null,
    /** Optional buttons at the end of the toolbar. */
    tools = null,
    /** Adds one item to the service where the console's layout puts it (Show: after the live one). */
    addToService = (item) => api.serviceAdd(item),
    /** Images: something with text is live, so a picture can go behind it. */
    textLive = false,
    /** Media: a video is playing, so no thumbnails are made now. */
    videoPlaying = false,
    /** Media: the one file selected. */
    onSelect = null,
    /** Media: a file as a service item (for dragging and "Add to service"). */
    itemOf = mediaItem,
    /** The operator chose or opened something in the list, or searched in it. */
    onChange = () => {},
    /** Media: show or play a file ((item, live) => …), as the controls under the list are set. */
    onOpen = null,
    /** Media: a double click goes live, not to Preview. */
    openLive = false,
    tree = $bindable({ folders: [], items: [] })
  } = $props();

  let loaded = $state(false);
  let expanded = $state({}); // folder id -> true
  let selected = $state([]); // keys 'f:<id>' | 'i:<id>'
  let anchor = $state(null);
  let query = $state('');
  let status = $state('');
  let busy = $state(false);
  let menu = $state(null); // { x, y }
  let moving = $state(null); // item ids being dragged inside the list
  let dropFolder = $state(undefined); // folder id (or null = top level) under a move drag
  let listEl = $state(null);

  const isImages = $derived(kind === 'images');
  const isMedia = $derived(kind === 'media');
  const addLabel = $derived(t(isImages ? 'pic_add_files' : isMedia ? 'media_add_files' : 'pres_add_files'));

  let pictures = $state.raw({}); // media: version -> the thumbnail's address
  const thumbs = new VideoThumbs((v, url) => (pictures = { ...pictures, [v]: url }));
  $effect(() => thumbs.hold(videoPlaying));
  onDestroy(() => thumbs.hold(true));

  // What the list shows, and what of it was last told of: opening the tab and `reload` are not the operator.
  const shown = $derived(JSON.stringify([query, selected, expanded]));
  let known = untrack(() => shown);
  $effect(() => {
    if (shown === known) return;
    known = shown;
    untrack(onChange);
  });

  /** `path`: the file to select then. */
  export async function reload(path = null) {
    try {
      tree = await api.libTree(kind);
      const item = path && tree.items.find((i) => i.path === path);
      if (item) {
        query = '';
        selected = [`i:${item.id}`];
        anchor = selected[0];
        // Also when it is in a folder that is closed.
        for (let f = item.folder_id; f != null && !expanded[f]; f = folderById.get(f)?.parent_id) expanded = { ...expanded, [f]: true };
        known = shown;
        tick().then(() => listEl?.querySelector('.lib-row.selected')?.scrollIntoView({ block: 'nearest' }));
      }
    } catch (e) {
      status = e.message;
    }
    loaded = true;
  }
  onMount(() => reload());

  const folderById = $derived(new Map(tree.folders.map((f) => [f.id, f])));
  const itemById = $derived(new Map(tree.items.map((i) => [i.id, i])));

  function folderPath(id) {
    const parts = [];
    let guard = 0;
    while (id != null && guard++ < 32) {
      const f = folderById.get(id);
      if (!f) break;
      parts.unshift(f.name);
      id = f.parent_id;
    }
    return parts.join(' / ');
  }

  // The visible rows: the folder tree (folders first, then files, as OpenLP), or a flat list of
  // matching files while searching.
  let rows = $derived.by(() => {
    const q = query.trim().toLowerCase();
    if (q) {
      return tree.items
        .filter((i) => `${folderPath(i.folder_id)} ${i.name} ${isMedia ? '' : i.path}`.toLowerCase().includes(q))
        .map((i) => ({ key: `i:${i.id}`, type: 'item', item: i, depth: 0, folderLabel: folderPath(i.folder_id) }));
    }
    const out = [];
    const walk = (parent, depth) => {
      for (const f of tree.folders.filter((x) => (x.parent_id ?? null) === parent)) {
        out.push({ key: `f:${f.id}`, type: 'folder', folder: f, depth });
        if (expanded[f.id]) walk(f.id, depth + 1);
      }
      for (const i of tree.items.filter((x) => (x.folder_id ?? null) === parent)) {
        out.push({ key: `i:${i.id}`, type: 'item', item: i, depth });
      }
    };
    walk(null, 0);
    return out;
  });

  function countIn(folderId) {
    return tree.items.filter((i) => i.folder_id === folderId).length;
  }

  function clickRow(row, e) {
    menu = null;
    if (e.shiftKey && anchor) {
      const keys = rows.map((r) => r.key);
      const a = keys.indexOf(anchor);
      const b = keys.indexOf(row.key);
      if (a >= 0 && b >= 0) {
        selected = keys.slice(Math.min(a, b), Math.max(a, b) + 1);
        return;
      }
    }
    if (e.ctrlKey || e.metaKey) {
      selected = selected.includes(row.key) ? selected.filter((k) => k !== row.key) : [...selected, row.key];
    } else {
      selected = [row.key];
    }
    anchor = row.key;
  }

  function toggleFolder(id, e) {
    e?.stopPropagation();
    expanded = { ...expanded, [id]: !expanded[id] };
  }

  const selItems = $derived(selected.filter((k) => k.startsWith('i:')).map((k) => Number(k.slice(2))));
  const selFolders = $derived(selected.filter((k) => k.startsWith('f:')).map((k) => Number(k.slice(2))));
  /** A video or a song is shown or played by itself: a folder of them only goes to the service. */
  const canShow = $derived(isMedia ? selItems.length > 0 : selected.length > 0);
  /** Folder new files go into: the selected folder, or the folder of the selected file. */
  const targetFolder = $derived.by(() => {
    const k = selected[selected.length - 1];
    if (!k) return null;
    if (k.startsWith('f:')) return Number(k.slice(2));
    return itemById.get(Number(k.slice(2)))?.folder_id ?? null;
  });

  $effect(() => {
    if (onSelect && selItems.length === 1 && !selFolders.length) {
      const item = untrack(() => itemById.get(selItems[0]));
      if (item) untrack(() => onSelect(item));
    }
  });

  /** The one picture selected, if it can be the live background. */
  const backgroundPicture = $derived.by(() => {
    if (!isImages || selItems.length !== 1 || selFolders.length) return null;
    const i = itemById.get(selItems[0]);
    return i?.exists ? i : null;
  });

  /** OpenLP's "Replace Background". */
  async function useAsBackground(id) {
    menu = null;
    try {
      await api.setLiveBackground(id);
      status = '';
    } catch (e) {
      status = e.message;
    }
  }

  /** Service items for the selection: one for pictures, one per presentation. */
  async function buildItems(ids = selItems, folderIds = selFolders) {
    if (!ids.length && !folderIds.length) return [];
    if (isImages) {
      const res = await api.libItem(kind, ids, folderIds);
      status = res.missing?.length ? t('pic_missing_some').replace('{n}', String(res.missing.length)) : '';
      return [res.item];
    }
    // A presentation (a video, a song) is one document; a folder brings each document in it.
    const docIds = [...new Set([...ids, ...tree.items.filter((i) => folderIds.includes(i.folder_id)).map((i) => i.id)])];
    if (isMedia) return docIds.map((id) => itemOf(itemById.get(id).path));
    const out = [];
    for (const id of docIds) {
      const name = itemById.get(id)?.name || '';
      status = `${t('pres_preparing')} ${name}…`;
      const res = await api.libItem(kind, [id], []);
      out.push(res.item);
    }
    status = '';
    await reload(); // thumbnails of newly drawn documents
    return out;
  }

  async function act(where, ids, folderIds) {
    if (busy) return;
    busy = true;
    try {
      if (isMedia && where !== 'service') {
        const item = itemById.get(ids[0]);
        if (item) await onOpen(item, where === 'live');
        return;
      }
      const items = await buildItems(ids, folderIds);
      if (!items.length) return;
      if (where === 'preview') await api.setPreview(items[0], 0);
      else if (where === 'live') await api.setLive(items[0], 0);
      else for (const it of items) await addToService(it);
    } catch (e) {
      status = e.message;
    } finally {
      busy = false;
    }
  }

  async function addFiles() {
    menu = null;
    status = t('pic_choose_files');
    try {
      const res = await api.libPick(kind, targetFolder);
      if (!res.chosen) {
        status = '';
        return;
      }
      if (targetFolder != null) expanded = { ...expanded, [targetFolder]: true };
      await reload();
      status =
        res.added < res.chosen
          ? t('pic_added_skipped').replace('{n}', String(res.added)).replace('{m}', String(res.chosen - res.added))
          : t('pic_added').replace('{n}', String(res.added));
      if (res.ids?.length) selected = res.ids.map((id) => `i:${id}`);
    } catch (e) {
      status = e.message;
    }
  }

  async function newFolder() {
    menu = null;
    const name = prompt(t('pic_folder_name'), '');
    if (!name?.trim()) return;
    try {
      const parent = selFolders.length === 1 && selItems.length === 0 ? selFolders[0] : null;
      const res = await api.libAddFolder(kind, name.trim(), parent);
      if (parent != null) expanded = { ...expanded, [parent]: true };
      await reload();
      selected = [`f:${res.id}`];
    } catch (e) {
      status = e.message;
    }
  }

  async function renameFolder(id) {
    menu = null;
    const f = folderById.get(id);
    const name = prompt(t('pic_folder_name'), f?.name || '');
    if (!name?.trim() || name.trim() === f?.name) return;
    await api.libRenameFolder(kind, id, name.trim()).catch((e) => (status = e.message));
    await reload();
  }

  async function removeSelected() {
    menu = null;
    if (!selected.length) return;
    // OpenLP asks before removing a folder and everything in it.
    for (const id of selFolders) {
      const f = folderById.get(id);
      if (!(await ask(t('pic_remove_folder_confirm').replace('{name}', f?.name || ''), t('ask_delete_folder')))) return;
    }
    if (selItems.length && !(await ask(t('pic_remove_confirm').replace('{n}', String(selItems.length)), t('ask_remove_library')))) return;
    try {
      if (selItems.length) await api.libDelete(kind, selItems);
      for (const id of selFolders) await api.libDeleteFolder(kind, id);
      selected = [];
      await reload();
    } catch (e) {
      status = e.message;
    }
  }

  // --- Drag: to Preview / Live / Service (Control's drop zones), or onto a folder (move) ---
  function dragRow(e, row) {
    if (!selected.includes(row.key)) {
      selected = [row.key];
      anchor = row.key;
    }
    const ids = [...selItems];
    const folderIds = [...selFolders];
    moving = ids.length ? ids : null;
    startDrag(e, {
      type: 'built',
      build: async () => (await buildItems(ids, folderIds))[0] ?? null
    });
  }

  function dragEnd() {
    moving = null;
    dropFolder = undefined;
    endDrag();
  }

  function overFolder(e, folderId) {
    if (!moving) return;
    e.preventDefault();
    e.stopPropagation();
    dropFolder = folderId;
  }

  async function dropOnFolder(e, folderId) {
    if (!moving) return;
    e.preventDefault();
    e.stopPropagation();
    const ids = moving;
    dragEnd();
    await api.libMove(kind, ids, folderId).catch((err) => (status = err.message));
    if (folderId != null) expanded = { ...expanded, [folderId]: true };
    await reload();
  }

  function onKey(e) {
    // The list or one of its rows (a clicked row keeps the focus).
    if (e.target !== listEl && !e.target.closest?.('.lib-row')) return;
    // These keys drive the projector at console level (next/previous slide, Enter = go live,
    // Space = next slide): here they belong to this list only.
    if (['ArrowDown', 'ArrowUp', 'ArrowLeft', 'ArrowRight', 'Enter', ' ', 'Delete'].includes(e.key)) e.stopPropagation();
    if (e.ctrlKey || e.metaKey || e.altKey) return;
    const keys = rows.map((r) => r.key);
    const cur = keys.indexOf(selected[selected.length - 1]);
    if (e.key === 'ArrowDown' || e.key === 'ArrowUp') {
      e.preventDefault();
      const next = keys[Math.max(0, Math.min(keys.length - 1, cur + (e.key === 'ArrowDown' ? 1 : -1)))];
      if (next) {
        selected = [next];
        anchor = next;
        const onRow = e.target !== listEl;
        tick().then(() => {
          const row = listEl?.querySelector('.lib-row.selected');
          // The focus moves with the selection, so Space/Enter act on the row now selected.
          if (onRow) row?.focus();
          row?.scrollIntoView({ block: 'nearest' });
        });
      }
    } else if (e.key === 'Enter') {
      e.preventDefault();
      act(e.shiftKey ? 'live' : 'preview', selItems, selFolders);
    } else if (e.key === 'Delete') {
      e.preventDefault();
      removeSelected();
    } else if ((e.key === 'ArrowRight' || e.key === 'ArrowLeft') && selected.length === 1 && selected[0].startsWith('f:')) {
      e.preventDefault();
      const id = Number(selected[0].slice(2));
      expanded = { ...expanded, [id]: e.key === 'ArrowRight' };
    }
  }

  function thumbUrl(i) {
    // The version changes when a presentation gets drawn, so its new thumbnail is fetched.
    return `/api/${kind}/${i.id}/thumb?w=160${i.hash ? `&v=${i.hash.slice(0, 8)}` : ''}${i.pages ? `&p=${i.pages}` : ''}`;
  }
</script>

<div class="lib-toolbar">
  <button class="icon-btn" title={addLabel} onclick={addFiles}>
    <Icon path={isImages ? icons.mdiImagePlusOutline : icons.mdiFilePlusOutline} size={16} />
  </button>
  <button class="icon-btn" title={t('pic_new_folder')} onclick={newFolder}>
    <Icon path={icons.mdiFolderPlusOutline} size={16} />
  </button>
  <button class="icon-btn" title={t('pic_remove')} disabled={!selected.length} onclick={removeSelected}>
    <Icon path={icons.mdiDeleteOutline} size={16} />
  </button>
  {#if !isMedia}
  <span class="tb-sep"></span>
  <button class="icon-btn" title={t('preview')} disabled={!selected.length || busy} onclick={() => act('preview', selItems, selFolders)}>
    <Icon path={icons.mdiEyeOutline} size={16} />
  </button>
  <button class="icon-btn" title={t('send_live')} disabled={!selected.length || busy} onclick={() => act('live', selItems, selFolders)}>
    <Icon path={icons.mdiMonitor} size={16} />
  </button>
  <button class="icon-btn" title={t('add_to_service')} disabled={!selected.length || busy} onclick={() => act('service', selItems, selFolders)}>
    <Icon path={icons.mdiPlaylistPlay} size={16} />
  </button>
  {/if}
  {#if tools}
    <span class="tb-sep"></span>
    {@render tools()}
  {/if}
</div>
{#if header}{@render header()}{/if}
<div class="lib-search">
  <input class="lib-input" type="search" placeholder={t('pic_search')} bind:value={query} />
</div>

<div
  class="lib-list"
  role="listbox"
  aria-multiselectable="true"
  class:drop-root={moving && dropFolder === null}
  tabindex="0"
  bind:this={listEl}
  onkeydown={onKey}
  ondragover={(e) => overFolder(e, null)}
  ondrop={(e) => dropOnFolder(e, null)}
  oncontextmenu={(e) => {
    e.preventDefault();
    menu = { x: e.clientX, y: e.clientY };
  }}
>
  {#each rows as row (row.key)}
    {#if row.type === 'folder'}
      <button
        class="lib-row folder-row"
        class:selected={selected.includes(row.key)}
        class:drop-into={moving && dropFolder === row.folder.id}
        style="padding-left: {8 + row.depth * 16}px;"
        draggable="true"
        ondragstart={(e) => dragRow(e, row)}
        ondragend={dragEnd}
        ondragover={(e) => overFolder(e, row.folder.id)}
        ondrop={(e) => dropOnFolder(e, row.folder.id)}
        onclick={(e) => clickRow(row, e)}
        ondblclick={() => toggleFolder(row.folder.id)}
        oncontextmenu={() => { if (!selected.includes(row.key)) { selected = [row.key]; anchor = row.key; } }}
      >
        <!-- svelte-ignore a11y_click_events_have_key_events -->
        <span class="caret" role="button" tabindex="-1" onclick={(e) => toggleFolder(row.folder.id, e)}>{expanded[row.folder.id] ? '▾' : '▸'}</span>
        <Icon path={icons.mdiFolderOutline} size={16} />
        <span class="name">{row.folder.name}</span>
        <span class="count">{countIn(row.folder.id)}</span>
      </button>
    {:else}
      <button
        class="lib-row"
        class:selected={selected.includes(row.key)}
        class:missing={!row.item.exists}
        style="padding-left: {8 + row.depth * 16 + 14}px;"
        title={row.item.exists ? row.item.path : `${t('pic_missing_file')}: ${row.item.path}`}
        draggable={row.item.exists || isMedia}
        ondragstart={(e) => dragRow(e, row)}
        ondragend={dragEnd}
        onclick={(e) => clickRow(row, e)}
        ondblclick={() => act(openLive ? 'live' : 'preview', [row.item.id], [])}
        oncontextmenu={() => { if (!selected.includes(row.key)) { selected = [row.key]; anchor = row.key; } }}
      >
        <span class="thumb">
          {#if isMedia}
            {#if row.item.thumb && pictures[row.item.thumb]}
              <img src={pictures[row.item.thumb]} alt="" decoding="async" />
            {:else}
              <span class="kind" {@attach row.item.thumb && onScreen(() => thumbs.want(row.item), () => thumbs.unwant(row.item))}>
                <Icon path={row.item.kind === 'audio' ? icons.mdiMusicNote : icons.mdiFilmstrip} size={16} />
              </span>
            {/if}
          {:else if isImages ? row.item.exists : row.item.thumb}
            <img {@attach inTurn(thumbUrl(row.item))} alt="" decoding="async" />
          {:else}
            <Icon path={icons.mdiImageOffOutline} size={16} />
          {/if}
        </span>
        <span class="name">
          {#if row.folderLabel}<span class="muted">{row.folderLabel} / </span>{/if}{row.item.name}
        </span>
        {#if row.item.pages}<span class="count">{row.item.pages}</span>{/if}
      </button>
    {/if}
  {/each}
  {#if loaded && tree.items.length === 0 && tree.folders.length === 0}
    <div class="empty">{t(isImages ? 'pic_empty' : isMedia ? 'media_empty' : 'pres_empty')}</div>
  {:else if loaded && query && rows.length === 0}
    <div class="empty">{t('pic_no_match')}</div>
  {/if}
</div>
{#if status}<div class="lib-status">{status}</div>{/if}

{#if menu}
  {#key menu}
  <Menu class="lib-menu" at={menu} onClose={() => (menu = null)}>
    <MenuItem icon={icons.mdiEyeOutline} disabled={!canShow} onclick={() => { menu = null; act('preview', selItems, selFolders); }}>{t('preview')}</MenuItem>
    <MenuItem icon={icons.mdiMonitor} disabled={!canShow} onclick={() => { menu = null; act('live', selItems, selFolders); }}>{t('send_live')}</MenuItem>
    <MenuItem icon={icons.mdiPlaylistPlay} disabled={!selected.length} onclick={() => { menu = null; act('service', selItems, selFolders); }}>{t('add_to_service')}</MenuItem>
    {#if backgroundPicture}
      <MenuItem icon={icons.mdiWallpaper} disabled={!textLive} title={textLive ? undefined : t('pic_live_bg_off')} onclick={() => useAsBackground(backgroundPicture.id)}>{t('pic_live_bg')}</MenuItem>
    {/if}
    <div class="ow-menu-sep"></div>
    <MenuItem icon={isImages ? icons.mdiImagePlusOutline : icons.mdiFilePlusOutline} onclick={addFiles}>{addLabel.replace(/…$/, '')}…</MenuItem>
    <MenuItem icon={icons.mdiFolderPlusOutline} onclick={newFolder}>{t('pic_new_folder')}…</MenuItem>
    {#if selFolders.length === 1 && selItems.length === 0}
      <MenuItem icon={icons.mdiPencilOutline} onclick={() => renameFolder(selFolders[0])}>{t('pic_rename_folder')}…</MenuItem>
    {/if}
    {#if selItems.length && tree.folders.length}
      <div class="ow-menu-sep"></div>
      <div class="ow-menu-label">{t('pic_move_to')}</div>
      <MenuItem icon={icons.mdiFolderOutline} onclick={async () => { menu = null; await api.libMove(kind, selItems, null); await reload(); }}>— {t('pic_top_level')} —</MenuItem>
      {#each tree.folders as f (f.id)}
        <MenuItem icon={icons.mdiFolderOutline} onclick={async () => { menu = null; await api.libMove(kind, selItems, f.id); expanded = { ...expanded, [f.id]: true }; await reload(); }}>{folderPath(f.id)}</MenuItem>
      {/each}
    {/if}
    <div class="ow-menu-sep"></div>
    <MenuItem icon={icons.mdiDeleteOutline} danger disabled={!selected.length} onclick={removeSelected}>{t('pic_remove')}</MenuItem>
  </Menu>
  {/key}
{/if}

<style>
  .lib-toolbar {
    display: flex;
    align-items: center;
    gap: var(--sp-1);
    padding: var(--sp-1) var(--sp-2);
    border-bottom: 1px solid var(--line);
  }
  .tb-sep {
    width: 1px;
    height: 16px;
    background: var(--line-strong);
    margin: 0 var(--sp-1);
  }
  .icon-btn {
    background: transparent;
    border: 1px solid transparent;
    border-radius: var(--r-sm);
    width: 32px;
    height: 32px;
    color: var(--text-2);
    display: inline-flex;
    align-items: center;
    justify-content: center;
    padding: 0;
    flex-shrink: 0;
  }
  .icon-btn:hover:not(:disabled) {
    background: var(--bg);
    border-color: var(--line-strong);
    color: var(--text-1);
  }
  .icon-btn:disabled {
    opacity: 0.35;
    cursor: not-allowed;
  }
  .lib-search {
    padding: var(--sp-1) var(--sp-2);
  }
  .lib-input {
    width: 100%;
    background: var(--bg);
    border: 1px solid var(--line-strong);
    border-radius: var(--r-sm);
    padding: var(--sp-2) var(--sp-2);
    font-size: var(--text-md);
    outline: none;
  }
  .lib-input:focus {
    border-color: var(--accent);
  }
  .lib-list {
    flex: 1;
    overflow-y: auto;
    padding: var(--sp-1) 0;
    outline: none;
    min-height: 60px;
  }
  .lib-list.drop-root {
    box-shadow: inset 0 0 0 2px var(--accent);
  }
  .lib-row {
    width: 100%;
    display: flex;
    align-items: center;
    gap: var(--sp-2);
    background: transparent;
    border: none;
    border-bottom: 1px solid var(--line);
    padding: var(--sp-1) var(--sp-3);
    text-align: left;
    font-size: var(--text-md);
    color: var(--text-1);
    white-space: nowrap;
    overflow: hidden;
    min-height: 32px;
  }
  .lib-row:where(:nth-of-type(even)) {
    background: var(--row-alt);
  }
  .lib-row:hover {
    background: var(--hover);
  }
  .lib-row.selected {
    background: var(--accent-tint);
    box-shadow: inset 0 0 0 1px var(--accent);
  }
  .lib-row.drop-into {
    box-shadow: inset 0 0 0 2px var(--accent);
  }
  .lib-row.missing {
    opacity: 0.5;
  }
  .folder-row {
    color: var(--text-1);
  }
  .caret {
    width: 12px;
    color: var(--text-2);
    flex-shrink: 0;
  }
  .thumb {
    width: 48px;
    height: 28px;
    flex-shrink: 0;
    background: #000;
    border-radius: var(--r-sm);
    display: inline-flex;
    align-items: center;
    justify-content: center;
    overflow: hidden;
    color: var(--text-2);
  }
  .thumb img {
    width: 100%;
    height: 100%;
    object-fit: contain;
  }
  .name {
    flex: 1;
    overflow: hidden;
    text-overflow: ellipsis;
  }
  .muted {
    color: var(--text-2);
    font-weight: 400;
  }
  .count {
    font-size: var(--text-xs);
    color: var(--text-2);
    background: var(--hover);
    border-radius: var(--r-md);
    padding: 0 var(--sp-2);
  }
  .lib-row.selected .count {
    color: var(--text-1);
  }
  .empty {
    padding: var(--sp-3);
    color: var(--text-2);
    font-size: var(--text-md);
    line-height: var(--lh-md);
  }
  .lib-status {
    padding: var(--sp-1) var(--sp-3);
    font-size: var(--text-xs);
    color: var(--text-2);
    border-top: 1px solid var(--line);
  }
</style>
