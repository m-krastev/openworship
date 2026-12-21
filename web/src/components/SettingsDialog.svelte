<script>
  import { untrack } from 'svelte';
  import { api } from '../lib/api.js';
  import { copySettings, settingsToSave } from '../lib/settingsDraft.js';
  import { BUILTIN_OPENLP_TAGS } from '../lib/formatTags.js';
  import { tr } from '../lib/i18n.js';
  import ObsSettings from './ObsSettings.svelte';
  import NetworkAccessSettings from './NetworkAccessSettings.svelte';
  import BackupSettings from './BackupSettings.svelte';
  import AudioOutputSettings from './AudioOutputSettings.svelte';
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
    onOpenBackups = () => {}
  } = $props();

  const t = (k) => tr(lang, k);

  let activeTab = $state('general');
  let draft = $state(null);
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

  // The settings the draft was copied from (to tell the operator's edits from changes made
  // elsewhere meanwhile).
  let base = null;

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
      activeTab = initialTab || 'general';
      base = copySettings(currentSettings);
      draft = copySettings(currentSettings);
      msg = '';
    });
  });

  async function save() {
    const res = await api.saveSettings(settingsToSave(base, $state.snapshot(draft), currentSettings));
    // Continue from what was saved (the tab and the dialog stay as they are).
    if (res?.settings) {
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
  <!-- svelte-ignore a11y_click_events_have_key_events a11y_no_static_element_interactions -->
  <!-- Clicking outside doesn't close: unsaved settings would be lost. Use Cancel / ×. -->
  <div class="dlg-backdrop">
    <div class="dlg-window" role="dialog" aria-modal="true">
      <header class="dlg-header">
        <strong>{t('configure_title')}</strong>
        <button class="dlg-close" onclick={onClose}>×</button>
      </header>

      <div class="dlg-body">
        <nav class="dlg-nav">
          <button class:active={activeTab === 'general'} onclick={() => (activeTab = 'general')}>{t('settings_tab_general')}</button>
          <button class:active={activeTab === 'themes'} onclick={() => (activeTab = 'themes')}>{t('themes')}</button>
          <button class:active={activeTab === 'songs'} onclick={() => (activeTab = 'songs')}>{t('songs')}</button>
          <button class:active={activeTab === 'bibles'} onclick={() => (activeTab = 'bibles')}>{t('bibles')}</button>
          <button class:active={activeTab === 'images'} onclick={() => (activeTab = 'images')}>{t('settings_tab_images')}</button>
          <button class:active={activeTab === 'tags'} onclick={() => (activeTab = 'tags')}>{t('settings_tab_tags')}</button>
          <button class:active={activeTab === 'pco'} onclick={() => (activeTab = 'pco')}>Planning Center</button>
          <button class:active={activeTab === 'remote'} onclick={() => (activeTab = 'remote')}>{t('settings_tab_remote')}</button>
          <button class:active={activeTab === 'obs'} onclick={() => (activeTab = 'obs')}>{t('settings_tab_obs')}</button>
          <!-- Network access (components/NetworkAccessSettings.svelte) -->
          <button class:active={activeTab === 'network'} onclick={() => (activeTab = 'network')}>{t('settings_tab_network')}</button>
          <button class:active={activeTab === 'backups'} onclick={() => (activeTab = 'backups')}>{t('settings_tab_backups')}</button>
        </nav>

        <div class="dlg-pane">
          {#if activeTab === 'general'}
            <h4>{t('language')}</h4>
            <select class="dlg-input" style="max-width: 240px;" bind:value={draft.language}>
              <option value="en">English</option>
              <option value="bg">Български (Bulgarian)</option>
            </select>

            <h4>{t('settings_display_text')}</h4>
            <label class="field-check">
              <input type="checkbox" bind:checked={draft.all_caps} />
              <span>{t('settings_all_caps')}</span>
            </label>
            <label class="field-check">
              <input type="checkbox" bind:checked={draft.slide_transitions} />
              <span>{t('settings_fade')}</span>
            </label>
            <label class="field-check">
              <input type="checkbox" bind:checked={draft.balance_lines} />
              <span>{t('settings_balance_lines')}</span>
            </label>
            <p class="dlg-hint" style="margin-top: 4px;">{t('settings_balance_lines_hint')}</p>

            <h4>{t('settings_projector')}</h4>
            <label class="field-check">
              <input type="checkbox" bind:checked={draft.open_on_start} />
              <span>{t('settings_open_on_start')}</span>
            </label>
            <p class="dlg-hint" style="margin-top: 4px;">
              {draft.display_screen
                ? t('settings_projector_saved').replace('{screen}', draft.display_screen.label || `${t('screen')} ${draft.display_screen.index + 1}`)
                : t('settings_projector_none')}
            </p>

            <label class="field-check">
              <input type="checkbox" bind:checked={draft.background_audio_paused} />
              <span>{t('settings_bg_audio_paused')}</span>
            </label>

            <h4>{t('settings_video_screen')}</h4>
            <select class="dlg-input" style="max-width: 240px;" bind:value={draft.video_screen}>
              <option value={0}>{t('screen_same_as_projector')}</option>
              {#each [1, 2, 3, 4] as n}
                <option value={n}>{t('screen_n').replace('{n}', String(n))}{n === 1 ? ` (${t('screen_main')})` : ''}</option>
              {/each}
            </select>
            <p class="dlg-hint" style="margin-top: 4px;">{t('settings_video_screen_hint')}</p>

            <AudioOutputSettings {lang} settings={currentSettings} missing={$snapshot ? ($snapshot.mpv?.audio_device_missing ?? null) : undefined} />

            <h4>{t('settings_visible_panels')}</h4>
            <label class="field-check">
              <input type="checkbox" bind:checked={draft.show_library} />
              <span>{t('settings_panel_library')}</span>
            </label>
            <label class="field-check">
              <input type="checkbox" bind:checked={draft.show_preview} />
              <span>{t('settings_panel_preview')}</span>
            </label>
            <label class="field-check">
              <input type="checkbox" bind:checked={draft.show_live} />
              <span>{t('settings_panel_live')}</span>
            </label>
            <label class="field-check">
              <input type="checkbox" bind:checked={draft.show_service} />
              <span>{t('view_service')}</span>
            </label>
            <label class="field-check">
              <input type="checkbox" bind:checked={draft.show_themes} />
              <span>{t('view_themes')}</span>
            </label>

          {:else if activeTab === 'themes'}
            <h4>{t('settings_theme_level')}</h4>
            <label class="field-radio">
              <input type="radio" name="theme_level" value="global" bind:group={draft.theme_level} />
              <span><strong>{t('theme_level_global')}</strong> — {t('theme_level_global_hint')}</span>
            </label>
            <label class="field-radio">
              <input type="radio" name="theme_level" value="song" bind:group={draft.theme_level} />
              <span><strong>{t('theme_level_song')}</strong> — {t('theme_level_song_hint')}</span>
            </label>

            <h4>{t('default_theme')}</h4>
            <select
              class="dlg-input"
              value={draft.default_theme || ''}
              onchange={(e) => (draft.default_theme = e.target.value || null)}
            >
              <option value="">{t('theme_none_builtin')}</option>
              {#each themes as t}
                <option value={t.name}>{t.name}</option>
              {/each}
            </select>

          {:else if activeTab === 'songs'}
            <h4>{t('settings_songs_usage')}</h4>
            <label class="field-check">
              <input type="checkbox" bind:checked={draft.song_usage_tracking} />
              <span>{t('settings_usage_record')} <code>songusage.sqlite</code></span>
            </label>
            <label class="field-check">
              <input type="checkbox" bind:checked={draft.stage_show_chords} />
              <span>{t('settings_stage_chords')} (<code>[G]</code>, <code>[Em]</code>) {t('settings_on_stage_monitor')} (<code>/stage</code>)</span>
            </label>
            <label class="field-check">
              <input type="checkbox" bind:checked={draft.add_song_from_service} />
              <span>{t('settings_add_song_from_service')}</span>
            </label>

          {:else if activeTab === 'bibles'}
            <h4>{t('settings_default_bible')}</h4>
            <select
              class="dlg-input"
              value={draft.default_bible_id || ''}
              onchange={(e) => (draft.default_bible_id = e.target.value || null)}
            >
              <option value="">{t('bible_auto_default')}</option>
              {#each bibles as b}
                <option value={b.id}>{b.name} ({b.verse_count} {t('verse_many')})</option>
              {/each}
            </select>

            <h4>{t('settings_bible_theme')}</h4>
            <select
              class="dlg-input"
              value={draft.bible_theme || ''}
              onchange={(e) => (draft.bible_theme = e.target.value || null)}
            >
              <option value="">{t('use_default_theme')}</option>
              {#each themes as t}
                <option value={t.name}>{t.name}</option>
              {/each}
            </select>

            <h4>{t('settings_layout_style')}</h4>
            <label class="field-radio">
              <input type="radio" name="bible_layout" value="verse_per_slide" bind:group={draft.bible_layout_style} />
              <span><strong>{t('layout_verse_per_slide')}</strong> ({t('layout_verse_per_slide_hint')})</span>
            </label>
            <label class="field-radio">
              <input type="radio" name="bible_layout" value="verse_per_line" bind:group={draft.bible_layout_style} />
              <span><strong>{t('layout_verse_per_line')}</strong> ({t('layout_verse_per_line_hint')})</span>
            </label>
            <label class="field-radio">
              <input type="radio" name="bible_layout" value="continuous" bind:group={draft.bible_layout_style} />
              <span><strong>{t('layout_continuous')}</strong> ({t('layout_continuous_hint')})</span>
            </label>
            <p class="dlg-hint" style="margin-top: 4px;">
              {t('layout_overflow_hint')}
            </p>

            <label class="field-check" style="margin-top: 12px;">
              <input type="checkbox" bind:checked={draft.seamless_verse_stepping} />
              <span>{t('seamless_stepping')}</span>
            </label>

            <h4>{t('web_bible_title')}</h4>
            <select class="dlg-input" bind:value={draft.web_bible_mode}>
              <option value="keep">{t('web_bible_keep')}</option>
              <option value="refresh">{t('web_bible_refresh')}</option>
              <option value="off">{t('web_bible_off')}</option>
            </select>
            <p class="dlg-hint" style="margin-top: 4px;">{t('web_bible_hint')}</p>

          {:else if activeTab === 'images'}
            <!-- OpenLP Settings > Images > Image Background -->
            <h4>{t('image_bg_title')}</h4>
            <p class="hint">{t('image_bg_hint')}</p>
            <label class="field-radio">
              <input
                type="radio"
                name="image_bg_mode"
                checked={!draft.image_theme}
                onchange={() => (draft.image_theme = null)}
              />
              <span>{t('image_bg_color')}</span>
              <input
                type="color"
                value={draft.image_background_color || '#000000'}
                disabled={!!draft.image_theme}
                oninput={(e) => (draft.image_background_color = e.target.value)}
              />
            </label>
            <label class="field-radio">
              <input
                type="radio"
                name="image_bg_mode"
                checked={!!draft.image_theme}
                disabled={themes.length === 0}
                onchange={() => (draft.image_theme = draft.image_theme || themes[0]?.name || null)}
              />
              <span>{t('image_bg_theme')}</span>
            </label>
            <select
              class="dlg-input"
              style="max-width: 280px; margin-left: 26px;"
              disabled={!draft.image_theme}
              value={draft.image_theme || ''}
              onchange={(e) => (draft.image_theme = e.target.value || null)}
            >
              {#each themes as th}
                <option value={th.name}>{th.name}</option>
              {/each}
            </select>

          {:else if activeTab === 'tags'}
            <h4>{t('tags_builtin')}</h4>
            <div class="tags-table">
              {#each BUILTIN_OPENLP_TAGS as t}
                <div class="tag-row">
                  <code>{t.start_tag}…{t.end_tag}</code>
                  <span>{t.desc}</span>
                </div>
              {/each}
            </div>

            <h4>{t('tags_custom')}</h4>
            {#if (draft.custom_format_tags || []).length > 0}
              <div class="tags-table">
                {#each draft.custom_format_tags as t, idx}
                  <div class="tag-row custom">
                    <code>{t.start_tag}…{t.end_tag}</code>
                    <span>{t.desc}</span>
                    <code class="small">{t.start_html}</code>
                    <button class="btn-sm" onclick={() => removeCustomTag(idx)}>×</button>
                  </div>
                {/each}
              </div>
            {/if}

            <div class="tag-form">
              <input class="dlg-input" placeholder={t('tag_desc_ph')} bind:value={newTagDesc} />
              <input class="dlg-input" placeholder={t('tag_key_ph')} bind:value={newTagKey} />
              <input class="dlg-input" placeholder={t('tag_start_html')} bind:value={newTagStartHtml} />
              <input class="dlg-input" placeholder={t('tag_end_html')} bind:value={newTagEndHtml} />
              <button class="btn-sm primary" onclick={addCustomTag}>{t('add_tag')}</button>
            </div>

          {:else if activeTab === 'pco'}
            <h4>{t('pco_credentials')}</h4>
            {#if pcoStatus?.shared_with_openlp}
              <p class="hint">{t('pco_shared_openlp')}</p>
            {/if}
            {#if pcoStatus?.configured}
              <p class="hint">{t('pco_connected')} (App ID: <code>{pcoStatus.app_id_hint}</code>)</p>
              <button class="btn-sm" onclick={disconnectPco}>{t('pco_disconnect')}</button>
            {:else}
              <p class="hint">
                {t('pco_token_hint')}
                <a href="https://api.planningcenteronline.com/oauth/applications" target="_blank">api.planningcenteronline.com/oauth/applications</a>.
              </p>
              <div class="col-fields">
                <input class="dlg-input" placeholder={t('pco_application_id')} bind:value={pcoAppId} />
                <input class="dlg-input" type="password" placeholder={t('pco_secret')} bind:value={pcoSecret} />
                <button class="btn-sm primary" disabled={saving} onclick={savePcoCreds}>{t('connect')}</button>
              </div>
            {/if}

          {:else if activeTab === 'remote'}
            <h4>{t('remote_urls')}</h4>
            {#if info?.urls}
              <div class="url-list">
                <div><span>{t('url_control')}:</span> <code>{info.urls.control}</code></div>
                <div><span>{t('url_display')}:</span> <code>{info.urls.display}</code></div>
                <div><span>{t('url_stage')}:</span> <code>{info.urls.stage}</code></div>
                <div><span>{t('url_obs')}:</span> <code>{info.urls.obs}</code></div>
              </div>
            {/if}
            <img src="/api/qr.svg" alt={t('qr_code')} class="qr-small" />
          {:else if activeTab === 'obs'}
            <ObsSettings bind:enabled={draft.obs_text_files} saved={currentSettings?.obs_text_files ?? false} {info} {lang} />
          {:else if activeTab === 'network'}
            <NetworkAccessSettings {lang} />
          {:else if activeTab === 'backups'}
            <BackupSettings {lang} onManage={onOpenBackups} />
          {/if}
        </div>
      </div>

      <footer class="dlg-footer">
        <span class="dlg-msg">{msg}</span>
        <div class="dlg-btns">
          <button class="btn-sm" onclick={onClose}>{t('cancel')}</button>
          <button class="btn-sm" disabled={saving} onclick={applyOnly}>{t('apply')}</button>
          <button class="btn-sm primary" disabled={saving} onclick={saveAndClose}>{t('ok')}</button>
        </div>
      </footer>
    </div>
  </div>
{/if}

<style>
  .dlg-backdrop {
    position: fixed;
    inset: 0;
    background: rgba(0, 0, 0, 0.68);
    display: flex;
    align-items: center;
    justify-content: center;
    z-index: 80;
    padding: 16px;
  }

  .dlg-window {
    width: min(780px, 100%);
    height: min(560px, 90vh);
    background: #141923;
    border: 1px solid #2b364d;
    border-radius: 8px;
    display: flex;
    flex-direction: column;
    overflow: hidden;
    box-shadow: 0 20px 60px rgba(0, 0, 0, 0.6);
  }

  .dlg-header {
    display: flex;
    justify-content: space-between;
    align-items: center;
    padding: 10px 14px;
    background: #1b2230;
    border-bottom: 1px solid #2b364d;
    font-size: 0.92rem;
  }

  .dlg-close {
    background: transparent;
    border: none;
    color: #94a3b8;
    font-size: 1.2rem;
    padding: 0 6px;
  }
  .dlg-close:hover {
    color: #fff;
  }

  .dlg-body {
    flex: 1;
    display: grid;
    grid-template-columns: 185px 1fr;
    min-height: 0;
  }

  .dlg-nav {
    background: #10141d;
    border-right: 1px solid #263044;
    padding: 8px 6px;
    display: flex;
    flex-direction: column;
    gap: 2px;
  }

  .dlg-nav button {
    text-align: left;
    background: transparent;
    border: none;
    border-radius: 5px;
    padding: 8px 10px;
    font-size: 0.84rem;
    color: #94a3b8;
  }
  .dlg-nav button:hover {
    background: #1a2130;
    color: #fff;
  }
  .dlg-nav button.active {
    background: #2563eb;
    color: #fff;
    font-weight: 600;
  }

  .dlg-pane {
    padding: 16px 20px;
    overflow-y: auto;
    display: flex;
    flex-direction: column;
    gap: 10px;
  }

  .dlg-pane h4 {
    margin: 8px 0 2px;
    font-size: 0.86rem;
    color: #cbd5e1;
    border-bottom: 1px solid #232c40;
    padding-bottom: 4px;
  }
  .dlg-pane h4:first-child {
    margin-top: 0;
  }

  .field-check,
  .field-radio {
    display: flex;
    align-items: center;
    gap: 8px;
    font-size: 0.85rem;
    color: #e2e8f0;
  }

  .dlg-input {
    width: 100%;
    background: #0b0e14;
    border: 1px solid #2b364d;
    border-radius: 5px;
    padding: 6px 8px;
    font-size: 0.84rem;
    color: #fff;
  }

  .tags-table {
    display: grid;
    grid-template-columns: repeat(2, 1fr);
    gap: 4px 12px;
    font-size: 0.8rem;
  }

  .tag-row {
    display: flex;
    align-items: center;
    gap: 8px;
    padding: 3px 6px;
    background: #0e121a;
    border-radius: 4px;
  }
  .tag-row.custom {
    grid-column: 1 / -1;
  }
  .tag-row code {
    color: #93c5fd;
  }
  .tag-row code.small {
    font-size: 0.72rem;
    color: #94a3b8;
    margin-left: auto;
  }

  .tag-form {
    display: grid;
    grid-template-columns: 1fr 1fr;
    gap: 6px;
    margin-top: 6px;
  }

  .col-fields {
    display: flex;
    flex-direction: column;
    gap: 8px;
    max-width: 380px;
  }

  .url-list {
    display: flex;
    flex-direction: column;
    gap: 6px;
    font-size: 0.83rem;
  }
  .url-list span {
    color: #94a3b8;
    display: inline-block;
    width: 120px;
  }
  .url-list code {
    color: #93c5fd;
  }

  .qr-small {
    width: 150px;
    height: 150px;
    background: #fff;
    padding: 5px;
    border-radius: 6px;
    margin-top: 8px;
  }

  .hint {
    font-size: 0.82rem;
    color: #94a3b8;
    margin: 0;
  }
  .hint a {
    color: #60a5fa;
  }

  .dlg-footer {
    display: flex;
    justify-content: space-between;
    align-items: center;
    padding: 10px 14px;
    background: #1b2230;
    border-top: 1px solid #2b364d;
  }

  .dlg-msg {
    font-size: 0.8rem;
    color: #93c5fd;
  }

  .dlg-btns {
    display: flex;
    gap: 6px;
  }

  .btn-sm {
    background: #232c40;
    border: 1px solid #334155;
    border-radius: 5px;
    padding: 5px 12px;
    font-size: 0.82rem;
    font-weight: 600;
    color: #e2e8f0;
  }
  .btn-sm:hover {
    background: #2d3852;
  }
  .btn-sm.primary {
    background: #2563eb;
    border-color: #2563eb;
    color: #fff;
  }
</style>
