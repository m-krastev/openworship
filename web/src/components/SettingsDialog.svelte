<script>
  import { untrack } from 'svelte';
  import { api } from '../lib/api.js';
  import { copySettings, settingsToSave } from '../lib/settingsDraft.js';
  import { BUILTIN_OPENLP_TAGS } from '../lib/formatTags.js';
  import { tr } from '../lib/i18n.js';
  import {
    mdiMonitor,
    mdiBookOpenPageVariantOutline,
    mdiPaletteOutline,
    mdiShieldLockOutline,
    mdiBroadcast,
    mdiBackupRestore,
    mdiClose
  } from '../lib/icons.js';
  import ObsSettings from './ObsSettings.svelte';
  import IntegrationsSettings from './IntegrationsSettings.svelte';
  import NetworkAccessSettings from './NetworkAccessSettings.svelte';
  import BackupSettings from './BackupSettings.svelte';
  import AudioOutputSettings from './AudioOutputSettings.svelte';
  import OutputsSettings from './OutputsSettings.svelte';
  import { mdiMonitorMultiple } from '@mdi/js';
  import { snapshot } from '../lib/ws.js';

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
    onLaunchDisplay = null
  } = $props();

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
    integrations: 'integrations',
    backups: 'backups',
    outputs: 'outputs'
  };

  const INSTANT_TABS = new Set(['network', 'backups', 'outputs']);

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
    let list = [];
    try {
      if ('getScreenDetails' in window) {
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
    const found = savedIdx != null ? list.findIndex((s) => s.index === savedIdx) : list.findIndex((s) => !s.primary);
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

  // The draft is taken once, when the dialog opens (or when the settings first arrive). Every
  // state update from the server (a slide change, the OBS folder, Apply) brings a new settings
  // object: that must not reset the tab or throw away unsaved edits.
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
    });
  });

  let hasDraftChanges = $derived(
    Boolean(draft && base && JSON.stringify($state.snapshot(draft)) !== JSON.stringify($state.snapshot(base)))
  );

  let showDraftFooter = $derived(!INSTANT_TABS.has(activeTab) || hasDraftChanges);

  // Settings > Integrations keeps its own file; OK / Apply save it too.
  let integrationsRef = $state(null);

  async function save() {
    await integrationsRef?.saveIfChanged();
    const res = await api.saveSettings(settingsToSave($state.snapshot(base), $state.snapshot(draft), currentSettings));
    // Continue from what was saved (guard against dialog closing while Apply was in flight).
    if (open && res?.settings) {
      base = copySettings(res.settings);
      draft = copySettings(res.settings);
    }
  }

  async function saveAndClose() {
    if (!draft) return;
    saving = true;
    try {
      await save();
      onClose();
    } catch (e) {
      msg = t('error_msg').replace('{msg}', e.message);
    } finally {
      saving = false;
    }
  }

  async function applyOnly() {
    if (!draft) return;
    saving = true;
    try {
      await save();
      msg = t('settings_saved');
    } catch (e) {
      msg = t('error_msg').replace('{msg}', e.message);
    } finally {
      saving = false;
    }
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
  }

  function removeCustomTag(idx) {
    if (!draft) return;
    draft.custom_format_tags = draft.custom_format_tags.filter((_, i) => i !== idx);
  }

  async function savePcoCreds() {
    saving = true;
    msg = '';
    try {
      const res = await api.pcoSaveConfig(pcoAppId, pcoSecret);
      pcoSecret = '';
      onPcoUpdated(res.status);
      msg = t('pco_connected_ok') + openlpNote(res.status);
    } catch (e) {
      msg = t('pco_error').replace('{msg}', e.message);
    } finally {
      saving = false;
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
  <!-- Clicking outside doesn't close: unsaved settings would be lost. Use Cancel / ×. -->
  <div class="dlg-backdrop">
    <div class="dlg-window" role="dialog" aria-modal="true" aria-label={t('configure_title')}>
      <header class="dlg-header">
        <strong class="dlg-title">{t('configure_title')}</strong>
        <button class="dlg-close" type="button" onclick={onClose} aria-label={t('settings_close')}>
          <svg viewBox="0 0 24 24" aria-hidden="true"><path d={mdiClose} /></svg>
        </button>
      </header>

      <div class="dlg-body">
        <nav class="dlg-nav" aria-label={t('configure_title')}>
          {#each TABS as tab (tab.id)}
            <button
              type="button"
              class:active={activeTab === tab.id}
              data-tab={tab.id}
              onclick={() => (activeTab = tab.id)}
            >
              <svg class="nav-ico" viewBox="0 0 24 24" aria-hidden="true"><path d={tab.icon} /></svg>
              <span>{t(tab.labelKey)}</span>
            </button>
          {/each}
        </nav>

        <div class="dlg-pane">
          {#if activeTab === 'general'}
            <h4 class="ow-sec">{t('language')}</h4>
            <div class="ow-card">
              <div class="ow-row">
                <div class="ow-row-text">
                  <span class="ow-row-title">{t('language')}</span>
                </div>
                <select class="ow-input ow-select" bind:value={draft.language}>
                  <option value="en">English</option>
                  <option value="bg">Български (Bulgarian)</option>
                </select>
              </div>
            </div>

            <h4 class="ow-sec">{t('settings_display_text')}</h4>
            <div class="ow-card">
              <label class="ow-row ow-row-click">
                <span class="ow-row-text">
                  <span class="ow-row-title">{t('settings_all_caps')}</span>
                </span>
                <input class="ow-switch" type="checkbox" bind:checked={draft.all_caps} />
              </label>
              <label class="ow-row ow-row-click">
                <span class="ow-row-text">
                  <span class="ow-row-title">{t('settings_fade')}</span>
                </span>
                <input class="ow-switch" type="checkbox" bind:checked={draft.slide_transitions} />
              </label>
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
                  <button class="ow-btn" type="button" onclick={detectScreens}>{t('settings_screens_detect')}</button>
                  <button class="ow-btn" type="button" onclick={identifyScreens}>{t('settings_screens_identify')}</button>
                  {#if onLaunchDisplay}
                    <button
                      class="ow-btn primary"
                      type="button"
                      disabled={!draft.display_custom_geometry && detectedScreens.length === 0 && !draft.display_screen}
                      onclick={launchFromSettings}
                    >{t('settings_screens_open')}</button>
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
                  <button class="ow-btn" type="button" disabled={logoUploading} onclick={() => logoInputEl?.click()}>{t('settings_logo_choose')}</button>
                  {#if draft.logo_image}
                    <button class="ow-btn" type="button" disabled={logoUploading} onclick={clearLogo}>{t('settings_logo_clear')}</button>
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
                <label class="panel-toggle">
                  <input class="ow-switch" type="checkbox" bind:checked={draft.show_themes} />
                  <span>{t('view_themes')}</span>
                </label>
              </div>
            </div>

          {:else if activeTab === 'content'}
            <h4 class="ow-sec">{t('settings_songs_usage')}</h4>
            <div class="ow-card">
              <label class="ow-row ow-row-click">
                <span class="ow-row-text">
                  <span class="ow-row-title">{t('settings_usage_record')} <code>songusage.sqlite</code></span>
                </span>
                <input class="ow-switch" type="checkbox" bind:checked={draft.song_usage_tracking} />
              </label>
              <label class="ow-row ow-row-click">
                <span class="ow-row-text">
                  <span class="ow-row-title">{t('settings_stage_chords')} (<code>[G]</code>, <code>[Em]</code>) {t('settings_on_stage_monitor')} (<code>/stage</code>)</span>
                </span>
                <input class="ow-switch" type="checkbox" bind:checked={draft.stage_show_chords} />
              </label>
              <label class="ow-row ow-row-click">
                <span class="ow-row-text">
                  <span class="ow-row-title">{t('settings_stage_clock')} (<code>/stage</code>)</span>
                </span>
                <input class="ow-switch" type="checkbox" bind:checked={draft.stage_show_clock} />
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
                  value={draft.default_bible_id || ''}
                  onchange={(e) => (draft.default_bible_id = e.target.value || null)}
                >
                  <option value="">{t('bible_auto_default')}</option>
                  {#each bibles as b}
                    <option value={b.id}>{b.name} ({b.verse_count} {t('verse_many')})</option>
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
                      <button class="ow-btn" type="button" onclick={() => removeCustomTag(idx)}>×</button>
                    </div>
                  {/each}
                </div>
              {/if}

              <div class="tag-form">
                <input class="ow-input" placeholder={t('tag_desc_ph')} bind:value={newTagDesc} />
                <input class="ow-input" placeholder={t('tag_key_ph')} bind:value={newTagKey} />
                <input class="ow-input" placeholder={t('tag_start_html')} bind:value={newTagStartHtml} />
                <input class="ow-input" placeholder={t('tag_end_html')} bind:value={newTagEndHtml} />
                <button class="ow-btn primary" type="button" onclick={addCustomTag}>{t('add_tag')}</button>
              </div>
            </div>

          {:else if activeTab === 'network'}
            <h4 class="ow-sec">{t('remote_urls')}</h4>
            <div class="ow-card ow-card-pad">
              <div class="remote-split">
                {#if info?.urls}
                  <div class="url-list">
                    <div class="url-item"><span>{t('url_control')}</span><code>{info.urls.control}</code></div>
                    <div class="url-item"><span>{t('url_display')}</span><code>{info.urls.display}</code></div>
                    <div class="url-item"><span>{t('url_stage')}</span><code>{info.urls.stage}</code></div>
                    <div class="url-item"><span>{t('url_obs')}</span><code>{info.urls.obs}</code></div>
                  </div>
                {/if}
                <img src="/api/qr.svg" alt={t('qr_code')} class="qr-small" />
              </div>
            </div>

            <NetworkAccessSettings {lang} />

          {:else if activeTab === 'integrations'}
            <ObsSettings bind:enabled={draft.obs_text_files} saved={currentSettings?.obs_text_files ?? false} {info} {lang} />

            <IntegrationsSettings bind:this={integrationsRef} {lang} {info} />

            <h4 class="ow-sec">Planning Center</h4>
            <div class="ow-card ow-card-pad">
              {#if pcoStatus?.shared_with_openlp}
                <p class="ow-note" style="margin-bottom: 10px;">{t('pco_shared_openlp')}</p>
              {/if}
              {#if pcoStatus?.configured}
                <div class="pco-connected">
                  <span class="ow-banner ok" style="flex: 1;">{t('pco_connected')} (App ID: <code>{pcoStatus.app_id_hint}</code>)</span>
                  <button class="ow-btn danger" type="button" onclick={disconnectPco}>{t('pco_disconnect')}</button>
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
                    <button class="ow-btn primary" type="button" disabled={saving} onclick={savePcoCreds}>{t('connect')}</button>
                  </div>
                </div>
              {/if}
            </div>

          {:else if activeTab === 'outputs'}
            <OutputsSettings {themes} {info} {lang} />
          {:else if activeTab === 'backups'}
            <BackupSettings {lang} onManage={onOpenBackups} />
          {/if}
        </div>
      </div>

      <footer class="dlg-footer">
        <div class="dlg-status">
          {#if msg}
            <span class="dlg-msg">{msg}</span>
          {:else if !showDraftFooter}
            <span class="dlg-auto">{t('settings_auto_save_note')}</span>
          {:else if hasDraftChanges}
            <span class="dlg-dirty"><span class="dirty-dot"></span>{t('settings_unsaved')}</span>
          {/if}
        </div>
        <div class="dlg-btns">
          {#if showDraftFooter}
            <button class="ow-btn" type="button" onclick={onClose}>{t('cancel')}</button>
            <button class="ow-btn" type="button" disabled={saving} onclick={applyOnly}>{t('apply')}</button>
            <button class="ow-btn primary" type="button" disabled={saving} onclick={saveAndClose}>{t('ok')}</button>
          {:else}
            <button class="ow-btn primary" type="button" onclick={onClose}>{t('settings_close')}</button>
          {/if}
        </div>
      </footer>
    </div>
  </div>
{/if}

<style>
  .dlg-backdrop {
    position: fixed;
    inset: 0;
    background: rgba(0, 0, 0, 0.72);
    display: flex;
    align-items: center;
    justify-content: center;
    z-index: 80;
    padding: 16px;
  }

  .dlg-window {
    width: min(860px, 94vw);
    height: min(620px, 88vh);
    background: var(--panel);
    border: 1px solid var(--border);
    border-radius: var(--r-lg);
    display: flex;
    flex-direction: column;
    overflow: hidden;
    box-shadow: var(--shadow-overlay);
    color: var(--text);
  }

  .dlg-header {
    display: flex;
    justify-content: space-between;
    align-items: center;
    padding: 12px 16px 12px 18px;
    background: var(--surface-1);
    border-bottom: 1px solid rgba(255, 255, 255, 0.08);
    flex-shrink: 0;
  }

  .dlg-title {
    font-size: var(--text-lyric);
    font-weight: 600;
    letter-spacing: -0.01em;
    color: var(--text);
  }

  .dlg-close {
    width: 28px;
    height: 28px;
    display: inline-flex;
    align-items: center;
    justify-content: center;
    background: transparent;
    border: none;
    border-radius: var(--r-sm);
    color: var(--muted);
    padding: 0;
  }
  .dlg-close svg {
    width: 18px;
    height: 18px;
    fill: currentColor;
  }
  .dlg-close:hover {
    background: rgba(255, 255, 255, 0.08);
    color: var(--text);
  }

  .dlg-body {
    flex: 1;
    display: grid;
    grid-template-columns: 212px 1fr;
    min-height: 0;
  }

  .dlg-nav {
    background: var(--bg);
    border-right: 1px solid rgba(255, 255, 255, 0.08);
    padding: 10px 8px;
    display: flex;
    flex-direction: column;
    gap: 3px;
    overflow-y: auto;
  }

  .dlg-nav button {
    display: flex;
    align-items: center;
    gap: 10px;
    text-align: left;
    background: transparent;
    border: 1px solid transparent;
    border-radius: var(--r-sm);
    padding: 9px 11px;
    font-size: var(--text-sm);
    font-weight: 500;
    color: var(--muted);
    transition: background 100ms ease, color 100ms ease;
  }
  .dlg-nav button:hover {
    background: rgba(255, 255, 255, 0.05);
    color: var(--text);
  }
  .dlg-nav button.active {
    background: var(--accent-tint);
    border-color: var(--accent-line);
    color: var(--text);
    font-weight: 600;
  }
  .nav-ico {
    width: 17px;
    height: 17px;
    fill: currentColor;
    flex-shrink: 0;
    opacity: 0.82;
  }
  .dlg-nav button.active .nav-ico {
    color: var(--accent-2);
    opacity: 1;
  }

  .dlg-pane {
    padding: 18px 22px 24px;
    overflow-y: auto;
    display: flex;
    flex-direction: column;
    gap: 8px;
    background: var(--panel);
  }
  .dlg-pane > :global(*) {
    flex-shrink: 0;
  }

  /* Shared Settings Design System (inherited by sub-components inside .dlg-pane) */
  .dlg-pane :global(.ow-sec) {
    margin: 14px 0 2px;
    font-size: var(--text-xs);
    font-weight: 600;
    text-transform: uppercase;
    letter-spacing: 0.06em;
    color: var(--text-2);
  }
  .dlg-pane :global(.ow-sec:first-child) {
    margin-top: 0;
  }

  .dlg-pane :global(.ow-card) {
    background: var(--bg);
    border: 1px solid rgba(255, 255, 255, 0.09);
    border-radius: var(--r-md);
    overflow: hidden;
  }
  .dlg-pane :global(.ow-card-pad) {
    padding: 12px 14px;
  }

  .dlg-pane :global(.ow-row) {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 16px;
    padding: 10px 14px;
    border-bottom: 1px solid rgba(255, 255, 255, 0.06);
  }
  .dlg-pane :global(.ow-row.ow-stack) {
    flex-direction: column;
    align-items: stretch;
    gap: 10px;
  }
  .dlg-pane :global(.ow-row:last-child) {
    border-bottom: none;
  }
  .dlg-pane :global(.ow-row-click) {
    cursor: pointer;
  }
  .dlg-pane :global(.ow-row-click:hover) {
    background: rgba(255, 255, 255, 0.025);
  }
  .dlg-pane :global(.ow-selected) {
    background: var(--accent-tint);
  }

  .dlg-pane :global(.ow-row-text) {
    display: flex;
    flex-direction: column;
    gap: 2px;
    min-width: 0;
    flex: 1;
  }
  .dlg-pane :global(.ow-row-title) {
    font-size: var(--text-sm);
    color: var(--text);
    line-height: 1.35;
  }
  .dlg-pane :global(.ow-row-title code) {
    font-size: var(--text-xs);
    color: var(--accent-2);
    background: rgba(255, 255, 255, 0.06);
    padding: 1px 5px;
    border-radius: var(--r-xs);
  }
  .dlg-pane :global(.ow-row-hint) {
    font-size: var(--text-xs);
    color: var(--muted);
    line-height: 1.4;
  }

  .dlg-pane :global(.ow-note) {
    font-size: var(--text-xs);
    color: var(--muted);
    margin: 2px 2px 0;
    line-height: 1.45;
  }
  .dlg-pane :global(.ow-note a) {
    color: var(--accent-2);
    text-underline-offset: 2px;
  }
  .dlg-pane :global(.ow-note code) {
    color: var(--accent-2);
    word-break: break-all;
  }

  /* Accessible pill switch on native checkbox */
  .dlg-pane :global(.ow-switch) {
    appearance: none;
    -webkit-appearance: none;
    width: 36px;
    height: 20px;
    border-radius: 999px;
    background: var(--surface-3);
    border: 1px solid rgba(255, 255, 255, 0.14);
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
    width: 14px;
    height: 14px;
    border-radius: 50%;
    background: #e4e4e7;
    transition: transform 120ms ease, background 120ms ease;
  }
  .dlg-pane :global(.ow-switch:checked) {
    background: var(--accent);
    border-color: var(--accent);
  }
  .dlg-pane :global(.ow-switch:checked::after) {
    transform: translateX(16px);
    background: #fff;
  }
  .dlg-pane :global(.ow-switch:focus-visible) {
    outline: 2px solid var(--accent-2);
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
    width: 17px;
    height: 17px;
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
    outline: 2px solid var(--accent-2);
    outline-offset: 2px;
  }

  .dlg-pane :global(.ow-input) {
    width: 100%;
    background: var(--bg);
    border: 1px solid var(--line-strong);
    border-radius: var(--r-sm);
    padding: 6px 9px;
    font-size: var(--text-sm);
    color: var(--text);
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
    max-width: 280px;
    flex-shrink: 0;
  }
  .dlg-pane :global(.ow-select-sm) {
    width: auto;
    min-width: 170px;
    max-width: 220px;
  }

  .dlg-pane :global(.ow-btn),
  .ow-btn {
    background: var(--panel-2);
    border: 1px solid var(--line-strong);
    border-radius: var(--r-sm);
    padding: 6px 12px;
    font-size: var(--text-sm);
    font-weight: 600;
    color: var(--text);
    white-space: nowrap;
    transition: background 100ms ease, border-color 100ms ease;
  }
  .dlg-pane :global(.ow-btn:hover:not(:disabled)),
  .ow-btn:hover:not(:disabled) {
    background: var(--surface-3);
    border-color: var(--text-3);
  }
  .dlg-pane :global(.ow-btn:disabled),
  .ow-btn:disabled {
    opacity: 0.45;
    cursor: not-allowed;
  }
  .dlg-pane :global(.ow-btn.primary),
  .ow-btn.primary {
    background: var(--accent);
    border-color: var(--accent);
    color: var(--on-accent);
  }
  .dlg-pane :global(.ow-btn.primary:hover:not(:disabled)),
  .ow-btn.primary:hover:not(:disabled) {
    background: var(--accent-hover);
    border-color: var(--accent);
  }
  .dlg-pane :global(.ow-btn.danger) {
    color: #fca5a5;
    border-color: var(--live-line);
    background: var(--live-tint);
  }
  .dlg-pane :global(.ow-btn.danger:hover:not(:disabled)) {
    background: var(--live-tint);
    border-color: var(--live-line);
  }

  .dlg-pane :global(.ow-banner) {
    margin: 0;
    padding: 9px 12px;
    border-radius: var(--r-md);
    font-size: var(--text-sm);
    line-height: 1.4;
  }
  .dlg-pane :global(.ow-banner.warn) {
    background: var(--warn-tint);
    border: 1px solid var(--warn-line);
    color: #fcd34d;
  }
  .dlg-pane :global(.ow-banner.ok) {
    background: var(--ok-tint);
    border: 1px solid var(--ok-line);
    color: #6ee7b7;
  }
  .dlg-pane :global(.ow-banner.err) {
    background: var(--live-tint);
    border: 1px solid var(--live-line);
    color: #fca5a5;
  }

  .dlg-pane :global(.ow-kv) {
    display: grid;
    grid-template-columns: 118px minmax(0, 1fr) auto;
    gap: 8px 10px;
    align-items: center;
    font-size: var(--text-sm);
  }
  .dlg-pane :global(.ow-kv-label) {
    color: var(--muted);
  }
  .dlg-pane :global(.ow-kv-val) {
    color: var(--text);
    min-width: 0;
  }
  .dlg-pane :global(.ow-kv-code) {
    color: var(--accent-2);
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
    gap: 8px;
    align-items: center;
  }

  .dlg-pane :global(.ow-details) {
    font-size: var(--text-xs);
    color: var(--muted);
    margin-top: 2px;
  }
  .dlg-pane :global(.ow-details summary) {
    cursor: pointer;
    user-select: none;
    color: var(--text-2);
  }
  .dlg-pane :global(.ow-details code) {
    display: block;
    margin-top: 4px;
    padding: 6px 8px;
    background: var(--bg);
    border: 1px solid rgba(255, 255, 255, 0.08);
    border-radius: var(--r-sm);
    color: var(--accent-2);
    word-break: break-all;
    user-select: all;
  }

  /* Local helpers inside SettingsDialog */
  .panel-grid {
    display: grid;
    grid-template-columns: repeat(2, minmax(0, 1fr));
    gap: 8px 16px;
    padding: 12px 14px;
  }
  .panel-toggle {
    display: flex;
    align-items: center;
    gap: 10px;
    font-size: var(--text-sm);
    color: var(--text);
    cursor: pointer;
  }

  .row-right {
    display: flex;
    align-items: center;
    gap: 10px;
    flex-shrink: 0;
  }

  .ow-color {
    width: 32px;
    height: 24px;
    padding: 1px;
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
    color: var(--muted);
    margin-bottom: 6px;
  }

  .tags-table {
    display: grid;
    grid-template-columns: repeat(2, 1fr);
    gap: 5px 10px;
    font-size: var(--text-xs);
  }
  .tag-row {
    display: flex;
    align-items: center;
    gap: 8px;
    padding: 4px 8px;
    background: var(--surface-1);
    border: 1px solid rgba(255, 255, 255, 0.05);
    border-radius: var(--r-sm);
  }
  .tag-row.custom {
    grid-column: 1 / -1;
  }
  .tag-row code {
    color: var(--accent-2);
  }
  .tag-row code.small {
    font-size: var(--text-xs);
    color: var(--muted);
    margin-left: auto;
  }

  .tag-form {
    display: grid;
    grid-template-columns: 1fr 1fr;
    gap: 6px;
    margin-top: 6px;
  }

  .remote-split {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 16px;
  }
  .url-list {
    display: flex;
    flex-direction: column;
    gap: 7px;
    font-size: var(--text-sm);
    min-width: 0;
    flex: 1;
  }
  .url-item {
    display: grid;
    grid-template-columns: 112px minmax(0, 1fr);
    gap: 8px;
    align-items: baseline;
  }
  .url-item span {
    color: var(--muted);
  }
  .url-item code {
    color: var(--accent-2);
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
    user-select: all;
  }
  .qr-small {
    width: 116px;
    height: 116px;
    background: #fff;
    padding: 5px;
    border-radius: var(--r-md);
    flex-shrink: 0;
  }

  .pco-connected {
    display: flex;
    align-items: center;
    gap: 10px;
  }

  .col-fields {
    display: flex;
    flex-direction: column;
    gap: 8px;
    max-width: 380px;
  }

  .dlg-footer {
    display: flex;
    justify-content: space-between;
    align-items: center;
    padding: 10px 16px;
    background: var(--surface-1);
    border-top: 1px solid rgba(255, 255, 255, 0.08);
    flex-shrink: 0;
  }

  .dlg-status {
    display: flex;
    align-items: center;
    min-width: 0;
  }
  .dlg-msg {
    font-size: var(--text-sm);
    color: var(--accent-2);
  }
  .dlg-auto {
    font-size: var(--text-xs);
    color: var(--muted);
  }
  .dlg-dirty {
    display: inline-flex;
    align-items: center;
    gap: 6px;
    font-size: var(--text-xs);
    color: #fcd34d;
  }
  .dirty-dot {
    width: 7px;
    height: 7px;
    border-radius: 50%;
    background: var(--preview);
  }

  .dlg-btns {
    display: flex;
    gap: 8px;
  }

  .ow-num {
    width: 86px;
    text-align: right;
  }
  .ow-disabled {
    opacity: 0.45;
  }
  .screen-actions {
    display: flex;
    flex-wrap: wrap;
    gap: 8px;
  }
  .geo-grid {
    display: grid;
    grid-template-columns: repeat(4, minmax(0, 1fr));
    gap: 8px;
    width: 100%;
  }
  .geo-grid label {
    display: flex;
    flex-direction: column;
    gap: 4px;
    font-size: var(--text-xs);
    color: var(--muted);
  }
  .logo-thumb {
    width: 34px;
    height: 34px;
    object-fit: contain;
    background: var(--bg);
    border: 1px solid rgba(255, 255, 255, 0.14);
    border-radius: var(--r-sm);
    padding: 2px;
  }
</style>
