<script>
  import { onMount, tick, untrack } from 'svelte';
  import { isLocalConsole, programScreens } from '../lib/screens.js';
  import { snapshot, connected } from '../lib/ws.js';
  import { api, onPreviewSet, pictureUrl } from '../lib/api.js';
  import { authApi } from '../lib/auth.js';
  import { mediaItem } from '../lib/items.js';
  import { isAudioFile } from '../lib/player.js';
  import { sectionColor, sectionTone } from '../lib/chords.js';
  import { stripOpenLpTags } from '../lib/formatTags.js';
  import { tr } from '../lib/i18n.js';
  import SlideCanvas from '../components/SlideCanvas.svelte';
  import SlideGrid from '../components/SlideGrid.svelte';
  import PlayerBar from '../components/PlayerBar.svelte';
  import SlideViewToggle from '../components/SlideViewToggle.svelte';
  import { GRID_SIZES, SLIDE_VIEWS, loadSlidePref, saveSlidePref } from '../lib/slideGrid.js';
  import {
    clampSplit,
    itemThemeName,
    keepEqual,
    liveServiceIndex,
    loadLayout,
    loadSplit,
    nextSlide,
    saveLayout,
    saveSplit,
    sectionButtons,
    sectionKeyAt,
    showClick,
    sectionKeyActions
  } from '../lib/showLayout.js';
  import SettingsDialog from '../components/SettingsDialog.svelte';
  import ShortcutsDialog from '../components/ShortcutsDialog.svelte';
  import { SHORTCUT_ACTIONS, actionForEvent, buildKeymap, comboFromEvent, effectiveBindings, formatCombo, parseCombo, worksWhileTyping } from '../lib/shortcuts.js';
  import SongEditorModal from '../components/SongEditorModal.svelte';
  import SongImportWizard from '../components/SongImportWizard.svelte';
  import BibleImportDialog from '../components/BibleImportDialog.svelte';
  import ThemeEditorModal from '../components/ThemeEditorModal.svelte';
  import PrintServiceDialog from '../components/PrintServiceDialog.svelte';
  import PrintChordSheetDialog from '../components/PrintChordSheetDialog.svelte';
  import ExportSongsDialog from '../components/ExportSongsDialog.svelte';
  import SongUsageDialog from '../components/SongUsageDialog.svelte';
  import SongMaintenanceDialog from '../components/SongMaintenanceDialog.svelte';
  import DuplicateSongsDialog from '../components/DuplicateSongsDialog.svelte';
  import BackupsDialog from '../components/BackupsDialog.svelte';
  import { backupApi, failureText } from '../lib/backups.js';
  import { mdiWrenchOutline } from '@mdi/js';
  import { mdiMenuDown, mdiNoteTextOutline, mdiStar, mdiStarOutline } from '@mdi/js';
  import { favouriteSet, filterFavourites, loadFavouritesOnly, saveFavouritesOnly, toggledValue } from '../lib/favourites.js';
  import { customSlidesToText, customTextToSlides } from '../lib/customText.js';
  import { MAX_NOTE_CHARS, noteOf, noteScope, notesAt } from '../lib/slideNotes.js';
  import ThemeTransfer from '../components/ThemeTransfer.svelte';
  import PcoPanel from '../components/PcoPanel.svelte';
  import { mdiCalendarCheckOutline } from '@mdi/js';
  import FolderLibrary from '../components/FolderLibrary.svelte';
  import PresentationSupport from '../components/PresentationSupport.svelte';
  import LayoutEditor from '../components/LayoutEditor.svelte';
  import OverlayPanel from '../components/OverlayPanel.svelte';
  import TimersPanel from '../components/TimersPanel.svelte';
  import MacrosDialog from '../components/MacrosDialog.svelte';
  import { macroName, recentServiceDir, recentServiceLabel } from '../lib/macros.js';
  import { overlaysApi } from '../lib/overlaysApi.js';
  import { indexKeys, slideRefFor, slideRefKey } from '../lib/layoutItems.js';
  import { bundledMissingText, missingDeviceText, MPV_FILES } from '../lib/media.js';
  import Icon from '../components/Icon.svelte';
  import { ask, question } from '../lib/ask.js';
  import Ask from '../lib/ui/Ask.svelte';
  import Button from '../lib/ui/Button.svelte';
  import Chip from '../lib/ui/Chip.svelte';
  import Dialog from '../lib/ui/Dialog.svelte';
  import EmptyState from '../lib/ui/EmptyState.svelte';
  import Field from '../lib/ui/Field.svelte';
  import Menu from '../lib/ui/Menu.svelte';
  import MenuItem from '../lib/ui/MenuItem.svelte';
  import SubMenu from '../lib/ui/SubMenu.svelte';
  import Segmented from '../lib/ui/Segmented.svelte';
  import * as icons from '../lib/icons.js';
  import { mdiFileDocumentEditOutline } from '@mdi/js';

  // The server's state, with the parts that didn't change since the last snapshot kept as the
  // same objects (lib/showLayout.js keepEqual). A Live step then changes only the live slide,
  // and the service, themes and settings (with every card and row drawn from them) are left as
  // they are instead of being rebuilt on every step.
  let lastSnap = null;
  let snap = $derived.by(() => (lastSnap = keepEqual(lastSnap, $snapshot)));
  // The settings and the favourite songs as signals of their own, replaced only when they
  // change. Read through a $derived of `snap`, every reader (every label of the ~500 library
  // rows, every Show grid block) would be visited and checked on each Live step, even with the
  // value unchanged; this way only this effect is.
  let settings = $state.raw(null);
  let favouriteIds = $state.raw(null);
  $effect.pre(() => {
    const s = snap;
    untrack(() => {
      if (s?.settings !== settings) settings = s?.settings;
      if (s?.favourite_songs !== favouriteIds) favouriteIds = s?.favourite_songs;
    });
  });

  // Menu bar & modals
  let openMenu = $state(null); // 'file' | 'view' | 'tools' | 'settings' | 'help' | null
  let menuAnchor = $state.raw(null); // its button in the menu bar
  function toggleMenu(e, name) {
    menuAnchor = e.currentTarget;
    openMenu = openMenu === name ? null : name;
  }
  let settingsOpen = $state(false);
  let settingsTab = $state('general');
  let shortcutsOpen = $state(false);
  let aboutOpen = $state(false);
  let songEditorOpen = $state(false);
  let songMaintOpen = $state(false); // Song Maintenance (authors / topics / song books)
  let backupsOpen = $state(false); // Tools > Backups… (list and restore)
  let macrosDialogOpen = $state(false); // Tools > Manage Macros…
  // A failed automatic backup (folder missing, disk full): a small notice, dismissed per failure.
  let backupNotice = $state(null);
  let backupNoticeDismissed = '';
  async function checkBackupNotice() {
    try {
      const n = await backupApi.notice();
      backupNotice = n?.failed && n.failed.at !== backupNoticeDismissed ? n.failed : null;
    } catch {
      /* the server is restarting: try again next time */
    }
  }
  $effect(() => {
    checkBackupNotice();
    const id = setInterval(checkBackupNotice, 60000);
    return () => clearInterval(id);
  });
  async function onBackupRestored(res) {
    await refreshSongs();
    customList = await api.listCustom('');
    themes = await api.listThemes();
  }
  let duplicatesOpen = $state(false); // Find Duplicate Songs
  let songEditorId = $state(null);
  let songImportOpen = $state(false);
  let songExportOpen = $state(false);
  let songUsageOpen = $state(false);
  let chordSheetSongId = $state(null);
  let bibleImportOpen = $state(false);
  let themeEditorOpen = $state(false);
  let themeEditorName = $state(null);
  let loopInterval = $state(8);
  const LOOP_DELAYS = [1, 2, 3, 5, 8, 10, 15, 20, 30, 45, 60, 90, 120, 180];
  let selectedServiceIdx = $state(null);
  let selectedSongId = $state(null);
  let selectedCustomId = $state(null);

  // Right-click context menu ({ x, y, kind: 'song'|'service'|'custom'|'theme', target })
  let ctxMenu = $state(null);
  let noteModal = $state(null); // { index, title, notes }
  let slideNoteModal = $state(null); // { where, serviceIndex, idx, tag, title, note, had, scope } (team note on a slide)
  let printOpen = $state(false); // File → Print Service

  // Drag-and-drop state (songs, custom slides, bible hits, recent passages, service rows, themes)
  let dragPayload = $state(null); // { type: 'song'|'custom'|'bible_recent'|'bible_hit'|'service'|'theme', ... }
  let dropTarget = $state(null); // 'preview' | 'live' | 'service' | 'service-row-<idx>'

  // Library state
  let tab = $state('songs'); // songs | bibles | custom | media | pco
  // Inside the Media tab: videos and audio, pictures or presentations (remembered on this computer).
  const MEDIA_KINDS = [
    { id: 'video', label: 'media_kind_video' },
    { id: 'images', label: 'images' },
    { id: 'presentations', label: 'presentations' }
  ];
  let mediaKind = $state(
    (() => {
      try {
        const v = localStorage.getItem('ow_media_kind');
        return MEDIA_KINDS.some((k) => k.id === v) ? v : 'video';
      } catch {
        return 'video';
      }
    })()
  );
  function setMediaKind(k) {
    mediaKind = k;
    try {
      localStorage.setItem('ow_media_kind', k);
    } catch {}
  }
  let pcoPanelMounted = $state(false);
  $effect(() => {
    if (tab === 'pco') pcoPanelMounted = true;
  });
  let info = $state(null);

  let themes = $state([]);
  // OpenLP lists the whole library; 10k covers any real church library.
  const SONG_LIST_LIMIT = 10000;
  const SONG_SEARCH_MODES = ['all', 'title', 'lyrics', 'author', 'songbook', 'topic', 'ccli', 'copyright', 'theme'];
  let songSearchMode = $state('all');
  let searchModeBtn = $state.raw(null); // the button, while its menu is open
  // A selection that no longer exists (a song deleted or filtered out of the list, a service item
  // removed from another console or the phone) is dropped, so the toolbar buttons that act on it
  // are disabled instead of failing.
  $effect(() => {
    if (selectedSongId != null && !listSongs.some((s) => s.id === selectedSongId)) selectedSongId = null;
  });
  $effect(() => {
    if (selectedServiceIdx != null && selectedServiceIdx >= service.length) selectedServiceIdx = null;
  });
  $effect(() => {
    // Keep the keyboard-selected song visible in the list.
    selectedSongId;
    queueMicrotask(() => document.querySelector('.compact-row.selected')?.scrollIntoView({ block: 'nearest' }));
  });
  async function refreshSongs() {
    songs = await api.searchSongs(songQuery, SONG_LIST_LIMIT, songSearchMode);
  }
  async function refreshBibles(imported) {
    const bList = await api.listBibles();
    bibles = bList;
    if (imported?.id && bList.some((b) => b.id === imported.id)) {
      selectedBible = imported.id;
      clearBibleResults();
    } else if (!selectedBible && bList.length > 0) {
      selectedBible = bList[0].id;
    }
    if (info) info = { ...info, bible_count: bList.length };
  }
  let themeQuery = $state('');
  let selectedThemeName = $state(null);
  let themeMulti = $state([]); // Ctrl/Shift-click selection in the Themes panel (for Export Theme)
  let themeTransfer = $state(null); // .otz import / export (ThemeTransfer)
  let themeAsking = $state(false); // ThemeTransfer's "theme already exists" question is up
  let expandedService = $state({}); // item id -> true when its slides are shown (OpenLP expand/collapse)
  let seenServiceIds = new Set();
  let serviceIdsInitialized = false;
  $effect(() => {
    const items = service || [];
    if (!serviceIdsInitialized) {
      seenServiceIds = new Set(items.map((i) => i.id));
      serviceIdsInitialized = true;
      return;
    }
    if (settings?.expand_new_service_items) {
      let added = null;
      for (const it of items) {
        if (!seenServiceIds.has(it.id)) {
          added = added || { ...expandedService };
          added[it.id] = true;
        }
      }
      if (added) expandedService = added;
    }
    seenServiceIds = new Set(items.map((i) => i.id));
  });

  async function removeServiceItem(idx) {
    if (idx == null || idx < 0 || idx >= service.length) return;
    if (settings?.confirm_service_delete) {
      const { id, title } = service[idx];
      if (!(await ask(t('confirm_remove_service_item').replace('{title}', title || ''), t('remove_from_service')))) return;
      idx = service.findIndex((i) => i.id === id); // a phone may have moved it meanwhile
      if (idx < 0) return;
    }
    api.serviceRemove(idx);
    if (selectedServiceIdx === idx) selectedServiceIdx = null;
  }
  let itemThemeModal = $state(null); // { idx, title, theme }
  let screenPicker = $state(null); // { screens: [...], chosen, note }

  /** List monitors (Window Management API in Chrome/Edge) so the operator can pick the projector. */
  async function openScreenPicker() {
    let note = '';
    let screens = await programScreens(t('screen'));
    try {
      if (!screens.length && 'getScreenDetails' in window) {
        const details = await window.getScreenDetails();
        screens = details.screens.map((sc, i) => ({
          index: i,
          label: sc.label || `${t('screen')} ${i + 1}`,
          left: sc.left,
          top: sc.top,
          width: sc.width,
          height: sc.height,
          primary: sc.isPrimary
        }));
      }
    } catch {
      note = t('screen_permission');
    }
    if (screens.length === 0) {
      // Without the API we only know this screen; assume a projector extends the desktop to the right.
      const w = window.screen.width;
      const h = window.screen.height;
      screens = [
        { index: 0, label: `${t('screen')} 1 (${t('screen_this')})`, left: 0, top: 0, width: w, height: h, primary: true },
        { index: 1, label: `${t('screen')} 2 (${t('screen_right')})`, left: w, top: 0, width: w, height: h, primary: false }
      ];
      if (!note) note = t('screen_guess');
    }
    const chosen = Math.max(0, screens.findIndex((x) => !x.primary));
    screenPicker = { screens, chosen, note, error: '' };
  }

  async function launchDisplayOn(sc, auto = false, customGeometry = false) {
    try {
      const res = await fetch('/api/display/launch', {
        method: 'POST',
        headers: { 'Content-Type': 'application/json' },
        body: JSON.stringify({
          left: sc.left,
          top: sc.top,
          width: sc.width,
          height: sc.height,
          index: sc.index ?? null,
          label: sc.label ?? null,
          device: sc.device ?? '',
          auto,
          custom_geometry: customGeometry
        })
      });
      if (!res.ok) throw new Error(await res.text());
      screenPicker = null;
      displayNotice = null;
    } catch (e) {
      if (auto) {
        displayNotice = { text: `${t('screen_launch_failed')}: ${e.message}`, pick: true };
        return;
      }
      // Fall back to a positioned browser window (double-click it for fullscreen).
      const w = window.open('/display', 'openworship-display', `left=${sc.left},top=${sc.top},width=${sc.width},height=${sc.height}`);
      screenPicker = w ? null : { ...screenPicker, error: `${t('screen_launch_failed')}: ${e.message}` };
    }
  }

  // Projector window at startup, like OpenLP: reopen it on the monitor chosen last time, but only
  // from the computer running OpenWorship, only if that monitor is connected, and never twice.
  let displayNotice = $state(null); // { text, pick, extend } shown when it couldn't open by itself

  async function autoOpenDisplay(saved) {
    if (!isLocalConsole || !saved?.open_on_start) return;
    const status = await fetch('/api/display/launch').then((r) => r.json()).catch(() => null);
    // The projector copies the console (Windows+P, "Duplicate"): there is no second screen to fill.
    if (status?.duplicated) displayNotice = { text: t('display_duplicated'), extend: true };
    // On Windows the program opens the projector window itself (src/screens.rs).
    if (!status || status.managed || status.display_open || !saved.display_screen) return;
    const want = saved.display_screen;
    if (!status.browser_available) {
      displayNotice = { text: t('display_auto_no_browser'), pick: true };
      return;
    }
    let perm = 'unsupported';
    try {
      perm = (await navigator.permissions.query({ name: 'window-management' })).state;
    } catch {}
    if (perm !== 'granted' || !('getScreenDetails' in window)) {
      // Asking for permission needs a click; offer the one-click button instead.
      displayNotice = { text: t('display_auto_click').replace('{screen}', want.label || `${t('screen')} ${want.index + 1}`), open: want };
      return;
    }
    let screens = [];
    try {
      screens = (await window.getScreenDetails()).screens;
    } catch {}
    const same = (sc) => sc.width === want.width && sc.height === want.height;
    const match =
      screens.find((sc) => sc.label && sc.label === want.label && same(sc)) ||
      screens.find((sc) => sc.left === want.left && sc.top === want.top && same(sc));
    if (!match) {
      displayNotice = { text: t('display_auto_missing').replace('{screen}', want.label || `${t('screen')} ${want.index + 1}`), pick: true };
      return;
    }
    await launchDisplayOn(
      { index: screens.indexOf(match), label: match.label, left: match.left, top: match.top, width: match.width, height: match.height },
      true
    );
  }

  async function extendScreens() {
    displayNotice = null;
    await fetch('/api/display/extend', { method: 'POST' }).catch(() => {});
  }

  /** The one-click version, for when the browser needs a click before it lists screens. */
  async function openRememberedDisplay(want) {
    displayNotice = null;
    await openScreenPicker();
    const list = screenPicker?.screens || [];
    const match =
      list.find((sc) => sc.label && sc.label === want.label && sc.width === want.width) ||
      list.find((sc) => sc.left === want.left && sc.top === want.top && sc.width === want.width);
    if (match) await launchDisplayOn(match);
    // Otherwise the screen picker stays open to choose.
  }

  let stopped = $state(false);
  async function quitApp() {
    openMenu = null;
    if (!(await ask(t('quit_confirm'), t('quit_app')))) return;
    await fetch('/api/quit', { method: 'POST' }).catch(() => {});
    stopped = true;
  }

  let alertsOpen = $state(false);
  let savedAlerts = $state([]);
  let alertDraft = $state({ id: null, text: '' });
  let alertParam = $state('');
  let alertActive = $derived(layers?.props?.alert_text || null);

  async function openAlerts() {
    alertsOpen = true;
    savedAlerts = await api.listAlerts().catch(() => []);
  }

  /** OpenLP alerts can hold "<>", filled in from the parameter box when shown. */
  function alertTextFor(text) {
    return text.includes('<>') ? text.replaceAll('<>', alertParam.trim()) : text;
  }

  async function displayAlert(close = false) {
    const text = alertDraft.text.trim();
    if (!text) return;
    if (text.includes('<>') && !alertParam.trim()) {
      alert(t('alert_param_needed'));
      return;
    }
    await api.showAlert(alertTextFor(text));
    if (close) alertsOpen = false;
  }

  async function saveAlertDraft() {
    const text = alertDraft.text.trim();
    if (!text) return;
    const res = await api.saveAlert(alertDraft.id, text);
    alertDraft = { id: res.id, text };
    savedAlerts = await api.listAlerts();
  }

  async function deleteSavedAlert(a) {
    await api.deleteAlert(a.id);
    if (alertDraft.id === a.id) alertDraft = { id: null, text: '' };
    savedAlerts = await api.listAlerts();
  }
  let serviceModified = $derived(snap?.service_modified ?? false);
  $effect(() => {
    document.title = `${serviceModified ? '* ' : ''}OpenWorship`;
  }); // theme picked in the Theme Manager (not the default)

  let songQuery = $state('');
  let songs = $state([]);
  // Song favourites: stars from the snapshot, and the "Favourites" filter (lib/favourites.js).
  let favouritesOnly = $state(loadFavouritesOnly());
  // Built again only when the favourites change (favouriteIds above), not on every Live step.
  let favSet = $derived(favouriteSet(favouriteIds));
  let listSongs = $derived(filterFavourites(songs, favSet, favouritesOnly));
  async function toggleFavourite(s) {
    try {
      await api.setFavourite(s.id, toggledValue(favSet, s.id));
    } catch (e) {
      alert(`${t('fav_failed')}: ${e.message}`);
    }
  }

  let bibles = $state([]);
  let selectedBible = $state('');
  let bibleInput = $state('');
  let bibleTextResults = $state([]);
  let selectedBibleIndices = $state([]);
  let lastBibleAnchor = $state(null);
  let bibleStatus = $state('');
  let bibleResultsArePassage = $state(false); // results came from a reference (not a word search)
  let secondBible = $state(''); // OpenLP "Second" version, shown side by side
  let bibleKeepResults = $state(false); // OpenLP's lock: add new results to the list instead of replacing

  let customList = $state([]);
  let customDraft = $state(null); // { id|null, title, text, credits, theme_name } while editing

  // mpv state
  let mpvPath = $state('');
  let mediaLibrary = $state([]);
  let mediaStatus = $state('');

  /** OpenLP's "Load new media": the system file dialog opens on this computer. */
  async function pickMediaFiles() {
    mediaStatus = '';
    try {
      const res = await api.mediaPick();
      if (!res.paths?.length) return;
      mediaLibrary = await api.mediaLibrary();
      mpvPath = res.paths[0];
      mediaStatus = t('media_added').replace('{n}', String(res.added));
    } catch (e) {
      mediaStatus = e.message;
    }
  }
  let mediaQuery = $state('');
  let filteredMedia = $derived.by(() => {
    const q = mediaQuery.trim().toLowerCase();
    if (!q) return mediaLibrary;
    return mediaLibrary.filter((m) => `${m.folder || ''} ${m.name}`.toLowerCase().includes(q));
  });
  $effect(() => {
    if (tab === 'media' && mediaKind === 'video' && mediaLibrary.length === 0) api.mediaLibrary().then((l) => (mediaLibrary = l)).catch(() => {});
  });

  async function openMedia(path, goLive = false) {
    const clean = path?.trim();
    if (!clean) return;
    if (goLive && (mpvAudioOnly || isAudioFile(clean))) {
      // Sound only (music, or a video with "Audio only" ticked) plays on under the slides: it
      // neither replaces what is live nor stops when the next song goes live.
      await api.mpvPlay(clean, mpvLoop, true);
      return;
    }
    const item = mediaItem(clean);
    if (goLive) {
      await api.setLive(item, 0, null, mpvLoop);
    } else {
      await api.setPreview(item, 0);
    }
  }

  let mpvLoop = $state(false);
  let mpvAudioOnly = $state(false);

  // Stage & Props controls
  let stageMsg = $state('');
  let alertInput = $state('');

  // Omni-search palette (Ctrl+K)
  let omniOpen = $state(false);
  let omniQuery = $state('');
  let omniSongs = $state([]);
  let omniInputEl = $state(null);

  // Quick Edit modal
  let editModal = $state(null); // { songId, openlpKey, tag, rawText }

  // QR & Stage/Macros drawer modals
  let qrOpen = $state(false);
  // Tools > Phone remote: whether a password is set, and a new QR picture (and pairing code)
  // every 4 minutes while it is open (codes last 5).
  let qrAuth = $state(null);
  let qrKey = $state(0);
  $effect(() => {
    if (!qrOpen) return;
    qrKey = Date.now();
    authApi.status().then((st) => (qrAuth = st)).catch(() => (qrAuth = null));
    const timer = setInterval(() => (qrKey = Date.now()), 4 * 60 * 1000);
    return () => clearInterval(timer);
  });
  let stageModalOpen = $state(false);

  // Planning Center Services modal
  let pcoOpen = $state(false);
  let pcoStatus = $state(null);
  let pcoAppId = $state('');
  let pcoSecret = $state('');
  let pcoTypes = $state([]);
  let pcoSelectedType = $state('');
  let pcoPlans = $state([]);
  let pcoBusy = $state(false);
  let pcoMsg = $state('');

  // Derived snapshot state
  let layers = $derived(snap?.layers);
  let preview = $derived(snap?.preview);
  let live = $derived(layers?.slide);
  let service = $derived(snap?.service || []);
  let activeServiceIdx = $derived(snap?.active_service_index);
  let macros = $derived(snap?.macros || []);
  let recentPassages = $derived(snap?.recent_passages || []);
  // File > Recent Services: asked for when the menu opens. Phones and screens never get the list,
  // it names folders on this computer.
  let recentServices = $state([]);
  $effect(() => {
    if (openMenu === 'file' && isLocalConsole) {
      api.recentServices().then((list) => (recentServices = list), () => (recentServices = []));
    }
  });
  let mpv = $derived(snap?.mpv);
  let mask = $derived(layers?.mask || 'normal');
  /** The projector doesn't show the live slide (black, theme only, desktop): the live marks turn
      amber and the badge names what is on instead of saying the slide is on the screen. */
  let offAir = $derived(mask !== 'normal');
  let canUndo = $derived(snap?.can_undo || false);
  let stage = $derived(snap?.stage);
  let defaultTheme = $derived(snap?.default_theme ?? null);
  let liveTheme = $derived(snap?.live_theme ?? null);
  let previewTheme = $derived(snap?.preview_theme ?? null);
  let lang = $derived(settings?.language || 'en');
  const t = (key) => tr(lang, key);
  let allCaps = $derived(settings?.all_caps ?? false);
  const NO_TAGS = [];
  let customFormatTags = $derived(settings?.custom_format_tags ?? NO_TAGS);
  let showLibrary = $derived(settings?.show_library ?? true);
  let showPreview = $derived(settings?.show_preview ?? true);
  let showLive = $derived(settings?.show_live ?? true);
  let showService = $derived(settings?.show_service ?? true);
  let showThemes = $derived(settings?.show_themes ?? false);
  let autoLoop = $derived(snap?.auto_loop ?? { enabled: false, interval_secs: 8 });
  let previewSlide = $derived(preview?.item?.slides?.[preview?.slide_index ?? 0] ?? null);
  let liveSlide = $derived(live?.item?.slides?.[live?.slide_index ?? 0] ?? null);

  // The overlays the projector shows: an overlay meant for other outputs only (a lobby TV,
  // the stream; src/outputs.rs) is not in the Live picture.
  let projectorOverlays = $derived(
    ($snapshot?.overlays?.active ?? []).filter((o) => {
      const ids = $snapshot?.prop_targets?.[o.id];
      return !ids?.length || ids.includes('main');
    })
  );
  // Overlays and slide layouts (LayoutEditor, OverlayPanel; src/overlays.rs).
  let layoutEditor = $state(null); // { mode: 'slide', item, index, theme } | { mode: 'overlay', overlay }
  let ovSnap = $derived(snap?.overlays ?? null);
  let clockOffset = $derived(ovSnap?.now_ms ? ovSnap.now_ms - Date.now() : 0);
  let liveSlideItems = $derived(ovSnap?.live_items?.length ? { items: ovSnap.live_items, since: ovSnap.live_since_ms } : null);
  let previewSlideItems = $derived(ovSnap?.preview_items?.length ? { items: ovSnap.preview_items, since: null } : null);
  let activeOverlayIds = $derived((ovSnap?.active ?? []).map((o) => o.id));
  // Which slides have a layout (a small mark on them), reloaded when slide items change.
  let slideItemKeys = $state(new Set());
  let slideItemsVersion = $derived(ovSnap?.items_version ?? 0);
  $effect(() => {
    void slideItemsVersion;
    overlaysApi
      .index()
      .then((ix) => (slideItemKeys = indexKeys(ix)))
      .catch(() => {});
  });
  function slideHasLayout(item, idx) {
    if (!slideItemKeys.size) return false;
    const r = slideRefFor(item, idx);
    return !!r && slideItemKeys.has(slideRefKey(r));
  }
  /** Right-click on a slide in Preview, Live or the Show grid: Quick Edit (songs in the Preview and
      the Show grid), Edit layout and the team note. `where` is 'preview', 'live' or 'service' (a
      Show grid item, with its row as serviceIndex). */
  function slideMenu(e, item, idx, where, theme, serviceIndex = null) {
    if (!item || !(idx >= 0)) return;
    openContextMenu(e, 'slide', { item, idx, where, theme, serviceIndex, sl: item.slides?.[idx] });
  }
  // Team notes on slides (lib/slideNotes.js): shown here and on /stage, never on the projector.
  let teamNotes = $derived(snap?.team_notes);
  let previewNotes = $derived(notesAt(teamNotes, 'preview'));
  let liveNotes = $derived(notesAt(teamNotes, 'live'));
  let filteredThemes = $derived.by(() => {
    // The default theme sits at the top of the Themes panel (OpenLP marks it "(default)").
    const q = themeQuery.trim().toLowerCase();
    const list = q ? themes.filter((t) => t.name.toLowerCase().includes(q)) : themes;
    const d = list.find((t) => t.name === defaultTheme);
    return d ? [d, ...list.filter((t) => t !== d)] : list;
  });

  const bgPresets = [
    {
      name: 'Deep Navy',
      kind: 'gradient',
      value: 'radial-gradient(ellipse at 30% 20%, #1b2a4a 0%, #0b1020 65%, #05070e 100%)'
    },
    {
      name: 'Warm Dusk',
      kind: 'gradient',
      value: 'linear-gradient(155deg, #2d1b36 0%, #141225 55%, #090a12 100%)'
    },
    {
      name: 'Emerald Night',
      kind: 'gradient',
      value: 'radial-gradient(ellipse at 70% 20%, #103731 0%, #09161b 65%, #05090d 100%)'
    },
    {
      name: 'Pure Slate',
      kind: 'gradient',
      value: 'linear-gradient(160deg, #161822 0%, #090b10 100%)'
    }
  ];

  // onMount must stay synchronous: an async callback returns a promise, and its cleanup never runs.
  onMount(() => {
    window.addEventListener('keydown', onKeyDown);
    // Show layout: something picked here (library, a dropped song, a service item's Preview)
    // opens the preview area under the service slides.
    const offPreview = onPreviewSet(() => {
      if (layout === 'show') showPreviewOpen = true;
    });
    loadLibraries();
    return () => {
      window.removeEventListener('keydown', onKeyDown);
      offPreview();
    };
  });

  async function loadLibraries() {
    try {
      const [inf, sList, bList, cList, pStatus, tList] = await Promise.all([
        api.info(),
        api.searchSongs('', SONG_LIST_LIMIT),
        api.listBibles(),
        api.listCustom(''),
        api.pcoStatus().catch(() => null),
        api.listThemes().catch(() => [])
      ]);
      info = inf;
      songs = sList;
      bibles = bList;
      const savedSettings = await api.getSettings().catch(() => null);
      const preferred = savedSettings?.default_bible_id;
      selectedBible = bList.some((b) => b.id === preferred) ? preferred : (bList[0]?.id ?? '');
      customList = cList;
      pcoStatus = pStatus;
      themes = tList;
      autoOpenDisplay(savedSettings);
    } catch (e) {
      console.error(e);
    }
  }

  function isTypingTarget(el) {
    if (!el) return false;
    const tag = el.tagName;
    return tag === 'INPUT' || tag === 'TEXTAREA' || tag === 'SELECT' || el.isContentEditable;
  }

  // Keyboard shortcuts: a table of named actions (lib/shortcuts.js) whose keys the operator can
  // change in Settings → Configure Shortcuts. These are what each action does.
  const shortcutHandlers = {
    open_service: () => triggerImportService(),
    save_service: () => saveServiceOsz(),
    print_service: () => openPrint(),
    quick_search: () => {
      omniOpen = !omniOpen;
      if (omniOpen) {
        omniQuery = '';
        omniSongs = songs.slice(0, 8);
        setTimeout(() => omniInputEl?.focus(), 20);
      }
    },
    alerts: () => openAlerts(),
    configure: () => openSettings('general'),
    go_live: (e) => {
      // On a focused button the key presses that button instead. Not on a slide of the Preview
      // or Live list/grid: clicking one already selected it, so the key is go-live there too.
      const btn = e.target?.closest?.('button, a, [role="button"], summary');
      if ((btn && !btn.matches(SLIDE_ROWS)) || !preview?.item) return false;
      // Show layout: the Preview is only on screen while its area is open.
      if (layout === 'show' && !showPreviewOpen) return false;
      api.previewToLive();
      // Like OpenLP after "go live": the keys drive Live again, not the Preview slides.
      if (btn && e.target.closest('.deck-panel:not(.live-panel), .show-preview')) btn.blur();
    },
    next_slide: () => api.liveNext(),
    next_slide_more: () => api.liveNext(),
    prev_slide: () => api.livePrev(),
    prev_slide_more: () => api.livePrev(),
    next_item: () => stepServiceItem(1),
    next_item_more: () => stepServiceItem(1),
    prev_item: () => stepServiceItem(-1),
    prev_item_more: () => stepServiceItem(-1),
    // "." is the blank-screen key on most presentation clickers.
    blank: () => api.setMask(mask === 'black' ? 'normal' : 'black'),
    theme: () => api.setMask(mask === 'theme' ? 'normal' : 'theme'),
    desktop: () => api.setMask(mask === 'desktop' ? 'normal' : 'desktop'),
    undo_live: () => api.liveUndo(),
    delete_item: () => {
      if (selectedServiceIdx == null || !document.activeElement?.closest?.('.service-panel')) return false;
      removeServiceItem(selectedServiceIdx);
      selectedServiceIdx = null;
    },
    tag_c: () => api.liveJumpTag('C'),
    tag_b: () => api.liveJumpTag('B'),
    tag_p: () => api.liveJumpTag('P'),
    tag_i: () => api.liveJumpTag('I'),
    tag_e: () => api.liveJumpTag('E'),
    ...Object.fromEntries([1, 2, 3, 4, 5, 6, 7, 8, 9].map((n) => [`tag_v${n}`, () => api.liveJumpTag(`V${n}`)]))
  };

  // The slides in the Preview and Live panels (list rows and grid cards).
  const SLIDE_ROWS = '.deck-panel .slide-card, .deck-panel .sg-card, .show-panel .sg-card, .show-preview .sg-card';

  let shortcutBindings = $derived(effectiveBindings(settings?.shortcuts));
  let keymap = $derived(buildKeymap(shortcutBindings));

  /** The keys of an action as shown in menus and tooltips ("Ctrl+S", ". / X"), or ''. */
  function keysOf(id, all = false) {
    const keys = (shortcutBindings[id] || []).filter(Boolean).map((k) => formatCombo(k));
    return all ? keys.join(' / ') : (keys[0] ?? '');
  }
  /** "Label (key)" for a button tooltip, or just the label when the action has no key. */
  function withKeys(label, id) {
    const k = keysOf(id, true);
    return k ? `${label} (${k})` : label;
  }

  function onKeyDown(e) {
    if (e.key === 'Escape') {
      // An open menu or dialog answers Escape itself (lib/ui). What is left for the console: the
      // Show layout's preview area, then the operator's own shortcut.
      // In a text field (the library search) Escape is the field's own: it clears the search.
      if (layout === 'show' && showPreviewOpen && !isTypingTarget(e.target)) {
        // Not behind a dialog opened from the preview or the library: that dialog is what
        // Escape is about.
        if (!anyModalOpen()) {
          closeShowPreview();
          e.preventDefault();
        }
        return;
      }
      // Only when nothing was open can Escape be a shortcut (OpenLP's Show Desktop alternate).
      if (!keymap.has(comboFromEvent(e))) return;
    }
    if (runShortcut(e)) return;
    // Printing the console page itself is never useful (Ctrl+P may be rebound or blocked by a dialog).
    if ((e.metaKey || e.ctrlKey) && e.code === 'KeyP') e.preventDefault();
    // F5 / Shift+F5 come from presentation clickers ("start slideshow"): never reload the console.
    if (e.key === 'F5' && !e.metaKey && !e.ctrlKey) e.preventDefault();
  }

  // Keys that move and pick in a list. In the library (Songs, Bibles, Custom, Media, Images,
  // Presentations, Planning Center) they belong to that list and never change Live; clicker keys
  // (PgUp/PgDn, ".", F5) and the verse/blank letters still work from there.
  const LIST_KEYS = new Set(['ArrowUp', 'ArrowDown', 'ArrowLeft', 'ArrowRight', 'Enter', 'Space']);

  /** Run the action bound to this key, if it may run here. True when the key belongs to one. */
  function runShortcut(e) {
    const hit = actionForEvent(keymap, e);
    if (!hit) return false;
    const { action, combo } = hit;
    // Typing in a field never triggers a shortcut, except Ctrl/Alt/F-key ones meant to (Ctrl+S…).
    if (isTypingTarget(e.target) && !(action.fields && worksWhileTyping(combo))) return false;
    if (LIST_KEYS.has(parseCombo(combo).key) && e.target?.closest?.('.library-panel')) return false;
    // Nothing runs behind a dialog. A dialog opener (Ctrl+K, F7, Ctrl+,) may still run while its
    // own dialog is the only one open, to close or refresh it.
    const open = openDialogs();
    if (open.length && !(action.modals && open.length === 1 && open[0] === action.id)) return false;
    const run = shortcutHandlers[action.id];
    if (!run) return false;
    if (run(e) !== false) e.preventDefault();
    return true;
  }

  /** The dialogs that are open, by name (a dialog opened by a shortcut has the action's id). */
  function openDialogs() {
    const dialogs = {
      quick_search: omniOpen,
      quick_edit: !!editModal,
      note: !!noteModal,
      slide_note: !!slideNoteModal,
      qr: qrOpen,
      pco: pcoOpen,
      stage: stageModalOpen,
      configure: settingsOpen,
      shortcuts: shortcutsOpen,
      alerts: alertsOpen,
      screens: !!screenPicker,
      item_theme: !!itemThemeModal,
      about: aboutOpen,
      print_service: printOpen,
      song_editor: songEditorOpen,
      theme_editor: themeEditorOpen,
      song_maintenance: songMaintOpen,
      duplicates: duplicatesOpen,
      backups: backupsOpen,
      song_import: songImportOpen,
      song_export: songExportOpen,
      song_usage: songUsageOpen,
      chord_sheet: chordSheetSongId != null,
      bible_import: bibleImportOpen,
      theme_import: themeAsking,
      layout_editor: !!layoutEditor,
      question: !!$question
    };
    return Object.keys(dialogs).filter((k) => dialogs[k]);
  }

  function anyModalOpen() {
    return openDialogs().length > 0;
  }

  /** Next/previous service item goes live (OpenLP's next/previous service item). */
  function stepServiceItem(delta) {
    if (!service.length) return;
    const cur = activeServiceIdx ?? (delta > 0 ? -1 : service.length);
    const next = Math.max(0, Math.min(service.length - 1, cur + delta));
    if (next === activeServiceIdx) return;
    selectedServiceIdx = next;
    api.serviceSelect(next, true);
  }

  let songTimer = null;
  function onSongSearchInput() {
    clearTimeout(songTimer);
    songTimer = setTimeout(async () => {
      songs = await api.searchSongs(songQuery, SONG_LIST_LIMIT, songSearchMode);
    }, 90);
  }

  async function openSong(id, goLive = false) {
    const item = await api.getSong(id);
    if (goLive) await api.setLive(item, 0);
    else await api.setPreview(item, 0);
  }

  // What the library adds to the service. Classic appends, as OpenLP does. Show puts it right
  // after the live service item (or the selected one when nothing from the service is live), so
  // it comes up next; adding more while the same item is live places each after the one added
  // before it, so they keep the order they were added in.
  let showAddedAfter = null; // { anchor: id of the live/selected item, id: id of the last added }
  async function addToService(item) {
    const base = layout === 'show' ? (liveRow >= 0 ? liveRow : (selectedServiceIdx ?? -1)) : -1;
    if (base < 0 || base >= service.length) {
      showAddedAfter = null;
      return api.serviceAdd(item);
    }
    const anchor = service[base].id;
    let pos = base + 1;
    if (showAddedAfter?.anchor === anchor) {
      const at = service.findIndex((s) => s.id === showAddedAfter.id);
      if (at >= pos) pos = at + 1;
    }
    const snap = pos >= service.length ? await api.serviceAdd(item) : await api.serviceInsert(pos, item);
    const added = snap?.service?.[Math.min(pos, (snap?.service?.length ?? 1) - 1)];
    showAddedAfter = added ? { anchor, id: added.id } : null;
    return snap;
  }

  async function addSongToService(id) {
    const item = await api.getSong(id);
    await addToService(item);
  }

  function openSongEditor(id = null) {
    songEditorId = id;
    songEditorOpen = true;
  }

  async function onSongSaved(res) {
    songs = await api.searchSongs(songQuery, SONG_LIST_LIMIT, songSearchMode);
    if (res?.item) {
      await api.setPreview(res.item, 0);
    }
  }

  async function removeSong(s) {
    if (!(await ask(t('confirm_delete_song').replace('{title}', s.title), t('delete_song')))) return;
    await api.deleteSong(s.id);
    songs = await api.searchSongs(songQuery, SONG_LIST_LIMIT, songSearchMode);
  }

  // From Settings > Themes the editor takes the place of Settings, and gives it back.
  let settingsAfterTheme = false;
  function openThemeEditor(name = null) {
    settingsAfterTheme = settingsOpen;
    settingsOpen = false;
    themeEditorName = name;
    themeEditorOpen = true;
  }
  function closeThemeEditor() {
    themeEditorOpen = false;
    if (settingsAfterTheme) openSettings('appearance');
    settingsAfterTheme = false;
  }

  async function onThemeSaved(name) {
    themes = await api.listThemes();
    if (name) selectedThemeName = name;
  }

  /** Themes panel click: plain = one theme, Ctrl/Cmd = add or remove, Shift = range. */
  function clickTheme(e, name) {
    if (e.ctrlKey || e.metaKey) {
      const base = themeMulti.length ? themeMulti : selectedThemeName ? [selectedThemeName] : [];
      themeMulti = base.includes(name) ? base.filter((n) => n !== name) : [...base, name];
    } else if (e.shiftKey && selectedThemeName) {
      const names = filteredThemes.map((th) => th.name);
      const a = names.indexOf(selectedThemeName);
      const b = names.indexOf(name);
      if (a >= 0 && b >= 0) {
        themeMulti = names.slice(Math.min(a, b), Math.max(a, b) + 1);
        return; // the first clicked one stays the anchor
      }
    } else {
      themeMulti = [];
    }
    selectedThemeName = name;
  }

  function exportSelectedThemes(name = null) {
    openMenu = null;
    const picked = themeMulti.length ? themeMulti : selectedThemeName ? [selectedThemeName] : [];
    themeTransfer?.exportThemes(name && !picked.includes(name) ? [name] : picked);
  }

  function importThemeFiles() {
    openMenu = null;
    themeTransfer?.importThemes();
  }

  async function onThemesImported(name) {
    themes = await api.listThemes();
    if (name) {
      selectedThemeName = name;
      themeMulti = [];
      themeQuery = '';
      await tick();
      document.querySelector('.themes-list .theme-row.selected')?.scrollIntoView({ block: 'nearest' });
    }
  }

  /** OpenLP's Delete Theme: asks first; the default theme and themes in use are refused. */
  async function deleteTheme(name) {
    if (!name || !(await ask(t('confirm_delete_theme').replace('{name}', name), t('delete_theme')))) return;
    try {
      const r = await api.deleteTheme(name);
      if (!r.ok) {
        const u = r.in_use || {};
        const why = [
          u.default && t('theme_in_use_default'),
          u.songs && t('theme_in_use_songs').replace('{n}', String(u.songs)),
          u.custom && t('theme_in_use_custom').replace('{n}', String(u.custom)),
          u.bibles && t('theme_in_use_bibles'),
          u.images && t('theme_in_use_images')
        ].filter(Boolean);
        alert([t('theme_in_use').replace('{name}', name), ...why].join('\n'));
        return;
      }
      if (selectedThemeName === name) selectedThemeName = null;
      themeMulti = themeMulti.filter((n) => n !== name);
      themes = await api.listThemes();
    } catch (e) {
      alert(`${t('delete_theme')}: ${e.message}`);
    }
  }

  async function duplicateSelectedTheme(name) {
    const newName = prompt(t('duplicate_theme_prompt'), `${name} ${t('copy_suffix')}`);
    if (!newName || !newName.trim()) return;
    await api.duplicateTheme(name, newName.trim());
    themes = await api.listThemes();
  }

  /** OpenLP "Auto play slides Loop/Once": toggles; the delay defaults to the Live delay. */
  function setItemAutoPlay(idx, item, mode) {
    const cur = item.auto_play?.mode || 'off';
    const next = cur === mode ? 'off' : mode;
    api.serviceAutoPlay(idx, next, item.auto_play?.interval_secs || loopInterval);
  }
  function setItemAutoPlayDelay(idx, item) {
    const v = prompt(t('auto_play_delay_prompt'), String(item.auto_play?.interval_secs || loopInterval));
    if (v == null) return;
    const secs = Math.max(0, Math.min(180, Math.round(Number(v) || 0)));
    // As OpenLP: a delay turns Loop on, a delay of 0 turns auto play off.
    const mode = secs === 0 ? 'off' : item.auto_play?.mode && item.auto_play.mode !== 'off' ? item.auto_play.mode : 'loop';
    api.serviceAutoPlay(idx, mode, secs);
  }
  function item_delay_label(item) {
    return item.auto_play?.mode && item.auto_play.mode !== 'off' ? ` (${item.auto_play.interval_secs}s)` : '';
  }

  function openContextMenu(e, kind, target) {
    e.preventDefault();
    e.stopPropagation();
    // The menu key (or Shift+F10) starts in the menu; the mouse doesn't, so the slide keys go on.
    ctxMenu = { x: e.clientX, y: e.clientY, kind, target, byKey: e.button !== 2 && !e.ctrlKey };
  }

  async function saveServiceNoteModal() {
    if (!noteModal) return;
    await api.serviceNotes(noteModal.index, noteModal.notes);
    noteModal = null;
  }

  // --- Drag-and-Drop Helpers ---
  function startDrag(e, payload) {
    dragPayload = payload;
    try {
      e.dataTransfer.effectAllowed = 'copyMove';
      e.dataTransfer.setData('application/x-openworship', JSON.stringify(payload));
    } catch {
      // ignore
    }
  }

  function endDrag() {
    dragPayload = null;
    dropTarget = null;
  }

  function allowDrop(e, zone) {
    if (!dragPayload) return;
    e.preventDefault();
    dropTarget = zone;
  }

  async function resolveDraggedItem(payload) {
    if (!payload) return null;
    if (payload.resolve) return await payload.resolve(); // e.g. Planning Center items, built on drop
    if (payload.type === 'song') return await api.getSong(payload.id);
    if (payload.type === 'custom') return await api.getCustom(payload.id);
    if (payload.type === 'bible_recent') {
      return await recentPassageItem(payload.rec);
    }
    if (payload.type === 'bible_hit') {
      if (selectedBibleIndices.includes(payload.idx) && selectedBibleIndices.length > 1) {
        return await passageFromHits([...selectedBibleIndices].sort((a, b) => a - b).map((i) => bibleTextResults[i]));
      }
      const m = payload.meta;
      return await api.biblePassage(m.bible_id, [[m.book_id, m.chapter, m.verse]], secondBible);
    }
    if (payload.type === 'service') return service[payload.index] || null;
    // Images/Presentations library rows build their item on drop.
    if (payload.type === 'built') return await payload.build();
    return null;
  }

  async function handleDropPreview(e) {
    e.preventDefault();
    const p = dragPayload;
    endDrag();
    if (!p) return;
    if (p.type === 'theme') {
      await api.applyItemTheme('preview', p.name);
      return;
    }
    const item = await resolveDraggedItem(p);
    if (item) await api.setPreview(item, 0);
  }

  async function handleDropLive(e) {
    e.preventDefault();
    const p = dragPayload;
    endDrag();
    if (!p) return;
    if (p.type === 'theme') {
      await api.applyItemTheme('live', p.name);
      return;
    }
    if (p.type === 'service') {
      await api.serviceSelect(p.index, true);
      return;
    }
    const item = await resolveDraggedItem(p);
    if (item) await api.setLive(item, 0);
  }

  async function handleDropService(e, insertAt = null) {
    e.preventDefault();
    e.stopPropagation();
    const p = dragPayload;
    endDrag();
    if (!p) return;
    if (p.type === 'theme') {
      if (insertAt != null) await api.applyItemTheme('service', p.name, insertAt);
      return;
    }
    if (p.type === 'service') {
      const target = insertAt != null ? insertAt : service.length - 1;
      if (p.index !== target && target >= 0 && target < service.length) {
        await api.serviceMove(p.index, target);
        selectedServiceIdx = target;
      }
      return;
    }
    const item = await resolveDraggedItem(p);
    if (!item) return;
    if (insertAt != null) await api.serviceInsert(insertAt, item);
    else await api.serviceAdd(item);
  }

  function selectBibleRow(idx, e) {
    if (e?.shiftKey && lastBibleAnchor != null) {
      const lo = Math.min(lastBibleAnchor, idx);
      const hi = Math.max(lastBibleAnchor, idx);
      const range = [];
      for (let i = lo; i <= hi; i++) range.push(i);
      selectedBibleIndices = range;
    } else if (e?.metaKey || e?.ctrlKey) {
      if (selectedBibleIndices.includes(idx)) {
        selectedBibleIndices = selectedBibleIndices.filter((i) => i !== idx);
      } else {
        selectedBibleIndices = [...selectedBibleIndices, idx].sort((a, b) => a - b);
      }
      lastBibleAnchor = idx;
    } else {
      selectedBibleIndices = [idx];
      lastBibleAnchor = idx;
    }
  }

  /** Turn a list of verse hits into one passage item, keeping exactly those verses (gaps included). */
  async function passageFromHits(hits) {
    const metas = hits.map((h) => h.bible_meta).filter(Boolean);
    if (metas.length === 0) return null;
    return await api.biblePassage(
      metas[0].bible_id,
      metas.map((m) => [m.book_id, m.chapter, m.verse]),
      secondBible
    );
  }

  async function buildItemFromBibleSelection(fallbackIdx = null) {
    let indices;
    if (selectedBibleIndices.length > 0) indices = [...selectedBibleIndices].sort((a, b) => a - b);
    else if (fallbackIdx != null) indices = [fallbackIdx];
    else if (bibleResultsArePassage) indices = bibleTextResults.map((_, i) => i);
    else {
      // A word search: never send every hit at once; make the operator pick.
      bibleStatus = t('bible_pick_verses');
      return null;
    }
    const picked = indices.map((i) => bibleTextResults[i]).filter(Boolean);
    if (picked.length === 0) return null;
    return await passageFromHits(picked);
  }

  async function sendSelectedVerses(mode = 'preview', fallbackIdx = null) {
    const item = await buildItemFromBibleSelection(fallbackIdx);
    if (!item) return;
    if (mode === 'live') await api.setLive(item, 0);
    else if (mode === 'service') await addToService(item);
    else await api.setPreview(item, 0);
  }

  async function lookupBible(goLive = false) {
    const q = bibleInput.trim();
    if (!selectedBible || !q) return;
    bibleStatus = '';
    const keep = bibleKeepResults && bibleTextResults.length > 0;
    if (!keep) {
      selectedBibleIndices = [];
      lastBibleAnchor = null;
    }
    try {
      const [hits, passage] = await Promise.all([
        api.searchBibleText(selectedBible, q, 200),
        api.lookupBibleRef(selectedBible, q, secondBible).catch(() => null)
      ]);
      if (keep) {
        const seen = new Set(bibleTextResults.map((h) => h.id));
        bibleTextResults = [...bibleTextResults, ...hits.filter((h) => !seen.has(h.id))];
        bibleResultsArePassage = bibleResultsArePassage && !!passage;
      } else {
        bibleTextResults = hits;
        bibleResultsArePassage = !!passage;
      }
      const n = bibleTextResults.length;
      if (n === 0) {
        const info = bibles.find((b) => b.id === selectedBible);
        const webKey = settings?.web_bible_mode === 'off' ? 'bible_web_off' : 'bible_web_partial';
        bibleStatus = info?.download_source && looksLikeReference(q)
          ? t(webKey).replaceAll('{source}', info.download_source).replace('{count}', String(info.verse_count))
          : t('bible_no_results');
        return;
      }
      const count = `${n} ${t(n === 1 ? 'verse_one' : 'verse_many')}`;
      bibleStatus = passage && !keep ? `${passage.title} · ${count}` : `${count}${hits.length >= 200 ? ' (200+)' : ''}`;
      if (goLive) {
        if (keep || !passage) await sendSelectedVerses('live');
        else await api.setLive(passage, 0);
      }
    } catch (e) {
      if (!keep) bibleTextResults = [];
      bibleStatus = `${t('bible_no_results')} (${e.message})`;
    }
  }

  /** "Йоан 3:16", "1 Кор 13" — a book name followed by a chapter number. */
  function looksLikeReference(q) {
    return /\S\s*\d+\s*([:,.]\s*\d+)?/.test(q) && /^\s*\d?\s*\p{L}/u.test(q);
  }

  function clearBibleResults() {
    bibleTextResults = [];
    selectedBibleIndices = [];
    lastBibleAnchor = null;
    bibleStatus = '';
    bibleResultsArePassage = false;
  }

  async function addBibleToService() {
    if (bibleTextResults.length > 0) {
      await sendSelectedVerses('service');
      return;
    }
    const q = bibleInput.trim();
    if (!selectedBible || !q) return;
    try {
      const item = await api.lookupBibleRef(selectedBible, q, secondBible);
      await addToService(item);
      bibleStatus = `${t('added')}: ${item.title}`;
    } catch {
      bibleStatus = t('bible_invalid_ref');
    }
  }

  function recentPassageItem(rec) {
    if (rec.verses?.length) return api.biblePassage(rec.bible_id, rec.verses);
    return api.lookupBibleByIds(rec.bible_id, rec.book_id, rec.chapter, rec.start_verse, rec.end_verse);
  }

  async function openRecentPassage(rec, goLive = false) {
    const item = await recentPassageItem(rec);
    if (goLive) await api.setLive(item, 0);
    else await api.setPreview(item, 0);
  }

  async function openBibleHit(slide, goLive = false) {
    const meta = slide.bible_meta;
    if (!meta) return;
    const item = await api.lookupBibleByIds(
      meta.bible_id,
      meta.book_id,
      meta.chapter,
      meta.verse,
      meta.verse
    );
    if (goLive) await api.setLive(item, 0);
    else await api.setPreview(item, 0);
  }

  /** Split editor text into slides: a blank line or a line with [===] starts a new slide. */

  function newCustom() {
    customDraft = { id: null, title: '', text: '', credits: '', theme_name: '' };
  }

  async function editCustom(id) {
    const item = await api.getCustom(id);
    tab = 'custom';
    customDraft = {
      id,
      title: item.title,
      text: customSlidesToText(item.slides.map((sl) => sl.raw_text)),
      credits: item.subtitle || '',
      theme_name: item.theme_name || ''
    };
  }

  async function saveCustomDraft() {
    const d = customDraft;
    if (!d || !d.title.trim()) return;
    const slides = customTextToSlides(d.text);
    if (slides.length === 0) return;
    const item = d.id == null
      ? await api.createCustom(d.title.trim(), slides, d.credits, d.theme_name)
      : await api.updateCustom(d.id, d.title.trim(), slides, d.credits, d.theme_name);
    customList = await api.listCustom('');
    customDraft = null;
    await api.setPreview(item, 0);
  }

  async function removeCustom(c) {
    if (!(await ask(t('confirm_delete_custom').replace('{title}', c.title), t('ask_delete_slide')))) return;
    await api.deleteCustom(c.id);
    customList = await api.listCustom('');
  }

  async function openCustom(id, goLive = false) {
    const item = await api.getCustom(id);
    if (goLive) await api.setLive(item, 0);
    else await api.setPreview(item, 0);
  }

  async function addCustomToService(id) {
    const item = await api.getCustom(id);
    await addToService(item);
  }

  // Omni-search handlers
  let omniTimer = null;
  function onOmniInput() {
    clearTimeout(omniTimer);
    omniTimer = setTimeout(async () => {
      omniSongs = await api.searchSongs(omniQuery, 8);
    }, 60);
  }

  async function onOmniSubmit(e) {
    if (e.key !== 'Enter') return;
    e.preventDefault();
    const goLive = e.shiftKey;
    const q = omniQuery.trim();
    if (!q) return;

    // Try Bible reference first if it contains a digit
    if (selectedBible && /\d/.test(q)) {
      try {
        const item = await api.lookupBibleRef(selectedBible, q);
        if (goLive) await api.setLive(item, 0);
        else await api.setPreview(item, 0);
        omniOpen = false;
        return;
      } catch {
        // fall through to song
      }
    }
    if (omniSongs.length > 0) {
      await openSong(omniSongs[0].id, goLive);
      omniOpen = false;
    }
  }

  // Preview / Live slides as OpenLP's list or as a grid of cards, chosen per panel (remembered).
  let previewView = $state(loadSlidePref('preview', 'view', SLIDE_VIEWS, 'list'));
  let liveView = $state(loadSlidePref('live', 'view', SLIDE_VIEWS, 'list'));
  let previewCardSize = $state(loadSlidePref('preview', 'size', GRID_SIZES, 'm'));
  let liveCardSize = $state(loadSlidePref('live', 'size', GRID_SIZES, 'm'));

  // Console layout, chosen per device in View → Layout (lib/showLayout.js): Classic (OpenLP's
  // panels, the default) or Show (the whole service as one scrolling grid of slides).
  let layout = $state(loadLayout());
  // Show: the preview area under the service slides (opens when something is picked here).
  let showPreviewOpen = $state(false);
  let showCardSize = $state(loadSlidePref('show', 'size', GRID_SIZES, 'm'));
  let showScrollEl = $state(null);
  // Show: the library's share of the left column, the preview's share of the middle one.
  let showSplit = $state({ library: loadSplit('library'), preview: loadSplit('preview') });

  function setLayout(v) {
    openMenu = null;
    layout = v;
    saveLayout(v);
    if (v !== 'show') showPreviewOpen = false;
  }
  function closeShowPreview() {
    showPreviewOpen = false;
    // Focus left inside the closed area would leave the keys nowhere useful.
    if (document.activeElement === document.body || !document.activeElement?.isConnected) return;
    if (document.activeElement.closest?.('.show-preview')) document.activeElement.blur();
  }

  /** Dragging a Show split bar. `pane` ('library' or 'preview') is the pane below the bar; its
      share follows the pointer and is remembered on release. */
  function startSplit(e, pane) {
    if (e.button !== 0) return;
    e.preventDefault();
    const bar = e.currentTarget;
    const box = bar.parentElement.getBoundingClientRect();
    bar.setPointerCapture(e.pointerId);
    let frame = 0;
    let y = e.clientY;
    const apply = () => {
      frame = 0;
      const f = (y - box.top) / box.height;
      const v = clampSplit(1 - f);
      if (v != null && v !== showSplit[pane]) showSplit = { ...showSplit, [pane]: v };
    };
    const move = (ev) => {
      y = ev.clientY;
      if (!frame) frame = requestAnimationFrame(apply);
    };
    const done = () => {
      cancelAnimationFrame(frame);
      apply();
      bar.removeEventListener('pointermove', move);
      bar.removeEventListener('pointerup', done);
      bar.removeEventListener('pointercancel', done);
      saveSplit(pane, showSplit[pane]);
    };
    bar.addEventListener('pointermove', move);
    bar.addEventListener('pointerup', done);
    bar.addEventListener('pointercancel', done);
  }
  /** The split bar from the keyboard: arrows move it, Home / End to the ends. The keys stay
      here (Up / Down are also Live's slide keys). */
  function splitKey(e, pane) {
    const step = { ArrowUp: -0.05, ArrowDown: 0.05, PageUp: -0.2, PageDown: 0.2, Home: -1, End: 1 }[e.key];
    if (step == null) return;
    e.preventDefault();
    e.stopPropagation();
    const v = clampSplit(showSplit[pane] - step);
    showSplit = { ...showSplit, [pane]: v };
    saveSplit(pane, v);
  }
  function setShowCardSize(sz) {
    showCardSize = sz;
    saveSlidePref('show', 'size', sz);
  }

  // The section jump bar (both layouts): one button per section of the live song.
  let sections = $derived(sectionButtons(live?.item));
  let liveSectionKey = $derived(sectionKeyAt(live?.item, live?.slide_index ?? 0));
  /** The server picks the repetition: the closest one at or before the live slide, or the very
      next slide when that starts it (state.rs section_jump_target), as the keys do. */
  function jumpToSection(b) {
    if (!live?.item) return;
    api.liveJumpTag(b.tag);
  }
  /** The key that reaches each section button, shown on it: { sectionKey: "1" | "C" ... }. */
  let sectionKeys = $derived.by(() => {
    const ids = sectionKeyActions(sections, SHORTCUT_ACTIONS);
    return Object.fromEntries(Object.entries(ids).map(([k, id]) => [k, keysOf(id)]).filter(([, v]) => v));
  });
  /** Keeps the live section's button in sight when the bar scrolls sideways (an attachment:
      it runs again when the live section changes). */
  function keepActiveSection(node) {
    void liveSectionKey;
    const raf = requestAnimationFrame(() => {
      const btn = node.querySelector('.section-btn.active');
      if (!btn || node.scrollWidth <= node.clientWidth) return;
      const l = btn.offsetLeft;
      const r = l + btn.offsetWidth;
      if (l < node.scrollLeft) node.scrollLeft = l - 8;
      else if (r > node.scrollLeft + node.clientWidth) node.scrollLeft = r - node.clientWidth + 8;
    });
    return () => cancelAnimationFrame(raf);
  }

  /** A panel toolbar that doesn't fit its panel (a 1280x800 laptop, longer Bulgarian labels)
      first moves its buttons closer ('tight'), then shows its labelled buttons as icons with the
      label in the tooltip ('icons-only'). Measured, not guessed, so it holds for any language
      and window. Checked again only when the toolbar's size or content changes, at most once a
      frame: measuring forces a layout, which must not happen in the middle of every update while
      the console loads (that cost ~50 ms of load time at 4x CPU throttle). */
  function fitToolbar(node) {
    const fits = () => node.scrollWidth <= node.clientWidth + 1;
    let frame = 0;
    const fit = () => {
      frame = 0;
      if (!node.isConnected) return;
      const tight = node.classList.contains('tight');
      // Already fitting without help: nothing to change, nothing more to measure.
      if (!tight && fits()) return;
      node.classList.remove('tight', 'icons-only');
      if (fits()) return;
      node.classList.add('tight');
      if (!fits()) node.classList.add('icons-only');
    };
    const later = () => {
      if (!frame) frame = requestAnimationFrame(fit);
    };
    const ro = new ResizeObserver(later);
    ro.observe(node);
    const mo = new MutationObserver(later);
    mo.observe(node, { childList: true, subtree: true, characterData: true });
    return () => {
      cancelAnimationFrame(frame);
      ro.disconnect();
      mo.disconnect();
    };
  }

  // Show layout: which service row is live, what comes next, and what a click on a slide does.
  let liveRow = $derived(liveServiceIndex(service, activeServiceIdx, live?.item));
  let upNext = $derived(layout === 'show' ? nextSlide(service, liveRow, live?.item, live?.slide_index ?? 0) : null);
  let upNextItem = $derived(
    upNext ? { id: `next|${upNext.item.id}|${upNext.index}`, kind: upNext.item.kind, title: upNext.item.title, media_path: upNext.item.media_path, slides: [upNext.slide] } : null
  );

  function showSelect(row, idx) {
    const a = showClick(service, row, idx, liveRow);
    if (!a) return;
    if (a.type === 'slide') api.liveSelectSlide(a.index);
    else api.setLive(a.item, a.index, a.serviceIndex);
  }
  /** Service manager click in Show: bring that item's slides to the top of the grid. */
  function scrollShowTo(row) {
    if (layout !== 'show') return;
    showScrollEl?.querySelector(`.show-block[data-row="${row}"]`)?.scrollIntoView({ block: 'start' });
  }

  // Card backgrounds and text colours in the Show grid come from each item's own theme (as the
  // server resolves it), fetched once per theme name in use; edited themes are fetched again.
  // The list of names is kept as the same array while it doesn't change, so the fetch below runs
  // when the service or the themes change, not on every Live step. A theme that fails to load
  // (deleted, renamed) is not asked for again until the theme list changes.
  let showThemeCache = $state({});
  let themeNameSet = $derived(new Set(themes.map((th) => th.name)));
  let lastShowThemeNames = [];
  let showItemThemes = $derived.by(() => {
    const names = layout === 'show' ? service.map((it) => itemThemeName(it, settings, (n) => themeNameSet.has(n))) : [];
    return (lastShowThemeNames = keepEqual(lastShowThemeNames, names));
  });
  const showThemeRequests = new Set();
  let showThemeFailed = new Set();
  let showThemesOf = null; // the theme list the cache belongs to
  $effect(() => {
    const names = showItemThemes;
    const list = themes;
    untrack(() => {
      if (list !== showThemesOf) {
        showThemesOf = list;
        showThemeCache = {};
        showThemeFailed = new Set();
        showThemeRequests.clear();
      }
      for (const n of names) {
        if (!n || showThemeCache[n] || showThemeRequests.has(n) || showThemeFailed.has(n)) continue;
        showThemeRequests.add(n);
        api
          .getTheme(n)
          .then((th) => {
            if (showThemesOf === list) showThemeCache = { ...showThemeCache, [n]: th };
          })
          .catch(() => {
            if (showThemesOf === list) showThemeFailed.add(n);
          })
          .finally(() => {
            if (showThemesOf === list) showThemeRequests.delete(n);
          });
      }
    });
  });
  function showThemeFor(row) {
    if (row === liveRow && liveTheme) return liveTheme;
    const n = showItemThemes[row];
    return n ? (showThemeCache[n] ?? null) : null;
  }
  /** Right-click on a Preview slide (list row or grid card): the slide menu. */
  function previewSlideMenu(e, sl, idx) {
    if (!preview?.item) return;
    slideMenu(e, preview.item, idx, 'preview', previewTheme);
  }
  /** Right-click on a Live slide (list row or grid card): the slide menu. */
  function liveSlideMenu(e, sl, idx) {
    if (!live?.item) return;
    slideMenu(e, live.item, idx, 'live', liveTheme);
  }
  function openSlideNote({ where, item, sl, idx, serviceIndex = null }) {
    if (!item) return;
    const notes = where === 'preview' ? previewNotes : where === 'live' ? liveNotes : notesAt(teamNotes, where, serviceIndex);
    slideNoteModal = { where, serviceIndex, idx, tag: sl?.tag || String(idx + 1), title: item.title, note: noteOf(notes, idx), was: noteOf(notes, idx), had: !!noteOf(notes, idx), scope: noteScope(item, idx) };
  }
  async function saveSlideNote(note = slideNoteModal?.note ?? '') {
    if (!slideNoteModal) return;
    const m = slideNoteModal;
    try {
      await api.setSlideNote(m.where, m.idx, note, m.serviceIndex);
      slideNoteModal = null;
    } catch (e) {
      alert(`${t('team_note_failed')}: ${e.message}`);
    }
  }

  // Quick Edit
  function openQuickEdit(item, slide) {
    if (!item?.source_id || !slide?.openlp_key) return;
    editModal = {
      songId: item.source_id,
      openlpKey: slide.openlp_key,
      tag: slide.tag,
      rawText: slide.raw_text,
      originalRawText: slide.raw_text
    };
  }

  // The small editors ask before they throw typed text away, as the song editor does.
  const discard = async (changed) => !changed || (await ask(t('discard_changes'), t('ask_discard'), { no: t('ask_keep_editing') }));
  async function closeQuickEdit() {
    if (await discard(editModal.rawText !== editModal.originalRawText)) editModal = null;
  }
  async function closeNote() {
    if (await discard(noteModal.notes !== (service[noteModal.index]?.notes || ''))) noteModal = null;
  }
  async function closeSlideNote() {
    if (await discard(slideNoteModal.note !== slideNoteModal.was)) slideNoteModal = null;
  }

  async function saveQuickEdit() {
    if (!editModal) return;
    await api.quickEditSong(editModal.songId, editModal.openlpKey, editModal.rawText, editModal.originalRawText);
    editModal = null;
  }

  // Stage / Props helpers
  async function sendStageMessage() {
    await api.updateStage({
      ...stage,
      message: stageMsg.trim() ? stageMsg.trim() : null
    });
  }

  async function toggleStageChords() {
    await api.updateStage({ ...stage, show_chords: !stage?.show_chords });
  }


  async function setAlert() {
    await api.showAlert(alertInput.trim() ? alertInput.trim() : null);
  }

  async function applyBgPreset(preset) {
    await api.updateMediaLayer({
      ...layers.media,
      kind: preset.kind,
      value: preset.value
    });
  }

  async function updateDim(e) {
    const dim = Number(e.target.value) / 100;
    await api.updateMediaLayer({ ...layers.media, dim });
  }

  // Planning Center Services helpers
  /** File > Import > Planning Center: its tab in the library, or first the connection. */
  function openPco() {
    openMenu = null;
    if (!pcoStatus?.configured) return openPcoModal();
    if (layout !== 'show' && !showLibrary) toggleViewSetting('show_library');
    tab = 'pco';
  }

  async function openPcoModal() {
    pcoOpen = true;
    pcoMsg = '';
    pcoStatus = await api.pcoStatus().catch(() => pcoStatus);
    if (pcoStatus?.configured) {
      await loadPcoTypes();
    }
  }

  async function savePcoConfig() {
    pcoBusy = true;
    pcoMsg = '';
    try {
      const res = await api.pcoSaveConfig(pcoAppId, pcoSecret);
      pcoStatus = res.status;
      pcoTypes = res.service_types || [];
      pcoSecret = '';
      if (pcoTypes.length > 0) {
        pcoSelectedType = pcoTypes[0].id;
        await loadPcoPlans(pcoSelectedType);
      }
      pcoMsg = t('pco_connected_types').replace('{n}', String(pcoTypes.length)) + pcoOpenlpNote(res.status);
    } catch (e) {
      pcoMsg = t('error_msg').replace('{msg}', e.message);
    } finally {
      pcoBusy = false;
    }
  }

  async function disconnectPco() {
    pcoStatus = await api.pcoDisconnect();
    if (tab === 'pco') tab = 'songs';
    pcoTypes = [];
    pcoPlans = [];
    pcoSelectedType = '';
    pcoMsg = t('pco_disconnected') + pcoOpenlpNote(pcoStatus);
  }

  // OpenLP's settings couldn't be changed (OpenWorship's own copy was).
  function pcoOpenlpNote(st) {
    return st?.openlp_error ? ' ' + t('pco_openlp_write_failed').replace('{msg}', st.openlp_error) : '';
  }

  async function loadPcoTypes() {
    pcoBusy = true;
    try {
      pcoTypes = await api.pcoServiceTypes();
      if (pcoTypes.length > 0 && !pcoSelectedType) {
        pcoSelectedType = pcoTypes[0].id;
      }
      if (pcoSelectedType) {
        await loadPcoPlans(pcoSelectedType);
      }
    } catch (e) {
      pcoMsg = t('error_msg').replace('{msg}', e.message);
    } finally {
      pcoBusy = false;
    }
  }

  async function loadPcoPlans(typeId) {
    if (!typeId) return;
    pcoBusy = true;
    try {
      pcoPlans = await api.pcoPlans(typeId);
    } catch (e) {
      pcoMsg = t('error_msg').replace('{msg}', e.message);
    } finally {
      pcoBusy = false;
    }
  }

  async function syncPcoPlan(plan, replace = true) {
    pcoBusy = true;
    pcoMsg = '';
    try {
      const res = await api.pcoSync(
        pcoSelectedType,
        plan.id,
        plan.title,
        plan.dates,
        replace
      );
      pcoStatus = res.status;
      const r = res.report;
      pcoMsg = t('pco_synced')
        .replace('{total}', String(r.total_items))
        .replace('{songs}', String(r.matched_local_songs))
        .replace('{bibles}', String(r.matched_bibles))
        .replace('{pco}', String(r.imported_from_pco));
    } catch (e) {
      pcoMsg = t('pco_sync_error').replace('{msg}', e.message);
    } finally {
      pcoBusy = false;
    }
  }

  async function resyncPco() {
    pcoBusy = true;
    try {
      const res = await api.pcoResync();
      pcoStatus = res.status;
    } catch (e) {
      alert(t('pco_error').replace('{msg}', e.message));
    } finally {
      pcoBusy = false;
    }
  }

  function openPrint() {
    openMenu = null;
    printOpen = true;
  }

  function openSettings(tabName = 'general') {
    openMenu = null;
    settingsTab = tabName;
    settingsOpen = true;
  }

  async function toggleViewSetting(key) {
    openMenu = null;
    if (!settings) return;
    await api.saveSettings({ [key]: !settings[key] });
  }

  /** Start an empty service, asking first if the current one has items (OpenLP asks to save). */
  async function newService() {
    openMenu = null;
    if (service.length > 0 && serviceModified && !(await ask(t('confirm_new_service').replace('{n}', String(service.length)), t('ask_new_service')))) return;
    await api.serviceClear();
    selectedServiceIdx = null;
    expandedService = {};
  }

  /** Saving or opening a service file: with videos in it, that takes a while (OpenLP shows the
      busy cursor too). A second Ctrl+S or Ctrl+O waits for the first to end. */
  let serviceFileBusy = false;
  async function withServiceFile(work) {
    if (serviceFileBusy) return;
    serviceFileBusy = true;
    document.documentElement.style.cursor = 'progress';
    try {
      await work();
    } finally {
      serviceFileBusy = false;
      document.documentElement.style.cursor = '';
    }
  }

  /** Save the service as an OpenLP .osz (opens in OpenLP 3 too). */
  async function saveServiceOsz() {
    openMenu = null;
    await withServiceFile(async () => {
      let made;
      try {
        made = await api.exportOsz();
      } catch (e) {
        alert(`${t('save_failed')}: ${e.message}`);
        return;
      }
      const a = document.createElement('a');
      a.href = api.exportOszUrl(made.id);
      a.download = made.name;
      a.click();
      if (made.skipped.length) alert(`${t('osz_media_skipped')}\n\n${made.skipped.join('\n')}`);
    });
  }

  async function confirmReplaceModifiedService() {
    if (service.length > 0 && serviceModified) {
      return ask(t('confirm_replace_service').replace('{n}', String(service.length)), t('ask_open_service'));
    }
    return true;
  }

  /** After a service file replaced the service: what came with it, and nothing selected. */
  function openedService(res) {
    if (res.cancelled) return;
    if (res.added_songs?.length) refreshSongs();
    if (res.skipped?.length) alert(`${t('osz_items_skipped')}\n\n${res.skipped.join('\n')}`);
    selectedServiceIdx = null;
    expandedService = {};
  }

  /** Open an OpenLP .osz (via native picker on this computer so Recent Services remembers it,
      or via browser file upload on remote devices). */
  async function triggerImportService() {
    openMenu = null;
    if (isLocalConsole) {
      if (!(await confirmReplaceModifiedService())) return;
      let noDialog = false;
      await withServiceFile(async () => {
        try {
          openedService(await api.openLocalService('replace'));
        } catch (e) {
          // No system dialog here (a Linux without zenity or kdialog): the browser's own.
          if (e.status === 501) noDialog = true;
          else alert(`${t('invalid_service_file')}: ${e.message}`);
        }
      });
      if (!noDialog) return;
    }
    const input = document.createElement('input');
    input.type = 'file';
    input.accept = '.osz,.oszl,.osj,.json';
    input.onchange = async () => {
      const file = input.files?.[0];
      if (!file) return;
      if (!(await confirmReplaceModifiedService())) return;
      try {
        if (/\.json$/i.test(file.name) && !/\.osj$/i.test(file.name)) {
          const items = JSON.parse(await file.text());
          if (!Array.isArray(items)) throw new Error('not a service list');
          await api.serviceClear();
          for (const it of items) await api.serviceAdd(it);
          await api.serviceMarkSaved();
        } else {
          await withServiceFile(async () => {
            const res = await api.importOsz(file);
            if (res.added_songs?.length) refreshSongs();
            if (res.skipped?.length) alert(`${t('osz_items_skipped')}\n\n${res.skipped.join('\n')}`);
          });
        }
        selectedServiceIdx = null;
        expandedService = {};
      } catch (e) {
        alert(`${t('invalid_service_file')}: ${e.message}`);
      }
    };
    input.click();
  }

  async function openRecentService(path) {
    openMenu = null;
    if (!(await confirmReplaceModifiedService())) return;
    await withServiceFile(async () => {
      try {
        openedService(await api.openRecentService(path, 'replace'));
      } catch (e) {
        alert(`${t('recent_service_open_failed')}: ${e.message}`);
      }
    });
  }

  async function clearRecentServices() {
    openMenu = null;
    try {
      await api.clearRecentServices();
    } catch (e) {
      alert(e.message);
    }
  }

  function toggleServiceExpand(item, e) {
    e?.stopPropagation();
    expandedService = { ...expandedService, [item.id]: !expandedService[item.id] };
  }

  /** Click on a slide under an expanded service item: preview (or go live) at that slide. */
  async function openServiceSlide(idx, slideIdx, live) {
    selectedServiceIdx = idx;
    await api.serviceSelect(idx, live);
    if (live) await api.liveSelectSlide(slideIdx);
    else await api.setPreviewSlide(slideIdx);
  }

