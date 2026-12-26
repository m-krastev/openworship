<script>
  // The right-click menu (OpenLP style), for whatever was clicked.
  import { api } from '../../lib/api.js';
  import { slideRefFor } from '../../lib/layoutItems.js';
  import { isAudioFile, soundOnly } from '../../lib/player.js';
  import { delayLabel } from '../../lib/console/serviceList.svelte.js';
  import { useConsole } from '../../lib/console/console.svelte.js';
  import Menu from '../../lib/ui/Menu.svelte';
  import MenuItem from '../../lib/ui/MenuItem.svelte';
  import SubMenu from '../../lib/ui/SubMenu.svelte';

  const { t, server, songs, bibles, custom, webPages, themes, serviceList, dialogs, editors } = useConsole();
</script>

{#if dialogs.ctxMenu}
  {#key dialogs.ctxMenu}
  <Menu class="ctx-menu" at={dialogs.ctxMenu} focusFirst={dialogs.ctxMenu.byKey} onClose={() => (dialogs.ctxMenu = null)}>
    {#if dialogs.ctxMenu.kind === 'song'}
      <MenuItem onclick={() => { const s = dialogs.ctxMenu.target; dialogs.ctxMenu = null; songs.open(s.id, false); }}>{t('preview')}</MenuItem>
      <MenuItem onclick={() => { const s = dialogs.ctxMenu.target; dialogs.ctxMenu = null; songs.open(s.id, true); }}>{t('send_live')}</MenuItem>
      <MenuItem onclick={() => { const s = dialogs.ctxMenu.target; dialogs.ctxMenu = null; songs.addToService(s.id); }}>{t('add_to_service')}</MenuItem>
      <MenuItem onclick={() => { const s = dialogs.ctxMenu.target; dialogs.ctxMenu = null; songs.toggleFavourite(s); }}>{songs.favourites.has(dialogs.ctxMenu.target.id) ? t('fav_remove') : t('fav_add')}</MenuItem>
      <div class="ow-menu-sep"></div>
      <MenuItem onclick={() => { const s = dialogs.ctxMenu.target; dialogs.ctxMenu = null; dialogs.openSongEditor(s.id); }}>{t('edit_song')}…</MenuItem>
      <MenuItem onclick={() => { dialogs.ctxMenu = null; dialogs.openSongEditor(null); }}>{t('new_song')}…</MenuItem>
      <div class="ow-menu-sep"></div>
      <MenuItem onclick={() => { const s = dialogs.ctxMenu.target; dialogs.ctxMenu = null; dialogs.chordSheetSongId = s.id; }}>{t('print_chord_sheet')}</MenuItem>
      <SubMenu label={t('menu_export')}>
        <MenuItem href={api.songExportUrl(dialogs.ctxMenu.target.id, 'openlyrics')} download onclick={() => (dialogs.ctxMenu = null)}>{t('export_openlyrics')}</MenuItem>
        <MenuItem href={api.songExportUrl(dialogs.ctxMenu.target.id, 'chordpro')} download onclick={() => (dialogs.ctxMenu = null)}>{t('export_chordpro')}</MenuItem>
      </SubMenu>
      <div class="ow-menu-sep"></div>
      <MenuItem danger class="danger-item" onclick={() => { const s = dialogs.ctxMenu.target; dialogs.ctxMenu = null; songs.remove(s); }}>{t('delete_song')}</MenuItem>
    {:else if dialogs.ctxMenu.kind === 'service'}
      <MenuItem onclick={() => { const { idx } = dialogs.ctxMenu.target; dialogs.ctxMenu = null; api.serviceSelect(idx, false); }}>{t('preview')}</MenuItem>
      <MenuItem onclick={() => { const { idx } = dialogs.ctxMenu.target; dialogs.ctxMenu = null; api.serviceSelect(idx, true); }}>{t('send_live')}</MenuItem>
      <div class="ow-menu-sep"></div>
      <MenuItem onclick={() => { const { item, idx } = dialogs.ctxMenu.target; dialogs.ctxMenu = null; editors.note = { index: idx, title: item.title, notes: item.notes || '' }; }}>{t('edit_note')}</MenuItem>
      <MenuItem onclick={() => { const { item, idx } = dialogs.ctxMenu.target; dialogs.ctxMenu = null; dialogs.itemTheme = { idx, title: item.title, theme: item.theme_name || '' }; }}>{t('change_item_theme')}…</MenuItem>
      {#if dialogs.ctxMenu.target.item.kind === 'song' && dialogs.ctxMenu.target.item.source_id}
        <MenuItem onclick={() => { const { item } = dialogs.ctxMenu.target; dialogs.ctxMenu = null; dialogs.openSongEditor(item.source_id); }}>{t('edit_song')}…</MenuItem>
      {:else if dialogs.ctxMenu.target.item.kind === 'custom' && dialogs.ctxMenu.target.item.source_id}
        <MenuItem onclick={() => { const { item } = dialogs.ctxMenu.target; dialogs.ctxMenu = null; custom.edit(item.source_id); }}>{t('edit_custom')}…</MenuItem>
      {:else if dialogs.ctxMenu.target.item.kind === 'web'}
        <MenuItem onclick={() => { const { item } = dialogs.ctxMenu.target; dialogs.ctxMenu = null; webPages.edit(item); }}>{t('web_edit')}…</MenuItem>
      {/if}
      <MenuItem onclick={() => { const { item } = dialogs.ctxMenu.target; dialogs.ctxMenu = null; serviceList.toggleExpand(item); }}>{serviceList.expanded[dialogs.ctxMenu.target.item.id] ? t('collapse') : t('expand')}</MenuItem>
      <div class="ow-menu-sep"></div>
      {#if dialogs.ctxMenu.target.item.kind === 'media'}
        <MenuItem checked={soundOnly(dialogs.ctxMenu.target.item)} disabled={isAudioFile(dialogs.ctxMenu.target.item.media_path)} onclick={() => { const { item, idx } = dialogs.ctxMenu.target; dialogs.ctxMenu = null; api.servicePlay(idx, { ...item.play, audio_only: !item.play?.audio_only }); }}>{t('media_audio_only')}</MenuItem>
        <MenuItem checked={!!dialogs.ctxMenu.target.item.play?.loop} onclick={() => { const { item, idx } = dialogs.ctxMenu.target; dialogs.ctxMenu = null; api.servicePlay(idx, { ...item.play, loop: !item.play?.loop }); }}>{t('media_loop')}</MenuItem>
        <div class="ow-menu-sep"></div>
      {:else}
      <!-- OpenLP's "Auto play slides" submenu, flattened -->
      <MenuItem checked={dialogs.ctxMenu.target.item.auto_play?.mode === 'loop'} onclick={() => { const { item, idx } = dialogs.ctxMenu.target; dialogs.ctxMenu = null; serviceList.setAutoPlay(idx, item, 'loop'); }}>{t('auto_play_loop')}</MenuItem>
      <MenuItem checked={dialogs.ctxMenu.target.item.auto_play?.mode === 'once'} onclick={() => { const { item, idx } = dialogs.ctxMenu.target; dialogs.ctxMenu = null; serviceList.setAutoPlay(idx, item, 'once'); }}>{t('auto_play_once')}</MenuItem>
      <MenuItem onclick={() => { const { item, idx } = dialogs.ctxMenu.target; dialogs.ctxMenu = null; serviceList.setAutoPlayDelay(idx, item); }}>{t('auto_play_delay')}{delayLabel(dialogs.ctxMenu.target.item)}…</MenuItem>
      {/if}
      <MenuItem disabled={dialogs.ctxMenu.target.idx <= 0} onclick={() => { const { idx } = dialogs.ctxMenu.target; dialogs.ctxMenu = null; api.serviceMove(idx, idx - 1); serviceList.selected = idx - 1; }}>{t('move_up')}</MenuItem>
      <MenuItem disabled={dialogs.ctxMenu.target.idx >= server.service.length - 1} onclick={() => { const { idx } = dialogs.ctxMenu.target; dialogs.ctxMenu = null; api.serviceMove(idx, idx + 1); serviceList.selected = idx + 1; }}>{t('move_down')}</MenuItem>
      <div class="ow-menu-sep"></div>
      <MenuItem danger class="danger-item" onclick={() => { const { idx } = dialogs.ctxMenu.target; dialogs.ctxMenu = null; serviceList.remove(idx); }}>{t('remove_from_service')}</MenuItem>
    {:else if dialogs.ctxMenu.kind === 'bible_verse'}
      <MenuItem onclick={() => { const { idx } = dialogs.ctxMenu.target; dialogs.ctxMenu = null; bibles.send('preview', idx); }}>{t('preview')}</MenuItem>
      <MenuItem onclick={() => { const { idx } = dialogs.ctxMenu.target; dialogs.ctxMenu = null; bibles.send('live', idx); }}>{t('send_live')}</MenuItem>
      <MenuItem onclick={() => { const { idx } = dialogs.ctxMenu.target; dialogs.ctxMenu = null; bibles.send('service', idx); }}>{t('add_to_service')}</MenuItem>
      <div class="ow-menu-sep"></div>
      <MenuItem onclick={() => { dialogs.ctxMenu = null; bibles.picked = bibles.results.map((_, i) => i); }}>{t('select_all')} ({bibles.results.length})</MenuItem>
    {:else if dialogs.ctxMenu.kind === 'custom'}
      <MenuItem onclick={() => { const c = dialogs.ctxMenu.target; dialogs.ctxMenu = null; custom.open(c.id, false); }}>{t('preview')}</MenuItem>
      <MenuItem onclick={() => { const c = dialogs.ctxMenu.target; dialogs.ctxMenu = null; custom.open(c.id, true); }}>{t('send_live')}</MenuItem>
      <MenuItem onclick={() => { const c = dialogs.ctxMenu.target; dialogs.ctxMenu = null; custom.addToService(c.id); }}>{t('add_to_service')}</MenuItem>
      <div class="ow-menu-sep"></div>
      <MenuItem onclick={() => { const c = dialogs.ctxMenu.target; dialogs.ctxMenu = null; custom.edit(c.id); }}>{t('edit_custom')}…</MenuItem>
      <MenuItem danger class="danger-item" onclick={() => { const c = dialogs.ctxMenu.target; dialogs.ctxMenu = null; custom.remove(c); }}>{t('delete_custom')}</MenuItem>
    {:else if dialogs.ctxMenu.kind === 'slide'}
      {@const tg = dialogs.ctxMenu.target}
      {@const sl = tg.item.slides?.[tg.idx]}
      <!-- Quick edit: a song's slide in the Preview or in the Show grid (a service item). Saving
           updates that song wherever it is (Preview, Live, service), as from the Preview. -->
      {#if (tg.where === 'preview' || tg.where === 'service') && tg.item.kind === 'song' && tg.item.source_id && sl?.openlp_key}
        <MenuItem onclick={() => { const { item } = tg; const slide = sl; dialogs.ctxMenu = null; editors.openQuickEdit(item, slide); }}>{t('quick_edit_slide')}…</MenuItem>
      {/if}
      <MenuItem
        disabled={!slideRefFor(tg.item, tg.idx)}
        title={slideRefFor(tg.item, tg.idx) ? '' : t('le_slide_no_items')}
        onclick={() => { const { item, idx, theme } = tg; dialogs.ctxMenu = null; dialogs.layoutEditor = { mode: 'slide', item, index: idx, theme }; }}
      >{t('le_edit_layout')}</MenuItem>
      <MenuItem onclick={() => { const target = dialogs.ctxMenu.target; dialogs.ctxMenu = null; editors.openSlideNote(target); }}>{t('team_note_menu')}</MenuItem>
    {:else if dialogs.ctxMenu.kind === 'theme'}
      <MenuItem onclick={() => { const th = dialogs.ctxMenu.target; dialogs.ctxMenu = null; api.setDefaultTheme(th.name); }}>{t('set_default_theme')}</MenuItem>
      <MenuItem onclick={() => { const th = dialogs.ctxMenu.target; dialogs.ctxMenu = null; api.applyItemTheme('preview', th.name); }}>{t('apply_preview')}</MenuItem>
      <MenuItem onclick={() => { const th = dialogs.ctxMenu.target; dialogs.ctxMenu = null; api.applyItemTheme('live', th.name); }}>{t('apply_live')}</MenuItem>
      <div class="ow-menu-sep"></div>
      <MenuItem onclick={() => { const th = dialogs.ctxMenu.target; dialogs.ctxMenu = null; themes.openEditor(th.name); }}>{t('edit_theme')}…</MenuItem>
      <MenuItem onclick={() => { const th = dialogs.ctxMenu.target; dialogs.ctxMenu = null; themes.duplicate(th.name); }}>{t('duplicate_theme')}…</MenuItem>
      <MenuItem onclick={() => { dialogs.ctxMenu = null; themes.openEditor(null); }}>{t('new_theme')}…</MenuItem>
      <MenuItem danger class="danger-item" disabled={dialogs.ctxMenu.target.name === server.defaultTheme} onclick={() => { const th = dialogs.ctxMenu.target; dialogs.ctxMenu = null; themes.remove(th.name); }}>{t('delete_theme')}…</MenuItem>
      <div class="ow-menu-sep"></div>
      <MenuItem onclick={() => { const th = dialogs.ctxMenu.target; dialogs.ctxMenu = null; themes.exportSelected(th.name); }}>{t('export_theme')}{themes.multi.length > 1 && themes.multi.includes(dialogs.ctxMenu.target.name) ? ` (${themes.multi.length})` : ''}</MenuItem>
      <MenuItem onclick={() => { dialogs.ctxMenu = null; themes.importFiles(); }}>{t('import_theme')}</MenuItem>
    {/if}
  </Menu>
  {/key}
{/if}

<style>
  @import './console.css';
</style>
