<script>
  // The right-click menu (OpenLP style), for whatever was clicked.
  import { api } from '../../lib/api.js';
  import { slideRefFor } from '../../lib/layoutItems.js';
  import * as icons from '../../lib/icons.js';
  import { isAudioFile, soundOnly } from '../../lib/player.js';
  import { canHaveWords } from '../../lib/console/editors.svelte.js';
  import { delayLabel } from '../../lib/console/serviceList.svelte.js';
  import { useConsole } from '../../lib/console/console.svelte.js';
  import Menu from '../../lib/ui/Menu.svelte';
  import MenuItem from '../../lib/ui/MenuItem.svelte';
  import SubMenu from '../../lib/ui/SubMenu.svelte';

  const { t, server, songs, bibles, custom, webPages, themes, serviceList, dialogs, editors } = useConsole();

  /** The service item the menu is about, as it is now: a phone may move or change it meanwhile. */
  const row = $derived(dialogs.ctxMenu?.kind === 'service' ? (server.service.find((i) => i.id === dialogs.ctxMenu.target.id) ?? null) : null);
  function withRow(act) {
    const item = row;
    dialogs.ctxMenu = null;
    if (item) act(item);
  }
  // It is gone, and the menu with it.
  $effect(() => {
    if (dialogs.ctxMenu?.kind === 'service' && !row) dialogs.ctxMenu = null;
  });
</script>

