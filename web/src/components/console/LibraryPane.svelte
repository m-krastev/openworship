<script>
  // The library: one tab each for songs, Bibles, custom slides, media and Planning Center.
  import { mdiCalendarCheckOutline } from '@mdi/js';
  import * as icons from '../../lib/icons.js';
  import { useConsole } from '../../lib/console/console.svelte.js';
  import Icon from '../Icon.svelte';
  import PcoPanel from '../PcoPanel.svelte';
  import SongsTab from './SongsTab.svelte';
  import BiblesTab from './BiblesTab.svelte';
  import CustomTab from './CustomTab.svelte';
  import MediaTab from './MediaTab.svelte';

  const { t, count, library, songs, drag, pco } = useConsole();
</script>

<section class="panel library-panel" data-no-focus-return>
  <div class="tabs icon-tabs">
    <button class:active={library.tab === 'songs'} onclick={() => (library.tab = 'songs')} title={t('songs')}>
      <Icon path={icons.mdiMusicNote} size={18} />
    </button>
    <button class:active={library.tab === 'bibles'} onclick={() => (library.tab = 'bibles')} title={t('bibles')}>
      <Icon path={icons.mdiBookOpenPageVariantOutline} size={18} />
    </button>
    <button class:active={library.tab === 'custom'} onclick={() => (library.tab = 'custom')} title={t('custom_slides')}>
      <Icon path={icons.mdiTextBoxOutline} size={18} />
    </button>
    <button class:active={library.tab === 'media'} onclick={() => (library.tab = 'media')} title={t('media_tab')}>
      <Icon path={icons.mdiFilmstrip} size={18} />
    </button>
    {#if pco.status?.configured}
      <button class:active={library.tab === 'pco'} onclick={() => (library.tab = 'pco')} title={t('pco_tab')}>
        <Icon path={mdiCalendarCheckOutline} size={18} />
      </button>
    {/if}
  </div>

  {#if library.tab === 'songs'}
    <SongsTab />
  {:else if library.tab === 'bibles'}
    <BiblesTab />
  {:else if library.tab === 'custom'}
    <CustomTab />
  {:else if library.tab === 'media'}
    <MediaTab />
  {/if}
  <!-- Planning Center stays mounted once opened, so switching tabs keeps the chosen plan. -->
  {#if pco.status?.configured && (library.tab === 'pco' || library.pcoMounted)}
    <div class="pco-host" class:hidden-tab={library.tab !== 'pco'}>
      <PcoPanel
        {t}
        {count}
        startDrag={drag.start}
        endDrag={drag.end}
        onSongsChanged={songs.refresh}
        onStatus={(st) => (pco.status = st)}
        openSettings={pco.openDialog}
      />
    </div>
  {/if}
</section>

<style>
  @import './console.css';

  .tabs {
    display: grid;
    /* One row however many library tabs there are. */
    grid-auto-flow: column;
    grid-auto-columns: 1fr;
    border-bottom: 1px solid var(--border);
  }
  .tabs button {
    background: transparent;
    border: none;
    padding: 9px 4px;
    font-size: var(--text-sm);
    font-weight: 600;
    color: var(--muted);
    border-bottom: 2px solid transparent;
  }

  /* Library icon tabs: one row however many tabs there are (Planning Center shows up when connected). */
  .tabs.icon-tabs {
    grid-template-columns: none;
    grid-auto-flow: column;
    grid-auto-columns: 1fr;
  }
  .tabs button.active {
    color: var(--text-1);
    border-bottom-color: var(--accent);
    background: var(--accent-tint);
  }
  .pco-host {
    display: flex;
    flex-direction: column;
    flex: 1;
    min-height: 0;
  }
  .pco-host.hidden-tab {
    display: none;
  }
</style>
