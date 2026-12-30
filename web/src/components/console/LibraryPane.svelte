<script>
  // The library: one tab each for songs, Bibles, custom slides, media and Planning Center.
  import { mdiCalendarCheckOutline } from '@mdi/js';
  import { useConsole } from '../../lib/console/console.svelte.js';
  import { kindIcon } from '../../lib/kindIcon.js';
  import Icon from '../Icon.svelte';
  import PcoPanel from '../PcoPanel.svelte';
  import SongsTab from './SongsTab.svelte';
  import BiblesTab from './BiblesTab.svelte';
  import CustomTab from './CustomTab.svelte';
  import MediaTab from './MediaTab.svelte';

  const { t, count, library, songs, drag, pco } = useConsole();
  const tabs = $derived([
    ['songs', 'songs', kindIcon('song')],
    ['bibles', 'bibles', kindIcon('bible')],
    ['custom', 'custom_slides', kindIcon('custom')],
    ['media', 'media', kindIcon('media')],
    ...(pco.status?.configured ? [['pco', 'pco_tab', mdiCalendarCheckOutline]] : [])
  ]);
</script>

<section class="panel library-panel" data-no-focus-return>
  <div class="tabs">
    {#each tabs as [id, word, icon] (id)}
      <button class:active={library.tab === id} aria-label={t(word)} title={t(id === 'media' ? 'media_tab' : word)} onclick={() => (library.tab = id)}>
        <Icon path={icon} size={20} />
      </button>
    {/each}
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
    display: flex;
    flex-shrink: 0;
    height: 40px;
    border-bottom: 1px solid var(--line);
  }
  .tabs button {
    display: inline-flex;
    align-items: center;
    justify-content: center;
    flex: 1 1 0;
    padding: 0;
    background: transparent;
    border: none;
    box-shadow: none;
    color: var(--text-2);
  }
  .tabs button:hover {
    background: var(--hover);
    color: var(--text-1);
  }
  .tabs button.active {
    color: var(--text-1);
    background: var(--accent-tint);
    box-shadow: inset 0 -2px var(--accent);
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