</script>

<div class="control-shell" class:off-air={offAir}>
  <!-- Classic OpenLP Menu Bar: File | View | Tools | Settings | Help -->
  <header class="menubar">
    <div class="menu-left">
      <div class="menu-item">
        <button class="menu-trigger" class:open={openMenu === 'file'} aria-haspopup="menu" aria-expanded={openMenu === 'file'} onclick={(e) => toggleMenu(e, 'file')}>{t('menu_file')}</button>
        {#if openMenu === 'file'}
          <Menu class="dropdown" anchor={menuAnchor} gap={2} onClose={() => (openMenu = null)}>
            <MenuItem onclick={newService}>{t('new_service')}</MenuItem>
            <MenuItem keycap={keysOf('open_service')} onclick={triggerImportService}>{t('open_service')}</MenuItem>
            {#if isLocalConsole}
              <SubMenu label={t('recent_services')}>
                {#if recentServices.length === 0}
                  <MenuItem disabled>{t('recent_services_empty')}</MenuItem>
                {:else}
                  {#each recentServices as rec (rec.path)}
                    <MenuItem title={rec.path} onclick={() => openRecentService(rec.path)}>
                      {recentServiceLabel(rec)}{#if recentServiceDir(rec.path)}&nbsp;<span style="opacity:.55;font-size:.85em">({recentServiceDir(rec.path)})</span>{/if}
                    </MenuItem>
                  {/each}
                  <div class="ow-menu-sep"></div>
                  <MenuItem onclick={clearRecentServices}>{t('recent_services_clear')}</MenuItem>
                {/if}
              </SubMenu>
            {/if}
            <MenuItem keycap={keysOf('save_service')} onclick={saveServiceOsz}>{t('save_service')}</MenuItem>
            <div class="ow-menu-sep"></div>
            <SubMenu label={t('menu_import')}>
              <MenuItem onclick={() => { openMenu = null; songImportOpen = true; }}>{t('import_songs_menu')}</MenuItem>
              <MenuItem onclick={() => { openMenu = null; bibleImportOpen = true; }}>{t('import_bible_menu')}</MenuItem>
              <MenuItem onclick={openPco}>{t('import_pco_menu')}</MenuItem>
            </SubMenu>
            <MenuItem onclick={() => { openMenu = null; songExportOpen = true; }}>{t('export_songs')}</MenuItem>
            <div class="ow-menu-sep"></div>
            <MenuItem keycap={keysOf('print_service')} onclick={openPrint}>{t('print_service')}</MenuItem>
            {#if isLocalConsole}
              <div class="ow-menu-sep"></div>
              <MenuItem onclick={quitApp}>{t('quit_app')}</MenuItem>
            {/if}
          </Menu>
        {/if}
      </div>

      <div class="menu-item">
        <button class="menu-trigger" class:open={openMenu === 'view'} aria-haspopup="menu" aria-expanded={openMenu === 'view'} onclick={(e) => toggleMenu(e, 'view')}>{t('menu_view')}</button>
        {#if openMenu === 'view'}
          <Menu class="dropdown" anchor={menuAnchor} gap={2} onClose={() => (openMenu = null)}>
            <div class="ow-menu-label">{t('view_layout')}</div>
            <MenuItem radio checked={layout === 'classic'} class="layout-classic" onclick={() => setLayout('classic')}>{t('layout_classic')}</MenuItem>
            <MenuItem radio checked={layout === 'show'} class="layout-show" onclick={() => setLayout('show')}>{t('layout_show')}</MenuItem>
            <div class="ow-menu-sep"></div>
            {#if layout === 'classic'}
            <MenuItem checked={showLibrary} onclick={() => toggleViewSetting('show_library')}>{t('view_library')}</MenuItem>
            <MenuItem checked={showPreview} onclick={() => toggleViewSetting('show_preview')}>{t('view_preview')}</MenuItem>
            <MenuItem checked={showLive} onclick={() => toggleViewSetting('show_live')}>{t('view_live')}</MenuItem>
            <MenuItem checked={showService} onclick={() => toggleViewSetting('show_service')}>{t('view_service')}</MenuItem>
            <MenuItem checked={showThemes} onclick={() => toggleViewSetting('show_themes')}>{t('view_themes')}</MenuItem>
            <div class="ow-menu-sep"></div>
            {/if}
            <MenuItem onclick={() => { openMenu = null; openScreenPicker(); }}>{t('show_display_on')}…</MenuItem>
          </Menu>
        {/if}
      </div>

      <div class="menu-item">
        <button class="menu-trigger" class:open={openMenu === 'tools'} aria-haspopup="menu" aria-expanded={openMenu === 'tools'} onclick={(e) => toggleMenu(e, 'tools')}>{t('menu_tools')}</button>
        {#if openMenu === 'tools'}
          <Menu class="dropdown" anchor={menuAnchor} gap={2} onClose={() => (openMenu = null)}>
            <MenuItem keycap={keysOf('quick_search')} onclick={() => { openMenu = null; omniOpen = true; omniSongs = songs.slice(0, 8); setTimeout(() => omniInputEl?.focus(), 20); }}>{t('quick_search')}</MenuItem>
            <MenuItem keycap={keysOf('alerts')} onclick={() => { openMenu = null; openAlerts(); }}>{t('alerts')}…</MenuItem>
            <MenuItem onclick={() => { openMenu = null; stageModalOpen = true; }}>{t('stage_timers_macros')}</MenuItem>
            <MenuItem onclick={() => { openMenu = null; qrOpen = true; }}>{t('qr_remote')}</MenuItem>
            <div class="ow-menu-sep"></div>
            <SubMenu label={t('songs')}>
              <MenuItem onclick={() => { openMenu = null; songMaintOpen = true; }}>{t('song_maintenance')}</MenuItem>
              <MenuItem onclick={() => { openMenu = null; duplicatesOpen = true; }}>{t('find_duplicates')}</MenuItem>
              <MenuItem onclick={() => { openMenu = null; songUsageOpen = true; }}>{t('usage_report_menu')}</MenuItem>
              <MenuItem onclick={async () => { openMenu = null; await api.reindexSongs(); songs = await api.searchSongs(songQuery, SONG_LIST_LIMIT, songSearchMode); }}>{t('reindex_songs')}</MenuItem>
            </SubMenu>
            <MenuItem onclick={() => { openMenu = null; backupsOpen = true; }}>{t('bk_menu')}</MenuItem>
          </Menu>
        {/if}
      </div>

      <div class="menu-item">
        <button class="menu-trigger" class:open={openMenu === 'settings'} aria-haspopup="menu" aria-expanded={openMenu === 'settings'} onclick={(e) => toggleMenu(e, 'settings')}>{t('menu_settings')}</button>
        {#if openMenu === 'settings'}
          <Menu class="dropdown" anchor={menuAnchor} gap={2} onClose={() => (openMenu = null)}>
            <MenuItem keycap={keysOf('configure')} onclick={() => openSettings('general')}>{t('configure_app')}</MenuItem>
            <MenuItem onclick={() => openSettings('themes')}>{t('theme_settings')}</MenuItem>
            <MenuItem onclick={() => { openMenu = null; shortcutsOpen = true; }}>{t('sc_menu')}</MenuItem>
          </Menu>
        {/if}
      </div>

      <div class="menu-item">
        <button class="menu-trigger" class:open={openMenu === 'help'} aria-haspopup="menu" aria-expanded={openMenu === 'help'} onclick={(e) => toggleMenu(e, 'help')}>{t('menu_help')}</button>
        {#if openMenu === 'help'}
          <Menu class="dropdown" anchor={menuAnchor} gap={2} onClose={() => (openMenu = null)}>
            <MenuItem onclick={() => { openMenu = null; aboutOpen = true; }}>{t('about_app')}</MenuItem>
          </Menu>
        {/if}
      </div>
    </div>

    <div class="menu-right">
      <span class="status-dot" class:online={$connected} title={$connected ? t('connected') : t('reconnecting')}></span>
      <span class="menu-meta">OpenWorship</span>
    </div>
  </header>

  {#if layout === 'show'}
  {@render showWorkspace()}
  {:else}
  <!-- Main OpenLP-Style 4-Pane Studio Workspace -->
  <div
    class="workspace"
    style="grid-template-columns: {showLibrary ? '275px ' : ''}{showPreview ? '1fr ' : ''}{showLive ? '1fr ' : ''}300px;"
  >
    <!-- LEFT: Dockable Library (icon-only tabs + OpenLP select+toolbar + right-click menu) -->
    {#if showLibrary}
    {@render libraryPanel()}
    {/if}

    <!-- CENTER-LEFT: Preview (drop target for songs/bibles/custom/themes) -->
    {#if showPreview}
    {@render previewPanel()}
    {/if}

    <!-- CENTER-RIGHT: Live (drop target for songs/bibles/custom/service/themes) -->
    {#if showLive}
    <!-- svelte-ignore a11y_no_static_element_interactions -->
    <section
      class="panel deck-panel live-panel"
      class:drop-active={dropTarget === 'live'}
      ondragover={(e) => allowDrop(e, 'live')}
      ondragleave={() => { if (dropTarget === 'live') dropTarget = null; }}
      ondrop={handleDropLive}
    >
      <div class="deck-head live-head">
        <div class="row-gap deck-title">
          <Icon path={icons.mdiMonitor} size={15} />
          {#if live?.item}<span class="live-dot" title={t(offAir ? `mask_${mask}` : 'live')}></span>{/if}
          <strong title={live?.item?.title || ''}>{live?.item?.title || t('live')}</strong>
        </div>
        <SlideViewToggle panel="live" bind:view={liveView} bind:size={liveCardSize} {lang} />
      </div>

      <!-- Per-slide pills only where the section bar (at the bottom) isn't shown (Bible, custom slides,
           one-section songs): for songs the section bar does the same job in one row. -->
      {#if live?.item?.slides?.length && liveView !== 'grid' && !sections.length}
        <div class="pills-bar">
          {#each live.item.slides as sl, idx}
            <button
              class="hotkey-pill"
              class:active={live.slide_index === idx}
              style="--pc: {sectionColor(sl.section_type)};"
              onclick={() => api.liveSelectSlide(idx)}
            >
              {sl.tag}
            </button>
          {/each}
        </div>
      {/if}

      {#if liveView === 'grid'}
      <SlideGrid
        item={live?.item}
        index={live?.slide_index ?? 0}
        theme={liveTheme}
        imageBackground={settings?.image_background_color}
        {customFormatTags}
        {allCaps}
        size={liveCardSize}
        {lang}
        live
        notes={liveNotes}
        onselect={(idx) => api.liveSelectSlide(idx)}
        oncardmenu={liveSlideMenu}
        marked={(idx) => slideHasLayout(live?.item, idx)}
        markHint={t('le_has_layout')}
      />
      {:else}
      <div class="slides-grid">
        {#if live?.item}
          {#each live.item.slides as sl, idx}
            <button
              class="slide-card live-slide-btn"
              class:selected={live.slide_index === idx}
              onclick={() => api.liveSelectSlide(idx)}
              oncontextmenu={(e) => liveSlideMenu(e, sl, idx)}
            >
              <Chip tone={sectionTone(sl.section_type)} class="tag-pill">{sl.tag}</Chip>
              {#if slideHasLayout(live.item, idx)}<span class="layout-mark" title={t('le_has_layout')}><Icon path={icons.mdiViewDashboardEditOutline} size={12} /></span>{/if}
              {#if sl.image}<img class="slide-thumb" src={pictureUrl(sl.image, 320)} alt="" loading="lazy" decoding="async" />{/if}
              <span class="slide-preview-text">{stripOpenLpTags(sl.text)}{#if liveNotes[idx]}<span class="team-note" title={t('team_note')}>{liveNotes[idx]}</span>{/if}</span>
            </button>
          {/each}
        {/if}
      </div>
      {/if}

      <!-- Section jump bar at the bottom, next to the slide keys (under the slides). -->
      {@render sectionBar(true)}

      <div class="deck-toolbar" {@attach fitToolbar}>
        <div class="row-gap">
          <button class="icon-btn" title={withKeys(t('prev_slide'), 'prev_slide_more')} onclick={() => api.livePrev()}>
            <Icon path={icons.mdiArrowUp} size={16} />
          </button>
          <button class="icon-btn" title={withKeys(t('next_slide'), 'next_slide_more')} onclick={() => api.liveNext()}>
            <Icon path={icons.mdiArrowDown} size={16} />
          </button>
          <button class="icon-btn" title={withKeys(t('live_undo'), 'undo_live')} disabled={!canUndo} onclick={() => api.liveUndo()}>
            <Icon path={icons.mdiUndo} size={16} />
          </button>
        </div>
        <div class="row-gap">
          {@render loopControls()}
          <button class="icon-btn" class:active-ico={mask === 'normal'} title={t('show_slide')} onclick={() => api.setMask('normal')}>
            <Icon path={icons.mdiMonitor} size={16} />
          </button>
          <button class="icon-btn" class:active-ico={mask === 'theme'} title={withKeys(t('blank_theme'), 'theme')} onclick={() => api.setMask('theme')}>
            <Icon path={icons.mdiImageOutline} size={16} />
          </button>
          <button class="icon-btn" class:active-ico={mask === 'desktop'} title={withKeys(t('show_desktop'), 'desktop')} onclick={() => api.setMask(mask === 'desktop' ? 'normal' : 'desktop')}>
            <Icon path={icons.mdiLaptop} size={16} />
          </button>
          <button class="icon-btn" class:danger-ico={mask === 'black'} title={withKeys(t('blank_screen'), 'blank')} onclick={() => api.setMask('black')}>
            <Icon path={icons.mdiMonitorOff} size={16} />
          </button>
        </div>
      </div>

      {@render liveMonitor()}
      {@render playerBar()}
    </section>
    {/if}

    <!-- RIGHT: Service + OpenLP Themes, and the overlays (always: they have no View toggle, so
         hiding Service and Themes leaves the column to them) -->
    <section
      class="right-col"
      class:overlays-only={!showService && !showThemes}
      style="grid-template-rows: {showService && showThemes ? '1fr 1fr auto' : showService || showThemes ? '1fr auto' : 'minmax(0, 1fr)'};"
    >
      {#if showService}
      {@render servicePanel()}
      {/if}

      {#if showThemes}
      {@render themesPanel()}
      {/if}

      <!-- Overlays: switched on and off live, independent of the slides -->
      <OverlayPanel
        {lang}
        active={activeOverlayIds}
        libraryVersion={ovSnap?.library_version ?? 0}
        onEdit={(o) => (layoutEditor = { mode: 'overlay', overlay: o })}
        onNew={(o) => (layoutEditor = { mode: 'overlay', overlay: o })}
      />
    </section>
  </div>
  {/if}

</div>

<!-- Panels shared by the Classic and Show layouts -->
<!-- The themes: Settings > Themes, and next to the service with View > Themes -->
{#snippet themesPanel()}
      <div class="panel themes-panel">
        <div class="deck-head themes-head">
          <strong>{t('themes')} ({themes.length})</strong>
          <div class="row-gap">
            <button class="icon-btn" title={t('new_theme')} onclick={() => openThemeEditor(null)}>
              <Icon path={icons.mdiPlusCircleOutline} size={15} />
            </button>
            {#if selectedThemeName || defaultTheme}
              <button class="icon-btn" title={t('edit_theme')} onclick={() => openThemeEditor(selectedThemeName || defaultTheme)}>
                <Icon path={icons.mdiPencilOutline} size={15} />
              </button>
              <button class="icon-btn" title={t('duplicate_theme')} onclick={() => duplicateSelectedTheme(selectedThemeName || defaultTheme)}>
                <Icon path={icons.mdiContentCopy} size={15} />
              </button>
            {/if}
            <button
              class="icon-btn theme-delete"
              title={t('delete_theme')}
              disabled={!selectedThemeName || selectedThemeName === defaultTheme}
              onclick={() => deleteTheme(selectedThemeName)}
            >
              <Icon path={icons.mdiDeleteOutline} size={15} />
            </button>
            <button
              class="icon-btn"
              title={t('set_default_theme')}
              disabled={!selectedThemeName || selectedThemeName === defaultTheme}
              onclick={() => api.setDefaultTheme(selectedThemeName)}
            >
              <Icon path={icons.mdiStarOutline} size={15} />
            </button>
            <span class="tool-sep" aria-hidden="true"></span>
            <button class="icon-btn" title={t('import_theme_tip')} onclick={importThemeFiles}>
              <Icon path={icons.mdiImport} size={15} />
            </button>
            <button
              class="icon-btn"
              title={t('export_theme_tip')}
              disabled={!selectedThemeName && !themeMulti.length}
              onclick={() => exportSelectedThemes()}
            >
              <Icon path={icons.mdiExport} size={15} />
            </button>
          </div>
        </div>
        <div class="panel-pad" style="padding-bottom: 4px;">
          <Field
            size="sm"
            icon={icons.mdiMagnify}
            type="search"
            placeholder={t('filter_themes')}
            bind:value={themeQuery}
          />
        </div>
        <div class="list themes-list">
          {#each filteredThemes as th (th.name)}
            <button
              class="theme-row"
              class:selected={themeMulti.length ? themeMulti.includes(th.name) : selectedThemeName === th.name}
              class:is-default={defaultTheme === th.name}
              draggable="true"
              ondragstart={(e) => startDrag(e, { type: 'theme', name: th.name })}
              ondragend={endDrag}
              onclick={(e) => clickTheme(e, th.name)}
              ondblclick={() => openThemeEditor(th.name)}
              oncontextmenu={(e) => { if (!themeMulti.includes(th.name)) themeMulti = []; selectedThemeName = th.name; openContextMenu(e, 'theme', th); }}
              title={t('theme_row_hint')}
            >
              {#if th.thumb_url}
                <img class="theme-thumb" src={th.thumb_url} alt={th.name} loading="lazy" />
              {:else}
                <div class="theme-thumb swatch" style="background: {th.background_color};"></div>
              {/if}
              <span class="theme-name">{th.name}{#if defaultTheme === th.name} <em class="default-tag">({t('default_short')})</em>{/if}</span>
            </button>
          {/each}
          {#if filteredThemes.length === 0}
            <div class="empty-hint">{t('no_themes')}</div>
          {/if}
        </div>
      </div>
{/snippet}

{#snippet libraryPanel()}
    <section class="panel library-panel" data-no-focus-return>
      <div class="tabs icon-tabs">
        <button class:active={tab === 'songs'} onclick={() => (tab = 'songs')} title={t('songs')}>
          <Icon path={icons.mdiMusicNote} size={18} />
        </button>
        <button class:active={tab === 'bibles'} onclick={() => (tab = 'bibles')} title={t('bibles')}>
          <Icon path={icons.mdiBookOpenPageVariantOutline} size={18} />
        </button>
        <button class:active={tab === 'custom'} onclick={() => (tab = 'custom')} title={t('custom_slides')}>
          <Icon path={icons.mdiTextBoxOutline} size={18} />
        </button>
        <button class:active={tab === 'media'} onclick={() => (tab = 'media')} title={t('media_tab')}>
          <Icon path={icons.mdiFilmstrip} size={18} />
        </button>
        {#if pcoStatus?.configured}
          <button class:active={tab === 'pco'} onclick={() => (tab = 'pco')} title={t('pco_tab')}>
            <Icon path={mdiCalendarCheckOutline} size={18} />
          </button>
        {/if}
      </div>

      {#if tab === 'songs'}
        <div class="lib-toolbar">
          <button class="icon-btn" title={t('new_song')} onclick={() => openSongEditor(null)}>
            <Icon path={icons.mdiPlusCircleOutline} size={16} />
          </button>
          <button class="icon-btn" title={t('edit_song')} disabled={selectedSongId == null} onclick={() => openSongEditor(selectedSongId)}>
            <Icon path={icons.mdiPencilOutline} size={16} />
          </button>
          <button
            class="icon-btn"
            title={t('delete_song')}
            disabled={selectedSongId == null}
            onclick={() => { const s = songs.find((x) => x.id === selectedSongId); if (s) removeSong(s); }}
          >
            <Icon path={icons.mdiDeleteOutline} size={16} />
          </button>
          <button class="icon-btn" title={t('sm_title')} onclick={() => (songMaintOpen = true)}>
            <Icon path={mdiWrenchOutline} size={16} />
          </button>
          <span class="tb-sep"></span>
          <button class="icon-btn" title={t('preview')} disabled={selectedSongId == null} onclick={() => openSong(selectedSongId, false)}>
            <Icon path={icons.mdiMagnify} size={16} />
          </button>
          <button class="icon-btn" title={t('send_live')} disabled={selectedSongId == null} onclick={() => openSong(selectedSongId, true)}>
            <Icon path={icons.mdiMonitor} size={16} />
          </button>
          <button class="icon-btn" title={t('add_to_service')} disabled={selectedSongId == null} onclick={() => addSongToService(selectedSongId)}>
            <Icon path={icons.mdiPlaylistPlay} size={17} />
          </button>
        </div>
        <div class="panel-pad row-gap" style="padding: 6px 8px;">
          <!-- What the search looks in: the field says so while it is empty, the button is lit
               while it isn't the whole song. -->
          <button
            type="button"
            class="icon-btn search-mode"
            class:active-ico={songSearchMode !== 'all'}
            title={`${t('search_type')}: ${t(`song_search_${songSearchMode}`)}`}
            aria-label={`${t('search_type')}: ${t(`song_search_${songSearchMode}`)}`}
            aria-haspopup="menu"
            aria-expanded={!!searchModeBtn}
            onclick={(e) => (searchModeBtn = searchModeBtn ? null : e.currentTarget)}
          >
            <Icon path={icons.mdiMagnify} size={16} /><Icon path={mdiMenuDown} size={14} />
          </button>
          {#if searchModeBtn}
            <Menu class="search-mode-menu" label={t('search_type')} anchor={searchModeBtn} onClose={() => (searchModeBtn = null)}>
              {#each SONG_SEARCH_MODES as m (m)}
                <MenuItem radio checked={songSearchMode === m} data-mode={m} onclick={() => { searchModeBtn = null; songSearchMode = m; refreshSongs(); }}>{t(`song_search_${m}`)}</MenuItem>
              {/each}
            </Menu>
          {/if}
          <Field
            class="lib-search"
            size="sm"
            type="search"
            placeholder={(songSearchMode === 'all' ? t('search') : t(`song_search_${songSearchMode}`)) + '…'}
            bind:value={songQuery}
            oninput={onSongSearchInput}
            onkeydown={(e) => {
              if (e.key === 'Enter' && listSongs.length > 0) {
                e.preventDefault();
                const id = selectedSongId != null && listSongs.some((x) => x.id === selectedSongId) ? selectedSongId : listSongs[0].id;
                selectedSongId = id;
                openSong(id, e.shiftKey);
              } else if (e.key === 'ArrowDown' && listSongs.length > 0) {
                e.preventDefault();
                const i = listSongs.findIndex((x) => x.id === selectedSongId);
                selectedSongId = listSongs[Math.min(listSongs.length - 1, i + 1)].id;
              } else if (e.key === 'ArrowUp' && listSongs.length > 0) {
                e.preventDefault();
                const i = listSongs.findIndex((x) => x.id === selectedSongId);
                selectedSongId = listSongs[Math.max(0, i - 1)].id;
              }
            }}
          />
          <button
            class="icon-btn fav-filter"
            class:active-ico={favouritesOnly}
            aria-pressed={favouritesOnly}
            title={t('fav_filter')}
            onclick={() => { favouritesOnly = !favouritesOnly; saveFavouritesOnly(favouritesOnly); }}
          >
            <Icon path={favouritesOnly ? mdiStar : mdiStarOutline} size={16} />
          </button>
        </div>
        <div class="list compact-list">
          {#if favouritesOnly && listSongs.length === 0}
            <div class="empty-hint">{songQuery.trim() ? t('fav_none_match') : t('fav_empty')}</div>
          {/if}
          {#each listSongs as s (s.id)}
            <button
              class="compact-row"
              class:fav={favSet.has(s.id)}
              class:selected={selectedSongId === s.id}
              draggable="true"
              ondragstart={(e) => startDrag(e, { type: 'song', id: s.id })}
              ondragend={endDrag}
              onclick={() => { selectedSongId = s.id; if (settings?.preview_on_library_click) openSong(s.id, false); }}
              ondblclick={() => openSong(s.id, !!settings?.double_click_to_live)}
              oncontextmenu={(e) => { selectedSongId = s.id; openContextMenu(e, 'song', s); }}
              title={s.authors ? `${s.title} (${s.authors})` : s.title}
            >
              <!-- The star: a click stars / unstars the song (also in the context menu). Not a
                   nested button (invalid inside the row's button); the row stays one control. -->
              <!-- svelte-ignore a11y_click_events_have_key_events a11y_no_static_element_interactions -->
              <span
                class="fav-star"
                title={favSet.has(s.id) ? t('fav_remove') : t('fav_add')}
                onclick={(e) => { e.stopPropagation(); toggleFavourite(s); }}
                ondblclick={(e) => e.stopPropagation()}
              ><Icon path={favSet.has(s.id) ? mdiStar : mdiStarOutline} size={13} /></span>
              <span class="song-text">{#if songSearchMode === 'songbook' && s.songbooks}<span class="row-muted">{s.songbooks} ·</span>{' '}{/if}{s.title}{#if s.authors}<span class="row-muted song-authors">({s.authors})</span>{/if}</span>
            </button>
          {/each}
        </div>
      {:else if tab === 'bibles'}
        {#if bibles.length === 0}
          <div class="panel-pad col-gap" style="align-items: flex-start; padding-top: 16px;">
            <div style="font-weight: 600; color: var(--text-1);">{t('bibles_empty_title')}</div>
            <div class="hint">{t('bibles_empty_hint')}</div>
            <Button variant="primary" size="sm" class="btn primary" onclick={() => (bibleImportOpen = true)}>
              {t('bibles_empty_btn')}
            </Button>
          </div>
        {:else}
        <div class="panel-pad col-gap">
          <label class="field-row">
            <span>{t('bible_version')}</span>
            <select class="input" bind:value={selectedBible} onchange={() => { if (!bibleKeepResults) clearBibleResults(); }}>
              {#each bibles as b}
                <option value={b.id}>{b.name}{b.download_source ? ` (${t('bible_web_tag')})` : ''}</option>
              {/each}
            </select>
          </label>
          {#if settings?.bible_display_second !== false}
            <label class="field-row">
              <span>{t('bible_second')}</span>
              <select class="input" bind:value={secondBible}>
                <option value="">— {t('none')} —</option>
                {#each bibles.filter((b) => b.id !== selectedBible) as b}
                  <option value={b.id}>{b.name}{b.download_source ? ` (${t('bible_web_tag')})` : ''}</option>
                {/each}
              </select>
            </label>
          {/if}
          <Field
            size="sm"
            type="search"
            placeholder={t('bible_placeholder')}
            bind:value={bibleInput}
            onkeydown={(e) => {
              if (e.key === 'Enter') lookupBible(e.shiftKey);
            }}
          />
          <div class="row-gap">
            <Button variant="primary" size="sm" class="btn primary" onclick={() => lookupBible(false)}>{t('search')}</Button>
            <label class="check" title={t('bible_keep_hint')}>
              <input type="checkbox" bind:checked={bibleKeepResults} /> {t('bible_keep')}
            </label>
            {#if bibleTextResults.length > 0}
              <Button variant="ghost" size="sm" class="btn subtle" style="margin-left: auto;" onclick={clearBibleResults}>{t('clear')}</Button>
            {/if}
          </div>
          {#if bibleTextResults.length > 0}
            <div class="lib-toolbar" style="padding: 2px 0; border: none; background: transparent;">
              <button
                class="icon-btn"
                title={t('preview')}
                onclick={() => sendSelectedVerses('preview')}
              ><Icon path={icons.mdiMagnify} size={15} /></button>
              <button
                class="icon-btn"
                title={t('send_live')}
                onclick={() => sendSelectedVerses('live')}
              ><Icon path={icons.mdiMonitor} size={15} /></button>
              <button
                class="icon-btn"
                title={t('add_to_service')}
                onclick={() => sendSelectedVerses('service')}
              ><Icon path={icons.mdiPlaylistPlay} size={16} /></button>
              <span class="hint" style="margin-left: auto;">
                {selectedBibleIndices.length > 0
                  ? `${selectedBibleIndices.length} / ${bibleTextResults.length}`
                  : bibleStatus}
              </span>
            </div>
          {:else if bibleStatus}
            <div class="hint">{bibleStatus}</div>
          {/if}

          {#if recentPassages.length > 0 && bibleTextResults.length === 0}
            <div class="sub-label">{t('recent_passages')}</div>
            <div class="chip-wrap">
              {#each recentPassages as rp}
                <button
                  class="chip"
                  draggable="true"
                  ondragstart={(e) => startDrag(e, { type: 'bible_recent', rec: rp })}
                  ondragend={endDrag}
                  onclick={() => openRecentPassage(rp, false)}
                  ondblclick={() => openRecentPassage(rp, !!settings?.double_click_to_live)}
                >
                  {rp.reference}
                </button>
              {/each}
            </div>
          {/if}
        </div>

        {#if bibleTextResults.length > 0}
          <div class="list bible-verse-list">
            {#each bibleTextResults as hit, idx (hit.id)}
              <button
                class="verse-list-row"
                class:selected={selectedBibleIndices.includes(idx)}
                draggable="true"
                ondragstart={(e) => startDrag(e, { type: 'bible_hit', meta: hit.bible_meta, idx })}
                ondragend={endDrag}
                onclick={(e) => selectBibleRow(idx, e)}
                ondblclick={() => sendSelectedVerses(settings?.double_click_to_live ? 'live' : 'preview', idx)}
                oncontextmenu={(e) => {
                  if (!selectedBibleIndices.includes(idx)) {
                    selectedBibleIndices = [idx];
                    lastBibleAnchor = idx;
                  }
                  openContextMenu(e, 'bible_verse', { idx, hit });
                }}
              >
                <div class="verse-ref-line">{hit.verse_ref}</div>
                <div class="verse-preview-line">{hit.text}</div>
              </button>
            {/each}
          </div>
        {/if}
        {/if}
      {:else if tab === 'custom'}
        <div class="panel-pad row-gap">
          <Button variant="primary" size="sm" class="btn primary full" style="width: 100%;" onclick={() => (customDraft ? (customDraft = null) : newCustom())}>
            {customDraft ? t('close') : t('new_custom')}
          </Button>
        </div>
        {#if customDraft}
          <div class="panel-pad col-gap">
            <div class="sub-label">{customDraft.id == null ? t('new_custom') : t('edit_custom')}</div>
            <input class="input" placeholder={t('title')} bind:value={customDraft.title} />
            <textarea
              class="input"
              rows="7"
              placeholder={t('custom_text_placeholder')}
              bind:value={customDraft.text}
            ></textarea>
            <div class="hint">{t('custom_split_hint')}</div>
            <input class="input" placeholder={t('credits')} bind:value={customDraft.credits} />
            <select class="input" bind:value={customDraft.theme_name}>
              <option value="">{t('theme_default_option')}</option>
              {#each themes as th (th.name)}
                <option value={th.name}>{th.name}</option>
              {/each}
            </select>
            <div class="row-gap end">
              <Button variant="ghost" size="sm" class="btn subtle" onclick={() => (customDraft = null)}>{t('cancel')}</Button>
              <Button variant="primary" size="sm" class="btn primary" onclick={saveCustomDraft} disabled={!customDraft.title.trim() || !customDraft.text.trim()}>{t('save')}</Button>
            </div>
          </div>
        {/if}
        <div class="list">
          {#each customList as c (c.id)}
            <div
              class="list-row"
              draggable="true"
              ondragstart={(e) => startDrag(e, { type: 'custom', id: c.id })}
              ondragend={endDrag}
              oncontextmenu={(e) => openContextMenu(e, 'custom', c)}
            >
              <button
                class="row-main"
                onclick={() => openCustom(c.id, false)}
                ondblclick={() => openCustom(c.id, !!settings?.double_click_to_live)}
              >
                <div class="row-title">{c.title}</div>
                <div class="row-sub">{c.slide_count} {t(c.slide_count === 1 ? 'slide_one' : 'slide_many')}</div>
              </button>
              <button class="icon-btn" title={t('edit_custom')} onclick={() => editCustom(c.id)}><Icon path={icons.mdiPencilOutline} size={14} /></button>
              <button class="icon-btn" title={t('add_to_service')} onclick={() => addCustomToService(c.id)}><Icon path={icons.mdiPlusCircleOutline} size={14} /></button>
            </div>
          {/each}
        </div>
      {:else if tab === 'media'}
        <!-- One tab for everything that isn't text: videos and audio (mpv), pictures, presentations. -->
        <div class="media-kinds">
          <Segmented
            fullWidth
            class="tight"
            ariaLabel={t('media_tab')}
            value={mediaKind}
            items={MEDIA_KINDS.map((k) => ({ value: k.id, label: t(k.label) }))}
            onValueChange={setMediaKind}
          />
        </div>
        {#if mediaKind === 'images'}
          <FolderLibrary kind="images" {t} {startDrag} {endDrag} {addToService} />
        {:else if mediaKind === 'presentations'}
          {#snippet presHeader()}
            <PresentationSupport {t} />
          {/snippet}
          <FolderLibrary kind="presentations" {t} {startDrag} {endDrag} {addToService} header={presHeader} />
        {:else}
        <div class="panel-pad col-gap">
          {#if mpv && !mpv.available && !mpv.error}
            <div class="hint error-text">{bundledMissingText(t, 'mpv_missing_help', mpv.expected_files, MPV_FILES)}</div>
          {/if}
          {#if mpv?.error}<div class="hint error-text">{mpv.error}</div>{/if}
          {#if mpv?.audio_device_missing}
            <div class="hint error-text">{missingDeviceText(t, mpv.audio_device_missing)}</div>
          {/if}
          <Button variant="secondary" size="sm" class="btn" onclick={pickMediaFiles}>{t('media_add_files')}</Button>
          {#if mediaStatus}<div class="hint">{mediaStatus}</div>{/if}
          <Field size="sm" icon={icons.mdiMagnify} type="search" placeholder={t('media_filter')} bind:value={mediaQuery} />
        </div>
        <div class="list compact-list media-list">
          {#each filteredMedia as m (m.id)}
            <button
              class="compact-row"
              class:selected={mpvPath === m.path}
              class:missing={!m.exists}
              draggable="true"
              title={m.exists ? m.path : `${t('media_missing_file')}: ${m.path}`}
              onclick={() => (mpvPath = m.path)}
              ondblclick={() => { mpvPath = m.path; openMedia(m.path, !!settings?.double_click_to_live); }}
              ondragstart={(e) => startDrag(e, { type: 'built', build: () => mediaItem(m.path) })}
              ondragend={endDrag}
              oncontextmenu={(e) => { e.preventDefault(); mpvPath = m.path; }}
            >
              <span>{m.kind === 'audio' ? '♪' : '▶'}</span>
              {#if m.folder}<span class="row-muted">{m.folder} / </span>{/if}{m.name}
            </button>
          {/each}
          {#if mediaLibrary.length === 0}
            <div class="empty-hint">{t('media_empty')}</div>
          {/if}
        </div>
        <div class="panel-pad col-gap">
          <div class="row-gap">
            <input class="input" placeholder={t('media_path')} bind:value={mpvPath} />
            <Button variant="secondary" size="sm"
              class="btn"
              title={t('media_add_to_library')}
              disabled={!mpvPath.trim() || mediaLibrary.some((m) => m.path === mpvPath.trim())}
              onclick={async () => {
                try {
                  const r = await api.mediaAdd([mpvPath.trim()]);
                  mediaLibrary = await api.mediaLibrary();
                  mediaStatus = r.added ? t('media_added').replace('{n}', String(r.added)) : t('media_not_added');
                } catch (e) { mediaStatus = e.message; }
              }}
            >+</Button>
          </div>
          <div class="row-gap">
            <label class="check"><input type="checkbox" bind:checked={mpvAudioOnly} /> {t('media_audio_only')}</label>
            <label class="check"><input type="checkbox" bind:checked={mpvLoop} /> {t('media_loop')}</label>
          </div>
          <div class="row-gap wrap">
            <Button variant="primary" size="sm" class="btn primary" disabled={!mpvPath.trim()} onclick={() => openMedia(mpvPath, true)}>▶ {t('media_play')}</Button>
            <Button variant="secondary" size="sm" class="btn" disabled={!mpvPath.trim()} onclick={() => openMedia(mpvPath, false)}>{t('preview')}</Button>
            <Button variant="secondary" size="sm" class="btn" onclick={() => api.mpvTogglePause()}>⏯ {t('mpv_pause')}</Button>
            <Button variant="secondary" size="sm" class="btn" onclick={() => api.mpvSeek(-10)}>-10s</Button>
            <Button variant="secondary" size="sm" class="btn" onclick={() => api.mpvSeek(10)}>+10s</Button>
            <Button variant="secondary" size="sm" class="btn" onclick={() => api.mpvFadeOut(1500)}>{t('media_fade_out')}</Button>
            <Button variant="danger" size="sm" class="btn danger" onclick={() => api.mpvStop()}>■ {t('media_stop')}</Button>
            <Button variant="secondary" size="sm" class="btn" disabled={!mpvPath.trim()} onclick={() => addToService(mediaItem(mpvPath))}>+ {t('add_to_service')}</Button>
          </div>
          <label class="col-gap">
            <span class="sub-label">{t('media_volume')}: {Math.round(mpv?.volume ?? 100)}%</span>
            <input
              type="range"
              min="0"
              max="100"
              value={mpv?.volume ?? 100}
              oninput={(e) => api.mpvVolume(Number(e.target.value))}
            />
          </label>
        </div>
        {/if}
      {/if}
      <!-- Planning Center stays mounted once opened, so switching tabs keeps the chosen plan. -->
      {#if pcoStatus?.configured && (tab === 'pco' || pcoPanelMounted)}
        <div class="pco-host" class:hidden-tab={tab !== 'pco'}>
          <PcoPanel
            {t}
            {startDrag}
            {endDrag}
            onSongsChanged={refreshSongs}
            onStatus={(st) => (pcoStatus = st)}
            openSettings={openPcoModal}
          />
        </div>
      {/if}
    </section>
{/snippet}

{#snippet previewPanel()}
    <!-- svelte-ignore a11y_no_static_element_interactions -->
    <section
      class="panel deck-panel"
      class:drop-active={dropTarget === 'preview'}
      ondragover={(e) => allowDrop(e, 'preview')}
      ondragleave={() => { if (dropTarget === 'preview') dropTarget = null; }}
      ondrop={handleDropPreview}
    >
      <div class="deck-head preview-head">
        <div class="row-gap deck-title">
          <Icon path={icons.mdiMagnify} size={15} />
          <strong title={preview?.item?.title || ''}>{preview?.item?.title || t('preview')}</strong>
        </div>
        <SlideViewToggle panel="preview" bind:view={previewView} bind:size={previewCardSize} {lang} />
      </div>

      {#if previewView === 'grid'}
      <SlideGrid
        item={preview?.item}
        index={preview?.slide_index ?? 0}
        theme={previewTheme}
        imageBackground={settings?.image_background_color}
        {customFormatTags}
        {allCaps}
        size={previewCardSize}
        {lang}
        navigate
        hint={t('slide_row_hint_layout')}
        emptyText={t('empty_preview')}
        onselect={(idx) => api.setPreviewSlide(idx)}
        onactivate={(idx) => api.setLive(preview.item, idx)}
        oncardmenu={previewSlideMenu}
        marked={(idx) => slideHasLayout(preview?.item, idx)}
        markHint={t('le_has_layout')}
        notes={previewNotes}
      />
      {:else}
      <div class="slides-grid">
        {#if preview?.item}
          {#each preview.item.slides as sl, idx}
            <button
              class="slide-card"
              class:selected={preview.slide_index === idx}
              onclick={() => api.setPreviewSlide(idx)}
              ondblclick={() => api.setLive(preview.item, idx)}
              oncontextmenu={(e) => previewSlideMenu(e, sl, idx)}
              title={t('slide_row_hint_layout')}
            >
              <Chip tone={sectionTone(sl.section_type)} class="tag-pill">{sl.tag}</Chip>
              {#if slideHasLayout(preview.item, idx)}<span class="layout-mark" title={t('le_has_layout')}><Icon path={icons.mdiViewDashboardEditOutline} size={12} /></span>{/if}
              {#if sl.image}<img class="slide-thumb" src={pictureUrl(sl.image, 320)} alt="" loading="lazy" decoding="async" />{/if}
              <span class="slide-preview-text">{stripOpenLpTags(sl.text)}{#if previewNotes[idx]}<span class="team-note" title={t('team_note')}>{previewNotes[idx]}</span>{/if}</span>
            </button>
          {/each}
        {:else}
          <div class="empty-hint">{t('empty_preview')}</div>
        {/if}
      </div>
      {/if}

      <div class="deck-toolbar" {@attach fitToolbar}>
        <div class="row-gap">
          <button
            class="icon-btn"
            title={t('first_slide')}
            disabled={!preview?.item || (preview?.slide_index ?? 0) <= 0}
            onclick={() => api.setPreviewSlide(0)}
          ><Icon path={icons.mdiArrowCollapseUp} size={16} /></button>
          <button
            class="icon-btn"
            title={t('prev_slide')}
            disabled={!preview?.item || (preview?.slide_index ?? 0) <= 0}
            onclick={() => api.setPreviewSlide((preview?.slide_index ?? 0) - 1)}
          ><Icon path={icons.mdiArrowUp} size={16} /></button>
          <button
            class="icon-btn"
            title={t('next_slide')}
            disabled={!preview?.item || (preview?.slide_index ?? 0) >= (preview?.item?.slides?.length ?? 1) - 1}
            onclick={() => api.setPreviewSlide((preview?.slide_index ?? 0) + 1)}
          ><Icon path={icons.mdiArrowDown} size={16} /></button>
          <button
            class="icon-btn"
            title={t('last_slide')}
            disabled={!preview?.item || (preview?.slide_index ?? 0) >= (preview?.item?.slides?.length ?? 1) - 1}
            onclick={() => api.setPreviewSlide((preview?.item?.slides?.length ?? 1) - 1)}
          ><Icon path={icons.mdiArrowCollapseDown} size={16} /></button>
          {@render previewActions(false)}
        </div>
      </div>

      <div class="monitor-wrap">
        <div class="monitor-box">
          <SlideCanvas
            slide={previewSlide}
            theme={previewTheme}
            media={layers?.media}
            propsLayer={null}
            mask="normal"
            {allCaps}
            {customFormatTags}
            animate={false}
            showProps={false}
            imageBackground={settings?.image_background_color}
            slideItems={previewSlideItems}
            balanceLines={settings?.balance_lines ?? false}
            slideNumber={settings?.include_slide_number_in_footer && preview?.item?.slides?.length ? `${(preview.slide_index ?? 0) + 1}/${preview.item.slides.length}` : null}
          />
        </div>
      </div>
    </section>
{/snippet}

{#snippet previewActions(labelled)}
          <!-- The Preview's actions: Classic's Preview toolbar (icons) and Show's preview area
               (Send live and Add to service with their labels). -->
          {#if preview?.item}
            <button
              class="icon-btn"
              class:text-btn={labelled}
              class:pv-live={labelled}
              title={`${t('send_live')} (Enter)`}
              aria-label={labelled ? t('send_live') : undefined}
              onclick={() => api.previewToLive()}
            >
              {#if labelled}
                <span class="tb-icon"><Icon path={icons.mdiMonitor} size={16} /></span>
                <span class="tb-label">{t('show_pv_live')}</span>
              {:else}
                <Icon path={icons.mdiMonitor} size={16} />
              {/if}
            </button>
            <button
              class="icon-btn"
              class:text-btn={labelled}
              class:pv-add={labelled}
              title={t('add_to_service')}
              aria-label={labelled ? t('add_to_service') : undefined}
              onclick={() => addToService(preview.item)}
            >
              {#if labelled}
                <span class="tb-icon"><Icon path={icons.mdiPlusCircleOutline} size={16} /></span>
                <span class="tb-label">{t('show_pv_add')}</span>
              {:else}
                <Icon path={icons.mdiPlusCircleOutline} size={16} />
              {/if}
            </button>
            {#if preview.item.kind === 'song' && preview.item.source_id}
              <button
                class="icon-btn"
                title={t('quick_edit_slide')}
                disabled={!previewSlide?.openlp_key}
                onclick={() => openQuickEdit(preview.item, previewSlide)}
              ><Icon path={icons.mdiPencilOutline} size={16} /></button>
              <button class="icon-btn text-btn" title={t('edit_song')} aria-label={t('edit_song')} onclick={() => openSongEditor(preview.item.source_id)}>
                <span class="tb-icon"><Icon path={mdiFileDocumentEditOutline} size={16} /></span>
                <span class="tb-label">{t('edit_song')}</span>
              </button>
            {:else if preview.item.kind === 'custom' && preview.item.source_id}
              <button class="icon-btn" title={t('edit_custom')} onclick={() => editCustom(preview.item.source_id)}>
                <Icon path={icons.mdiPencilOutline} size={16} />
              </button>
            {/if}
          {/if}
{/snippet}

{#snippet servicePanel()}
      <!-- svelte-ignore a11y_no_static_element_interactions -->
      <div
        class="panel service-panel"
        class:drop-active={dropTarget === 'service'}
        ondragover={(e) => allowDrop(e, 'service')}
        ondragleave={() => { if (dropTarget === 'service') dropTarget = null; }}
        ondrop={(e) => handleDropService(e, null)}
      >
        <div class="deck-head">
          <strong title={serviceModified ? t('service_unsaved') : ''}>{t('service')} ({service.length}){serviceModified ? ' *' : ''}</strong>
          <div class="row-gap">
            <button class="icon-btn" title={t('new_service')} onclick={newService}>
              <Icon path={icons.mdiFilePlusOutline} size={15} />
            </button>
            <button class="icon-btn" title={t('open_service')} onclick={triggerImportService}>
              <Icon path={icons.mdiFolderOpenOutline} size={15} />
            </button>
            <button class="icon-btn" title={t('save_service')} onclick={saveServiceOsz}>
              <Icon path={icons.mdiContentSaveOutline} size={15} />
            </button>
            <button class="icon-btn" title={withKeys(t('print_service'), 'print_service')} onclick={openPrint}>
              <Icon path={icons.mdiPrinterOutline} size={15} />
            </button>
            {#if pcoStatus?.linked_plan}
              <button
                class="icon-btn"
                disabled={pcoBusy}
                onclick={resyncPco}
                title="{t('resync_pco')}: {pcoStatus.linked_plan.title}"
              >
                <Icon path={icons.mdiRefresh} size={15} />
              </button>
            {/if}
          </div>
        </div>
        <div class="list compact-list">
          {#each service as item, idx (item.id)}
            <button
              class="compact-row service-item-row"
              class:active-service={activeServiceIdx === idx}
              class:selected={selectedServiceIdx === idx}
              class:drop-row={dropTarget === `service-row-${idx}`}
              draggable="true"
              ondragstart={(e) => startDrag(e, { type: 'service', index: idx })}
              ondragend={endDrag}
              ondragover={(e) => { e.stopPropagation(); allowDrop(e, `service-row-${idx}`); }}
              ondrop={(e) => handleDropService(e, idx)}
              onclick={() => { selectedServiceIdx = idx; if (layout === 'show') scrollShowTo(idx); else if (settings?.preview_on_service_click !== false) api.serviceSelect(idx, false); }}
              ondblclick={() => { selectedServiceIdx = idx; api.serviceSelect(idx, true); }}
              oncontextmenu={(e) => { selectedServiceIdx = idx; openContextMenu(e, 'service', { item, idx }); }}
              title={item.theme_name ? `${t('theme')}: ${item.theme_name}` : ''}
            >
              <!-- svelte-ignore a11y_click_events_have_key_events a11y_no_static_element_interactions -->
              <span class="svc-caret" title={expandedService[item.id] ? t('collapse') : t('expand')} onclick={(e) => toggleServiceExpand(item, e)}>{expandedService[item.id] ? '▾' : '▸'}</span>
              <span class="kind-dot {item.kind}"></span>
              <span class="svc-title">{item.title}</span>
              {#if item.theme_name}
                <span class="row-muted svc-theme">{item.theme_name}</span>
              {/if}
              {#if item.notes}
                <span class="note-badge" title={item.notes}><Icon path={mdiNoteTextOutline} size={14} /></span>
              {/if}
            </button>
            {#if expandedService[item.id]}
              <div class="svc-children">
                {#each item.slides as sl, si}
                  <button
                    class="svc-child"
                    class:active-service={activeServiceIdx === idx && live?.slide_index === si}
                    onclick={() => openServiceSlide(idx, si, false)}
                    ondblclick={() => openServiceSlide(idx, si, true)}
                  >
                    <Chip tone={sectionTone(sl.section_type)} class="tag-pill small">{sl.tag}</Chip>
                    <span class="svc-child-text">{stripOpenLpTags(sl.text).split('\n')[0]}</span>
                  </button>
                {/each}
              </div>
            {/if}
          {/each}
          {#if service.length === 0}
            <EmptyState icon={icons.mdiPlaylistPlay} message={t('empty_service')} />
          {/if}
        </div>
        <!-- OpenLP-style bottom Service Manager action toolbar -->
        <div class="deck-toolbar" {@attach fitToolbar}>
          <div class="row-gap">
            <button
              class="icon-btn"
              title={t('move_top')}
              disabled={selectedServiceIdx == null || selectedServiceIdx <= 0}
              onclick={() => { api.serviceMove(selectedServiceIdx, 0); selectedServiceIdx = 0; }}
            ><Icon path={icons.mdiArrowCollapseUp} size={15} /></button>
            <button
              class="icon-btn"
              title={t('move_up')}
              disabled={selectedServiceIdx == null || selectedServiceIdx <= 0}
              onclick={() => { api.serviceMove(selectedServiceIdx, selectedServiceIdx - 1); selectedServiceIdx = selectedServiceIdx - 1; }}
            ><Icon path={icons.mdiArrowUp} size={15} /></button>
            <button
              class="icon-btn"
              title={t('move_down')}
              disabled={selectedServiceIdx == null || selectedServiceIdx >= service.length - 1}
              onclick={() => { api.serviceMove(selectedServiceIdx, selectedServiceIdx + 1); selectedServiceIdx = selectedServiceIdx + 1; }}
            ><Icon path={icons.mdiArrowDown} size={15} /></button>
            <button
              class="icon-btn"
              title={t('move_bottom')}
              disabled={selectedServiceIdx == null || selectedServiceIdx >= service.length - 1}
              onclick={() => { const last = service.length - 1; api.serviceMove(selectedServiceIdx, last); selectedServiceIdx = last; }}
            ><Icon path={icons.mdiArrowCollapseDown} size={15} /></button>
            <button
              class="icon-btn"
              title={`${t('remove_from_service')} (Delete)`}
              disabled={selectedServiceIdx == null}
              onclick={() => removeServiceItem(selectedServiceIdx)}
            ><Icon path={icons.mdiDeleteOutline} size={15} /></button>
            <button
              class="icon-btn"
              title={t('send_live')}
              disabled={selectedServiceIdx == null}
              onclick={() => api.serviceSelect(selectedServiceIdx, true)}
            ><Icon path={icons.mdiMonitor} size={15} /></button>
            <button
              class="icon-btn"
              title={t('edit_note')}
              disabled={selectedServiceIdx == null}
              onclick={() => { const it = service[selectedServiceIdx]; noteModal = { index: selectedServiceIdx, title: it.title, notes: it.notes || '' }; }}
            ><Icon path={mdiNoteTextOutline} size={15} /></button>
            <button
              class="icon-btn"
              title={t('change_item_theme')}
              disabled={selectedServiceIdx == null}
              onclick={() => { const it = service[selectedServiceIdx]; itemThemeModal = { idx: selectedServiceIdx, title: it.title, theme: it.theme_name || '' }; }}
            ><Icon path={icons.mdiImageOutline} size={15} /></button>
            <button
              class="icon-btn"
              title={Object.values(expandedService).some(Boolean) ? t('collapse_all') : t('expand_all')}
              disabled={service.length === 0}
              onclick={() => { expandedService = Object.values(expandedService).some(Boolean) ? {} : Object.fromEntries(service.map((it) => [it.id, true])); }}
            >{Object.values(expandedService).some(Boolean) ? '▴' : '▾'}</button>
          </div>
        </div>
      </div>
{/snippet}

{#snippet playerBar()}
      <!-- A video, or the song's own audio: timeline, play/pause, stop, loop, volume. -->
      <PlayerBar {mpv} item={live?.item} {clockOffset} {lang} />
{/snippet}

{#snippet loopControls()}
          <!-- OpenLP's "Play Slides in Loop" / "Play Slides to End" and "Delay between slides" -->
          <button
            class="icon-btn"
            class:active-ico={autoLoop.enabled && !autoLoop.once}
            title={t('auto_loop_hint')}
            onclick={() => api.setAutoLoop(!(autoLoop.enabled && !autoLoop.once), loopInterval, false)}
          >
            <Icon path={icons.mdiRepeat} size={16} />
          </button>
          <button
            class="icon-btn"
            class:active-ico={autoLoop.enabled && autoLoop.once}
            title={t('play_to_end_hint')}
            onclick={() => api.setAutoLoop(!(autoLoop.enabled && autoLoop.once), loopInterval, true)}
          >
            <Icon path={icons.mdiRepeatOnce} size={16} />
          </button>
          <select
            class="loop-sel"
            title={t('slide_delay')}
            value={autoLoop.enabled ? autoLoop.interval_secs : loopInterval}
            onchange={(e) => {
              loopInterval = Number(e.target.value);
              if (autoLoop.enabled) api.setAutoLoop(true, loopInterval, autoLoop.once);
            }}
          >
            {#each LOOP_DELAYS.includes(autoLoop.interval_secs) ? LOOP_DELAYS : [...LOOP_DELAYS, autoLoop.interval_secs].sort((a, b) => a - b) as s}
              <option value={s}>{s}s</option>
            {/each}
          </select>
{/snippet}

{#snippet liveMonitor()}
      <div class="monitor-wrap">
        <div class="monitor-box live-monitor">
          <SlideCanvas
            slide={liveSlide}
            theme={liveTheme}
            media={layers?.media}
            propsLayer={layers?.props}
            alertStyle={{ location: settings?.alert_location, background: settings?.alert_background_color, color: settings?.alert_font_color, size: settings?.alert_font_size }}
            mask={mask}
            {allCaps}
            {customFormatTags}
            animate={false}
            showProps={true}
            imageBackground={settings?.image_background_color}
            slideItems={liveSlideItems}
            overlays={projectorOverlays}
            {clockOffset}
            balanceLines={settings?.balance_lines ?? false}
            slideNumber={settings?.include_slide_number_in_footer && live?.item?.slides?.length ? `${(live.slide_index ?? 0) + 1}/${live.item.slides.length}` : null}
            logoImage={settings?.logo_image ?? null}
            logoBackground={settings?.logo_background_color || '#000000'}
          />
        </div>
      </div>
{/snippet}

<!-- Section jump bar (ProPresenter's group buttons): one button per section of the live song,
     in order of first appearance; the live section is lit. One row that scrolls sideways. -->
{#snippet sectionBar(atBottom = false)}
  {#if sections.length}
    <div class="section-bar" class:at-bottom={atBottom} role="group" aria-label={t('sections_bar')} {@attach keepActiveSection}>
      {#each sections as b (b.key)}
        <button
          type="button"
          class="section-btn"
          class:active={b.key === liveSectionKey}
          aria-pressed={b.key === liveSectionKey}
          style="--pc: {b.color};"
          title={sectionKeys[b.key] ? `${t('section_jump').replace('{tag}', b.tag)} (${sectionKeys[b.key]})` : t('section_jump').replace('{tag}', b.tag)}
          data-key={sectionKeys[b.key] || null}
          onclick={() => jumpToSection(b)}
        >{b.tag}</button>
      {/each}
    </div>
  {/if}
{/snippet}

<!-- Show layout: service plan | the whole service as slides | live output and controls -->
{#snippet showWorkspace()}
  <div class="workspace show-workspace">
    <!-- Left: the service on top, the library under it, with a bar between them to drag. -->
    <div class="show-left show-split" style="grid-template-rows: minmax(0, {(1 - showSplit.library) * 100}fr) 8px minmax(0, {showSplit.library * 100}fr);">
      {@render servicePanel()}
      {@render splitBar('library', t('show_split_library'))}
      {@render libraryPanel()}
    </div>

    <!-- Middle: the whole service as slides, and under it the preview area for what was picked. -->
    <div
      class="show-mid show-split"
      style={showPreviewOpen ? `grid-template-rows: minmax(0, ${(1 - showSplit.preview) * 100}fr) 8px minmax(0, ${showSplit.preview * 100}fr);` : ''}
    >
    <section class="panel show-panel">
      <div class="deck-head">
        <div class="row-gap deck-title">
          <Icon path={icons.mdiPlaylistPlay} size={16} />
          <strong>{t('show_service_slides')}</strong>
        </div>
        <div class="row-gap">
          <Segmented
            class="show-sizes"
            ariaLabel={t('slides_card_size')}
            value={showCardSize}
            items={GRID_SIZES.map((sz) => ({ value: sz, label: t(`slides_size_${sz}_word`), title: t(`slides_size_${sz}`) }))}
            onValueChange={setShowCardSize}
          />
          {#if preview?.item}
            <Button variant="secondary" size="sm" icon={icons.mdiMagnify} active={showPreviewOpen} aria-pressed={undefined}
             
              class="btn show-preview-btn"
             
              aria-expanded={showPreviewOpen}
              title={showPreviewOpen ? t('show_preview_close') : t('show_preview_open')}
              onclick={() => (showPreviewOpen ? closeShowPreview() : (showPreviewOpen = true))}
            >{t('preview')}</Button>
          {/if}
        </div>
      </div>

      <div class="show-body">
      <div class="show-scroll" bind:this={showScrollEl}>
        {#if live?.item && liveRow < 0}
          <div class="show-block live-block">
            <div class="show-item-head">
              <span class="kind-dot {live.item.kind}"></span>
              <span class="show-item-title" title={live.item.title}>{live.item.title}</span>
              <span class="show-item-meta">{t('show_not_in_service')}</span>
              <Chip tone={offAir ? 'warn' : 'live'} dot class="deck-badge {offAir ? 'amber' : 'red'}">{t(offAir ? `mask_${mask}` : 'show_item_live')}</Chip>
            </div>
            <SlideGrid
              item={live.item}
              index={live.slide_index ?? 0}
              theme={liveTheme}
              imageBackground={settings?.image_background_color}
              {customFormatTags}
              {allCaps}
              size={showCardSize}
              {lang}
              live
              flow
              strip
              comfortable
              hint={t('show_slide_hint')}
              notes={liveNotes}
              onselect={(idx) => api.liveSelectSlide(idx)}
              oncardmenu={(e, sl, idx) => slideMenu(e, live.item, idx, 'live', liveTheme)}
              marked={(idx) => slideHasLayout(live.item, idx)}
              markHint={t('le_has_layout')}
            />
          </div>
        {/if}
        {#each service as item, row (item.id)}
          <div
            class="show-block"
            class:live-block={row === liveRow}
            data-row={row}
          >
            <div class="show-item-head">
              <span class="kind-dot {item.kind}"></span>
              <span class="show-item-title" title={item.title}>{item.title}</span>
              <span class="show-item-meta">
                {t(`print_kind_${item.kind}`)} · {item.slides?.length ?? 0} {t((item.slides?.length ?? 0) === 1 ? 'slide_one' : 'slide_many')}
              </span>
              {#if row === liveRow}<Chip tone={offAir ? 'warn' : 'live'} dot class="deck-badge {offAir ? 'amber' : 'red'}">{t(offAir ? `mask_${mask}` : 'show_item_live')}</Chip>{/if}
              <button
                type="button"
                class="icon-btn"
                title={t('show_item_go_live')}
                disabled={!item.slides?.length}
                onclick={(e) => {
                  showSelect(row, 0);
                  // Like OpenLP after "go live": the keys drive Live again, and a later Enter
                  // doesn't press this button and restart the item.
                  e.currentTarget.blur();
                }}
              ><Icon path={icons.mdiPlay} size={15} /></button>
            </div>
            <SlideGrid
              {item}
              index={row === liveRow ? (live?.slide_index ?? 0) : -1}
              theme={showThemeFor(row)}
              imageBackground={settings?.image_background_color}
              {customFormatTags}
              {allCaps}
              size={showCardSize}
              {lang}
              live
              flow
              strip
              comfortable
              hint={t('show_slide_hint')}
              emptyText="—"
              notes={notesAt(teamNotes, 'service', row)}
              onselect={(idx) => showSelect(row, idx)}
              oncardmenu={(e, sl, idx) => slideMenu(e, item, idx, 'service', showThemeFor(row), row)}
              marked={(idx) => slideHasLayout(item, idx)}
              markHint={t('le_has_layout')}
            />
          </div>
        {/each}
        {#if service.length === 0 && !live?.item}
          <EmptyState class="show-empty" icon={icons.mdiPlaylistPlay} message={t('show_empty_service')} />
        {/if}
      </div>

      </div>
    </section>

    {#if showPreviewOpen}
      {@render splitBar('preview', t('show_split_preview'))}
      {@render showPreviewArea()}
    {/if}
    </div>

    <!-- svelte-ignore a11y_no_static_element_interactions -->
    <section
      class="panel deck-panel live-panel show-side"
      class:drop-active={dropTarget === 'live'}
      ondragover={(e) => allowDrop(e, 'live')}
      ondragleave={() => { if (dropTarget === 'live') dropTarget = null; }}
      ondrop={handleDropLive}
    >
      <div class="deck-head live-head">
        <div class="row-gap deck-title">
          <Icon path={icons.mdiMonitor} size={15} />
          {#if live?.item}<span class="live-dot" title={t(offAir ? `mask_${mask}` : 'live')}></span>{/if}
          <strong title={live?.item?.title || ''}>{live?.item?.title || t('live')}</strong>
        </div>
      </div>
      {@render liveMonitor()}
      {@render playerBar()}

      <!-- Blank / Black / Theme / Clear: always on screen in this layout. -->
      <div class="mask-row" role="group" aria-label={t('live')}>
        <button type="button" class="mask-btn mask-show" class:on={mask === 'normal'} aria-pressed={mask === 'normal'} title={t('show_slide')} onclick={() => api.setMask('normal')}>
          <Icon path={icons.mdiMonitor} size={16} /><span>{t('mask_show')}</span>
        </button>
        <button type="button" class="mask-btn mask-black" class:on={mask === 'black'} aria-pressed={mask === 'black'} title={withKeys(t('blank_screen'), 'blank')} onclick={() => api.setMask(mask === 'black' ? 'normal' : 'black')}>
          <Icon path={icons.mdiMonitorOff} size={16} /><span>{t('mask_black')}</span>
        </button>
        <button type="button" class="mask-btn mask-theme" class:on={mask === 'theme'} aria-pressed={mask === 'theme'} title={withKeys(t('blank_theme'), 'theme')} onclick={() => api.setMask(mask === 'theme' ? 'normal' : 'theme')}>
          <Icon path={icons.mdiImageOutline} size={16} /><span>{t('mask_theme')}</span>
        </button>
        <button type="button" class="mask-btn mask-desktop" class:on={mask === 'desktop'} aria-pressed={mask === 'desktop'} title={withKeys(t('show_desktop'), 'desktop')} onclick={() => api.setMask(mask === 'desktop' ? 'normal' : 'desktop')}>
          <Icon path={icons.mdiLaptop} size={16} /><span>{t('mask_desktop')}</span>
        </button>
      </div>

      <div class="deck-toolbar">
        <div class="row-gap">
          <button class="icon-btn big" title={withKeys(t('prev_slide'), 'prev_slide_more')} onclick={() => api.livePrev()}>
            <Icon path={icons.mdiArrowUp} size={18} />
          </button>
          <button class="icon-btn big" title={withKeys(t('next_slide'), 'next_slide_more')} onclick={() => api.liveNext()}>
            <Icon path={icons.mdiArrowDown} size={18} />
          </button>
          <button class="icon-btn big" title={withKeys(t('live_undo'), 'undo_live')} disabled={!canUndo} onclick={() => api.liveUndo()}>
            <Icon path={icons.mdiUndo} size={16} />
          </button>
        </div>
        <div class="row-gap">
          {@render loopControls()}
        </div>
      </div>

      {@render sectionBar()}

      <div class="show-next">
        <div class="show-next-label">{t('show_next')}</div>
        {#if upNextItem}
          <div class="show-next-body">
            <div class="show-next-card">
              <SlideGrid
                item={upNextItem}
                index={-1}
                theme={upNext.sameItem ? liveTheme : showThemeFor(upNext.row)}
                imageBackground={settings?.image_background_color}
                {customFormatTags}
                {allCaps}
                size="s"
                {lang}
                flow
                strip
                hint={t('show_slide_hint')}
                onselect={() => (upNext.sameItem ? api.liveSelectSlide(upNext.index) : showSelect(upNext.row, upNext.index))}
              />
            </div>
            <div class="show-next-meta">
              {#if !upNext.sameItem}<strong title={upNext.item.title}>{upNext.item.title}</strong>{/if}
              <span>{upNext.slide.tag}</span>
            </div>
          </div>
        {:else}
          <div class="show-next-end">{t('show_next_end')}</div>
        {/if}
      </div>
      <OverlayPanel
        compact
        {lang}
        active={activeOverlayIds}
        libraryVersion={ovSnap?.library_version ?? 0}
        onEdit={(o) => (layoutEditor = { mode: 'overlay', overlay: o })}
        onNew={(o) => (layoutEditor = { mode: 'overlay', overlay: o })}
      />
    </section>
  </div>
{/snippet}

<!-- A bar between two panes of a Show column: drag it, or focus it and use the arrow keys. -->
{#snippet splitBar(pane, label)}
  <!-- A focusable separator is a widget (WAI-ARIA window splitter); Svelte counts it as static. -->
  <!-- svelte-ignore a11y_no_noninteractive_tabindex -->
  <!-- svelte-ignore a11y_no_noninteractive_element_interactions -->
  <div
    class="split-bar"
    role="separator"
    aria-orientation="horizontal"
    aria-label={label}
    aria-valuemin="20"
    aria-valuemax="80"
    aria-valuenow={Math.round(showSplit[pane] * 100)}
    tabindex="0"
    title={label}
    data-pane={pane}
    onpointerdown={(e) => startSplit(e, pane)}
    onkeydown={(e) => splitKey(e, pane)}
  ></div>
{/snippet}

<!-- Show layout: the item picked in the library (or dropped here), under the service slides.
     A click picks a slide, a double click or Enter sends it live. -->
{#snippet showPreviewArea()}
  <!-- svelte-ignore a11y_no_static_element_interactions -->
  <section
    class="panel show-preview"
    class:drop-active={dropTarget === 'preview'}
    aria-label={t('preview')}
    ondragover={(e) => allowDrop(e, 'preview')}
    ondragleave={() => { if (dropTarget === 'preview') dropTarget = null; }}
    ondrop={handleDropPreview}
  >
    <div class="deck-toolbar show-preview-bar" {@attach fitToolbar}>
      <div class="row-gap deck-title">
        <Icon path={icons.mdiMagnify} size={15} />
        <span class="show-preview-label">{t('preview')}</span>
        {#if preview?.item}<strong title={preview.item.title}>{preview.item.title}</strong>{/if}
      </div>
      <div class="row-gap">
        {@render previewActions(true)}
        <button class="icon-btn pv-close" title={t('show_preview_close')} aria-label={t('show_preview_close')} onclick={closeShowPreview}>
          <Icon path={icons.mdiClose} size={16} />
        </button>
      </div>
    </div>
    <SlideGrid
      item={preview?.item}
      index={preview?.slide_index ?? 0}
      theme={previewTheme}
      imageBackground={settings?.image_background_color}
      {customFormatTags}
      {allCaps}
      size={showCardSize}
      {lang}
      navigate
      strip
      hint={t('slide_row_hint_layout')}
      emptyText={t('empty_preview')}
      onselect={(idx) => api.setPreviewSlide(idx)}
      onactivate={(idx) => api.setLive(preview.item, idx)}
      oncardmenu={previewSlideMenu}
      marked={(idx) => slideHasLayout(preview?.item, idx)}
      markHint={t('le_has_layout')}
      notes={previewNotes}
    />
  </section>
{/snippet}
<!-- Omni-Search Command Palette (Ctrl+K) -->
{#if omniOpen}
  <Dialog open class="omni-modal" label={t('quick_search')} width="560px" align="top" closeOnOutsideClick onClose={() => (omniOpen = false)}>
    <input
      bind:this={omniInputEl}
      class="input omni-input"
      data-autofocus
      placeholder={t('omni_placeholder')}
      bind:value={omniQuery}
      oninput={onOmniInput}
      onkeydown={onOmniSubmit}
    />
    <div class="omni-list">
      {#each omniSongs as s}
        <button
          class="omni-item"
          onclick={() => { openSong(s.id, false); omniOpen = false; }}
          ondblclick={() => { openSong(s.id, true); omniOpen = false; }}
        >
          <strong>{s.title}</strong>
          <span>{s.snippet}</span>
        </button>
      {/each}
    </div>
  </Dialog>
{/if}

<!-- Quick Edit Modal -->
{#if editModal}
  <Dialog open title={`${t('quick_edit_slide')} — ${editModal.tag}`} width="560px" closeLabel={t('close')} onClose={closeQuickEdit}>
    <p class="hint">{t('quick_edit_hint')}</p>
    <textarea class="input" data-autofocus rows="7" bind:value={editModal.rawText}></textarea>
    {#snippet footer()}
      <Button variant="ghost" size="sm" class="btn subtle" onclick={closeQuickEdit}>{t('cancel')}</Button>
      <Button variant="primary" size="sm" class="btn primary" onclick={saveQuickEdit}>{t('save')}</Button>
    {/snippet}
  </Dialog>
{/if}

<!-- QR Connect Modal -->
{#if qrOpen}
  <Dialog open class="qr-modal" title={t('qr_title')} width="340px" closeLabel={t('close')} closeOnOutsideClick onClose={() => (qrOpen = false)}>
    <!-- With a password set, each picture carries a new one-time pairing code (5 minutes). -->
    <img src={`/api/qr.svg?k=${qrKey}`} alt={t('qr_code')} class="qr-img" />
    <p class="dlg-hint">{t('qr_hint')}</p>
    {#if info?.urls?.remote}
      <code class="qr-url">{info.urls.remote}</code>
    {/if}
    {#if qrAuth?.password_set}
      <p class="dlg-hint">{t('qr_pair_hint')}</p>
    {:else if qrAuth}
      <p class="qr-warn">{t('qr_open_warning')}</p>
      <Button variant="secondary" size="sm" class="btn" onclick={() => { qrOpen = false; openSettings('network'); }}>{t('qr_set_password')}</Button>
    {/if}
    {#snippet footer()}
      <Button variant="secondary" size="sm" class="btn" onclick={() => (qrOpen = false)}>{t('close')}</Button>
    {/snippet}
  </Dialog>
{/if}

<!-- Stage, Props & Macros Modal -->
{#if stageModalOpen}
  <Dialog open title={t('stage_modal_title')} width="560px" closeLabel={t('close')} closeOnOutsideClick onClose={() => (stageModalOpen = false)}>
    <div class="row-gap" style="justify-content: space-between; align-items: center;">
      <div class="sub-label" style="margin: 0;">{t('macros_label')}</div>
      <Button variant="ghost" size="sm" class="btn subtle" onclick={() => { stageModalOpen = false; macrosDialogOpen = true; }}>{t('manage_macros')}</Button>
    </div>
    <div class="row-gap wrap">
      {#each macros as m}
        <button class="macro-btn" style="--mc: {m.color};" onclick={() => api.runMacro(m.id)}>
          {macroName(m, lang)}
        </button>
      {/each}
    </div>

    <div class="sub-label">{t('clear_layers_label')}</div>
    <div class="row-gap wrap">
      <Button variant="ghost" size="sm" class="btn subtle" onclick={() => api.clearLayer('text')}>{t('clear_text')}</Button>
      <Button variant="ghost" size="sm" class="btn subtle" onclick={() => api.clearLayer('props')}>{t('clear_props')}</Button>
      <Button variant="danger" size="sm" class="btn danger" onclick={() => api.clearLayer('all')}>{t('clear_all')}</Button>
    </div>

    <div class="sub-label">{t('stage_label')} (/stage)</div>
    <div class="row-gap">
      <input
        class="input"
        placeholder={t('stage_msg_placeholder')}
        bind:value={stageMsg}
        onkeydown={(e) => e.key === 'Enter' && sendStageMessage()}
      />
      <Button variant="secondary" size="sm" class="btn" onclick={sendStageMessage}>{t('send')}</Button>
      <Button variant="ghost" size="sm" class="btn subtle" onclick={() => { stageMsg = ''; sendStageMessage(); }}>×</Button>
    </div>

    <div class="row-gap wrap">
      <Button variant="secondary" size="sm" active={stage?.show_chords} class="btn" onclick={toggleStageChords}>{t('chords')}</Button>
    </div>

    <!-- Stage timer (countdown, until a time, elapsed) and the projector's countdown -->
    <TimersPanel {stage} props={layers?.props} {lang} />

    <div class="sub-label">{t('display_label')} (/display)</div>

    <div class="row-gap">
      <input
        class="input"
        placeholder={t('screen_alert_placeholder')}
        bind:value={alertInput}
        onkeydown={(e) => e.key === 'Enter' && setAlert()}
      />
      <Button variant="secondary" size="sm" class="btn" onclick={setAlert}>{t('alert_display')}</Button>
      <Button variant="ghost" size="sm" class="btn subtle" onclick={() => { alertInput = ''; setAlert(); }}>×</Button>
    </div>

    <div class="sub-label">{t('default_bg_label')}</div>
    <div class="chip-wrap">
      {#each bgPresets as preset}
        <button class="chip" onclick={() => applyBgPreset(preset)}>{t(`bg_preset_${preset.name}`)}</button>
      {/each}
    </div>
    <label class="row-gap">
      <span class="sub-label">{t('dim')}: {Math.round((layers?.media?.dim ?? 0.25) * 100)}%</span>
      <input
        type="range"
        min="0"
        max="80"
        value={Math.round((layers?.media?.dim ?? 0.25) * 100)}
        oninput={updateDim}
      />
    </label>
  </Dialog>
{/if}

<!-- Planning Center Services Modal -->
{#if pcoOpen}
  <Dialog open title="Planning Center Services" width="620px" closeLabel={t('close')} onClose={() => (pcoOpen = false)}>
    {#if !pcoStatus?.configured}
      <p class="hint">
        {t('pco_token_hint')}
        <a href="https://api.planningcenteronline.com/oauth/applications" target="_blank" style="color: var(--accent-2);">
          api.planningcenteronline.com/oauth/applications
        </a>
        {t('pco_enter_creds')}
      </p>
      {#if pcoStatus?.shared_with_openlp}
        <p class="hint">{t('pco_shared_openlp')}</p>
      {/if}
      <input class="input" placeholder={t('pco_application_id')} bind:value={pcoAppId} />
      <input class="input" type="password" placeholder={t('pco_secret')} bind:value={pcoSecret} />
    {:else}
      <div class="hint">
        {t('pco_connected')} (App ID: <code>{pcoStatus.app_id_hint}</code>)
        {#if pcoStatus.linked_plan}
          · {t('pco_last_plan')}: <strong>{pcoStatus.linked_plan.title}</strong> ({pcoStatus.linked_plan.last_synced})
        {/if}
        · <Button variant="ghost" size="sm" class="btn subtle" onclick={() => { pcoOpen = false; if (layout !== 'show' && !showLibrary) toggleViewSetting('show_library'); tab = 'pco'; }}>{t('pco_browse_in_library')}</Button>
      </div>

      <div class="row-gap">
        <select
          class="input"
          bind:value={pcoSelectedType}
          onchange={() => loadPcoPlans(pcoSelectedType)}
        >
          {#each pcoTypes as st}
            <option value={st.id}>{st.name}</option>
          {/each}
        </select>
        <Button variant="secondary" size="sm" class="btn" disabled={pcoBusy} onclick={loadPcoTypes}>↻</Button>
      </div>

      <div class="pco-plans">
        {#each pcoPlans as plan (plan.id)}
          <div class="pco-plan-row">
            <div class="pco-plan-info">
              <strong>{plan.dates || plan.title}</strong>
              <span>{plan.title} · {t('items_count').replace('{n}', String(plan.items_count))}</span>
            </div>
            <div class="row-gap">
              <Button variant="primary" size="sm" class="btn primary" disabled={pcoBusy} onclick={() => syncPcoPlan(plan, true)}>
                {t('sync')}
              </Button>
              <Button variant="ghost" size="sm" class="btn subtle" disabled={pcoBusy} onclick={() => syncPcoPlan(plan, false)}>
                {t('append')}
              </Button>
            </div>
          </div>
        {/each}
        {#if pcoPlans.length === 0 && !pcoBusy}
          <div class="empty-hint">{t('pco_no_plans')}</div>
        {/if}
      </div>

    {/if}

    {#if pcoMsg}
      <div class="hint" style="color: var(--accent-hover);">{pcoMsg}</div>
    {/if}
    {#snippet footer()}
      {#if !pcoStatus?.configured}
        <Button variant="ghost" size="sm" class="btn subtle" onclick={() => (pcoOpen = false)}>{t('cancel')}</Button>
        <Button variant="primary" size="sm" class="btn primary" disabled={pcoBusy} onclick={savePcoConfig}>
          {pcoBusy ? t('connecting') : t('connect')}
        </Button>
      {:else}
        <Button variant="ghost" size="sm" class="foot-left" onclick={disconnectPco}>{t('disconnect')}</Button>
        <Button variant="secondary" size="sm" class="btn" onclick={() => (pcoOpen = false)}>{t('close')}</Button>
      {/if}
    {/snippet}
  </Dialog>
{/if}

<!-- File → Print Service (OpenLP's Print Service dialog); built only while open -->
{#if printOpen}
  <PrintServiceDialog {service} {settings} {lang} onClose={() => (printOpen = false)} />
{/if}

<!-- Persistent Settings Dialog (OpenLP Configure OpenWorship…) -->
<SettingsDialog
  open={settingsOpen}
  initialTab={settingsTab}
  currentSettings={settings}
  {themes}
  {bibles}
  {info}
  {pcoStatus}
  {lang}
  themesList={themesPanel}
  onClose={() => (settingsOpen = false)}
  onPcoUpdated={(st) => (pcoStatus = st)}
  onOpenBackups={() => { settingsOpen = false; backupsOpen = true; }}
  onLaunchDisplay={(sc, custom) => launchDisplayOn(sc, false, custom)}
/>

<!-- Settings → Configure Shortcuts… (OpenLP's shortcut dialog) -->
<ShortcutsDialog open={shortcutsOpen} currentSettings={settings} {lang} onClose={() => (shortcutsOpen = false)} />

<!-- Full Song Editor Modal -->
<SongEditorModal
  open={songEditorOpen}
  songId={songEditorId}
  {themes}
  {lang}
  onClose={() => (songEditorOpen = false)}
  onSaved={onSongSaved}
  onPrintChordSheet={(id) => (chordSheetSongId = id)}
/>

<!-- File → Export → Songs… (.zip) -->
<ExportSongsDialog open={songExportOpen} songCount={info?.song_count ?? songs.length} {lang} onClose={() => (songExportOpen = false)} />

<!-- Tools → Song Usage Report… (CCLI & pruning) -->
<SongUsageDialog open={songUsageOpen} canDelete={isLocalConsole} {settings} {lang} onClose={() => (songUsageOpen = false)} />

<!-- Printable Chord Sheet (with transposition) -->
{#if chordSheetSongId != null}
  <PrintChordSheetDialog songId={chordSheetSongId} {settings} {lang} onClose={() => (chordSheetSongId = null)} />
{/if}

<!-- Song Maintenance and Find Duplicate Songs (OpenLP Tools / Songs toolbar) -->
<SongMaintenanceDialog open={songMaintOpen} {lang} onClose={() => (songMaintOpen = false)} onChanged={refreshSongs} />
<DuplicateSongsDialog open={duplicatesOpen} {lang} onClose={() => (duplicatesOpen = false)} onChanged={refreshSongs} />
<!-- Tools > Backups… (src/backup): list and restore -->
<BackupsDialog open={backupsOpen} {lang} onClose={() => (backupsOpen = false)} onRestored={onBackupRestored} onSettings={() => openSettings('backups')} />
<!-- Tools > Manage Macros… -->
<MacrosDialog open={macrosDialogOpen} {macros} {lang} onClose={() => (macrosDialogOpen = false)} />
<!-- OpenLP theme files (.otz): import / export, with its questions and result toasts -->
<ThemeTransfer bind:this={themeTransfer} bind:asking={themeAsking} {lang} isLocal={isLocalConsole} onImported={onThemesImported} />

<!-- Layout editor: items on a slide, or an overlay -->
{#if layoutEditor}
  <LayoutEditor
    mode={layoutEditor.mode}
    item={layoutEditor.item ?? null}
    index={layoutEditor.index ?? 0}
    overlay={layoutEditor.overlay ?? null}
    theme={layoutEditor.mode === 'slide' ? layoutEditor.theme : liveTheme}
    media={layers?.media}
    sampleSlide={mask === 'normal' ? liveSlide : null}
    {allCaps}
    {customFormatTags}
    imageBackground={settings?.image_background_color}
    {lang}
    isLocal={isLocalConsole}
    onClose={() => (layoutEditor = null)}
  />
{/if}
<!-- File > Import > Songs (OpenLP's Song Import Wizard) -->
<SongImportWizard
  open={songImportOpen}
  {lang}
  local={isLocalConsole}
  onClose={() => (songImportOpen = false)}
  onImported={refreshSongs}
/>
<!-- File > Import > Bible -->
<BibleImportDialog
  open={bibleImportOpen}
  {lang}
  onClose={() => (bibleImportOpen = false)}
  onImported={refreshBibles}
/>

<!-- Visual Theme Editor Modal -->
<ThemeEditorModal
  open={themeEditorOpen}
  themeName={themeEditorName}
  {lang}
  onClose={closeThemeEditor}
  onSaved={onThemeSaved}
/>

<!-- Questions before something is lost (lib/ask.js) -->
<Ask {lang} />

<!-- Right-Click Context Menu (OpenLP style) -->
{#if ctxMenu}
  {#key ctxMenu}
  <Menu class="ctx-menu" at={ctxMenu} focusFirst={ctxMenu.byKey} onClose={() => (ctxMenu = null)}>
    {#if ctxMenu.kind === 'song'}
      <MenuItem onclick={() => { const s = ctxMenu.target; ctxMenu = null; openSong(s.id, false); }}>{t('preview')}</MenuItem>
      <MenuItem onclick={() => { const s = ctxMenu.target; ctxMenu = null; openSong(s.id, true); }}>{t('send_live')}</MenuItem>
      <MenuItem onclick={() => { const s = ctxMenu.target; ctxMenu = null; addSongToService(s.id); }}>{t('add_to_service')}</MenuItem>
      <MenuItem onclick={() => { const s = ctxMenu.target; ctxMenu = null; toggleFavourite(s); }}>{favSet.has(ctxMenu.target.id) ? t('fav_remove') : t('fav_add')}</MenuItem>
      <div class="ow-menu-sep"></div>
      <MenuItem onclick={() => { const s = ctxMenu.target; ctxMenu = null; openSongEditor(s.id); }}>{t('edit_song')}…</MenuItem>
      <MenuItem onclick={() => { ctxMenu = null; openSongEditor(null); }}>{t('new_song')}…</MenuItem>
      <div class="ow-menu-sep"></div>
      <MenuItem onclick={() => { const s = ctxMenu.target; ctxMenu = null; chordSheetSongId = s.id; }}>{t('print_chord_sheet')}</MenuItem>
      <SubMenu label={t('menu_export')}>
        <MenuItem href={api.songExportUrl(ctxMenu.target.id, 'openlyrics')} download onclick={() => (ctxMenu = null)}>{t('export_openlyrics')}</MenuItem>
        <MenuItem href={api.songExportUrl(ctxMenu.target.id, 'chordpro')} download onclick={() => (ctxMenu = null)}>{t('export_chordpro')}</MenuItem>
      </SubMenu>
      <div class="ow-menu-sep"></div>
      <MenuItem danger class="danger-item" onclick={() => { const s = ctxMenu.target; ctxMenu = null; removeSong(s); }}>{t('delete_song')}</MenuItem>
    {:else if ctxMenu.kind === 'service'}
      <MenuItem onclick={() => { const { idx } = ctxMenu.target; ctxMenu = null; api.serviceSelect(idx, false); }}>{t('preview')}</MenuItem>
      <MenuItem onclick={() => { const { idx } = ctxMenu.target; ctxMenu = null; api.serviceSelect(idx, true); }}>{t('send_live')}</MenuItem>
      <div class="ow-menu-sep"></div>
      <MenuItem onclick={() => { const { item, idx } = ctxMenu.target; ctxMenu = null; noteModal = { index: idx, title: item.title, notes: item.notes || '' }; }}>{t('edit_note')}</MenuItem>
      <MenuItem onclick={() => { const { item, idx } = ctxMenu.target; ctxMenu = null; itemThemeModal = { idx, title: item.title, theme: item.theme_name || '' }; }}>{t('change_item_theme')}…</MenuItem>
      {#if ctxMenu.target.item.kind === 'song' && ctxMenu.target.item.source_id}
        <MenuItem onclick={() => { const { item } = ctxMenu.target; ctxMenu = null; openSongEditor(item.source_id); }}>{t('edit_song')}…</MenuItem>
      {:else if ctxMenu.target.item.kind === 'custom' && ctxMenu.target.item.source_id}
        <MenuItem onclick={() => { const { item } = ctxMenu.target; ctxMenu = null; editCustom(item.source_id); }}>{t('edit_custom')}…</MenuItem>
      {/if}
      <MenuItem onclick={() => { const { item } = ctxMenu.target; ctxMenu = null; toggleServiceExpand(item); }}>{expandedService[ctxMenu.target.item.id] ? t('collapse') : t('expand')}</MenuItem>
      <!-- OpenLP's "Auto play slides" submenu, flattened -->
      <div class="ow-menu-sep"></div>
      <MenuItem checked={ctxMenu.target.item.auto_play?.mode === 'loop'} onclick={() => { const { item, idx } = ctxMenu.target; ctxMenu = null; setItemAutoPlay(idx, item, 'loop'); }}>{t('auto_play_loop')}</MenuItem>
      <MenuItem checked={ctxMenu.target.item.auto_play?.mode === 'once'} onclick={() => { const { item, idx } = ctxMenu.target; ctxMenu = null; setItemAutoPlay(idx, item, 'once'); }}>{t('auto_play_once')}</MenuItem>
      <MenuItem onclick={() => { const { item, idx } = ctxMenu.target; ctxMenu = null; setItemAutoPlayDelay(idx, item); }}>{t('auto_play_delay')}{item_delay_label(ctxMenu.target.item)}…</MenuItem>
      <MenuItem disabled={ctxMenu.target.idx <= 0} onclick={() => { const { idx } = ctxMenu.target; ctxMenu = null; api.serviceMove(idx, idx - 1); selectedServiceIdx = idx - 1; }}>{t('move_up')}</MenuItem>
      <MenuItem disabled={ctxMenu.target.idx >= service.length - 1} onclick={() => { const { idx } = ctxMenu.target; ctxMenu = null; api.serviceMove(idx, idx + 1); selectedServiceIdx = idx + 1; }}>{t('move_down')}</MenuItem>
      <div class="ow-menu-sep"></div>
      <MenuItem danger class="danger-item" onclick={() => { const { idx } = ctxMenu.target; ctxMenu = null; removeServiceItem(idx); }}>{t('remove_from_service')}</MenuItem>
    {:else if ctxMenu.kind === 'bible_verse'}
      <MenuItem onclick={() => { const { idx } = ctxMenu.target; ctxMenu = null; sendSelectedVerses('preview', idx); }}>{t('preview')}</MenuItem>
      <MenuItem onclick={() => { const { idx } = ctxMenu.target; ctxMenu = null; sendSelectedVerses('live', idx); }}>{t('send_live')}</MenuItem>
      <MenuItem onclick={() => { const { idx } = ctxMenu.target; ctxMenu = null; sendSelectedVerses('service', idx); }}>{t('add_to_service')}</MenuItem>
      <div class="ow-menu-sep"></div>
      <MenuItem onclick={() => { ctxMenu = null; selectedBibleIndices = bibleTextResults.map((_, i) => i); }}>{t('select_all')} ({bibleTextResults.length})</MenuItem>
    {:else if ctxMenu.kind === 'custom'}
      <MenuItem onclick={() => { const c = ctxMenu.target; ctxMenu = null; openCustom(c.id, false); }}>{t('preview')}</MenuItem>
      <MenuItem onclick={() => { const c = ctxMenu.target; ctxMenu = null; openCustom(c.id, true); }}>{t('send_live')}</MenuItem>
      <MenuItem onclick={() => { const c = ctxMenu.target; ctxMenu = null; addCustomToService(c.id); }}>{t('add_to_service')}</MenuItem>
      <div class="ow-menu-sep"></div>
      <MenuItem onclick={() => { const c = ctxMenu.target; ctxMenu = null; editCustom(c.id); }}>{t('edit_custom')}…</MenuItem>
      <MenuItem danger class="danger-item" onclick={() => { const c = ctxMenu.target; ctxMenu = null; removeCustom(c); }}>{t('delete_custom')}</MenuItem>
    {:else if ctxMenu.kind === 'slide'}
      {@const tg = ctxMenu.target}
      {@const sl = tg.item.slides?.[tg.idx]}
      <!-- Quick edit: a song's slide in the Preview or in the Show grid (a service item). Saving
           updates that song wherever it is (Preview, Live, service), as from the Preview. -->
      {#if (tg.where === 'preview' || tg.where === 'service') && tg.item.kind === 'song' && tg.item.source_id && sl?.openlp_key}
        <MenuItem onclick={() => { const { item } = tg; const slide = sl; ctxMenu = null; openQuickEdit(item, slide); }}>{t('quick_edit_slide')}…</MenuItem>
      {/if}
      <MenuItem
        disabled={!slideRefFor(tg.item, tg.idx)}
        title={slideRefFor(tg.item, tg.idx) ? '' : t('le_slide_no_items')}
        onclick={() => { const { item, idx, theme } = tg; ctxMenu = null; layoutEditor = { mode: 'slide', item, index: idx, theme }; }}
      >{t('le_edit_layout')}</MenuItem>
      <MenuItem onclick={() => { const target = ctxMenu.target; ctxMenu = null; openSlideNote(target); }}>{t('team_note_menu')}</MenuItem>
    {:else if ctxMenu.kind === 'theme'}
      <MenuItem onclick={() => { const th = ctxMenu.target; ctxMenu = null; api.setDefaultTheme(th.name); }}>{t('set_default_theme')}</MenuItem>
      <MenuItem onclick={() => { const th = ctxMenu.target; ctxMenu = null; api.applyItemTheme('preview', th.name); }}>{t('apply_preview')}</MenuItem>
      <MenuItem onclick={() => { const th = ctxMenu.target; ctxMenu = null; api.applyItemTheme('live', th.name); }}>{t('apply_live')}</MenuItem>
      <div class="ow-menu-sep"></div>
      <MenuItem onclick={() => { const th = ctxMenu.target; ctxMenu = null; openThemeEditor(th.name); }}>{t('edit_theme')}…</MenuItem>
      <MenuItem onclick={() => { const th = ctxMenu.target; ctxMenu = null; duplicateSelectedTheme(th.name); }}>{t('duplicate_theme')}…</MenuItem>
      <MenuItem onclick={() => { ctxMenu = null; openThemeEditor(null); }}>{t('new_theme')}…</MenuItem>
      <MenuItem danger class="danger-item" disabled={ctxMenu.target.name === defaultTheme} onclick={() => { const th = ctxMenu.target; ctxMenu = null; deleteTheme(th.name); }}>{t('delete_theme')}…</MenuItem>
      <div class="ow-menu-sep"></div>
      <MenuItem onclick={() => { const th = ctxMenu.target; ctxMenu = null; exportSelectedThemes(th.name); }}>{t('export_theme')}{themeMulti.length > 1 && themeMulti.includes(ctxMenu.target.name) ? ` (${themeMulti.length})` : ''}</MenuItem>
      <MenuItem onclick={() => { ctxMenu = null; importThemeFiles(); }}>{t('import_theme')}</MenuItem>
    {/if}
  </Menu>
  {/key}
{/if}

<!-- Display screen picker (OpenLP Settings > Screens) -->
<!-- Hidden while a dialog is open, so it never covers the dialog's buttons; it comes back after. -->
{#if displayNotice && !anyModalOpen() && !openMenu && !ctxMenu}
  <div class="display-notice" role="status">
    <span>{displayNotice.text}</span>
    {#if displayNotice.open}
      <Button variant="primary" size="sm" class="btn primary" onclick={() => openRememberedDisplay(displayNotice.open)}>{t('display_open_now')}</Button>
    {:else if displayNotice.pick}
      <Button variant="primary" size="sm" class="btn primary" onclick={() => { displayNotice = null; openScreenPicker(); }}>{t('show_display_on')}…</Button>
    {:else if displayNotice.extend}
      <Button variant="primary" size="sm" class="btn primary" onclick={extendScreens}>{t('display_extend')}</Button>
    {/if}
    <Button variant="ghost" size="sm" class="btn subtle" onclick={() => (displayNotice = null)} ariaLabel={t('close')}>×</Button>
  </div>
{/if}

{#if backupNotice && !anyModalOpen() && !openMenu && !ctxMenu}
  <div class="backup-notice" role="status">
    <span title={backupNotice.error || ''}>{t('bk_notice_failed').replace('{msg}', failureText(t, backupNotice))}</span>
    <Button variant="ghost" size="sm" class="btn subtle" onclick={() => { backupNoticeDismissed = backupNotice.at; backupNotice = null; openSettings('backups'); }}>{t('bk_notice_settings')}</Button>
    <Button variant="ghost" size="sm" class="btn subtle" onclick={() => { backupNoticeDismissed = backupNotice.at; backupNotice = null; }} ariaLabel={t('close')}>×</Button>
  </div>
{/if}

{#if stopped}
  <div class="stopped-overlay">
    <div>
      <h2>{t('quit_done_title')}</h2>
      <p>{t('quit_done_text')}</p>
    </div>
  </div>
{/if}

{#if screenPicker}
  <Dialog open title={t('show_display_on')} width="560px" closeLabel={t('close')} onClose={() => (screenPicker = null)}>
    <div class="col-gap">
      {#each screenPicker.screens as sc, i}
        <label class="check screen-choice">
          <input type="radio" name="ow-screen" checked={screenPicker.chosen === i} onchange={() => (screenPicker.chosen = i)} />
          <span>{sc.label} — {sc.width}×{sc.height}{sc.primary ? ` (${t('screen_primary')})` : ''}</span>
        </label>
      {/each}
      {#if screenPicker.note}<div class="hint">{screenPicker.note}</div>{/if}
      {#if screenPicker.error}<div class="hint" style="color: #f87171;">{screenPicker.error}</div>{/if}
    </div>
    {#snippet footer()}
      <Button variant="ghost" size="sm" class="btn subtle" onclick={() => (screenPicker = null)}>{t('cancel')}</Button>
      <Button variant="primary" size="sm" class="btn primary" onclick={() => launchDisplayOn(screenPicker.screens[screenPicker.chosen])}>{t('screen_open_fullscreen')}</Button>
    {/snippet}
  </Dialog>
{/if}

<!-- Alerts (OpenLP Tools > Alert, F7) -->
{#if alertsOpen}
  <Dialog open class="alerts-modal" title={t('alerts')} width="560px" closeLabel={t('close')} onClose={() => (alertsOpen = false)}>
    <div class="alerts-body">
      <div class="list alerts-list">
        {#each savedAlerts as a (a.id)}
          <div class="list-row" class:selected={alertDraft.id === a.id}>
            <button class="row-main" onclick={() => (alertDraft = { id: a.id, text: a.text })} ondblclick={() => { alertDraft = { id: a.id, text: a.text }; displayAlert(); }}>
              <div class="row-title">{a.text}</div>
            </button>
            <button class="icon-btn" title={t('delete')} onclick={() => deleteSavedAlert(a)}><Icon path={icons.mdiDeleteOutline} size={14} /></button>
          </div>
        {/each}
        {#if savedAlerts.length === 0}
          <div class="empty-hint">{t('alerts_none')}</div>
        {/if}
      </div>
      <label class="col-gap">
        <span class="sub-label">{t('alert_text')}</span>
        <input class="input" bind:value={alertDraft.text} placeholder={t('alert_text_hint')} onkeydown={(e) => { if (e.key === 'Enter') displayAlert(); }} />
      </label>
      {#if alertDraft.text.includes('<>')}
        <label class="col-gap">
          <span class="sub-label">{t('alert_param')}</span>
          <input class="input" bind:value={alertParam} onkeydown={(e) => { if (e.key === 'Enter') displayAlert(); }} />
        </label>
      {/if}
      <div class="row-gap wrap">
        <Button variant="secondary" size="sm" class="btn" onclick={() => (alertDraft = { id: null, text: '' })}>{t('new')}</Button>
        <Button variant="secondary" size="sm" class="btn" onclick={saveAlertDraft} disabled={!alertDraft.text.trim()}>{t('save')}</Button>
        {#if alertActive}
          <span class="hint" style="margin-left: auto;">{t('alert_showing')}: “{alertActive}”</span>
        {/if}
      </div>
      <div class="alert-settings">
        <label>{t('alert_location')}
          <select class="input" value={settings?.alert_location || 'bottom'} onchange={(e) => api.saveSettings({ alert_location: e.target.value })}>
            <option value="top">{t('loc_top')}</option>
            <option value="middle">{t('loc_middle')}</option>
            <option value="bottom">{t('loc_bottom')}</option>
          </select>
        </label>
        <label>{t('alert_timeout')}
          <input class="input num-in" type="number" min="0" max="600" value={settings?.alert_timeout_secs ?? 5} onchange={(e) => api.saveSettings({ alert_timeout_secs: Math.max(0, Number(e.target.value) || 0) })} />
        </label>
        <label>{t('alert_bg')}
          <input type="color" value={settings?.alert_background_color || '#660000'} onchange={(e) => api.saveSettings({ alert_background_color: e.target.value })} />
        </label>
        <label>{t('alert_fg')}
          <input type="color" value={settings?.alert_font_color || '#ffffff'} onchange={(e) => api.saveSettings({ alert_font_color: e.target.value })} />
        </label>
      </div>
    </div>
    {#snippet footer()}
      <Button variant="ghost" size="sm" class="btn subtle" onclick={() => api.showAlert(null)} disabled={!alertActive}>{t('alert_clear')}</Button>
      <Button variant="ghost" size="sm" class="btn subtle" onclick={() => (alertsOpen = false)}>{t('close')}</Button>
      <Button variant="secondary" size="sm" class="btn" onclick={() => displayAlert(false)} disabled={!alertDraft.text.trim()}>{t('alert_display')}</Button>
      <Button variant="primary" size="sm" class="btn primary" onclick={() => displayAlert(true)} disabled={!alertDraft.text.trim()}>{t('alert_display_close')}</Button>
    {/snippet}
  </Dialog>
{/if}

<!-- Change Item Theme (OpenLP service item "Change Item Theme") -->
{#if itemThemeModal}
  <Dialog open title={`${t('change_item_theme')} — ${itemThemeModal.title}`} width="480px" closeLabel={t('close')} onClose={() => (itemThemeModal = null)}>
    <select class="input" bind:value={itemThemeModal.theme}>
      <option value="">{t('theme_default_option')}</option>
      {#each themes as th (th.name)}
        <option value={th.name}>{th.name}</option>
      {/each}
    </select>
    {#snippet footer()}
      <Button variant="ghost" size="sm" class="btn subtle" onclick={() => (itemThemeModal = null)}>{t('cancel')}</Button>
      <Button variant="primary" size="sm" class="btn primary" onclick={async () => { const m = itemThemeModal; itemThemeModal = null; await api.applyItemTheme('service', m.theme || null, m.idx); }}>{t('apply')}</Button>
    {/snippet}
  </Dialog>
{/if}

<!-- Service Item Note Modal (via right-click -> Edit Note…) -->
{#if noteModal}
  <Dialog open title={`${t('edit_note').replace('…', '')} — ${noteModal.title}`} width="560px" closeLabel={t('close')} onClose={closeNote}>
    <textarea class="input" data-autofocus rows="4" placeholder={t('note_placeholder')} bind:value={noteModal.notes}></textarea>
    {#snippet footer()}
      <Button variant="ghost" size="sm" class="btn subtle" onclick={closeNote}>{t('cancel')}</Button>
      <Button variant="primary" size="sm" class="btn primary" onclick={saveServiceNoteModal}>{t('save')}</Button>
    {/snippet}
  </Dialog>
{/if}

<!-- Team note on a slide (shown here and on /stage, never on the projector) -->
{#if slideNoteModal}
  <Dialog open title={`${t('team_note_title')} — ${slideNoteModal.title} · ${slideNoteModal.tag}`} width="560px" closeLabel={t('close')} onClose={closeSlideNote}>
    <input
      class="input"
      type="text"
      maxlength={MAX_NOTE_CHARS}
      data-autofocus
      placeholder={t('team_note_placeholder')}
      bind:value={slideNoteModal.note}
      onkeydown={(e) => { if (e.key === 'Enter') { e.preventDefault(); saveSlideNote(); } }}
    />
    <p class="hint">{t(`team_note_scope_${slideNoteModal.scope || 'item'}`)}</p>
    {#snippet footer()}
      <Button variant="ghost" size="sm" class="btn subtle" onclick={closeSlideNote}>{t('cancel')}</Button>
      <Button variant="secondary" size="sm" class="btn" disabled={!slideNoteModal.had} onclick={() => saveSlideNote('')}>{t('team_note_remove')}</Button>
      <Button variant="primary" size="sm" class="btn primary" onclick={() => saveSlideNote()}>{t('save')}</Button>
    {/snippet}
  </Dialog>
{/if}

<!-- About Modal -->
{#if aboutOpen}
  <Dialog open title="OpenWorship" width="560px" closeLabel={t('close')} closeOnOutsideClick onClose={() => (aboutOpen = false)}>
    <p class="hint">
      {t('about_desc')}<br />
      {t('data_dir')}: <code>{info?.data_dir}</code><br />
      {t('loaded')}: {t('about_counts').replace('{songs}', String(info?.song_count)).replace('{bibles}', String(info?.bible_count)).replace('{themes}', String(info?.theme_count ?? themes.length))}
    </p>
    {#snippet footer()}
      <Button variant="primary" size="sm" class="btn primary" onclick={() => (aboutOpen = false)}>{t('ok')}</Button>
    {/snippet}
  </Dialog>
{/if}

<style>
  .control-shell {
    display: flex;
    flex-direction: column;
    height: 100vh;
    overflow: hidden;
  }

  .menubar {
    display: flex;
    align-items: center;
    justify-content: space-between;
    padding: 0 8px;
    height: 30px;
    background: var(--surface-1);
    border-bottom: 1px solid var(--border);
    font-size: var(--text-sm);
    user-select: none;
    z-index: 40;
  }

  .menu-left,
  .menu-right {
    display: flex;
    align-items: center;
    gap: 4px;
  }

  .menu-item {
    position: relative;
  }

  .menu-trigger {
    background: transparent;
    border: none;
    color: var(--text);
    padding: 4px 10px;
    border-radius: var(--r-xs);
    font-size: var(--text-sm);
  }
  .menu-trigger:hover,
  .menu-trigger.open {
    background: var(--surface-3);
  }

  .menu-meta {
    font-size: var(--text-xs);
    color: var(--muted);
    margin-left: 4px;
  }

  .status-dot {
    width: 8px;
    height: 8px;
    border-radius: 50%;
    background: var(--live);
  }
  .status-dot.online {
    background: var(--ok);
  }

  .meta-badge {
    font-size: var(--text-xs);
    color: var(--muted);
    background: var(--panel-2);
    padding: 2px 8px;
    border-radius: 999px;
  }

  .top-actions {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 8px;
  }

  .btn-group {
    display: inline-flex;
    gap: 2px;
  }

  .link-btn {
    text-decoration: none;
    display: inline-flex;
    align-items: center;
  }

  .omni-btn {
    color: var(--muted);
    display: inline-flex;
    align-items: center;
    gap: 8px;
  }
  .omni-btn kbd {
    background: var(--bg);
    border: 1px solid var(--border);
    border-radius: var(--r-xs);
    padding: 1px 5px;
    font-size: var(--text-xs);
  }

  .output-links {
    display: inline-flex;
    gap: 6px;
    margin-left: 4px;
  }
  .output-links a {
    color: var(--accent-2);
    text-decoration: none;
    font-size: var(--text-sm);
    font-weight: 600;
    padding: 4px 7px;
    border-radius: var(--r-sm);
    background: var(--accent-tint);
  }
  .output-links a:hover {
    background: var(--accent-tint);
  }

  .macro-bar {
    display: flex;
    align-items: center;
    gap: 8px;
    padding: 6px 14px;
    background: var(--bg);
    border-bottom: 1px solid var(--border);
    overflow-x: auto;
  }
  .bar-label {
    font-size: var(--text-xs);
    font-weight: 600;
    color: var(--muted);
  }
  .macro-btn {
    background: color-mix(in srgb, var(--mc) 20%, var(--panel-2));
    border: 1px solid color-mix(in srgb, var(--mc) 55%, var(--border));
    color: var(--text-1);
    padding: 4px 11px;
    border-radius: 999px;
    font-size: var(--text-sm);
    font-weight: 600;
    white-space: nowrap;
  }
  .macro-btn:hover {
    background: color-mix(in srgb, var(--mc) 38%, var(--panel-2));
  }

  .workspace {
    flex: 1;
    display: grid;
    grid-template-columns: 280px 1fr 1fr 310px;
    gap: 8px;
    padding: 8px;
    min-height: 0;
  }
  .workspace.lib-hidden {
    grid-template-columns: 1fr 1fr 310px;
  }

  .display-notice {
    font-size: var(--text-md);
    position: fixed;
    right: 16px;
    bottom: 16px;
    z-index: 900;
    display: flex;
    align-items: center;
    gap: 10px;
    max-width: 560px;
    padding: 10px 12px;
    background: var(--panel);
    border: 1px solid var(--border);
    border-radius: var(--r-md);
    box-shadow: var(--shadow-overlay);
  }
  .display-notice span {
    flex: 1;
  }
  /* Bottom left, so it never covers the projector notice (bottom right) or Live controls. */
  .backup-notice {
    position: fixed;
    left: 16px;
    bottom: 16px;
    z-index: 890;
    display: flex;
    align-items: center;
    gap: 8px;
    max-width: 520px;
    padding: 8px 10px;
    font-size: var(--text-sm);
    background: linear-gradient(var(--warn-tint), var(--warn-tint)), var(--panel);
    border: 1px solid var(--warn-line);
    border-radius: var(--r-md);
    box-shadow: var(--shadow-overlay);
  }
  .backup-notice span {
    flex: 1;
  }
  .stopped-overlay {
    position: fixed;
    inset: 0;
    z-index: 2000;
    display: grid;
    place-items: center;
    background: rgba(0, 0, 0, 0.85);
    text-align: center;
  }

  @media (max-width: 1120px) {
    .control-shell {
      height: auto;
      min-height: 100vh;
      overflow: auto;
    }
    .workspace,
    .workspace.lib-hidden {
      grid-template-columns: 1fr;
    }
  }

  .panel {
    background: var(--panel);
    border: 1px solid var(--border);
    border-radius: var(--r-md);
    display: flex;
    flex-direction: column;
    min-height: 0;
    overflow: hidden;
  }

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

  .panel-pad {
    padding: 10px;
  }
  .col-gap {
    display: flex;
    flex-direction: column;
    gap: 8px;
  }
  .row-gap {
    display: flex;
    align-items: center;
    gap: 6px;
  }
  .row-gap.wrap {
    flex-wrap: wrap;
  }
  .row-gap.end {
    justify-content: flex-end;
  }

  .input {
    width: 100%;
    background: var(--bg);
    border: 1px solid var(--border);
    border-radius: var(--r-sm);
    padding: 7px 9px;
    font-size: var(--text-md);
    outline: none;
  }
  .input:focus {
    border-color: var(--accent);
  }
  .num-in {
    width: 68px;
  }

  .list {
    flex: 1;
    overflow-y: auto;
    padding: 4px 6px 8px;
  }

  .list-row {
    display: flex;
    align-items: center;
    gap: 4px;
    border-radius: var(--r-sm);
  }
  .list-row:where(:nth-of-type(even)) {
    background: rgba(255, 255, 255, 0.035);
  }
  .list-row:hover {
    background: var(--panel-2);
  }

  .row-main {
    flex: 1;
    text-align: left;
    background: transparent;
    border: none;
    padding: 7px 8px;
    min-width: 0;
  }
  .row-title {
    font-size: var(--text-md);
    font-weight: 600;
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
    display: flex;
    align-items: center;
    gap: 6px;
  }
  .row-sub {
    font-size: var(--text-xs);
    color: var(--muted);
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
    margin-top: 2px;
  }

  .error-text {
    color: #f87171;
  }

  .icon-btn.text-btn {
    width: auto;
    padding: 0 8px;
    white-space: nowrap;
    font-size: var(--text-xs);
  }
  .text-btn .tb-icon {
    display: none;
  }
  /* A toolbar too narrow for its buttons (fitToolbar): buttons closer together, then labels as
     icons (the label stays in the tooltip). */
  .deck-toolbar:global(.tight) {
    gap: 4px;
    padding-left: 6px;
    padding-right: 6px;
  }
  .deck-toolbar:global(.tight) .row-gap {
    gap: 2px;
  }
  .deck-toolbar:global(.tight) .icon-btn {
    width: 26px;
  }
  .deck-toolbar:global(.tight) .icon-btn.text-btn {
    width: auto;
    padding: 0 6px;
  }
  .deck-toolbar:global(.icons-only) .icon-btn.text-btn {
    width: 26px;
    padding: 0;
  }
  .deck-toolbar:global(.icons-only) .tb-icon {
    display: inline-flex;
  }
  .deck-toolbar:global(.icons-only) .tb-label {
    display: none;
  }

  .icon-btn {
    background: transparent;
    border: 1px solid transparent;
    border-radius: var(--r-sm);
    width: 28px;
    height: 28px;
    color: var(--muted);
    font-weight: 600;
    flex-shrink: 0;
    display: inline-flex;
    align-items: center;
    justify-content: center;
    padding: 0;
  }
  .icon-btn:hover:not(:disabled) {
    background: var(--bg);
    border-color: var(--border);
    color: var(--text-1);
  }
  .icon-btn:disabled {
    opacity: 0.35;
    cursor: not-allowed;
  }
  .tool-sep {
    width: 1px;
    height: 16px;
    margin: 0 2px;
    background: var(--border);
  }
  /* Six tools (OpenLP's Theme Manager toolbar) fit beside the title in the 300px column. */
  /* Two-part selectors here and below on purpose: with three parts Svelte takes half a minute to
     compile this file. */
  .deck-head.themes-head {
    padding-inline: 8px;
    gap: 4px;
  }
  .themes-head strong {
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }
  .themes-head .row-gap {
    gap: 2px;
  }
  .themes-head .icon-btn {
    width: 24px;
    height: 24px;
  }
  .icon-btn.active-ico {
    background: var(--accent-tint);
    border-color: var(--accent);
    color: var(--accent-hover);
  }
  .icon-btn.danger-ico {
    background: var(--warn-tint);
    border-color: var(--warn);
    color: #fde68a;
  }
  .loop-sel {
    background: var(--bg);
    border: 1px solid var(--border);
    border-radius: var(--r-sm);
    font-size: var(--text-xs);
    padding: 2px 4px;
    color: var(--muted);
  }

  .right-col {
    display: grid;
    grid-template-rows: 1fr 1fr;
    gap: 8px;
    min-height: 0;
  }
  /* Service and Themes hidden: the overlays have the whole column. */
  .right-col.overlays-only :global(.ov-panel) {
    max-height: 100%;
    align-self: start;
  }

  .deck-toolbar {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 6px;
    padding: 5px 8px;
    background: var(--panel-2);
    border-top: 1px solid var(--border);
    border-bottom: 1px solid var(--border);
  }

  .monitor-wrap {
    padding: 8px;
    background: var(--bg);
    display: flex;
    justify-content: center;
    align-items: center;
  }

  .monitor-box {
    width: 100%;
    aspect-ratio: 16 / 9;
    border-radius: var(--r-xs);
    overflow: hidden;
    border: 1px solid var(--border);
    background: #000;
  }


  .theme-chip {
    font-size: var(--text-xs);
    color: var(--muted);
    background: var(--bg);
    padding: 2px 7px;
    border-radius: var(--r-sm);
    max-width: 160px;
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }

  .theme-row {
    width: 100%;
    display: flex;
    align-items: center;
    gap: 8px;
    background: transparent;
    border: 1px solid transparent;
    border-radius: var(--r-sm);
    padding: 4px 6px;
    text-align: left;
  }
  .theme-row:hover {
    background: var(--panel-2);
  }
  .theme-row.selected {
    background: var(--accent-tint);
    border-color: var(--accent);
  }
  .theme-row.is-default .theme-name {
    font-weight: 600;
  }
  .compact-row.missing {
    opacity: 0.5;
  }
  .media-list {
    max-height: 40vh;
  }
  .alerts-body {
    display: flex;
    flex-direction: column;
    gap: 8px;
  }
  .alerts-list {
    max-height: 200px;
    overflow-y: auto;
    border: 1px solid var(--border);
    border-radius: var(--r-sm);
  }
  .list-row.selected {
    background: var(--accent-tint);
  }
  .alert-settings {
    display: grid;
    grid-template-columns: 1fr 1fr;
    gap: 6px 12px;
    font-size: var(--text-sm);
    color: var(--muted);
  }
  .alert-settings label {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 8px;
  }
  .svc-caret {
    width: 14px;
    flex-shrink: 0;
    color: var(--muted);
    cursor: pointer;
  }
  .svc-theme {
    margin-left: auto;
    max-width: 40%;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .svc-children {
    display: flex;
    flex-direction: column;
    padding: 0 0 4px 26px;
  }
  .svc-child {
    display: flex;
    gap: 6px;
    align-items: center;
    background: transparent;
    border: none;
    padding: 2px 6px;
    text-align: left;
    color: var(--muted);
    font-size: var(--text-sm);
    border-radius: var(--r-xs);
  }
  .svc-child:hover {
    background: var(--panel-2);
  }
  .svc-child.active-service {
    color: var(--text-1);
  }
  .svc-child-text {
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .kbd {
    padding-left: 16px;
    color: var(--text-2);
    font-size: var(--text-xs);
  }
  .field-row {
    display: grid;
    grid-template-columns: 64px 1fr;
    align-items: center;
    gap: 6px;
    font-size: var(--text-sm);
    color: var(--muted);
  }
  .search-mode {
    width: auto;
    padding: 0 3px 0 6px;
    flex-shrink: 0;
  }
  .row-muted {
    color: var(--muted);
    font-size: 0.92em;
  }
  .default-tag {
    margin-left: 0.3em;
    font-style: normal;
    font-weight: 400;
    color: var(--muted);
  }
  .theme-thumb {
    width: 56px;
    height: 36px;
    object-fit: cover;
    border-radius: 3px;
    border: 1px solid var(--border);
    flex-shrink: 0;
  }
  .theme-name {
    font-size: var(--text-sm);
    font-weight: 600;
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }


  .deck-head {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 8px;
    min-height: 44px;
    padding: 5px 12px;
    background: var(--panel-2);
    border-bottom: 1px solid var(--border);
    font-size: var(--text-md);
  }

  /* A long item title is cut short (full title on hover): the List/Grid switch stays visible. */
  .deck-title {
    flex: 1 1 auto;
    min-width: 0;
  }
  .deck-title :global(svg) {
    flex-shrink: 0;
  }
  .deck-title strong {
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  /* Black, theme only or desktop: nothing is marked as on the projector (red means it is). */
  .off-air .live-dot,
  .off-air .show-scroll :global(.sg-card.selected)::after {
    background: var(--warn);
  }
  .control-shell.off-air .show-block.live-block .show-item-head,
  .control-shell.off-air .service-item-row.active-service,
  .control-shell.off-air .slide-card.live-slide-btn.selected {
    background: var(--warn-tint);
  }
  .control-shell.off-air .service-item-row.active-service:not(.selected),
  .control-shell.off-air .slide-card.live-slide-btn.selected {
    box-shadow: inset 0 0 0 1px var(--warn-line);
  }
  .control-shell.off-air .slide-card.live-slide-btn.selected {
    border-left-color: var(--warn);
  }
  .control-shell.off-air :global(.sg.live .sg-card.selected) {
    background: var(--warn-tint);
    border-color: var(--warn);
    box-shadow: 0 0 0 1px var(--warn);
  }
  .off-air .live-monitor {
    border-color: var(--warn);
  }

  /* Live is marked by a red dot by its title, not a red frame round the panel. */
  .live-dot {
    width: 9px;
    height: 9px;
    flex-shrink: 0;
    border-radius: 50%;
    background: var(--live);
  }

  .pills-bar {
    display: flex;
    flex-wrap: wrap;
    gap: 5px;
    padding: 6px 8px;
    border-bottom: 1px solid var(--border);
    background: var(--surface-1);
  }
  .hotkey-pill {
    background: color-mix(in srgb, var(--pc) 16%, transparent);
    border: 1px solid color-mix(in srgb, var(--pc) 45%, transparent);
    color: var(--pc);
    font-size: var(--text-xs);
    font-weight: 600;
    padding: 3px 9px;
    border-radius: var(--r-sm);
  }
  .hotkey-pill.active {
    background: var(--pc);
    border-color: var(--pc);
    color: var(--on-accent);
  }

  .slides-grid {
    flex: 1;
    overflow-y: auto;
    padding: 0;
    display: flex;
    flex-direction: column;
    gap: 0;
  }

  .slide-card {
    display: flex;
    align-items: flex-start;
    gap: 10px;
    text-align: left;
    background: var(--surface-1);
    border: none;
    border-left: 3px solid transparent;
    border-bottom: 1px solid var(--line);
    border-radius: 0;
    padding: 7px 10px;
    width: 100%;
    color: var(--text-1);
  }
  /* Zebra stripes like OpenLP's lists. :where() keeps them at the base class's specificity,
     so the hover/selected/live rules below still win. */
  .slide-thumb {
    width: 96px;
    height: 54px;
    object-fit: contain;
    background: #000;
    border-radius: 3px;
    flex-shrink: 0;
  }
  .kind-dot.image,
  .kind-dot.presentation {
    background: #14b8a6;
  }
  .slide-card:where(:nth-of-type(even)) {
    background: var(--surface-2);
  }
  .slide-card:hover {
    background: var(--surface-2);
  }
  .slide-card.selected {
    background: var(--accent-tint);
    border-left-color: var(--accent);
  }
  .slide-card.live-slide-btn.selected {
    background: var(--live-tint);
    border-left-color: var(--live);
    box-shadow: inset 0 0 0 1px var(--live-line);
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

  .compact-list {
    padding: 2px 0;
  }
  .compact-row {
    width: 100%;
    display: flex;
    align-items: center;
    gap: 7px;
    background: transparent;
    border: none;
    border-bottom: 1px solid var(--line);
    padding: 5px 10px;
    text-align: left;
    font-size: var(--text-sm);
    color: var(--text);
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }
  .compact-row:where(:nth-of-type(even)) {
    background: rgba(255, 255, 255, 0.035);
  }
  .compact-row:hover {
    background: rgba(255, 255, 255, 0.07);
  }
  .compact-row.selected {
    background: var(--accent-tint);
    box-shadow: inset 0 0 0 1px var(--accent-line);
  }
  .song-text {
    flex: 1;
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
  }
  .song-authors {
    margin-left: 7px;
  }
  /* Song favourites: a filled amber star; the outline shows on hover / selection only. */
  .fav-star {
    flex-shrink: 0;
    display: inline-grid;
    place-items: center;
    width: 15px;
    height: 15px;
    margin-left: -3px;
    color: var(--muted);
    opacity: 0;
    cursor: pointer;
  }
  .compact-row:hover .fav-star,
  .compact-row.selected .fav-star {
    opacity: 0.7;
  }
  .fav-star:hover {
    opacity: 1 !important;
    color: #fbbf24;
  }
  .compact-row.fav .fav-star {
    opacity: 1;
    color: #fbbf24;
  }
  .panel-pad :global(.lib-search) {
    flex: 1;
  }
  .fav-filter {
    flex-shrink: 0;
  }
  .service-item-row.active-service:not(.selected) {
    background: var(--live-tint);
    box-shadow: inset 0 0 0 1px var(--live-line);
  }
  /* On the projector and selected: the live wash stays, the outline says it is selected. */
  .service-item-row.active-service.selected {
    background: var(--live-tint);
  }
  .svc-title {
    flex: 1;
    overflow: hidden;
    text-overflow: ellipsis;
  }
  .note-badge {
    display: inline-flex;
    flex-shrink: 0;
    color: var(--warn);
  }

  .slide-card-btn {
    flex: 1;
    display: flex;
    align-items: flex-start;
    gap: 8px;
    text-align: left;
    background: transparent;
    border: none;
    padding: 4px 6px 4px 10px;
  }
  .edit-mini {
    background: var(--panel-2);
    border: 1px solid var(--border);
    border-radius: var(--r-sm);
    width: 26px;
    height: 26px;
    color: var(--muted);
    font-size: var(--text-sm);
  }
  .edit-mini:hover {
    color: var(--text-1);
    border-color: var(--accent);
  }

  .layout-mark {
    display: inline-flex;
    align-self: center;
    flex-shrink: 0;
    color: var(--accent-hover);
  }
  .slide-preview-text {
    white-space: pre-wrap;
    font-size: var(--text-sm);
    line-height: 1.35;
    color: var(--text);
  }
  /* Team note under a slide's text (operator / band only, never on the projector). */
  .team-note {
    display: block;
    width: fit-content;
    max-width: 100%;
    margin-top: 4px;
    padding: 1px 6px;
    font-size: var(--text-xs);
    font-weight: 600;
    line-height: 1.35;
    white-space: normal;
    color: #fcd34d;
    background: var(--warn-tint);
    border: 1px solid var(--warn-line);
    border-radius: var(--r-xs);
  }

  .service-row {
    background: var(--bg);
    border: 1px solid var(--border);
    border-radius: var(--r-md);
    padding: 4px 6px 6px;
    margin-bottom: 6px;
  }
  .service-row.active-service {
    border-color: var(--live);
  }
  .service-row.selected-service {
    background: var(--accent-tint);
    border-color: var(--accent);
  }
  .service-row.drop-row {
    border-top: 2px solid var(--accent);
  }
  .panel.drop-active {
    box-shadow: inset 0 0 0 2px var(--accent);
  }
  .service-top {
    display: flex;
    align-items: center;
  }
  .row-actions {
    display: flex;
    gap: 2px;
  }
  .note-input {
    width: 100%;
    background: transparent;
    border: none;
    border-top: 1px dashed var(--line);
    padding: 4px 8px 0;
    font-size: var(--text-xs);
    color: #fbbf24;
    outline: none;
  }

  .kind-dot {
    width: 7px;
    height: 7px;
    border-radius: 50%;
    flex-shrink: 0;
  }
  .kind-dot.song {
    background: var(--verse);
  }
  .kind-dot.bible {
    background: var(--ok);
  }
  .kind-dot.custom {
    background: var(--bridge);
  }

  .sub-label {
    font-size: var(--text-xs);
    font-weight: 600;
    color: var(--muted);
  }

  .chip-wrap {
    display: flex;
    flex-wrap: wrap;
    gap: 5px;
  }
  .chip {
    background: var(--panel-2);
    border: 1px solid var(--border);
    padding: 3px 9px;
    border-radius: 999px;
    font-size: var(--text-xs);
  }
  .chip:hover {
    border-color: var(--accent);
  }

  .hint {
    font-size: var(--text-sm);
    color: var(--muted);
  }
  .empty-hint {
    padding: 18px;
    text-align: center;
    color: var(--muted);
    font-size: var(--text-sm);
  }
  .check {
    display: inline-flex;
    align-items: center;
    gap: 5px;
    font-size: var(--text-sm);
    color: var(--muted);
  }

  .omni-input {
    font-size: var(--text-lg);
    padding: 10px 12px;
  }
  .omni-list {
    display: flex;
    flex-direction: column;
    gap: 4px;
    max-height: 45vh;
    overflow-y: auto;
  }
  .omni-item {
    text-align: left;
    background: var(--bg);
    border: 1px solid var(--border);
    border-radius: var(--r-md);
    padding: 8px 10px;
    display: flex;
    flex-direction: column;
    gap: 2px;
  }
  .omni-item:hover {
    border-color: var(--accent);
  }
  .omni-item span {
    font-size: var(--text-xs);
    color: var(--muted);
  }

  :global(.qr-modal .ow-dialog-body) {
    align-items: center;
    text-align: center;
  }
  .qr-img {
    width: 210px;
    height: 210px;
    border-radius: var(--r-md);
    background: #fff;
    padding: 6px;
  }
  .qr-warn {
    margin: 0;
    padding: 8px 10px;
    border-radius: var(--r-sm);
    font-size: var(--text-sm);
    background: var(--warn-tint);
    border: 1px solid var(--warn-line);
    color: #fcd34d;
  }
  .qr-url {
    font-size: var(--text-sm);
    color: var(--accent-2);
    word-break: break-all;
  }

  .pco-plans {
    display: flex;
    flex-direction: column;
    gap: 6px;
    max-height: 45vh;
    overflow-y: auto;
  }
  .pco-plan-row {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 10px;
    background: var(--bg);
    border: 1px solid var(--border);
    border-radius: var(--r-md);
    padding: 8px 10px;
  }
  .pco-plan-info {
    display: flex;
    flex-direction: column;
    gap: 2px;
    min-width: 0;
  }
  .pco-plan-info span {
    font-size: var(--text-xs);
    color: var(--muted);
  }

  .bible-verse-list {
    display: flex;
    flex-direction: column;
    gap: 1px;
    padding: 2px 4px 8px;
  }
  .verse-list-row {
    width: 100%;
    text-align: left;
    background: transparent;
    border: 1px solid transparent;
    border-bottom: 1px solid rgba(255, 255, 255, 0.05);
    border-radius: var(--r-xs);
    padding: 6px 8px;
    color: var(--text);
    cursor: pointer;
    display: flex;
    flex-direction: column;
    gap: 2px;
  }
  .verse-list-row:where(:nth-of-type(even)) {
    background: rgba(255, 255, 255, 0.035);
  }
  .verse-list-row:hover {
    background: rgba(255, 255, 255, 0.06);
  }
  .verse-list-row.selected {
    background: var(--accent-tint);
    border-color: var(--accent);
    color: var(--text-1);
  }
  .verse-ref-line {
    font-size: var(--text-sm);
    font-weight: 600;
    line-height: 1.25;
  }
  .verse-preview-line {
    font-size: var(--text-xs);
    color: var(--muted);
    line-height: 1.3;
    display: -webkit-box;
    -webkit-line-clamp: 2;
    -webkit-box-orient: vertical;
    overflow: hidden;
  }
  .verse-list-row.selected .verse-preview-line {
    color: rgba(255, 255, 255, 0.88);
  }
  /* View → Layout heading */
  /* Section jump bar (both layouts): one row that scrolls sideways, never many rows. */
  .section-bar {
    position: relative;
    display: flex;
    flex-wrap: nowrap;
    flex-shrink: 0;
    gap: 6px;
    padding: 6px 8px;
    overflow-x: auto;
    overflow-y: hidden;
    overscroll-behavior-x: contain;
    scrollbar-width: thin;
    border-bottom: 1px solid var(--border);
    background: var(--surface-1);
  }
  .section-btn {
    flex: 0 0 auto;
    min-width: 46px;
    min-height: 36px;
    padding: 4px 12px;
    border-radius: var(--r-sm);
    font-size: var(--text-md);
    font-weight: 600;
    color: var(--pc);
    background: color-mix(in srgb, var(--pc) 16%, transparent);
    border: 1px solid color-mix(in srgb, var(--pc) 45%, transparent);
    touch-action: manipulation;
  }
  .section-bar.at-bottom {
    border-bottom: 0;
    border-top: 1px solid var(--border);
  }
  /* The key that jumps here (1 for V1, C for the chorus): a small keycap after the tag, drawn
     from data-key so the button's text stays the tag (the title names the key too). */
  .section-btn[data-key]::after {
    content: attr(data-key);
    display: inline-block;
    margin-left: 7px;
    padding: 0 4px;
    border: 1px solid currentColor;
    border-radius: var(--r-xs);
    font: inherit;
    font-size: var(--text-xs);
    font-weight: 600;
    line-height: 1.35;
    opacity: 0.8;
    vertical-align: 1px;
  }
  .section-btn:not(.active):hover {
    background: color-mix(in srgb, var(--pc) 26%, transparent);
  }
  /* The live section is on the projector, so it is red like the live slide, whatever its kind;
     amber while the projector is black, on the theme only or on the desktop. */
  .section-btn.active {
    background: var(--live-tint);
    border-color: var(--live);
    box-shadow: inset 0 0 0 1px var(--live);
    color: var(--text-1);
  }
  .off-air .section-btn.active {
    background: var(--warn-tint);
    border-color: var(--warn);
    box-shadow: inset 0 0 0 1px var(--warn);
  }
  @media (pointer: coarse) {
    .section-btn {
      min-width: 54px;
      min-height: 44px;
    }
  }

  /* Show layout: service over the library | the whole service as slides over the preview |
     live output and controls. */
  .show-workspace {
    grid-template-columns: 280px minmax(0, 1fr) 340px;
  }
  @media (min-width: 1600px) {
    .show-workspace {
      grid-template-columns: 330px minmax(0, 1fr) 420px;
    }
  }
  .show-split {
    display: grid;
    grid-template-rows: minmax(0, 1fr);
    min-height: 0;
    min-width: 0;
  }
  /* The left column's lists (the ~500 songs, the service) scroll on a compositor layer of their
     own, opaque so their text keeps its subpixel smoothing. Painted into the page instead, they
     added ~2 ms of paint and hit testing to every Live step (4x CPU throttle), though nothing in
     them changes. */
  .show-left .list {
    will-change: transform;
    background: var(--panel);
  }
  /* The bar between two panes: the gap between them, a short grip in its middle. */
  .split-bar {
    position: relative;
    cursor: row-resize;
    touch-action: none;
    border-radius: var(--r-xs);
    outline: none;
  }
  .split-bar::after {
    content: '';
    position: absolute;
    left: 50%;
    top: 50%;
    width: 36px;
    height: 4px;
    margin: -2px 0 0 -18px;
    border-radius: 2px;
    background: var(--border);
  }
  .split-bar:hover::after,
  .split-bar:focus-visible::after {
    background: var(--accent-hover);
  }
  .split-bar:focus-visible {
    background: var(--accent-tint);
  }
  .show-preview {
    min-width: 0;
  }
  .show-preview.drop-active {
    border-color: var(--accent);
  }
  .show-preview-bar {
    border-top: none;
  }
  /* The title gives way first; the buttons lose their labels only below this. */
  .show-preview-bar .deck-title {
    min-width: 120px;
  }
  .show-preview-label {
    flex-shrink: 0;
    font-size: var(--text-xs);
    font-weight: 600;
    color: var(--muted);
  }
  .show-preview-bar .text-btn {
    gap: 5px;
  }
  .show-preview-bar .tb-icon {
    display: inline-flex;
  }
  .show-preview-bar .pv-live {
    color: var(--text);
    background: var(--accent-tint);
    border-color: var(--accent);
  }
  .show-panel {
    min-width: 0;
  }
  /* The Media tab's switch: videos and audio | images | presentations. */
  .media-kinds {
    margin: 8px 8px 0;
    flex-shrink: 0;
  }
  /* Each as wide as its word (Видео is short, Презентации long), sharing what is left. */
  .show-body {
    position: relative;
    flex: 1;
    min-height: 0;
    display: flex;
    flex-direction: column;
  }
  .show-scroll {
    flex: 1;
    min-height: 0;
    overflow-y: auto;
    overscroll-behavior: contain;
    padding-bottom: 24px;
  }
  /* No content-visibility: measured with ~250 cards at 4x CPU throttle it made scrolling and
     Live steps slower (scroll 229 vs 75 ms main thread, step 32 vs 25 ms), not faster. */
  .show-block {
    border-bottom: 1px solid var(--border);
  }
  .show-item-head {
    display: flex;
    align-items: center;
    gap: 8px;
    height: 34px;
    padding: 0 6px 0 12px;
    background: var(--panel-2);
    border-bottom: 1px solid var(--border);
    font-size: var(--text-md);
  }
  /* The live item: a faint tint and the LIVE badge, no outline. */
  .show-block.live-block .show-item-head {
    background: var(--live-tint);
  }
  .show-item-title {
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
    font-weight: 600;
  }
  .show-item-meta {
    margin-right: auto;
    white-space: nowrap;
    font-size: var(--text-xs);
    color: var(--muted);
  }
  /* The grid follows the live slide with a little of what comes before and after in sight. */
  .show-scroll :global(.sg-card) {
    scroll-margin-block: 48px;
  }
  /* The live slide: the grid's own red outline plus a red live dot in its corner. */
  .show-scroll :global(.sg-card.selected) {
    position: relative;
  }
  .show-scroll :global(.sg-card.selected)::after {
    content: '';
    position: absolute;
    top: 7px;
    right: 7px;
    width: 10px;
    height: 10px;
    border-radius: 50%;
    background: var(--live);
    box-shadow: 0 0 0 2px rgba(0, 0, 0, 0.55);
    pointer-events: none;
  }
  .show-side {
    min-width: 0;
  }
  .show-side .monitor-wrap {
    flex-shrink: 0;
  }
  .mask-row {
    display: grid;
    grid-template-columns: repeat(4, minmax(0, 1fr));
    gap: 3px;
    flex-shrink: 0;
    padding: 6px;
    border-top: 1px solid var(--border);
  }
  .mask-btn {
    display: flex;
    flex-direction: column;
    align-items: center;
    justify-content: center;
    gap: 2px;
    min-width: 0;
    min-height: 46px;
    /* Narrow sides and gaps: "Изчисти" (Bulgarian Clear) fits whole at 1280x800, with a few px
       to spare for other fonts. */
    padding: 4px 1px;
    background: var(--panel-2);
    border: 1px solid var(--border);
    border-radius: var(--r-sm);
    font-size: var(--text-xs);
    font-weight: 600;
    color: var(--muted);
    touch-action: manipulation;
  }
  .mask-btn span {
    max-width: 100%;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .mask-btn:hover {
    color: var(--text-1);
    border-color: var(--text-3);
  }
  .mask-btn.on {
    color: var(--text-1);
    background: var(--accent-tint);
    border-color: var(--accent);
  }
  .mask-btn.mask-black.on {
    background: var(--warn-tint);
    border-color: var(--warn);
  }
  .mask-btn.mask-theme.on,
  .mask-btn.mask-desktop.on {
    background: var(--warn-tint);
    border-color: var(--preview);
  }
  .icon-btn.big {
    width: 38px;
    height: 34px;
  }
  /* Never shrinks: when the column is short (overlays, a background-audio bar), the overlay
     list below gives way and scrolls instead of the Next card being cut off. */
  .show-next {
    flex: 1 0 auto;
    padding: 6px 8px;
  }
  .show-next-label {
    margin-bottom: 4px;
    font-size: var(--text-xs);
    font-weight: 600;
    color: var(--muted);
  }
  .show-next-body {
    display: flex;
    align-items: flex-start;
    gap: 8px;
  }
  .show-next-card {
    flex-shrink: 0;
    width: 170px;
  }
  .show-next-card :global(.sg) {
    padding: 0;
  }
  .show-next-meta {
    display: flex;
    flex-direction: column;
    gap: 3px;
    min-width: 0;
    font-size: var(--text-sm);
    color: var(--muted);
  }
  .show-next-meta strong {
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
    color: var(--text);
  }
  .show-next-end {
    font-size: var(--text-sm);
    color: var(--muted);
  }
  @media (max-width: 1120px) {
    .show-workspace {
      grid-template-columns: minmax(0, 1fr);
    }
    .show-side {
      order: -1;
    }
    .show-mid {
      height: 85vh;
    }
    .show-left {
      height: 90vh;
    }
  }
</style>
