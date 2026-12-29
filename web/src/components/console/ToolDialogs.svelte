<script>
  // The dialogs with a file of their own: Settings, the editors, imports, exports and tools.
  import { api } from '../../lib/api.js';
  import { slideRefFor, slideRefKey } from '../../lib/layoutItems.js';
  import { isLocalConsole } from '../../lib/screens.js';
  import { useConsole } from '../../lib/console/console.svelte.js';
  import Ask from '../../lib/ui/Ask.svelte';
  import BackupsDialog from '../BackupsDialog.svelte';
  import BibleImportDialog from '../BibleImportDialog.svelte';
  import DuplicateSongsDialog from '../DuplicateSongsDialog.svelte';
  import ExportSongsDialog from '../ExportSongsDialog.svelte';
  import LayoutEditor from '../LayoutEditor.svelte';
  import MacrosDialog from '../MacrosDialog.svelte';
  import PrintChordSheetDialog from '../PrintChordSheetDialog.svelte';
  import PrintServiceDialog from '../PrintServiceDialog.svelte';
  import SettingsDialog from '../SettingsDialog.svelte';
  import ShortcutsDialog from '../ShortcutsDialog.svelte';
  import SongEditorModal from '../SongEditorModal.svelte';
  import SongImportWizard from '../SongImportWizard.svelte';
  import SongMaintenanceDialog from '../SongMaintenanceDialog.svelte';
  import SongUsageDialog from '../SongUsageDialog.svelte';
  import ThemeEditorModal from '../ThemeEditorModal.svelte';
  import ThemeTransfer from '../ThemeTransfer.svelte';
  import ThemesPane from './ThemesPane.svelte';

  const { server, songs, bibles, custom, themes, dialogs, display, pco } = useConsole();

  /** What the hall sees now. */
  const shown = $derived(server.mask === 'normal' ? server.live?.item : null);

  async function onBackupRestored(res) {
    await songs.refresh();
    custom.list = await api.listCustom('');
    themes.list = await api.listThemes();
  }
</script>