{#if dialogs.ctxMenu}
  {#key dialogs.ctxMenu}
  <Menu class="ctx-menu" at={dialogs.ctxMenu} focusFirst={dialogs.ctxMenu.byKey} onClose={() => (dialogs.ctxMenu = null)}>
    {#if dialogs.ctxMenu.kind === 'song'}
      <MenuItem icon={icons.mdiEyeOutline} onclick={() => { const s = dialogs.ctxMenu.target; dialogs.ctxMenu = null; songs.open(s.id, false); }}>{t('preview')}</MenuItem>
      <MenuItem icon={icons.mdiMonitor} onclick={() => { const s = dialogs.ctxMenu.target; dialogs.ctxMenu = null; songs.open(s.id, true); }}>{t('send_live')}</MenuItem>
      <MenuItem icon={icons.mdiPlaylistPlay} onclick={() => { const s = dialogs.ctxMenu.target; dialogs.ctxMenu = null; songs.addToService(s.id); }}>{t('add_to_service')}</MenuItem>
      <MenuItem icon={songs.favourites.has(dialogs.ctxMenu.target.id) ? icons.mdiStar : icons.mdiStarOutline} onclick={() => { const s = dialogs.ctxMenu.target; dialogs.ctxMenu = null; songs.toggleFavourite(s); }}>{songs.favourites.has(dialogs.ctxMenu.target.id) ? t('fav_remove') : t('fav_add')}</MenuItem>
      <div class="ow-menu-sep"></div>
      <MenuItem icon={icons.mdiPencilOutline} onclick={() => { const s = dialogs.ctxMenu.target; dialogs.ctxMenu = null; dialogs.openSongEditor(s.id); }}>{t('edit_song')}…</MenuItem>
      <MenuItem icon={icons.mdiPlusCircleOutline} onclick={() => { dialogs.ctxMenu = null; dialogs.openSongEditor(null); }}>{t('new_song')}…</MenuItem>
      <div class="ow-menu-sep"></div>
      <MenuItem icon={icons.mdiPrinterOutline} onclick={() => { const s = dialogs.ctxMenu.target; dialogs.ctxMenu = null; dialogs.chordSheetSongId = s.id; }}>{t('print_chord_sheet')}</MenuItem>
      <MenuItem icon={icons.mdiPresentation} onclick={async () => { const s = dialogs.ctxMenu.target; dialogs.ctxMenu = null; dialogs.openPrint(await api.getSong(s.id)); }}>{t('print_slides')}</MenuItem>
      <SubMenu icon={icons.mdiExport} label={t('menu_export')}>
        <MenuItem href={api.songExportUrl(dialogs.ctxMenu.target.id, 'openlyrics')} download onclick={() => (dialogs.ctxMenu = null)}>{t('export_openlyrics')}</MenuItem>
        <MenuItem href={api.songExportUrl(dialogs.ctxMenu.target.id, 'chordpro')} download onclick={() => (dialogs.ctxMenu = null)}>{t('export_chordpro')}</MenuItem>
      </SubMenu>
      <div class="ow-menu-sep"></div>
      <MenuItem icon={icons.mdiDeleteOutline} danger class="danger-item" onclick={() => { const s = dialogs.ctxMenu.target; dialogs.ctxMenu = null; songs.remove(s); }}>{t('delete_song')}</MenuItem>
    {:else if row}
      <MenuItem icon={icons.mdiEyeOutline} onclick={() => withRow((i) => api.serviceSelect(i.id, false))}>{t('preview')}</MenuItem>
      <MenuItem icon={icons.mdiMonitor} onclick={() => withRow((i) => api.serviceSelect(i.id, true))}>{t('send_live')}</MenuItem>
      <div class="ow-menu-sep"></div>
      <MenuItem icon={icons.mdiNoteTextOutline} onclick={() => withRow(editors.openNote)}>{t('edit_note')}</MenuItem>
      <MenuItem icon={icons.mdiPaletteOutline} onclick={() => withRow((i) => (dialogs.itemTheme = { id: i.id, title: i.title, theme: i.theme_name || '' }))}>{t('change_item_theme')}…</MenuItem>
      {#if canHaveWords(row)}
        <MenuItem icon={icons.mdiPencilOutline} onclick={() => withRow((i) => editors.openWords(i))}>{t('words_edit')}…</MenuItem>
        {#if row.own_words && row.source_id}
          <MenuItem icon={icons.mdiBackupRestore} onclick={() => withRow(editors.libraryWords)}>{t('words_library')}</MenuItem>
        {/if}
      {:else if row.kind === 'web'}
        <MenuItem icon={icons.mdiPencilOutline} onclick={() => withRow(webPages.edit)}>{t('web_edit')}…</MenuItem>
      {/if}
      {#if row.kind !== 'media' && row.kind !== 'web'}
        <MenuItem icon={icons.mdiPresentation} onclick={() => withRow((i) => dialogs.openPrint(i))}>{t('print_slides')}</MenuItem>
      {/if}
      <MenuItem icon={serviceList.expanded[row.id] ? icons.mdiUnfoldLessHorizontal : icons.mdiUnfoldMoreHorizontal} onclick={() => withRow((i) => serviceList.toggleExpand(i))}>{serviceList.expanded[row.id] ? t('collapse') : t('expand')}</MenuItem>
      <div class="ow-menu-sep"></div>
      {#if row.kind === 'media'}
        <MenuItem icon={icons.mdiMusicNote} checked={soundOnly(row)} disabled={isAudioFile(row.media_path)} onclick={() => withRow((i) => api.servicePlay(i.id, { ...i.play, audio_only: !i.play?.audio_only }))}>{t('media_audio_only')}</MenuItem>
        <MenuItem icon={icons.mdiRepeat} checked={!!row.play?.loop} onclick={() => withRow((i) => api.servicePlay(i.id, { ...i.play, loop: !i.play?.loop }))}>{t('media_loop')}</MenuItem>
        <div class="ow-menu-sep"></div>
      {:else}
      <!-- OpenLP's "Auto play slides" submenu -->
      <SubMenu icon={icons.mdiMotionPlayOutline} label={t('auto_play')}>
        <MenuItem checked={row.auto_play?.mode === 'loop'} onclick={() => withRow((i) => serviceList.setAutoPlay(i, 'loop'))}>{t('auto_play_loop')}</MenuItem>
        <MenuItem checked={row.auto_play?.mode === 'once'} onclick={() => withRow((i) => serviceList.setAutoPlay(i, 'once'))}>{t('auto_play_once')}</MenuItem>
        <MenuItem onclick={() => withRow(serviceList.setAutoPlayDelay)}>{t('auto_play_delay')}{delayLabel(row)}…</MenuItem>
      </SubMenu>
      <div class="ow-menu-sep"></div>
      {/if}
      <MenuItem icon={icons.mdiArrowUp} disabled={row === server.service[0]} onclick={() => withRow((i) => serviceList.move(i.id, -1))}>{t('move_up')}</MenuItem>
      <MenuItem icon={icons.mdiArrowDown} disabled={row === server.service.at(-1)} onclick={() => withRow((i) => serviceList.move(i.id, 1))}>{t('move_down')}</MenuItem>
      <div class="ow-menu-sep"></div>
      <MenuItem icon={icons.mdiDeleteOutline} danger class="danger-item" onclick={() => withRow((i) => serviceList.remove(i.id))}>{t('remove_from_service')}</MenuItem>
    {:else if dialogs.ctxMenu.kind === 'bible_verse'}
      <MenuItem icon={icons.mdiEyeOutline} onclick={() => { const { idx } = dialogs.ctxMenu.target; dialogs.ctxMenu = null; bibles.send('preview', idx); }}>{t('preview')}</MenuItem>
      <MenuItem icon={icons.mdiMonitor} onclick={() => { const { idx } = dialogs.ctxMenu.target; dialogs.ctxMenu = null; bibles.send('live', idx); }}>{t('send_live')}</MenuItem>
      <MenuItem icon={icons.mdiPlaylistPlay} onclick={() => { const { idx } = dialogs.ctxMenu.target; dialogs.ctxMenu = null; bibles.send('service', idx); }}>{t('add_to_service')}</MenuItem>
      <div class="ow-menu-sep"></div>
      <MenuItem icon={icons.mdiSelectAll} onclick={() => { dialogs.ctxMenu = null; bibles.picked = bibles.results.map((_, i) => i); }}>{t('select_all')} ({bibles.results.length})</MenuItem>
    {:else if dialogs.ctxMenu.kind === 'custom'}
      <MenuItem icon={icons.mdiEyeOutline} onclick={() => { const c = dialogs.ctxMenu.target; dialogs.ctxMenu = null; custom.open(c.id, false); }}>{t('preview')}</MenuItem>
      <MenuItem icon={icons.mdiMonitor} onclick={() => { const c = dialogs.ctxMenu.target; dialogs.ctxMenu = null; custom.open(c.id, true); }}>{t('send_live')}</MenuItem>
      <MenuItem icon={icons.mdiPlaylistPlay} onclick={() => { const c = dialogs.ctxMenu.target; dialogs.ctxMenu = null; custom.addToService(c.id); }}>{t('add_to_service')}</MenuItem>
      <div class="ow-menu-sep"></div>
      <MenuItem icon={icons.mdiPencilOutline} onclick={() => { const c = dialogs.ctxMenu.target; dialogs.ctxMenu = null; custom.edit(c.id); }}>{t('edit_custom')}…</MenuItem>
      <MenuItem icon={icons.mdiPresentation} onclick={async () => { const c = dialogs.ctxMenu.target; dialogs.ctxMenu = null; dialogs.openPrint(await api.getCustom(c.id)); }}>{t('print_slides')}</MenuItem>
      <MenuItem icon={icons.mdiDeleteOutline} danger class="danger-item" onclick={() => { const c = dialogs.ctxMenu.target; dialogs.ctxMenu = null; custom.remove(c); }}>{t('delete_custom')}</MenuItem>
    {:else if dialogs.ctxMenu.kind === 'slide'}
      {@const tg = dialogs.ctxMenu.target}
      {#if canHaveWords(tg.item)}
        <MenuItem icon={icons.mdiPencilOutline} onclick={() => { const { item, idx } = tg; dialogs.ctxMenu = null; editors.openWords(item, idx); }}>{t('words_edit_slide')}…</MenuItem>
      {/if}
      <MenuItem
        icon={icons.mdiViewDashboardEditOutline}
        disabled={!slideRefFor(tg.item, tg.idx)}
        title={slideRefFor(tg.item, tg.idx) ? '' : t('le_slide_no_items')}
        onclick={() => { const { item, idx, theme } = tg; dialogs.ctxMenu = null; dialogs.layoutEditor = { mode: 'slide', item, index: idx, theme }; }}
      >{t('le_edit_layout')}</MenuItem>
      <MenuItem icon={icons.mdiNoteTextOutline} onclick={() => { const target = dialogs.ctxMenu.target; dialogs.ctxMenu = null; editors.openSlideNote(target); }}>{t('team_note_menu')}</MenuItem>
    {:else if dialogs.ctxMenu.kind === 'theme'}
      <MenuItem icon={icons.mdiCheckCircleOutline} onclick={() => { const th = dialogs.ctxMenu.target; dialogs.ctxMenu = null; api.setDefaultTheme(th.name); }}>{t('set_default_theme')}</MenuItem>
      <MenuItem icon={icons.mdiEyeOutline} onclick={() => { const th = dialogs.ctxMenu.target; dialogs.ctxMenu = null; api.applyItemTheme('preview', th.name); }}>{t('apply_preview')}</MenuItem>
      <MenuItem icon={icons.mdiMonitor} onclick={() => { const th = dialogs.ctxMenu.target; dialogs.ctxMenu = null; api.applyItemTheme('live', th.name); }}>{t('apply_live')}</MenuItem>
      <div class="ow-menu-sep"></div>
      <MenuItem icon={icons.mdiPencilOutline} onclick={() => { const th = dialogs.ctxMenu.target; dialogs.ctxMenu = null; themes.openEditor(th.name); }}>{t('edit_theme')}…</MenuItem>
      <MenuItem icon={icons.mdiContentCopy} onclick={() => { const th = dialogs.ctxMenu.target; dialogs.ctxMenu = null; themes.duplicate(th.name); }}>{t('duplicate_theme')}…</MenuItem>
      <MenuItem icon={icons.mdiPlusCircleOutline} onclick={() => { dialogs.ctxMenu = null; themes.openEditor(null); }}>{t('new_theme')}…</MenuItem>
      <MenuItem icon={icons.mdiDeleteOutline} danger class="danger-item" disabled={dialogs.ctxMenu.target.name === server.defaultTheme} onclick={() => { const th = dialogs.ctxMenu.target; dialogs.ctxMenu = null; themes.remove(th.name); }}>{t('delete_theme')}…</MenuItem>
      <div class="ow-menu-sep"></div>
      <MenuItem icon={icons.mdiExport} onclick={() => { const th = dialogs.ctxMenu.target; dialogs.ctxMenu = null; themes.exportSelected(th.name); }}>{t('export_theme')}{themes.multi.length > 1 && themes.multi.includes(dialogs.ctxMenu.target.name) ? ` (${themes.multi.length})` : ''}</MenuItem>
      <MenuItem icon={icons.mdiImport} onclick={() => { dialogs.ctxMenu = null; themes.importFiles(); }}>{t('import_theme')}</MenuItem>
    {/if}
  </Menu>
  {/key}
{/if}

<style>
  @import './console.css';
</style>
