<script>
  // Classic OpenLP menu bar: File | View | Tools | Settings | Help
  import { api } from '../../lib/api.js';
  import { recentServiceDir, recentServiceLabel } from '../../lib/macros.js';
  import { isLocalConsole } from '../../lib/screens.js';
  import { connected } from '../../lib/ws.js';
  import { SONG_LIST_LIMIT } from '../../lib/console/songs.svelte.js';
  import { useConsole } from '../../lib/console/console.svelte.js';
  import Chip from '../../lib/ui/Chip.svelte';
  import Menu from '../../lib/ui/Menu.svelte';
  import MenuItem from '../../lib/ui/MenuItem.svelte';
  import SubMenu from '../../lib/ui/SubMenu.svelte';
  import UpdateNotice from './UpdateNotice.svelte';

  const { t, layout, show, songs, serviceFile, server, templates, dialogs, search, alerts, display, pco, keys } = useConsole();

  // File > Recent Services: asked for when the menu opens. Phones and screens never get the list,
  // it names folders on this computer.
  let recentServices = $state([]);
  $effect(() => {
    if (dialogs.openMenu === 'file' && isLocalConsole) {
      templates.load();
      api.recentServices().then((list) => (recentServices = list), () => (recentServices = []));
    }
  });
</script>

<header class="menubar" data-connected={$connected}>
  <div class="menu-left">
    <div class="menu-item">
      <button class="menu-trigger" class:open={dialogs.openMenu === 'file'} aria-haspopup="menu" aria-expanded={dialogs.openMenu === 'file'} onclick={(e) => dialogs.toggleMenu(e, 'file')}>{t('menu_file')}</button>
      {#if dialogs.openMenu === 'file'}
        <Menu class="dropdown" anchor={dialogs.menuAnchor} gap={2} onClose={() => (dialogs.openMenu = null)}>
          <MenuItem onclick={serviceFile.startNew}>{t('new_service')}</MenuItem>
          {#if isLocalConsole}
            <SubMenu label={t('tpl_new')}>
              <div class="template-list">
                {#each templates.list as { name } (name)}
                  <MenuItem title={name} onclick={() => templates.start(name)}>{name}</MenuItem>
                {:else}
                  <MenuItem disabled>{t('tpl_none')}</MenuItem>
                {/each}
              </div>
              {#if templates.list.length}
                <div class="ow-menu-sep"></div>
                <MenuItem onclick={templates.openManage}>{t('tpl_manage')}</MenuItem>
              {/if}
            </SubMenu>
          {/if}
          <MenuItem keycap={keys.of('open_service')} onclick={serviceFile.open}>{t('open_service')}</MenuItem>
          {#if isLocalConsole}
            <SubMenu label={t('recent_services')}>
              {#if recentServices.length === 0}
                <MenuItem disabled>{t('recent_services_empty')}</MenuItem>
              {:else}
                {#each recentServices as rec (rec.path)}
                  <MenuItem title={rec.path} onclick={() => serviceFile.openRecent(rec.path)}>
                    {recentServiceLabel(rec)}{#if recentServiceDir(rec.path)}&nbsp;<span style="opacity:.55;font-size:.85em">({recentServiceDir(rec.path)})</span>{/if}
                  </MenuItem>
                {/each}
                <div class="ow-menu-sep"></div>
                <MenuItem onclick={serviceFile.clearRecent}>{t('recent_services_clear')}</MenuItem>
              {/if}
            </SubMenu>
          {/if}
          <MenuItem keycap={keys.of('save_service')} onclick={serviceFile.save}>{t('save_service')}</MenuItem>
          {#if isLocalConsole}
            <MenuItem disabled={server.service.length === 0} onclick={templates.openSave}>{t('tpl_save')}</MenuItem>
          {/if}
          <div class="ow-menu-sep"></div>
          <SubMenu label={t('menu_import')}>
            <MenuItem onclick={() => { dialogs.openMenu = null; dialogs.songImportOpen = true; }}>{t('import_songs_menu')}</MenuItem>
            <MenuItem onclick={() => { dialogs.openMenu = null; dialogs.bibleImportOpen = true; }}>{t('import_bible_menu')}</MenuItem>
            <MenuItem onclick={pco.browse}>{t('import_pco_menu')}</MenuItem>
          </SubMenu>
          <MenuItem onclick={() => { dialogs.openMenu = null; dialogs.songExportOpen = true; }}>{t('export_songs')}</MenuItem>
          <div class="ow-menu-sep"></div>
          <MenuItem keycap={keys.of('print_service')} onclick={() => dialogs.openPrint()}>{t('print_service')}</MenuItem>
          {#if isLocalConsole}
            <div class="ow-menu-sep"></div>
            <MenuItem onclick={dialogs.quitApp}>{t('quit_app')}</MenuItem>
          {/if}
        </Menu>
      {/if}
    </div>

    <div class="menu-item">
      <button class="menu-trigger" class:open={dialogs.openMenu === 'view'} aria-haspopup="menu" aria-expanded={dialogs.openMenu === 'view'} onclick={(e) => dialogs.toggleMenu(e, 'view')}>{t('menu_view')}</button>
      {#if dialogs.openMenu === 'view'}
        <Menu class="dropdown" anchor={dialogs.menuAnchor} gap={2} onClose={() => (dialogs.openMenu = null)}>
          <div class="ow-menu-label">{t('view_layout')}</div>
          <MenuItem radio checked={layout.mode === 'classic'} class="layout-classic" onclick={() => layout.set('classic')}>{t('layout_classic')}</MenuItem>
          <MenuItem radio checked={layout.mode === 'show'} class="layout-show" onclick={() => layout.set('show')}>{t('layout_show')}</MenuItem>
          <div class="ow-menu-sep"></div>
          {#if layout.mode === 'show'}
          <MenuItem checked={show.textCards} onclick={show.toggleTextCards}>{t('view_text_cards')}</MenuItem>
          <div class="ow-menu-sep"></div>
          {/if}
          {#if layout.mode === 'classic'}
          <MenuItem checked={layout.showLibrary} onclick={() => layout.toggle('show_library')}>{t('view_library')}</MenuItem>
          <MenuItem checked={layout.showPreview} onclick={() => layout.toggle('show_preview')}>{t('view_preview')}</MenuItem>
          <MenuItem checked={layout.showLive} onclick={() => layout.toggle('show_live')}>{t('view_live')}</MenuItem>
          <MenuItem checked={layout.showService} onclick={() => layout.toggle('show_service')}>{t('view_service')}</MenuItem>
          <div class="ow-menu-sep"></div>
          {/if}
          <MenuItem onclick={() => { dialogs.openMenu = null; display.openPicker(); }}>{t('show_display_on')}…</MenuItem>
        </Menu>
      {/if}
    </div>

    <div class="menu-item">
      <button class="menu-trigger" class:open={dialogs.openMenu === 'tools'} aria-haspopup="menu" aria-expanded={dialogs.openMenu === 'tools'} onclick={(e) => dialogs.toggleMenu(e, 'tools')}>{t('menu_tools')}</button>
      {#if dialogs.openMenu === 'tools'}
        <Menu class="dropdown" anchor={dialogs.menuAnchor} gap={2} onClose={() => (dialogs.openMenu = null)}>
          <MenuItem keycap={keys.of('quick_search')} onclick={() => { dialogs.openMenu = null; search.open = true; search.songs = songs.list.slice(0, 8); setTimeout(() => search.inputEl?.focus(), 20); }}>{t('quick_search')}</MenuItem>
          <MenuItem keycap={keys.of('alerts')} onclick={() => { dialogs.openMenu = null; alerts.show(); }}>{t('alerts')}…</MenuItem>
          <MenuItem onclick={() => { dialogs.openMenu = null; dialogs.stageOpen = true; }}>{t('stage_timers_macros')}</MenuItem>
          <MenuItem onclick={() => { dialogs.openMenu = null; dialogs.qrOpen = true; }}>{t('qr_remote')}</MenuItem>
          <div class="ow-menu-sep"></div>
          <SubMenu label={t('songs')}>
            <MenuItem onclick={() => { dialogs.openMenu = null; dialogs.songMaintOpen = true; }}>{t('song_maintenance')}</MenuItem>
            <MenuItem onclick={() => { dialogs.openMenu = null; dialogs.duplicatesOpen = true; }}>{t('find_duplicates')}</MenuItem>
            <MenuItem onclick={() => { dialogs.openMenu = null; dialogs.songUsageOpen = true; }}>{t('usage_report_menu')}</MenuItem>
            <MenuItem onclick={async () => { dialogs.openMenu = null; await api.reindexSongs(); songs.list = await api.searchSongs(songs.query, SONG_LIST_LIMIT, songs.searchMode); }}>{t('reindex_songs')}</MenuItem>
          </SubMenu>
          <MenuItem onclick={() => { dialogs.openMenu = null; dialogs.backupsOpen = true; }}>{t('bk_menu')}</MenuItem>
        </Menu>
      {/if}
    </div>

    <div class="menu-item">
      <button class="menu-trigger" class:open={dialogs.openMenu === 'settings'} aria-haspopup="menu" aria-expanded={dialogs.openMenu === 'settings'} onclick={(e) => dialogs.toggleMenu(e, 'settings')}>{t('menu_settings')}</button>
      {#if dialogs.openMenu === 'settings'}
        <Menu class="dropdown" anchor={dialogs.menuAnchor} gap={2} onClose={() => (dialogs.openMenu = null)}>
          <MenuItem keycap={keys.of('configure')} onclick={() => dialogs.openSettings('general')}>{t('configure_app')}</MenuItem>
          <MenuItem onclick={() => dialogs.openSettings('themes')}>{t('theme_settings')}</MenuItem>
          <MenuItem onclick={() => { dialogs.openMenu = null; dialogs.shortcutsOpen = true; }}>{t('sc_menu')}</MenuItem>
        </Menu>
      {/if}
    </div>

    <div class="menu-item">
      <button class="menu-trigger" class:open={dialogs.openMenu === 'help'} aria-haspopup="menu" aria-expanded={dialogs.openMenu === 'help'} onclick={(e) => dialogs.toggleMenu(e, 'help')}>{t('menu_help')}</button>
      {#if dialogs.openMenu === 'help'}
        <Menu class="dropdown" anchor={dialogs.menuAnchor} gap={2} onClose={() => (dialogs.openMenu = null)}>
          <MenuItem onclick={() => { dialogs.openMenu = null; dialogs.aboutOpen = true; }}>{t('about_app')}</MenuItem>
        </Menu>
      {/if}
    </div>
  </div>

  <div class="menu-right">
    <UpdateNotice />
    {#if $connected}
      <span class="link-ok" title={t('connected')}>OpenWorship</span>
    {:else}
      <Chip tone="warn" dot>{t('reconnecting')}</Chip>
    {/if}
  </div>
</header>

<style>
  @import './console.css';

  .menubar {
    display: flex;
    align-items: center;
    justify-content: space-between;
    padding: 0 var(--sp-2);
    min-height: 32px;
    background: var(--surface-1);
    border-bottom: 1px solid var(--line);
    font-size: var(--text-md);
    user-select: none;
    z-index: 40;
  }
  .menu-left,
  .menu-right {
    display: flex;
    align-items: center;
    gap: var(--sp-1);
  }
  .link-ok {
    display: inline-flex;
    align-items: center;
    gap: var(--sp-2);
    font-size: var(--text-xs);
    color: var(--text-2);
  }
  .link-ok::before {
    content: '';
    width: 8px;
    height: 8px;
    border-radius: 50%;
    background: var(--ok);
  }
  .menu-item {
    position: relative;
  }
  .menu-trigger {
    background: transparent;
    border: none;
    color: var(--text-1);
    padding: var(--sp-1) var(--sp-3);
    border-radius: var(--r-sm);
    font-size: var(--text-md);
  }
  .menu-trigger:hover,
  .menu-trigger.open {
    background: var(--surface-3);
  }
  .template-list {
    display: flex;
    flex-direction: column;
    max-width: 420px;
    max-height: 60vh;
    overflow: hidden auto;
  }
</style>