<!-- File → Print Service (OpenLP's Print Service dialog); built only while open -->
{#if dialogs.printOpen}
  <PrintServiceDialog service={server.service} settings={server.settings} lang={server.lang} onClose={() => (dialogs.printOpen = false)} />
{/if}

{#snippet themesList()}<ThemesPane />{/snippet}
<!-- Persistent Settings Dialog (OpenLP Configure OpenWorship…) -->
<SettingsDialog
  open={dialogs.settingsOpen}
  initialTab={dialogs.settingsTab}
  currentSettings={server.settings}
  themes={themes.list}
  bibles={bibles.list}
  info={server.info}
  pcoStatus={pco.status}
  lang={server.lang}
  {themesList}
  onClose={() => (dialogs.settingsOpen = false)}
  onPcoUpdated={(st) => (pco.status = st)}
  onOpenBackups={() => { dialogs.settingsOpen = false; dialogs.backupsOpen = true; }}
  onLaunchDisplay={(sc, custom) => display.launch(sc, false, custom)}
/>

<!-- Settings → Configure Shortcuts… (OpenLP's shortcut dialog) -->
<ShortcutsDialog open={dialogs.shortcutsOpen} currentSettings={server.settings} lang={server.lang} onClose={() => (dialogs.shortcutsOpen = false)} />

<!-- Full Song Editor Modal -->
<SongEditorModal
  open={dialogs.songEditorOpen}
  songId={dialogs.songEditorId}
  themes={themes.list}
  lang={server.lang}
  onClose={() => (dialogs.songEditorOpen = false)}
  onScreen={shown?.kind === 'song' && !shown.own_words && server.settings?.update_service_on_song_edit ? shown.source_id : null}
  onSaved={songs.onSaved}
  onPrintChordSheet={(id) => (dialogs.chordSheetSongId = id)}
/>

<!-- File → Export → Songs… (.zip) -->
<ExportSongsDialog open={dialogs.songExportOpen} songCount={server.info?.song_count ?? songs.list.length} lang={server.lang} onClose={() => (dialogs.songExportOpen = false)} />

<!-- Tools → Song Usage Report… (CCLI & pruning) -->
<SongUsageDialog open={dialogs.songUsageOpen} canDelete={isLocalConsole} settings={server.settings} lang={server.lang} onClose={() => (dialogs.songUsageOpen = false)} />

<!-- Printable Chord Sheet (with transposition) -->
{#if dialogs.chordSheetSongId != null}
  <PrintChordSheetDialog songId={dialogs.chordSheetSongId} settings={server.settings} lang={server.lang} onClose={() => (dialogs.chordSheetSongId = null)} />
{/if}

<!-- Song Maintenance and Find Duplicate Songs (OpenLP Tools / Songs toolbar) -->
<SongMaintenanceDialog open={dialogs.songMaintOpen} lang={server.lang} onClose={() => (dialogs.songMaintOpen = false)} onChanged={songs.refresh} />
<DuplicateSongsDialog open={dialogs.duplicatesOpen} lang={server.lang} onClose={() => (dialogs.duplicatesOpen = false)} onChanged={songs.refresh} />
<!-- Tools > Backups… (src/backup): list and restore -->
<BackupsDialog open={dialogs.backupsOpen} lang={server.lang} onClose={() => (dialogs.backupsOpen = false)} onRestored={onBackupRestored} onSettings={() => dialogs.openSettings('backups')} />
<!-- Tools > Manage Macros… -->
<MacrosDialog open={dialogs.macrosOpen} macros={server.macros} lang={server.lang} onClose={() => (dialogs.macrosOpen = false)} />
<!-- OpenLP theme files (.otz): import / export, with its questions and result toasts -->
<ThemeTransfer bind:this={themes.transfer} bind:asking={themes.asking} lang={server.lang} isLocal={isLocalConsole} onImported={themes.onImported} />

<!-- Layout editor: items on a slide, or an overlay -->
{#if dialogs.layoutEditor}
  <LayoutEditor
    mode={dialogs.layoutEditor.mode}
    onScreen={dialogs.layoutEditor.mode === 'slide' ? !!shown && slideRefKey(slideRefFor(dialogs.layoutEditor.item, dialogs.layoutEditor.index)) === slideRefKey(slideRefFor(shown, server.live.slide_index)) : !!server.snap?.overlays?.active?.some((o) => o.id === dialogs.layoutEditor.overlay?.id)}
    item={dialogs.layoutEditor.item ?? null}
    index={dialogs.layoutEditor.index ?? 0}
    overlay={dialogs.layoutEditor.overlay ?? null}
    theme={dialogs.layoutEditor.mode === 'slide' ? dialogs.layoutEditor.theme : server.liveTheme}
    media={server.layers?.media}
    sampleSlide={server.mask === 'normal' ? server.liveSlide : null}
    allCaps={server.allCaps}
    customFormatTags={server.customFormatTags}
    imageBackground={server.settings?.image_background_color}
    lang={server.lang}
    isLocal={isLocalConsole}
    onClose={() => (dialogs.layoutEditor = null)}
  />
{/if}
<!-- File > Import > Songs (OpenLP's Song Import Wizard) -->
<SongImportWizard
  open={dialogs.songImportOpen}
  lang={server.lang}
  local={isLocalConsole}
  onClose={() => (dialogs.songImportOpen = false)}
  onImported={songs.refresh}
/>
<!-- File > Import > Bible -->
<BibleImportDialog
  open={dialogs.bibleImportOpen}
  lang={server.lang}
  onClose={() => (dialogs.bibleImportOpen = false)}
  onImported={bibles.refresh}
/>

<!-- Visual Theme Editor Modal -->
<ThemeEditorModal
  open={themes.editorOpen}
  themeName={themes.editorName}
  onScreen={shown ? server.liveTheme?.name : null}
  lang={server.lang}
  onClose={themes.closeEditor}
  onSaved={themes.onSaved}
/>

<!-- Questions before something is lost (lib/ask.js) -->
<Ask lang={server.lang} />

<style>
  @import './console.css';
</style>
