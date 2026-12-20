<script>
  import { api } from '../lib/api.js';
  import { BUILTIN_OPENLP_TAGS } from '../lib/formatTags.js';

  let {
    open = false,
    initialTab = 'general',
    currentSettings = null,
    themes = [],
    bibles = [],
    info = null,
    pcoStatus = null,
    onClose = () => {},
    onPcoUpdated = () => {}
  } = $props();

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

  $effect(() => {
    if (open && currentSettings) {
      activeTab = initialTab || 'general';
      draft = JSON.parse(JSON.stringify(currentSettings));
      msg = '';
    }
  });

  async function saveAndClose() {
    if (!draft) return;
    saving = true;
    try {
      await api.saveSettings(draft);
      onClose();
    } catch (e) {
      msg = `Грешка: ${e.message}`;
    } finally {
      saving = false;
    }
  }

  async function applyOnly() {
    if (!draft) return;
    saving = true;
    try {
      await api.saveSettings(draft);
      msg = 'Настройките са запазени.';
    } catch (e) {
      msg = `Грешка: ${e.message}`;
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
      msg = 'Planning Center е свързан успешно.';
    } catch (e) {
      msg = `PCO грешка: ${e.message}`;
    } finally {
      saving = false;
    }
  }

  async function disconnectPco() {
    const st = await api.pcoDisconnect();
    onPcoUpdated(st);
    msg = 'Връзката с Planning Center е прекъсната.';
  }
</script>

