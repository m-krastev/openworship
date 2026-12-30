<script>
  // The control console. This file is the frame: it makes the state (lib/console/, one store per
  // subject) and places the panels and dialogs (components/console/, one file each).
  import { onMount } from 'svelte';
  import { onPreviewSet } from '../lib/api.js';
  import { question } from '../lib/ask.js';
  import { createConsole } from '../lib/console/console.svelte.js';
  import { showUiText } from '../lib/uiText.js';
  import { snapshot } from '../lib/ws.js';
  import OverlayPanel from '../components/OverlayPanel.svelte';
  import AboutDialog from '../components/console/AboutDialog.svelte';
  import AlertsDialog from '../components/console/AlertsDialog.svelte';
  import BackupNotice from '../components/console/BackupNotice.svelte';
  import ContextMenu from '../components/console/ContextMenu.svelte';
  import DisplayNotice from '../components/console/DisplayNotice.svelte';
  import ItemThemeDialog from '../components/console/ItemThemeDialog.svelte';
  import LibraryPane from '../components/console/LibraryPane.svelte';
  import LivePane from '../components/console/LivePane.svelte';
  import MenuBar from '../components/console/MenuBar.svelte';
  import NoteDialogs from '../components/console/NoteDialogs.svelte';
  import PcoDialog from '../components/console/PcoDialog.svelte';
  import PreviewPane from '../components/console/PreviewPane.svelte';
  import QrDialog from '../components/console/QrDialog.svelte';
  import WordsDialog from '../components/console/WordsDialog.svelte';
  import QuickSearch from '../components/console/QuickSearch.svelte';
  import ScreenPicker from '../components/console/ScreenPicker.svelte';
  import ServicePane from '../components/console/ServicePane.svelte';
  import ShowWorkspace from '../components/console/ShowWorkspace.svelte';
  import StageDialog from '../components/console/StageDialog.svelte';
  import ColumnBar from '../components/console/ColumnBar.svelte';
  import { classicColumns } from '../lib/showLayout.js';
  import TemplateDialogs from '../components/console/TemplateDialogs.svelte';
  import WebPageDialog from '../components/console/WebPageDialog.svelte';
  import ToolDialogs from '../components/console/ToolDialogs.svelte';

  showUiText();
  const app = createConsole({ snapshot: () => $snapshot, question: () => $question });
  const { t, server, layout, show, dialogs, keys } = app;

  // onMount must stay synchronous: an async callback returns a promise, and its cleanup never runs.
  onMount(() => {
    window.addEventListener('keydown', keys.onKeyDown);
    // Show layout: something picked here (library, a dropped song, a service item's Preview)
    // opens the preview area under the service slides.
    const offPreview = onPreviewSet(() => {
      if (layout.mode === 'show') show.previewOpen = true;
    });
    app.load();
    return () => {
      window.removeEventListener('keydown', keys.onKeyDown);
      offPreview();
    };
  });
</script>

<div class="control-shell" class:off-air={server.offAir}>
  <MenuBar />

  {#if layout.mode === 'show'}
    <ShowWorkspace />
  {:else}
    <!-- Main OpenLP-Style 4-Pane Studio Workspace: Library | Preview | Live | Service, Themes, overlays -->
    <div
      class="workspace"
      style="grid-template-columns: {classicColumns({ library: layout.showLibrary, preview: layout.showPreview, live: layout.showLive, service: true }, layout.widths)};"
    >
      {#if layout.showLibrary}
        <LibraryPane />
        <ColumnBar column="classic_library" sizes="before" />
      {/if}
      {#if layout.showPreview}
        <PreviewPane />
        {#if layout.showLive}
          <ColumnBar column="classic_preview" sizes="share" />
        {:else}
          <ColumnBar column="classic_service" sizes="after" />
        {/if}
      {/if}
      {#if layout.showLive}
        <LivePane />
        <ColumnBar column="classic_service" sizes="after" />
      {/if}

      <!-- The overlays always show (they have no View toggle), so hiding Service leaves the
           column to them. -->
      <section
        class="right-col"
        class:overlays-only={!layout.showService}
        style="grid-template-rows: {layout.showService ? '1fr auto' : 'minmax(0, 1fr)'};"
      >
        {#if layout.showService}<ServicePane />{/if}
        <OverlayPanel
          lang={server.lang}
          active={server.activeOverlayIds}
          libraryVersion={server.ovSnap?.library_version ?? 0}
          onEdit={(o) => (dialogs.layoutEditor = { mode: 'overlay', overlay: o })}
          onNew={(o) => (dialogs.layoutEditor = { mode: 'overlay', overlay: o })}
        />
      </section>
    </div>
  {/if}
</div>

<!-- Dialogs, in the order they may lie over each other -->
<QuickSearch />
<WordsDialog />
<QrDialog />
<StageDialog />
<PcoDialog />
<TemplateDialogs />
<WebPageDialog />
<ToolDialogs />
<ContextMenu />
<DisplayNotice />
<BackupNotice />

{#if dialogs.stopped}
  <div class="stopped-overlay">
    <div>
      <h2>{t('quit_done_title')}</h2>
      <p>{t('quit_done_text')}</p>
    </div>
  </div>
{/if}

<ScreenPicker />
<AlertsDialog />
<ItemThemeDialog />
<NoteDialogs />
<AboutDialog />

<style>
  @import '../components/console/console.css';

  .control-shell {
    display: flex;
    flex-direction: column;
    height: 100vh;
    overflow: hidden;
  }
  .stopped-overlay {
    position: fixed;
    inset: 0;
    z-index: 2000;
    display: grid;
    place-items: center;
    background: var(--scrim);
    text-align: center;
  }
  @media (max-width: 1120px) {
    .control-shell {
      height: auto;
      min-height: 100vh;
      overflow: auto;
    }
  }
  .right-col {
    display: grid;
    grid-template-rows: 1fr 1fr;
    gap: var(--sp-2);
    min-height: 0;
  }

  /* Service hidden: the overlays have the whole column. */
  .right-col.overlays-only :global(.ov-panel) {
    max-height: 100%;
    align-self: start;
  }
  .control-shell.off-air :global(.sg.live .sg-card.selected) {
    background: var(--warn-tint);
    border-color: var(--warn);
    box-shadow: 0 0 0 1px var(--warn);
  }
</style>
