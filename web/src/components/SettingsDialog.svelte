<script>
  import { untrack } from 'svelte';
  import { api } from '../lib/api.js';
  import { changedSettings, copySettings, followSettings, wholeNumbers } from '../lib/settingsDraft.js';
  import { ask } from '../lib/ask.js';
  import { isTextField } from '../lib/ui/layer.js';
  import { BUILTIN_OPENLP_TAGS } from '../lib/formatTags.js';
  import { tr, trCount } from '../lib/i18n.js';
  import { LANGUAGES, loadLocale } from '../lib/locales.js';
  import {
    mdiMonitor,
    mdiBookOpenPageVariantOutline,
    mdiPaletteOutline,
    mdiShieldLockOutline,
    mdiBroadcast,
    mdiBackupRestore
  } from '../lib/icons.js';
  import ObsSettings from './ObsSettings.svelte';
  import IntegrationsSettings from './IntegrationsSettings.svelte';
  import NetworkAccessSettings from './NetworkAccessSettings.svelte';
  import BackupSettings from './BackupSettings.svelte';
  import AudioOutputSettings from './AudioOutputSettings.svelte';
  import PlayerSettings from './PlayerSettings.svelte';
  import YouTubeSettings from './YouTubeSettings.svelte';
  import OutputsSettings from './OutputsSettings.svelte';
  import { mdiMonitorMultiple } from '@mdi/js';
  import { changeUiText, loadUiText, onlyHere, TEXT_SIZE } from '../lib/uiText.js';
  import { snapshot } from '../lib/ws.js';
  import Button from '../lib/ui/Button.svelte';
  import { isLocalConsole, programScreens } from '../lib/screens.js';
  import Dialog from '../lib/ui/Dialog.svelte';
  import TransitionSettings from './TransitionSettings.svelte';

  let {
    open = false,
    initialTab = 'general',
    currentSettings = null,
    themes = [],
    bibles = [],
    info = null,
    pcoStatus = null,
    lang = 'en',
    onClose = () => {},
    onPcoUpdated = () => {},
    onOpenBackups = () => {},
    onLaunchDisplay = null,
    themesList = null
  } = $props();

  /** Of this computer only, so not in the draft. */
  let uiText = $state.raw(loadUiText());
  let fonts = $state.raw([]);
  const fontChoices = $derived(!uiText.font || fonts.includes(uiText.font) ? fonts : [uiText.font, ...fonts]);
  $effect(() => {
    if (open && !untrack(() => fonts.length)) api.listFonts().then((all) => (fonts = isLocalConsole ? all : onlyHere(all)), () => {});
  });

  const t = (k) => tr(lang, k);

  const TAB_ALIAS = {
    general: 'general',
    songs: 'content',
    bibles: 'content',
    content: 'content',
    themes: 'appearance',
    images: 'appearance',
    tags: 'appearance',
    appearance: 'appearance',
    remote: 'network',
    network: 'network',
    obs: 'integrations',
    pco: 'integrations',
    youtube: 'integrations',
    integrations: 'integrations',
    backups: 'backups',
    outputs: 'outputs'
  };

  const TABS = [
    { id: 'general', labelKey: 'settings_tab_general', icon: mdiMonitor },
    { id: 'outputs', labelKey: 'settings_tab_outputs', icon: mdiMonitorMultiple },
    { id: 'content', labelKey: 'settings_tab_content', icon: mdiBookOpenPageVariantOutline },
    { id: 'appearance', labelKey: 'settings_tab_appearance', icon: mdiPaletteOutline },
    { id: 'network', labelKey: 'settings_tab_network', icon: mdiShieldLockOutline },
    { id: 'integrations', labelKey: 'settings_tab_integrations', icon: mdiBroadcast },
    { id: 'backups', labelKey: 'settings_tab_backups', icon: mdiBackupRestore }
  ];

  let activeTab = $state('general');
  let draft = $state(null);
  let base = $state(null);
  let saving = $state(false);
  let msg = $state('');
  let saveError = $state('');

  // Custom format tag form
  let newTagDesc = $state('');
  let newTagKey = $state('');
  let newTagStartHtml = $state('<span style="color: #fde047;">');
  let newTagEndHtml = $state('</span>');

  // PCO form
  let pcoAppId = $state('');
  let pcoSecret = $state('');

  // Screen detection & logo upload
  let detectedScreens = $state([]);
  let chosenScreenIdx = $state(0);
  let screenMsg = $state('');
  let logoUploading = $state(false);
  let logoInputEl = $state(null);

  async function detectScreens() {
    screenMsg = '';
    let list = await programScreens(t('screen'));
    try {
      if (!list.length && 'getScreenDetails' in window) {
        const details = await window.getScreenDetails();
        list = details.screens.map((sc, i) => ({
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
      screenMsg = t('screen_permission');
    }
    if (list.length === 0) {
      const w = window.screen.width;
      const h = window.screen.height;
      list = [
        { index: 0, label: `${t('screen')} 1 (${t('screen_this')})`, left: 0, top: 0, width: w, height: h, primary: true },
        { index: 1, label: `${t('screen')} 2 (${t('screen_right')})`, left: w, top: 0, width: w, height: h, primary: false }
      ];
      if (!screenMsg) screenMsg = t('screen_guess');
    }
    detectedScreens = list;
    const savedIdx = draft?.display_screen?.index;
    const savedDevice = draft?.display_screen?.device;
    const byDevice = savedDevice ? list.findIndex((s) => s.device === savedDevice) : -1;
    const found = byDevice >= 0 ? byDevice : savedIdx != null ? list.findIndex((s) => s.index === savedIdx) : list.findIndex((s) => !s.primary);
    chosenScreenIdx = found >= 0 ? found : 0;
  }

  function identifyScreens() {
    const list = detectedScreens.length ? detectedScreens : [
      { index: 0, label: `${t('screen')} 1`, left: 0, top: 0, width: window.screen.width, height: window.screen.height }
    ];
    for (const sc of list) {
      const w = 280;
      const h = 150;
      const left = Math.round(sc.left + (sc.width - w) / 2);
      const top = Math.round(sc.top + (sc.height - h) / 2);
      const win = window.open('', `ow-id-${sc.index}`, `left=${left},top=${top},width=${w},height=${h},menubar=no,toolbar=no,location=no,status=no`);
      if (win) {
        win.document.write(
          `<!doctype html><title>${sc.index + 1}</title><body style="margin:0;height:100vh;display:flex;flex-direction:column;align-items:center;justify-content:center;background:#18181b;color:#f4f4f5;font-family:system-ui,sans-serif;border:4px solid #3b82f6;box-sizing:border-box;"><div style="font-size:64px;font-weight:800;line-height:1;">${sc.index + 1}</div><div style="font-size:13px;color:#b9b9c3;margin-top:6px;">${sc.label} (${sc.width}×${sc.height})</div></body>`
        );
        win.document.close();
        setTimeout(() => { try { win.close(); } catch {} }, 3000);
      }
    }
  }

  async function launchFromSettings() {
    if (!onLaunchDisplay || !draft) return;
    if (draft.display_custom_geometry) {
      await onLaunchDisplay(
        {
          left: Number(draft.display_left) || 0,
          top: Number(draft.display_top) || 0,
          width: Math.max(320, Number(draft.display_width) || 1920),
          height: Math.max(240, Number(draft.display_height) || 1080)
        },
        true
      );
      return;
    }
    const sc = detectedScreens[chosenScreenIdx] || draft.display_screen;
    if (sc) await onLaunchDisplay(sc, false);
  }

  async function onLogoFileChange(e) {
    const file = e.target.files?.[0];
    if (!file) return;
    logoUploading = true;
    msg = '';
    try {
      const snap = await api.uploadLogo(file);
      if (draft && snap?.settings) {
        draft.logo_image = snap.settings.logo_image;
        if (base) base.logo_image = snap.settings.logo_image;
      }
      msg = t('settings_saved');
    } catch (err) {
      msg = t('error_msg').replace('{msg}', err.message);
    } finally {
      logoUploading = false;
      if (logoInputEl) logoInputEl.value = '';
    }
  }

  async function clearLogo() {
    logoUploading = true;
    msg = '';
    try {
      const snap = await api.deleteLogo();
      if (draft && snap?.settings) {
        draft.logo_image = null;
        if (base) base.logo_image = null;
      }
    } catch (err) {
      msg = t('error_msg').replace('{msg}', err.message);
    } finally {
      logoUploading = false;
    }
  }

  // "Start with Windows" (src/autostart.rs): on this computer only, and saved at once (it is a
  // Windows setting, not one of OpenWorship's), so it is not part of the draft.
  let autostart = $state(null); // { supported, enabled } | null
  let autostartErr = $state('');
  $effect(() => {
    if (!open) return;
    fetch('/api/system/autostart')
      .then((r) => (r.ok ? r.json() : null))
      .then((v) => (autostart = v))
      .catch(() => (autostart = null));
  });
  async function setAutostart(enabled) {
    autostartErr = '';
    try {
      const r = await fetch('/api/system/autostart', {
        method: 'PUT',
        headers: { 'Content-Type': 'application/json' },
        body: JSON.stringify({ enabled })
      });
      if (!r.ok) throw new Error((await r.text()) || `HTTP ${r.status}`);
      autostart = await r.json();
    } catch (e) {
      autostartErr = e.message;
    }
  }

  // The draft is taken when the dialog opens (or when the settings first arrive).
  $effect(() => {
    if (!open) {
      draft = null;
      base = null;
      return;
    }
    if (draft || !currentSettings) return;
    untrack(() => {
      activeTab = TAB_ALIAS[initialTab] || 'general';
      base = copySettings(currentSettings);
      draft = copySettings(currentSettings);
      msg = '';
      saveError = '';
    });
  });

  // Every state update from the server (a slide change, the star in the list of themes, another
  // console) brings a new settings object: the fields follow it, except one being changed here.
  let missed = false; // an update came while a save was under way
  $effect(() => {
    const now = currentSettings;
    untrack(() => {
      if (!now || !base || !draft) return;
      if (saving) {
        missed = true;
        return;
      }
      follow($state.snapshot(base), now);
    });
  });

  // Settings > Integrations and mpv's options keep their own files and save themselves; they are
  // asked before they go away.
  let integrationsRef = $state(null);
  let playerRef = $state(null);
  let youtubeRef = $state(null);

  /** Save what was changed; true when all of it is saved. One save at a time: a change made
      while one is under way goes next, as it was when it was made (`pending`), so what is being
      typed by then is not saved half finished. */
  let saveRun = null;
  let pending = null;
  let sending = null;
  function commit() {
    if (!draft) return Promise.resolve(true);
    draft = wholeNumbers(pending ?? sending ?? $state.snapshot(base), $state.snapshot(draft));
    pending = $state.snapshot(draft);
    saveRun ??= saveAll().finally(() => (saveRun = null));
    return saveRun;
  }
  function follow(from, now) {
    if (!draft) return; // closed meanwhile
    draft = followSettings(from, $state.snapshot(draft), now);
    if (pending) pending = followSettings(from, pending, now);
    base = copySettings(now);
  }
  async function saveAll() {
    saving = true;
    try {
      while (pending) {
        const sent = (sending = pending);
        pending = null;
        const changes = changedSettings($state.snapshot(base), sent);
        if (Object.keys(changes).length) follow(sent, (await api.saveSettings(changes)).settings);
      }
      saveError = '';
      if (missed) {
        missed = false;
        const now = await api.getSettings().catch(() => null); // or with the next update
        if (now) follow($state.snapshot(base), now);
      }
      return pending ? saveAll() : true;
    } catch (e) {
      pending = null; // still in the fields: the next change, or closing, tries again
      saveError = t('settings_not_saved').replace('{msg}', e.message);
      return false;
    } finally {
      sending = null;
      saving = false;
    }
  }

  /** A field was changed: `change` comes when a switch is pressed, a choice is made or a typed
      value is finished (Enter, or leaving the field), so half a number is never saved. */
  async function onChange() {
    if (draft.language !== lang) await loadLocale(draft.language); // no moment in English in between
    commit();
    integrationsRef?.saveIfChanged();
    youtubeRef?.saveIfChanged();
    playerRef?.saveIfChanged();
  }

  /** Save what is still being typed; when something can't be saved, ask before leaving it. */
  async function settled() {
    if (isTextField(document.activeElement)) document.activeElement.blur();
    const ok = [await commit()];
    for (const own of [integrationsRef, youtubeRef, playerRef]) ok.push((await own?.saveIfChanged()) ?? true);
    return ok.every(Boolean) || ask(t('settings_leave_unsaved'), t('ask_discard'), { no: t('ask_keep_editing') });
  }
  async function close() {
    if (await settled()) onClose();
  }
  async function goTo(tab) {
    if (tab === activeTab || ((integrationsRef || playerRef) && !(await settled()))) return;
    activeTab = tab;
  }
  async function openBackups() {
    if (await settled()) onOpenBackups();
  }

  function addCustomTag() {
    if (!draft || !newTagKey.trim()) return;
    const key = newTagKey.trim().replace(/^\{+|\}+$/g, '');
    if (!key) return;
    draft.custom_format_tags = [
      ...(draft.custom_format_tags || []),
      {
        desc: newTagDesc.trim() || key,
        start_tag: `{${key}}`,
        end_tag: `{/${key}}`,
        start_html: newTagStartHtml.trim(),
        end_html: newTagEndHtml.trim()
      }
    ];
    newTagDesc = '';
    newTagKey = '';
    commit();
  }

  function removeCustomTag(idx) {
    if (!draft) return;
    draft.custom_format_tags = draft.custom_format_tags.filter((_, i) => i !== idx);
    commit();
  }

  let connecting = $state(false);
  async function savePcoCreds() {
    connecting = true;
    msg = '';
    try {
      const res = await api.pcoSaveConfig(pcoAppId, pcoSecret);
      pcoSecret = '';
      onPcoUpdated(res.status);
      msg = t('pco_connected_ok') + openlpNote(res.status);
    } catch (e) {
      msg = t('pco_error').replace('{msg}', e.message);
    } finally {
      connecting = false;
    }
  }

  async function disconnectPco() {
    const st = await api.pcoDisconnect();
    onPcoUpdated(st);
    msg = t('pco_disconnected') + openlpNote(st);
  }

  // OpenLP's settings couldn't be changed (OpenWorship's own copy was).
  function openlpNote(st) {
    return st?.openlp_error ? ' ' + t('pco_openlp_write_failed').replace('{msg}', st.openlp_error) : '';
  }
</script>

{#if open && draft}
  <Dialog
    open flush
    class="dlg-window" title={t('configure_title')} width="860px" height="640px"
    closeLabel={t('settings_close')} onClose={close}
  >
    <div class="dlg-body">
      <nav class="dlg-nav" aria-label={t('configure_title')}>
        {#each TABS as tab (tab.id)}
          <button
            type="button"
            class:active={activeTab === tab.id}
            data-tab={tab.id}
            onclick={() => goTo(tab.id)}
          >
            <svg class="nav-ico" viewBox="0 0 24 24" aria-hidden="true"><path d={tab.icon} /></svg>
            <span>{t(tab.labelKey)}</span>
          </button>
        {/each}
      </nav>

      <!-- svelte-ignore a11y_no_static_element_interactions -->
      <div class="dlg-pane" onchange={onChange}>
        {#if activeTab === 'general'}
          <div class="ow-card">
            <div class="ow-row">
              <div class="ow-row-text">
                <span class="ow-row-title">{t('settings_language')}</span>
              </div>
              <select class="ow-input ow-select" bind:value={draft.language}>
                {#each LANGUAGES as l (l.id)}<option value={l.id}>{l.name}</option>{/each}
              </select>
            </div>
            <label class="ow-row">
              <span class="ow-row-text">
                <span class="ow-row-title">{t('settings_ui_size')}</span>
                <span class="ow-row-hint">{t('settings_ui_hint')}</span>
              </span>
              <span class="ow-ui-size">
                <input
                  class="ow-input"
                  type="number"
                  min={TEXT_SIZE.least}
                  max={TEXT_SIZE.most}
                  aria-label={t('settings_ui_size')}
                  value={uiText.size}
                  onchange={(e) => {
                    uiText = changeUiText({ size: e.currentTarget.value });
                    e.currentTarget.value = uiText.size;
                  }}
                />
                px
              </span>
            </label>
            <label class="ow-row">
              <span class="ow-row-text">
                <span class="ow-row-title">{t('settings_ui_font')}</span>
              </span>
              <select class="ow-input ow-select ow-ui-font" value={uiText.font} onchange={(e) => (uiText = changeUiText({ font: e.currentTarget.value }))}>
                <option value="">{t('settings_ui_font_system')}</option>
                {#each fontChoices as font (font)}<option value={font}>{font}</option>{/each}
              </select>
            </label>
            <label class="ow-row ow-row-click">
              <span class="ow-row-text">
                <span class="ow-row-title">{t('settings_check_updates')}</span>
                <span class="ow-row-hint">{t('settings_check_updates_hint')}</span>
              </span>
              <input class="ow-switch" type="checkbox" bind:checked={draft.check_updates} />
            </label>
          </div>

          <h4 class="ow-sec">{t('settings_display_text')}</h4>
          <div class="ow-card">
            <label class="ow-row ow-row-click">
              <span class="ow-row-text">
                <span class="ow-row-title">{t('settings_all_caps')}</span>
              </span>
              <input class="ow-switch" type="checkbox" bind:checked={draft.all_caps} />
            </label>
            <TransitionSettings bind:draft {t} {commit} />
            <label class="ow-row ow-row-click">
              <span class="ow-row-text">
                <span class="ow-row-title">{t('settings_low_power')}</span>
                <span class="ow-row-hint">{t('settings_low_power_hint')}</span>
              </span>
              <input class="ow-switch" type="checkbox" bind:checked={draft.low_power} />
            </label>
            <label class="ow-row ow-row-click">
              <span class="ow-row-text">
                <span class="ow-row-title">{t('settings_balance_lines')}</span>
                <span class="ow-row-hint">{t('settings_balance_lines_hint')}</span>
              </span>
              <input class="ow-switch" type="checkbox" bind:checked={draft.balance_lines} />
            </label>
            <label class="ow-row ow-row-click">
              <span class="ow-row-text">
                <span class="ow-row-title">{t('settings_slide_num_footer')}</span>
              </span>
              <input class="ow-switch" type="checkbox" bind:checked={draft.include_slide_number_in_footer} />
            </label>
          </div>

          <h4 class="ow-sec">{t('settings_service_controller')}</h4>
          <div class="ow-card">
            <label class="ow-row ow-row-click">
              <span class="ow-row-text">
                <span class="ow-row-title">{t('settings_unblank_on_live')}</span>
              </span>
              <input class="ow-switch" type="checkbox" bind:checked={draft.unblank_on_live} />
            </label>
            <label class="ow-row ow-row-click">
              <span class="ow-row-text">
                <span class="ow-row-title">{t('settings_unblank_on_slide')}</span>
              </span>
              <input class="ow-switch" type="checkbox" bind:checked={draft.unblank_on_slide_change} />
            </label>
            <div class="ow-row">
              <div class="ow-row-text">
                <span class="ow-row-title">{t('settings_slide_wrap')}</span>
              </div>
              <select class="ow-input ow-select" bind:value={draft.slide_wrap_mode}>
                <option value="remain">{t('settings_wrap_remain')}</option>
                <option value="wrap">{t('settings_wrap_around')}</option>
                <option value="next_item">{t('settings_wrap_next_item')}</option>
              </select>
            </div>
            <label class="ow-row ow-row-click">
              <span class="ow-row-text">
                <span class="ow-row-title">{t('settings_auto_preview_next')}</span>
              </span>
              <input class="ow-switch" type="checkbox" bind:checked={draft.auto_preview_next} />
            </label>
            <div class="ow-row">
              <div class="ow-row-text">
                <span class="ow-row-title">{t('settings_timed_interval')}</span>
              </div>
              <input class="ow-input ow-num" type="number" min="1" max="180" bind:value={draft.default_loop_interval_secs} />
            </div>
            <label class="ow-row ow-row-click">
              <span class="ow-row-text">
                <span class="ow-row-title">{t('settings_double_click_live')}</span>
              </span>
              <input class="ow-switch" type="checkbox" bind:checked={draft.double_click_to_live} />
            </label>
            <label class="ow-row ow-row-click">
              <span class="ow-row-text">
                <span class="ow-row-title">{t('settings_preview_on_lib_click')}</span>
              </span>
              <input class="ow-switch" type="checkbox" bind:checked={draft.preview_on_library_click} />
            </label>
            <label class="ow-row ow-row-click">
              <span class="ow-row-text">
                <span class="ow-row-title">{t('settings_preview_on_svc_click')}</span>
              </span>
              <input class="ow-switch" type="checkbox" bind:checked={draft.preview_on_service_click} />
            </label>
            <label class="ow-row ow-row-click">
              <span class="ow-row-text">
                <span class="ow-row-title">{t('settings_expand_new_svc')}</span>
              </span>
              <input class="ow-switch" type="checkbox" bind:checked={draft.expand_new_service_items} />
            </label>
            <label class="ow-row ow-row-click">
              <span class="ow-row-text">
                <span class="ow-row-title">{t('settings_confirm_svc_delete')}</span>
              </span>
              <input class="ow-switch" type="checkbox" bind:checked={draft.confirm_service_delete} />
            </label>
            <label class="ow-row ow-row-click">
              <span class="ow-row-text">
                <span class="ow-row-title">{t('settings_auto_open_last_svc')}</span>
              </span>
              <input class="ow-switch" type="checkbox" bind:checked={draft.auto_open_last_service} />
            </label>
            <label class="ow-row ow-row-click">
              <span class="ow-row-text">
                <span class="ow-row-title">{t('settings_default_svc_name')}</span>
              </span>
              <input class="ow-switch" type="checkbox" bind:checked={draft.default_service_name_enabled} />
            </label>
            {#if draft.default_service_name_enabled}
              <div class="ow-row">
                <div class="ow-row-text">
                  <span class="ow-row-title">{t('settings_default_svc_format')}</span>
                </div>
                <input class="ow-input ow-select" type="text" bind:value={draft.default_service_name_format} />
              </div>
            {/if}
            <div class="ow-row">
              <div class="ow-row-text">
                <span class="ow-row-title">{t('settings_ccli_number')}</span>
                <span class="ow-row-hint">{t('settings_ccli_hint')}</span>
              </div>
              <input class="ow-input ow-select-sm" type="text" placeholder="123456" bind:value={draft.ccli_number} />
            </div>
          </div>

          <h4 class="ow-sec">{t('settings_projector')}</h4>
          <div class="ow-card">
            <label class="ow-row ow-row-click">
              <span class="ow-row-text">
                <span class="ow-row-title">{t('settings_open_on_start')}</span>
                <span class="ow-row-hint">
                  {draft.display_screen
                    ? t('settings_projector_saved').replace('{screen}', draft.display_screen.label || `${t('screen')} ${draft.display_screen.index + 1}`)
                    : t('settings_projector_none')}
                </span>
              </span>
              <input class="ow-switch" type="checkbox" bind:checked={draft.open_on_start} />
            </label>
            {#if autostart?.supported}
              <label class="ow-row ow-row-click">
                <span class="ow-row-text">
                  <span class="ow-row-title">{t('settings_autostart')}</span>
                  <span class="ow-row-hint">{autostartErr || t('settings_autostart_hint')}</span>
                </span>
                <input class="ow-switch" type="checkbox" checked={autostart.enabled} onchange={(e) => setAutostart(e.currentTarget.checked)} />
              </label>
            {/if}
            <div class="ow-row ow-stack">
              <div class="screen-actions">
                <Button variant="secondary" size="sm" onclick={detectScreens}>{t('settings_screens_detect')}</Button>
                <Button variant="secondary" size="sm" onclick={identifyScreens}>{t('settings_screens_identify')}</Button>
                {#if onLaunchDisplay}
                  <Button
                    variant="primary" size="sm" class="primary"
                    disabled={!draft.display_custom_geometry && detectedScreens.length === 0 && !draft.display_screen}
                    onclick={launchFromSettings}
                  >{t('settings_screens_open')}</Button>
                {/if}
              </div>
              {#if detectedScreens.length > 0}
                <select class="ow-input" bind:value={chosenScreenIdx}>
                  {#each detectedScreens as sc, i}
                    <option value={i}>{sc.index + 1}: {sc.label} ({sc.width}×{sc.height}){sc.primary ? ` — ${t('screen_main')}` : ''}</option>
                  {/each}
                </select>
              {/if}
              {#if screenMsg}
                <span class="ow-row-hint">{screenMsg}</span>
              {/if}
            </div>
            <label class="ow-row ow-row-click">
              <span class="ow-row-text">
                <span class="ow-row-title">{t('settings_custom_geometry')}</span>
                <span class="ow-row-hint">{t('settings_custom_geometry_hint')}</span>
              </span>
              <input class="ow-switch" type="checkbox" bind:checked={draft.display_custom_geometry} />
            </label>
            {#if draft.display_custom_geometry}
              <div class="ow-row">
                <div class="geo-grid">
                  <label><span>{t('settings_geo_left')}</span><input class="ow-input" type="number" bind:value={draft.display_left} /></label>
                  <label><span>{t('settings_geo_top')}</span><input class="ow-input" type="number" bind:value={draft.display_top} /></label>
                  <label><span>{t('settings_geo_width')}</span><input class="ow-input" type="number" min="320" bind:value={draft.display_width} /></label>
                  <label><span>{t('settings_geo_height')}</span><input class="ow-input" type="number" min="240" bind:value={draft.display_height} /></label>
                </div>
              </div>
            {/if}
            <label class="ow-row ow-row-click">
              <span class="ow-row-text">
                <span class="ow-row-title">{t('settings_bg_audio_paused')}</span>
              </span>
              <input class="ow-switch" type="checkbox" bind:checked={draft.background_audio_paused} />
            </label>
            <div class="ow-row">
              <div class="ow-row-text">
                <span class="ow-row-title">{t('settings_video_screen')}</span>
                <span class="ow-row-hint">{t('settings_video_screen_hint')}</span>
              </div>
              <select class="ow-input ow-select" bind:value={draft.video_screen}>
                <option value={0}>{t('screen_same_as_projector')}</option>
                {#each [1, 2, 3, 4] as n}
                  <option value={n}>{t('screen_n').replace('{n}', String(n))}{n === 1 ? ` (${t('screen_main')})` : ''}</option>
                {/each}
              </select>
            </div>
          </div>

          <h4 class="ow-sec">{t('settings_logo_section')}</h4>
          <div class="ow-card">
            <label class="ow-row ow-row-click">
              <span class="ow-row-text">
                <span class="ow-row-title">{t('settings_logo_startup')}</span>
              </span>
              <input class="ow-switch" type="checkbox" bind:checked={draft.show_logo_on_startup} />
            </label>
            <div class="ow-row">
              <div class="ow-row-text">
                <span class="ow-row-title">{t('settings_logo_image')}</span>
                <span class="ow-row-hint">{draft.logo_image || t('settings_logo_none')}</span>
              </div>
              <div class="row-right">
                {#if draft.logo_image}
                  <img class="logo-thumb" src={`/api/settings/logo?v=${encodeURIComponent(draft.logo_image)}`} alt="" />
                {/if}
                <input
                  bind:this={logoInputEl}
                  type="file"
                  accept="image/*"
                  style="display:none"
                  onchange={onLogoFileChange}
                />
                <Button variant="secondary" size="sm" disabled={logoUploading} onclick={() => logoInputEl?.click()}>{t('settings_logo_choose')}</Button>
                {#if draft.logo_image}
                  <Button variant="secondary" size="sm" disabled={logoUploading} onclick={clearLogo}>{t('settings_logo_clear')}</Button>
                {/if}
              </div>
            </div>
            <div class="ow-row">
              <div class="ow-row-text">
                <span class="ow-row-title">{t('settings_logo_bg')}</span>
              </div>
              <input
                class="ow-color"
                type="color"
                value={draft.logo_background_color || '#000000'}
                oninput={(e) => (draft.logo_background_color = e.target.value)}
              />
            </div>
          </div>

          <AudioOutputSettings {lang} settings={currentSettings} missing={$snapshot ? ($snapshot.mpv?.audio_device_missing ?? null) : undefined} />

          <PlayerSettings bind:this={playerRef} {info} bind:decoding={draft.video_decoding} bind:fadeSecs={draft.fade_out_secs} />

          <h4 class="ow-sec">{t('settings_visible_panels')}</h4>
          <div class="ow-card">
            <div class="panel-grid">
              <label class="panel-toggle">
                <input class="ow-switch" type="checkbox" bind:checked={draft.show_library} />
                <span>{t('settings_panel_library')}</span>
              </label>
              <label class="panel-toggle">
                <input class="ow-switch" type="checkbox" bind:checked={draft.show_preview} />
                <span>{t('settings_panel_preview')}</span>
              </label>
              <label class="panel-toggle">
                <input class="ow-switch" type="checkbox" bind:checked={draft.show_live} />
                <span>{t('settings_panel_live')}</span>
              </label>
              <label class="panel-toggle">
                <input class="ow-switch" type="checkbox" bind:checked={draft.show_service} />
                <span>{t('view_service')}</span>
              </label>
            </div>
          </div>

        {:else if activeTab === 'content'}
          <h4 class="ow-sec">{t('settings_songs_usage')}</h4>
          <div class="ow-card">
            <label class="ow-row ow-row-click">
              <span class="ow-row-text">
                <span class="ow-row-title">{t('settings_usage_record')}</span>
              </span>
              <input class="ow-switch" type="checkbox" bind:checked={draft.song_usage_tracking} />
            </label>
            <label class="ow-row ow-row-click">
              <span class="ow-row-text">
                <span class="ow-row-title">{t('settings_stage_chords')}</span>
              </span>
              <input class="ow-switch" type="checkbox" bind:checked={draft.stage_show_chords} />
            </label>
            <label class="ow-row ow-row-click">
              <span class="ow-row-text">
                <span class="ow-row-title">{t('settings_stage_clock')}</span>
              </span>
              <input class="ow-switch" type="checkbox" bind:checked={draft.stage_show_clock} />
            </label>
            <label class="ow-row ow-row-click">
              <span class="ow-row-text">
                <span class="ow-row-title">{t('settings_stage_speaker_notes')}</span>
                <span class="ow-row-hint">{t('settings_stage_speaker_notes_hint')}</span>
              </span>
              <input class="ow-switch" type="checkbox" bind:checked={draft.stage_speaker_notes} />
            </label>
            <div class="ow-row">
              <div class="ow-row-text">
                <span class="ow-row-title">{t('settings_chord_notation')}</span>
              </div>
              <select class="ow-input ow-select" bind:value={draft.chord_notation}>
                <option value="english">{t('settings_chord_english')}</option>
                <option value="german">{t('settings_chord_german')}</option>
                <option value="neo_latin">{t('settings_chord_neo_latin')}</option>
              </select>
            </div>
            <label class="ow-row ow-row-click">
              <span class="ow-row-text">
                <span class="ow-row-title">{t('settings_update_svc_on_edit')}</span>
              </span>
              <input class="ow-switch" type="checkbox" bind:checked={draft.update_service_on_song_edit} />
            </label>
            <div class="ow-row">
              <div class="ow-row-text">
                <span class="ow-row-title">{t('settings_song_first_slide')}</span>
              </div>
              <select class="ow-input ow-select-sm" bind:value={draft.song_add_first_slide}>
                <option value="none">{t('settings_song_first_none')}</option>
                <option value="title">{t('settings_song_first_title')}</option>
              </select>
            </div>
            <label class="ow-row ow-row-click">
              <span class="ow-row-text">
                <span class="ow-row-title">{t('settings_add_song_from_service')}</span>
              </span>
              <input class="ow-switch" type="checkbox" bind:checked={draft.add_song_from_service} />
            </label>
            <label class="ow-row ow-row-click">
              <span class="ow-row-text">
                <span class="ow-row-title">{t('settings_ignore_chords_import')}</span>
              </span>
              <input class="ow-switch" type="checkbox" bind:checked={draft.ignore_chords_on_import} />
            </label>
          </div>

          <h4 class="ow-sec">{t('bibles')}</h4>
          <div class="ow-card">
            <div class="ow-row">
              <div class="ow-row-text">
                <span class="ow-row-title">{t('settings_default_bible')}</span>
              </div>
              <select
                class="ow-input ow-select"
                value={bibles.some((b) => b.id === draft.default_bible_id) ? draft.default_bible_id : bibles[0]?.id}
                disabled={!bibles.length}
                onchange={(e) => (draft.default_bible_id = e.target.value)}
              >
                {#each bibles as b}
                  <option value={b.id}>{b.name} ({b.verse_count} {trCount(lang, b.verse_count, 'verse_one', 'verse_many')})</option>
                {/each}
              </select>
            </div>
            <div class="ow-row">
              <div class="ow-row-text">
                <span class="ow-row-title">{t('settings_bible_theme')}</span>
              </div>
              <select
                class="ow-input ow-select"
                value={draft.bible_theme || ''}
                onchange={(e) => (draft.bible_theme = e.target.value || null)}
              >
                <option value="">{t('use_default_theme')}</option>
                {#each themes as th}
                  <option value={th.name}>{th.name}</option>
                {/each}
              </select>
            </div>
            <label class="ow-row ow-row-click">
              <span class="ow-row-text">
                <span class="ow-row-title">{t('settings_bible_show_nums')}</span>
              </span>
              <input class="ow-switch" type="checkbox" bind:checked={draft.bible_show_verse_numbers} />
            </label>
            <label class="ow-row ow-row-click" class:ow-disabled={!draft.bible_show_verse_numbers}>
              <span class="ow-row-text">
                <span class="ow-row-title">{t('settings_bible_only_new_ch')}</span>
              </span>
              <input class="ow-switch" type="checkbox" disabled={!draft.bible_show_verse_numbers} bind:checked={draft.bible_only_new_chapters} />
            </label>
            <div class="ow-row" class:ow-disabled={!draft.bible_show_verse_numbers}>
              <div class="ow-row-text">
                <span class="ow-row-title">{t('settings_bible_display_style')}</span>
              </div>
              <select class="ow-input ow-select" disabled={!draft.bible_show_verse_numbers} bind:value={draft.bible_verse_display_style}>
                <option value="no_brackets">{t('settings_bible_style_none')}</option>
                <option value="round">{t('settings_bible_style_round')}</option>
                <option value="curly">{t('settings_bible_style_curly')}</option>
                <option value="square">{t('settings_bible_style_square')}</option>
              </select>
            </div>
            <label class="ow-row ow-row-click">
              <span class="ow-row-text">
                <span class="ow-row-title">{t('settings_bible_display_second')}</span>
              </span>
              <input class="ow-switch" type="checkbox" bind:checked={draft.bible_display_second} />
            </label>
            <label class="ow-row ow-row-click">
              <span class="ow-row-text">
                <span class="ow-row-title">{t('seamless_stepping')}</span>
              </span>
              <input class="ow-switch" type="checkbox" bind:checked={draft.seamless_verse_stepping} />
            </label>
            <!-- Stacked: the choices are whole sentences, too long for a select beside the text. -->
            <div class="ow-row ow-stack">
              <div class="ow-row-text">
                <span class="ow-row-title">{t('web_bible_title')}</span>
                <span class="ow-row-hint">{t('web_bible_hint')}</span>
              </div>
              <select class="ow-input" bind:value={draft.web_bible_mode}>
                <option value="keep">{t('web_bible_keep')}</option>
                <option value="refresh">{t('web_bible_refresh')}</option>
                <option value="off">{t('web_bible_off')}</option>
              </select>
            </div>
          </div>

          <h4 class="ow-sec">{t('settings_layout_style')}</h4>
          <div class="ow-card">
            <label class="ow-row ow-row-click" class:ow-selected={draft.bible_layout_style === 'verse_per_slide'}>
              <span class="ow-row-text">
                <span class="ow-row-title">{t('layout_verse_per_slide')}</span>
                <span class="ow-row-hint">{t('layout_verse_per_slide_hint')}</span>
              </span>
              <input class="ow-radio" type="radio" name="bible_layout" value="verse_per_slide" bind:group={draft.bible_layout_style} />
            </label>
            <label class="ow-row ow-row-click" class:ow-selected={draft.bible_layout_style === 'verse_per_line'}>
              <span class="ow-row-text">
                <span class="ow-row-title">{t('layout_verse_per_line')}</span>
                <span class="ow-row-hint">{t('layout_verse_per_line_hint')}</span>
              </span>
              <input class="ow-radio" type="radio" name="bible_layout" value="verse_per_line" bind:group={draft.bible_layout_style} />
            </label>
            <label class="ow-row ow-row-click" class:ow-selected={draft.bible_layout_style === 'continuous'}>
              <span class="ow-row-text">
                <span class="ow-row-title">{t('layout_continuous')}</span>
                <span class="ow-row-hint">{t('layout_continuous_hint')}</span>
              </span>
              <input class="ow-radio" type="radio" name="bible_layout" value="continuous" bind:group={draft.bible_layout_style} />
            </label>
            <label class="ow-row ow-row-click" class:ow-selected={draft.bible_layout_style === 'continuous_whole_verses'}>
              <span class="ow-row-text">
                <span class="ow-row-title">{t('layout_continuous_whole')}</span>
                <span class="ow-row-hint">{t('layout_continuous_whole_hint')}</span>
              </span>
              <input class="ow-radio" type="radio" name="bible_layout" value="continuous_whole_verses" bind:group={draft.bible_layout_style} />
            </label>
          </div>
          <p class="ow-note">{t('layout_overflow_hint')}</p>

        {:else if activeTab === 'appearance'}
          {#if themesList}
            <div class="themes-box">{@render themesList()}</div>
          {/if}

          <h4 class="ow-sec">{t('settings_theme_level')}</h4>
          <div class="ow-card">
            <label class="ow-row ow-row-click" class:ow-selected={draft.theme_level === 'global'}>
              <span class="ow-row-text">
                <span class="ow-row-title">{t('theme_level_global')}</span>
                <span class="ow-row-hint">{t('theme_level_global_hint')}</span>
              </span>
              <input class="ow-radio" type="radio" name="theme_level" value="global" bind:group={draft.theme_level} />
            </label>
            <label class="ow-row ow-row-click" class:ow-selected={draft.theme_level === 'song'}>
              <span class="ow-row-text">
                <span class="ow-row-title">{t('theme_level_song')}</span>
                <span class="ow-row-hint">{t('theme_level_song_hint')}</span>
              </span>
              <input class="ow-radio" type="radio" name="theme_level" value="song" bind:group={draft.theme_level} />
            </label>
            <div class="ow-row">
              <div class="ow-row-text">
                <span class="ow-row-title">{t('default_theme')}</span>
              </div>
              <select
                class="ow-input ow-select"
                value={draft.default_theme || ''}
                onchange={(e) => (draft.default_theme = e.target.value || null)}
              >
                <option value="">{t('theme_none_builtin')}</option>
                {#each themes as th}
                  <option value={th.name}>{th.name}</option>
                {/each}
              </select>
            </div>
          </div>

          <h4 class="ow-sec">{t('image_bg_title')}</h4>
          <div class="ow-card">
            <label class="ow-row ow-row-click" class:ow-selected={!draft.image_theme}>
              <span class="ow-row-text">
                <span class="ow-row-title">{t('image_bg_color')}</span>
                <span class="ow-row-hint">{t('image_bg_hint')}</span>
              </span>
              <span class="row-right">
                <input
                  class="ow-color"
                  type="color"
                  value={draft.image_background_color || '#000000'}
                  disabled={!!draft.image_theme}
                  oninput={(e) => (draft.image_background_color = e.target.value)}
                />
                <input
                  class="ow-radio"
                  type="radio"
                  name="image_bg_mode"
                  checked={!draft.image_theme}
                  onchange={() => (draft.image_theme = null)}
                />
              </span>
            </label>
            <div class="ow-row" class:ow-selected={!!draft.image_theme}>
              <label class="ow-row-text" style="cursor: pointer;">
                <span class="ow-row-title">{t('image_bg_theme')}</span>
              </label>
              <span class="row-right">
                <select
                  class="ow-input ow-select-sm"
                  disabled={!draft.image_theme}
                  value={draft.image_theme || ''}
                  onchange={(e) => (draft.image_theme = e.target.value || null)}
                >
                  {#each themes as th}
                    <option value={th.name}>{th.name}</option>
                  {/each}
                </select>
                <input
                  class="ow-radio"
                  type="radio"
                  name="image_bg_mode"
                  checked={!!draft.image_theme}
                  disabled={themes.length === 0}
                  onchange={() => (draft.image_theme = draft.image_theme || themes[0]?.name || null)}
                />
              </span>
            </div>
          </div>

          <h4 class="ow-sec">{t('settings_tab_tags')}</h4>
          <div class="ow-card ow-card-pad">
            <div class="sub-label">{t('tags_builtin')}</div>
            <div class="tags-table">
              {#each BUILTIN_OPENLP_TAGS as bt}
                <div class="tag-row">
                  <code>{bt.start_tag}…{bt.end_tag}</code>
                  <span>{bt.desc}</span>
                </div>
              {/each}
            </div>

            <div class="sub-label" style="margin-top: 14px;">{t('tags_custom')}</div>
            {#if (draft.custom_format_tags || []).length > 0}
              <div class="tags-table" style="margin-bottom: 10px;">
                {#each draft.custom_format_tags as ct, idx}
                  <div class="tag-row custom">
                    <code>{ct.start_tag}…{ct.end_tag}</code>
                    <span>{ct.desc}</span>
                    <code class="small">{ct.start_html}</code>
                    <Button variant="secondary" size="sm" onclick={() => removeCustomTag(idx)}>×</Button>
                  </div>
                {/each}
              </div>
            {/if}

            <div class="tag-form">
              <input class="ow-input" placeholder={t('tag_desc_ph')} bind:value={newTagDesc} />
              <input class="ow-input" placeholder={t('tag_key_ph')} bind:value={newTagKey} />
              <input class="ow-input" placeholder={t('tag_start_html')} bind:value={newTagStartHtml} />
              <input class="ow-input" placeholder={t('tag_end_html')} bind:value={newTagEndHtml} />
              <Button variant="primary" size="sm" class="primary" onclick={addCustomTag}>{t('add_tag')}</Button>
            </div>
          </div>

        {:else if activeTab === 'network'}
          <NetworkAccessSettings {lang} />

        {:else if activeTab === 'integrations'}
          <YouTubeSettings bind:this={youtubeRef} />

          <ObsSettings bind:enabled={draft.obs_text_files} saved={currentSettings?.obs_text_files ?? false} {lang} />

          <IntegrationsSettings bind:this={integrationsRef} {lang} {info} />

          <h4 class="ow-sec">Planning Center</h4>
          <div class="ow-card ow-card-pad">
            {#if pcoStatus?.shared_with_openlp}
              <p class="ow-note" style="margin-bottom: 10px;">{t('pco_shared_openlp')}</p>
            {/if}
            {#if pcoStatus?.configured}
              <div class="pco-connected">
                <span class="ow-banner ok" style="flex: 1;">{t('pco_connected')} (App ID: <code>{pcoStatus.app_id_hint}</code>)</span>
                <Button variant="danger" size="sm" class="danger" onclick={disconnectPco}>{t('pco_disconnect')}</Button>
              </div>
            {:else}
              <p class="ow-note" style="margin-bottom: 10px;">
                {t('pco_token_hint')}
                <a href="https://api.planningcenteronline.com/oauth/applications" target="_blank">api.planningcenteronline.com/oauth/applications</a>.
              </p>
              <div class="col-fields">
                <input class="ow-input" placeholder={t('pco_application_id')} bind:value={pcoAppId} />
                <input class="ow-input" type="password" placeholder={t('pco_secret')} bind:value={pcoSecret} />
                <div>
                  <Button variant="primary" size="sm" class="primary" disabled={connecting} onclick={savePcoCreds}>{t('connect')}</Button>
                </div>
              </div>
            {/if}
          </div>

        {:else if activeTab === 'outputs'}
          <OutputsSettings {themes} {info} {lang} />
        {:else if activeTab === 'backups'}
          <BackupSettings {lang} onManage={openBackups} />
        {/if}
      </div>
    </div>
    {#snippet footer()}
      <div class="dlg-status" role="status">
        {#if saveError || msg}
          <span class="dlg-msg" class:bad={!!saveError}>{saveError || msg}</span>
        {:else}
          <span class="dlg-auto">{t('settings_auto_save_note')}</span>
        {/if}
      </div>
      <div class="dlg-btns">
        <Button size="sm" onclick={close}>{t('settings_close')}</Button>
      </div>
    {/snippet}
  </Dialog>
{/if}

<style>
  .themes-box {
    display: grid;
    height: 300px;
    margin-bottom: var(--sp-4);
  }

  .dlg-body {
    flex: 1;
    display: grid;
    grid-template-columns: 212px 1fr;
    min-height: 0;
  }

  .dlg-nav {
    background: var(--bg);
    border-right: 1px solid var(--line);
    padding: var(--sp-2) var(--sp-2);
    display: flex;
    flex-direction: column;
    gap: var(--sp-1);
    overflow-y: auto;
  }

  .dlg-nav button {
    display: flex;
    align-items: center;
    gap: var(--sp-2);
    text-align: left;
    background: transparent;
    border: 1px solid transparent;
    border-radius: var(--r-sm);
    padding: var(--sp-2) var(--sp-3);
    font-size: var(--text-md);
    font-weight: 400;
    color: var(--text-2);
    transition: background 100ms ease, color 100ms ease;
  }
  .dlg-nav button:hover {
    background: var(--hover);
    color: var(--text-1);
  }
  .dlg-nav button.active {
    background: var(--accent-tint);
    border-color: var(--accent-line);
    color: var(--text-1);
  }
  .nav-ico {
    width: 16px;
    height: 16px;
    fill: currentColor;
    flex-shrink: 0;
    opacity: 0.82;
  }
  .dlg-nav button.active .nav-ico {
    color: var(--accent-hover);
    opacity: 1;
  }

  .dlg-pane {
    padding: var(--sp-4) var(--sp-6) var(--sp-6);
    overflow-y: auto;
    display: flex;
    flex-direction: column;
    gap: var(--sp-2);
    background: var(--surface-1);
  }
  .dlg-pane > :global(*) {
    flex-shrink: 0;
  }

  /* Shared Settings Design System (inherited by sub-components inside .dlg-pane) */
  .dlg-pane :global(.ow-sec) {
    margin: var(--sp-4) 0 var(--sp-1);
    font-size: var(--text-md);
    line-height: var(--lh-md);
    font-weight: 600;
    color: var(--text-1);
  }
  .dlg-pane :global(.ow-sec:first-child) {
    margin-top: 0;
  }

  .dlg-pane :global(.ow-card) {
    background: var(--bg);
    border: 1px solid var(--line);
    border-radius: var(--r-md);
    overflow: hidden;
  }
  .dlg-pane :global(.ow-card-pad) {
    padding: var(--sp-3) var(--sp-4);
  }

  .dlg-pane :global(.ow-row) {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: var(--sp-4);
    padding: var(--sp-2) var(--sp-4);
    border-bottom: 1px solid var(--line);
  }
  .dlg-pane :global(.ow-row.ow-stack) {
    flex-direction: column;
    align-items: stretch;
    gap: var(--sp-2);
  }
  .dlg-pane :global(.ow-row:last-child) {
    border-bottom: none;
  }
  .dlg-pane :global(.ow-row-click) {
    cursor: pointer;
  }
  .dlg-pane :global(.ow-row-click:hover) {
    background: var(--hover);
  }
  .dlg-pane :global(.ow-selected) {
    background: var(--accent-tint);
  }

  .dlg-pane :global(.ow-row-text) {
    display: flex;
    flex-direction: column;
    gap: var(--sp-1);
    min-width: 0;
    flex: 1;
  }
  .dlg-pane :global(.ow-row-title) {
    font-size: var(--text-md);
    color: var(--text-1);
    line-height: var(--lh-md);
  }
  .dlg-pane :global(.ow-row-title code) {
    font-size: var(--text-xs);
    color: var(--accent-hover);
    background: var(--hover);
    padding: 0 var(--sp-1);
    border-radius: var(--r-sm);
  }
  .dlg-pane :global(.ow-row-hint) {
    font-size: var(--text-xs);
    color: var(--text-2);
    line-height: var(--lh-xs);
  }

  .dlg-pane :global(.ow-note) {
    font-size: var(--text-xs);
    color: var(--text-2);
    margin: var(--sp-1) var(--sp-1) 0;
    line-height: var(--lh-xs);
  }
  .dlg-pane :global(.ow-note a) {
    color: var(--accent-hover);
    text-underline-offset: 2px;
  }
  .dlg-pane :global(.ow-note code) {
    color: var(--accent-hover);
    word-break: break-all;
  }

  /* Accessible pill switch on native checkbox */
  .dlg-pane :global(.ow-switch) {
    appearance: none;
    -webkit-appearance: none;
    width: 36px;
    height: 20px;
    border-radius: var(--r-full);
    background: var(--surface-3);
    border: 1px solid var(--line-strong);
    position: relative;
    flex-shrink: 0;
    cursor: pointer;
    margin: 0;
    transition: background 120ms ease, border-color 120ms ease;
  }
  .dlg-pane :global(.ow-switch::after) {
    content: '';
    position: absolute;
    top: 2px;
    left: 2px;
    width: 16px;
    height: 16px;
    border-radius: 50%;
    background: var(--text-1);
    transition: transform 120ms ease, background 120ms ease;
  }
  .dlg-pane :global(.ow-switch:checked) {
    background: var(--accent);
    border-color: var(--accent);
  }
  .dlg-pane :global(.ow-switch:checked::after) {
    transform: translateX(16px);
    background: var(--text-1);
  }
  .dlg-pane :global(.ow-switch:focus-visible) {
    outline: 2px solid var(--accent-hover);
    outline-offset: 2px;
  }
  .dlg-pane :global(.ow-switch:disabled) {
    opacity: 0.45;
    cursor: not-allowed;
  }

  /* Styled radio */
  .dlg-pane :global(.ow-radio) {
    appearance: none;
    -webkit-appearance: none;
    width: 16px;
    height: 16px;
    border-radius: 50%;
    border: 1.5px solid var(--text-3);
    background: transparent;
    flex-shrink: 0;
    cursor: pointer;
    margin: 0;
    position: relative;
  }
  .dlg-pane :global(.ow-radio:checked) {
    border-color: var(--accent);
  }
  .dlg-pane :global(.ow-radio:checked::after) {
    content: '';
    position: absolute;
    inset: 3px;
    border-radius: 50%;
    background: var(--accent);
  }
  .dlg-pane :global(.ow-radio:focus-visible) {
    outline: 2px solid var(--accent-hover);
    outline-offset: 2px;
  }

  .dlg-pane :global(.ow-input) {
    width: 100%;
    background: var(--bg);
    border: 1px solid var(--line-strong);
    border-radius: var(--r-sm);
    padding: var(--sp-1) var(--sp-2);
    font-size: var(--text-md);
    color: var(--text-1);
  }
  .dlg-pane :global(.ow-input:focus) {
    outline: none;
    border-color: var(--accent);
  }
  .dlg-pane :global(.ow-input:disabled) {
    opacity: 0.5;
  }
  .dlg-pane :global(.ow-select) {
    width: auto;
    min-width: 210px;
    max-width: calc(320px * var(--ui-scale));
    flex-shrink: 0;
  }
  /* (Some fonts have long names.) */
  .dlg-pane .ow-ui-font {
    width: 210px;
  }
  .ow-ui-size {
    display: flex;
    align-items: center;
    gap: var(--sp-2);
    flex-shrink: 0;
    color: var(--text-2);
  }
  .ow-ui-size .ow-input {
    width: calc(76px * var(--ui-scale));
  }
  .dlg-pane :global(.ow-select-sm) {
    width: auto;
    min-width: 170px;
    max-width: calc(260px * var(--ui-scale));
  }

  .dlg-pane :global(.ow-banner) {
    margin: 0;
    padding: var(--sp-2) var(--sp-3);
    border-radius: var(--r-md);
    font-size: var(--text-md);
    line-height: var(--lh-md);
  }
  .dlg-pane :global(.ow-banner.warn) {
    background: var(--warn-tint);
    border: 1px solid var(--warn-line);
    color: var(--warn-text);
  }
  .dlg-pane :global(.ow-banner.ok) {
    background: var(--ok-tint);
    border: 1px solid var(--ok-line);
    color: var(--ok-text);
  }
  .dlg-pane :global(.ow-banner.err) {
    background: var(--live-tint);
    border: 1px solid var(--live-line);
    color: var(--live-text);
  }

  .dlg-pane :global(.ow-kv) {
    display: grid;
    grid-template-columns: 118px minmax(0, 1fr) auto;
    gap: var(--sp-2) var(--sp-2);
    align-items: center;
    font-size: var(--text-md);
  }
  .dlg-pane :global(.ow-kv-label) {
    color: var(--text-2);
  }
  .dlg-pane :global(.ow-kv-val) {
    color: var(--text-1);
    min-width: 0;
  }
  .dlg-pane :global(.ow-kv-code) {
    color: var(--accent-hover);
    font-size: var(--text-xs);
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
    user-select: all;
  }
  .dlg-pane :global(.ow-kv-code.wrap) {
    white-space: normal;
    word-break: break-all;
  }

  .dlg-pane :global(.ow-actions) {
    display: flex;
    flex-wrap: wrap;
    gap: var(--sp-2);
    align-items: center;
  }

  .dlg-pane :global(.ow-details) {
    font-size: var(--text-xs);
    color: var(--text-2);
    margin-top: var(--sp-1);
  }
  .dlg-pane :global(.ow-details summary) {
    cursor: pointer;
    user-select: none;
    color: var(--text-2);
  }
  .dlg-pane :global(.ow-details code) {
    display: block;
    margin-top: var(--sp-1);
    padding: var(--sp-1) var(--sp-2);
    background: var(--bg);
    border: 1px solid var(--line);
    border-radius: var(--r-sm);
    color: var(--accent-hover);
    word-break: break-all;
    user-select: all;
  }

  /* Local helpers inside SettingsDialog */
  .panel-grid {
    display: grid;
    grid-template-columns: repeat(2, minmax(0, 1fr));
    gap: var(--sp-2) var(--sp-4);
    padding: var(--sp-3) var(--sp-4);
  }
  .panel-toggle {
    display: flex;
    align-items: center;
    gap: var(--sp-2);
    font-size: var(--text-md);
    color: var(--text-1);
    cursor: pointer;
  }

  .row-right {
    display: flex;
    align-items: center;
    gap: var(--sp-2);
    flex-shrink: 0;
  }

  .ow-color {
    width: 32px;
    height: 24px;
    padding: 0;
    background: var(--bg);
    border: 1px solid var(--line-strong);
    border-radius: var(--r-sm);
    cursor: pointer;
  }
  .ow-color:disabled {
    opacity: 0.4;
    cursor: not-allowed;
  }

  .sub-label {
    font-size: var(--text-xs);
    font-weight: 600;
    color: var(--text-2);
    margin-bottom: var(--sp-2);
  }

  .tags-table {
    display: grid;
    grid-template-columns: repeat(2, 1fr);
    gap: var(--sp-1) var(--sp-2);
    font-size: var(--text-xs);
  }
  .tag-row {
    display: flex;
    align-items: center;
    gap: var(--sp-2);
    padding: var(--sp-1) var(--sp-2);
    background: var(--surface-1);
    border: 1px solid var(--line);
    border-radius: var(--r-sm);
  }
  .tag-row.custom {
    grid-column: 1 / -1;
  }
  .tag-row code {
    color: var(--accent-hover);
  }
  .tag-row code.small {
    font-size: var(--text-xs);
    color: var(--text-2);
    margin-left: auto;
  }

  .tag-form {
    display: grid;
    grid-template-columns: 1fr 1fr;
    gap: var(--sp-2);
    margin-top: var(--sp-2);
  }

  .pco-connected {
    display: flex;
    align-items: center;
    gap: var(--sp-2);
  }

  .col-fields {
    display: flex;
    flex-direction: column;
    gap: var(--sp-2);
    max-width: 380px;
  }

  .dlg-status {
    margin-right: auto;
    display: flex;
    align-items: center;
    min-width: 0;
  }
  .dlg-msg {
    font-size: var(--text-md);
    color: var(--accent-hover);
  }
  .dlg-auto {
    font-size: var(--text-xs);
    color: var(--text-2);
  }
  .dlg-msg.bad {
    color: var(--live-text);
  }

  .dlg-btns {
    display: flex;
    gap: var(--sp-2);
  }

  .dlg-pane :global(.ow-input.ow-num) {
    width: 86px;
    flex-shrink: 0;
    text-align: right;
  }
  .ow-disabled {
    opacity: 0.45;
  }
  .screen-actions {
    display: flex;
    flex-wrap: wrap;
    gap: var(--sp-2);
  }
  .geo-grid {
    display: grid;
    grid-template-columns: repeat(4, minmax(0, 1fr));
    gap: var(--sp-2);
    width: 100%;
  }
  .geo-grid label {
    display: flex;
    flex-direction: column;
    gap: var(--sp-1);
    font-size: var(--text-xs);
    color: var(--text-2);
  }
  .logo-thumb {
    width: 32px;
    height: 32px;
    object-fit: contain;
    background: var(--bg);
    border: 1px solid var(--line-strong);
    border-radius: var(--r-sm);
    padding: var(--sp-1);
  }
</style>