{#if open && draft}
  <!-- svelte-ignore a11y_click_events_have_key_events a11y_no_static_element_interactions -->
  <div class="dlg-backdrop" onclick={onClose}>
    <div class="dlg-window" onclick={(e) => e.stopPropagation()}>
      <header class="dlg-header">
        <strong>Configure OpenWorship</strong>
        <button class="dlg-close" onclick={onClose}>×</button>
      </header>

      <div class="dlg-body">
        <nav class="dlg-nav">
          <button class:active={activeTab === 'general'} onclick={() => (activeTab = 'general')}>General / Display</button>
          <button class:active={activeTab === 'themes'} onclick={() => (activeTab = 'themes')}>Themes</button>
          <button class:active={activeTab === 'songs'} onclick={() => (activeTab = 'songs')}>Songs</button>
          <button class:active={activeTab === 'bibles'} onclick={() => (activeTab = 'bibles')}>Bibles</button>
          <button class:active={activeTab === 'tags'} onclick={() => (activeTab = 'tags')}>Formatting Tags</button>
          <button class:active={activeTab === 'pco'} onclick={() => (activeTab = 'pco')}>Planning Center</button>
          <button class:active={activeTab === 'remote'} onclick={() => (activeTab = 'remote')}>Web Remote</button>
        </nav>

        <div class="dlg-pane">
          {#if activeTab === 'general'}
            <h4>Language</h4>
            <select class="dlg-input" style="max-width: 240px;" bind:value={draft.language}>
              <option value="en">English</option>
              <option value="bg">Български (Bulgarian)</option>
            </select>

            <h4>Display & Text Options</h4>
            <label class="field-check">
              <input type="checkbox" bind:checked={draft.all_caps} />
              <span>Display all lyrics and text in ALL CAPS</span>
            </label>
            <label class="field-check">
              <input type="checkbox" bind:checked={draft.slide_transitions} />
              <span>Enable fade transitions between slides</span>
            </label>
            <label class="field-check">
              <input type="checkbox" bind:checked={draft.show_bible_ref_header} />
              <span>Show Bible verse reference header above scripture text</span>
            </label>

            <h4>Visible Panels (View)</h4>
            <label class="field-check">
              <input type="checkbox" bind:checked={draft.show_library} />
              <span>Library Panel (Songs / Bibles / Custom / Media)</span>
            </label>
            <label class="field-check">
              <input type="checkbox" bind:checked={draft.show_preview} />
              <span>Preview Panel</span>
            </label>
            <label class="field-check">
              <input type="checkbox" bind:checked={draft.show_live} />
              <span>Live Panel</span>
            </label>
            <label class="field-check">
              <input type="checkbox" bind:checked={draft.show_service} />
              <span>Service Manager</span>
            </label>
            <label class="field-check">
              <input type="checkbox" bind:checked={draft.show_themes} />
              <span>Theme Manager</span>
            </label>

          {:else if activeTab === 'themes'}
            <h4>Theme Level (OpenLP Behavior)</h4>
            <label class="field-radio">
              <input type="radio" name="theme_level" value="global" bind:group={draft.theme_level} />
              <span><strong>Global level</strong> — Force Default Theme on all songs and slides</span>
            </label>
            <label class="field-radio">
              <input type="radio" name="theme_level" value="song" bind:group={draft.theme_level} />
              <span><strong>Song level</strong> — Use each song's own theme when set, otherwise Default Theme</span>
            </label>

            <h4>Default Theme</h4>
            <select
              class="dlg-input"
              value={draft.default_theme || ''}
              onchange={(e) => (draft.default_theme = e.target.value || null)}
            >
              <option value="">None (Built-in Dark Gradient)</option>
              {#each themes as t}
                <option value={t.name}>{t.name}</option>
              {/each}
            </select>

          {:else if activeTab === 'songs'}
            <h4>Songs & Usage Tracking</h4>
            <label class="field-check">
              <input type="checkbox" bind:checked={draft.song_usage_tracking} />
              <span>Automatically record live songs to <code>songusage.sqlite</code></span>
            </label>
            <label class="field-check">
              <input type="checkbox" bind:checked={draft.stage_show_chords} />
              <span>Display ChordPro chords (<code>[G]</code>, <code>[Em]</code>) on Stage Monitor (<code>/stage</code>)</span>
            </label>

          {:else if activeTab === 'bibles'}
            <h4>Default Bible Translation</h4>
            <select
              class="dlg-input"
              value={draft.default_bible_id || ''}
              onchange={(e) => (draft.default_bible_id = e.target.value || null)}
            >
              <option value="">Auto (РИ ББД first)</option>
              {#each bibles as b}
                <option value={b.id}>{b.name} ({b.verse_count} verses)</option>
              {/each}
            </select>

            <h4>Bible Theme (OpenLP)</h4>
            <select
              class="dlg-input"
              value={draft.bible_theme || ''}
              onchange={(e) => (draft.bible_theme = e.target.value || null)}
            >
              <option value="">Use Default Theme</option>
              {#each themes as t}
                <option value={t.name}>{t.name}</option>
              {/each}
            </select>

            <h4>Layout Style (OpenLP)</h4>
            <label class="field-radio">
              <input type="radio" name="bible_layout" value="verse_per_slide" bind:group={draft.bible_layout_style} />
              <span><strong>Verse per Slide</strong> (1 verse per slide, auto-splits long verses)</span>
            </label>
            <label class="field-radio">
              <input type="radio" name="bible_layout" value="verse_per_line" bind:group={draft.bible_layout_style} />
              <span><strong>Verse per Line</strong> (new line per verse with superscript verse number)</span>
            </label>
            <label class="field-radio">
              <input type="radio" name="bible_layout" value="continuous" bind:group={draft.bible_layout_style} />
              <span><strong>Continuous</strong> (inline flow across slides with superscript verse numbers)</span>
            </label>

            <label class="field" style="margin-top: 6px; max-width: 240px;">
              <span>Max characters per slide (auto-split)</span>
              <input class="dlg-input" type="number" min="80" max="600" bind:value={draft.bible_max_chars_per_slide} />
            </label>

            <label class="field-check" style="margin-top: 12px;">
              <input type="checkbox" bind:checked={draft.seamless_verse_stepping} />
              <span>Seamless verse stepping (pressing Next past last verse loads the next verse automatically)</span>
            </label>

          {:else if activeTab === 'tags'}
            <h4>OpenLP Built-in Formatting Tags</h4>
            <div class="tags-table">
              {#each BUILTIN_OPENLP_TAGS as t}
                <div class="tag-row">
                  <code>{t.start_tag}…{t.end_tag}</code>
                  <span>{t.desc}</span>
                </div>
              {/each}
            </div>

            <h4>Custom Formatting Tags</h4>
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
              <input class="dlg-input" placeholder="Description (e.g. Gold)" bind:value={newTagDesc} />
              <input class="dlg-input" placeholder="Tag (e.g. gold)" bind:value={newTagKey} />
              <input class="dlg-input" placeholder="Start HTML" bind:value={newTagStartHtml} />
              <input class="dlg-input" placeholder="End HTML" bind:value={newTagEndHtml} />
              <button class="btn-sm primary" onclick={addCustomTag}>Add Tag</button>
            </div>

          {:else if activeTab === 'pco'}
            <h4>Planning Center Services Credentials</h4>
            {#if pcoStatus?.configured}
              <p class="hint">Connected (App ID: <code>{pcoStatus.app_id_hint}</code>)</p>
              <button class="btn-sm" onclick={disconnectPco}>Disconnect Planning Center</button>
            {:else}
              <p class="hint">
                Create a Personal Access Token at
                <a href="https://api.planningcenteronline.com/oauth/applications" target="_blank">api.planningcenteronline.com/oauth/applications</a>.
              </p>
              <div class="col-fields">
                <input class="dlg-input" placeholder="Application ID" bind:value={pcoAppId} />
                <input class="dlg-input" type="password" placeholder="Secret" bind:value={pcoSecret} />
                <button class="btn-sm primary" disabled={saving} onclick={savePcoCreds}>Connect</button>
              </div>
            {/if}

          {:else if activeTab === 'remote'}
            <h4>Web Remote & Output URLs</h4>
            {#if info?.urls}
              <div class="url-list">
                <div><span>Control / Remote:</span> <code>{info.urls.control}</code></div>
                <div><span>Display:</span> <code>{info.urls.display}</code></div>
                <div><span>Stage:</span> <code>{info.urls.stage}</code></div>
                <div><span>OBS Lower-Third:</span> <code>{info.urls.obs}</code></div>
              </div>
            {/if}
            <img src="/api/qr.svg" alt="Web Remote QR" class="qr-small" />
          {/if}
        </div>
      </div>

      <footer class="dlg-footer">
        <span class="dlg-msg">{msg}</span>
        <div class="dlg-btns">
          <button class="btn-sm" onclick={onClose}>Cancel</button>
          <button class="btn-sm" disabled={saving} onclick={applyOnly}>Apply</button>
          <button class="btn-sm primary" disabled={saving} onclick={saveAndClose}>OK</button>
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
