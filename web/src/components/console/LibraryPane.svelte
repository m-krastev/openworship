<script>
  // The library: one tab each for songs, Bibles, custom slides, media and Planning Center.
  import { mdiCalendarCheckOutline } from '@mdi/js';
  import { useConsole } from '../../lib/console/console.svelte.js';
  import { fitToolbar } from '../../lib/console/fitToolbar.js';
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
  <div class="tabs" {@attach fitToolbar}>
    {#each tabs as [id, word, icon] (id)}
      <button class:active={library.tab === id} aria-label={t(word)} title={t(id === 'media' ? 'media_tab' : word)} onclick={() => (library.tab = id)}>
        <span class="tab-word">{id === 'pco' ? 'PCO' : t(word)}</span>
        <span class="tab-icon"><Icon path={icon} size={20} /></span>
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
    padding: 0 var(--sp-1);
    border-bottom: 1px solid var(--line);
  }
  .tabs button {
    flex: 1 0 auto;
    padding: 0 var(--sp-2);
    background: transparent;
    border: none;
    box-shadow: none;
    font-size: var(--text-md);
    font-weight: 600;
    white-space: nowrap;
    color: var(--text-2);
  }
  .tabs button:hover {
    color: var(--text-1);
  }
  .tabs button.active {
    color: var(--text-1);
    box-shadow: inset 0 -2px var(--accent);
  }
  /* The words, or pictures where they don't fit (fitToolbar): a longer language, larger text. */
  .tab-icon {
    display: none;
  }
  .tabs:global(.tight) button {
    padding: 0 var(--sp-1);
  }
  .tabs:global(.icons-only) .tab-word {
    display: none;
  }
  .tabs:global(.icons-only) .tab-icon {
    display: inline-flex;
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
