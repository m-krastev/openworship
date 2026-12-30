<script>
  // Settings > Outputs: the projector (plain /display) and named outputs at /display/<id>
  // (src/outputs.rs), each with its own theme, shape, layers and background. Every change is
  // saved at once and open output pages follow it.
  import { tr } from '../lib/i18n.js';
  import { ask } from '../lib/ask.js';
  import { outputsApi } from '../lib/outputsApi.js';
  import { snapshot } from '../lib/ws.js';
  import { idFromName, MAIN, OUTPUT_PRESETS, outputPath, outputPreset, parseResolution } from '../lib/outputs.js';
  import Button from '../lib/ui/Button.svelte';

  let { themes = [], info = null, lang = 'en' } = $props();
  const t = (k) => tr(lang, k);

  let outputs = $state([]);
  let selected = $state(MAIN);
  let msg = $state('');
  let err = $state('');
  let copied = $state('');
  let adding = $state('');

  let current = $derived(outputs.find((o) => o.id === selected) ?? outputs[0] ?? null);
  let isMain = $derived(current?.id === MAIN);
  let lower = $derived(current?.mode === 'lower_third');
  let themeNames = $derived((themes || []).map((th) => th.name));

  // The address other devices use (this computer's network address), else this page's.
  let origin = $derived((info?.urls?.display || `${location.origin}/display`).replace(/\/display\/?$/, ''));
  const urlOf = (o) => `${origin}${outputPath(o.id)}`;

  // Loaded when opened, and again when another console changes the outputs.
  let version = $derived($snapshot?.outputs_version ?? 0);
  $effect(() => {
    void version;
    load();
  });

  async function load() {
    try {
      outputs = (await outputsApi.list()).outputs || [];
      err = '';
    } catch (e) {
      err = t('out_load_error').replace('{msg}', e.message);
    }
  }

  async function save(o) {
    msg = '';
    try {
      outputs = (await outputsApi.save(o)).outputs || outputs;
      err = '';
      msg = t('out_saved');
    } catch (e) {
      err = t('out_error').replace('{msg}', e.message);
      await load();
    }
  }

  /** Change fields of the current output and save it. */
  function change(fields) {
    if (!current) return;
    const next = { ...$state.snapshot(current), ...fields };
    outputs = outputs.map((o) => (o.id === next.id ? next : o));
    save(next);
  }
  const changeLt = (fields) => change({ lower_third: { ...current.lower_third, ...fields } });

  async function add(kind) {
    adding = '';
    if (!kind) return;
    const name = t(`out_name_${kind}`);
    const taken = outputs.map((o) => o.id);
    const o = { ...outputPreset(kind), id: idFromName(kind, taken), name };
    await save(o);
    selected = o.id;
  }

  async function remove() {
    if (!current || isMain) return;
    const { id, name } = current;
    if (!(await ask(t('out_delete_confirm').replace('{name}', name || id), t('ask_delete_output')))) return;
    try {
      outputs = (await outputsApi.remove(id)).outputs || [];
      selected = MAIN;
      err = '';
    } catch (e) {
      err = t('out_error').replace('{msg}', e.message);
    }
  }

  function openWindow(o) {
    const [w, h] = parseResolution(o.resolution) || [1280, 720];
    // As large as asked, but on this screen.
    const k = Math.min(1, (screen.availWidth * 0.9) / w, (screen.availHeight * 0.9) / h);
    window.open(outputPath(o.id), `ow-output-${o.id}`, `width=${Math.round(w * k)},height=${Math.round(h * k)},menubar=no,toolbar=no,location=no,status=no`);
  }

  // The other pages of this program: this is the one place that lists their addresses (the phone
  // remote's is with its QR code, under Network access).
  const PAGES = ['stage', 'chords', 'obs', 'control'];
  // OBS on this computer keeps working when the network gives the computer another address.
  let localObs = $derived(`http://127.0.0.1:${info?.port || location.port || 80}/obs`);

  async function copy(o, text = urlOf(o)) {
    try {
      await navigator.clipboard.writeText(text);
    } catch {
      const ta = document.createElement('textarea');
      ta.value = text;
      document.body.appendChild(ta);
      ta.select();
      document.execCommand('copy');
      ta.remove();
    }
    copied = o.id;
    setTimeout(() => copied === o.id && (copied = ''), 1500);
  }
</script>

<p class="ow-note out-intro">{t('out_hint')}</p>

<div class="ow-card out-list" role="listbox" aria-label={t('settings_tab_outputs')}>
  {#each outputs as o (o.id)}
    <!-- svelte-ignore a11y_click_events_have_key_events -->
    <div
      class="ow-row ow-row-click"
      class:ow-selected={o.id === current?.id}
      role="option"
      tabindex="0"
      aria-selected={o.id === current?.id}
      data-output={o.id}
      onclick={() => (selected = o.id)}
      onkeydown={(e) => (e.key === 'Enter' || e.key === ' ') && (selected = o.id)}
    >
      <span class="ow-row-text">
        <span class="ow-row-title">
          {o.id === MAIN ? o.name || t('out_projector') : o.name}
          {#if o.mode === 'lower_third'}<span class="out-tag">{t('out_mode_lower')}</span>{/if}
        </span>
        <code class="out-url">{urlOf(o)}</code>
      </span>
      <span class="out-actions">
        <Button variant="secondary" size="sm" onclick={(e) => { e.stopPropagation(); copy(o); }}>{copied === o.id ? t('out_copied') : t('out_copy')}</Button>
        <Button variant="secondary" size="sm" title={t('out_open_hint')} onclick={(e) => { e.stopPropagation(); openWindow(o); }}>{t('out_open')}</Button>
      </span>
    </div>
  {/each}
</div>
<div class="out-add">
  <select class="ow-input ow-select" bind:value={adding} onchange={() => add(adding)} aria-label={t('out_add')} data-add-output>
    <option value="">{t('out_add')}…</option>
    {#each OUTPUT_PRESETS as k (k)}
      <option value={k}>{t(`out_preset_${k}`)}</option>
    {/each}
  </select>
</div>

{#if current}
  {#key current.id}
    <h4 class="ow-sec">{isMain ? current.name || t('out_projector') : current.name}</h4>
    <div class="ow-card" data-output-form={current.id}>
      <div class="ow-row">
        <span class="ow-row-text"><span class="ow-row-title">{t('out_name')}</span></span>
        <input class="ow-input ow-select" value={current.name} placeholder={isMain ? t('out_projector') : ''} maxlength="60" onchange={(e) => change({ name: e.currentTarget.value })} />
      </div>
      {#if !isMain}
        <div class="ow-row">
          <span class="ow-row-text"><span class="ow-row-title">{t('out_mode')}</span></span>
          <select class="ow-input ow-select" value={current.mode} onchange={(e) => change({ mode: e.currentTarget.value, background: e.currentTarget.value === 'lower_third' && current.background === 'theme' ? 'transparent' : current.background })} data-field="mode">
            <option value="full">{t('out_mode_full')}</option>
            <option value="lower_third">{t('out_mode_lower')}</option>
          </select>
        </div>
      {/if}
      {#if !lower && !isMain}
        <div class="ow-row">
          <span class="ow-row-text"><span class="ow-row-title">{t('out_theme')}</span></span>
          <select class="ow-input ow-select" value={current.theme ?? ''} onchange={(e) => change({ theme: e.currentTarget.value || null })} data-field="theme">
            <option value="">{t('out_theme_same')}</option>
            {#if current.theme && !themeNames.includes(current.theme)}
              <option value={current.theme}>{t('out_theme_missing').replace('{name}', current.theme)}</option>
            {/if}
            {#each themeNames as name (name)}
              <option value={name}>{name}</option>
            {/each}
          </select>
        </div>
      {/if}
      {#if !isMain}
        <div class="ow-row">
          <span class="ow-row-text"><span class="ow-row-title">{t('out_bg')}</span></span>
          <span class="out-inline">
            <select class="ow-input ow-select" value={current.background} onchange={(e) => change({ background: e.currentTarget.value })} data-field="background">
              {#if !lower}<option value="theme">{t('out_bg_theme')}</option>{/if}
              <option value="transparent">{t('out_bg_transparent')}</option>
              <option value="color">{t('out_bg_color')}</option>
            </select>
            {#if current.background === 'color'}
              <input class="out-color" type="color" value={current.background_color} onchange={(e) => change({ background_color: e.currentTarget.value })} aria-label={t('out_bg_color')} />
            {/if}
          </span>
        </div>
      {/if}
      {#if isMain}
        <p class="ow-note out-main-note">{t('out_main_note')}</p>
      {:else}
      <div class="ow-row ow-stack">
        <span class="ow-row-text">
          <span class="ow-row-title">{t('out_layers')}</span>
          {#if !lower}<span class="ow-row-hint">{t('out_layers_hint')}</span>{/if}
        </span>
        <span class="out-layers">
          {#if !lower}
            <label><input type="checkbox" class="ow-switch" checked={current.slides} onchange={(e) => change({ slides: e.currentTarget.checked })} data-layer="slides" />{t('out_layer_slides')}</label>
          {/if}
          {#if !lower}
            <label><input type="checkbox" class="ow-switch" checked={current.footer} onchange={(e) => change({ footer: e.currentTarget.checked })} data-layer="footer" />{t('out_layer_footer')}</label>
            <label><input type="checkbox" class="ow-switch" checked={current.alerts} onchange={(e) => change({ alerts: e.currentTarget.checked })} data-layer="alerts" />{t('out_layer_alerts')}</label>
          {/if}
          <label><input type="checkbox" class="ow-switch" checked={current.overlays} onchange={(e) => change({ overlays: e.currentTarget.checked })} data-layer="overlays" />{t('out_layer_overlays')}</label>
        </span>
      </div>
      {/if}
      {#if lower}
        <div class="ow-row">
          <span class="ow-row-text"><span class="ow-row-title">{t('out_lt_pos')}</span></span>
          <span class="out-inline">
            <select class="ow-input ow-select-sm" value={current.lower_third.pos} onchange={(e) => changeLt({ pos: e.currentTarget.value })} aria-label={t('out_lt_pos')}>
              <option value="bottom">{t('out_lt_bottom')}</option>
              <option value="middle">{t('out_lt_middle')}</option>
              <option value="top">{t('out_lt_top')}</option>
            </select>
            <select class="ow-input ow-select-sm" value={current.lower_third.align} onchange={(e) => changeLt({ align: e.currentTarget.value })} aria-label={t('out_lt_align')}>
              <option value="center">{t('out_lt_center')}</option>
              <option value="left">{t('out_lt_left')}</option>
              <option value="right">{t('out_lt_right')}</option>
            </select>
          </span>
        </div>
        <div class="ow-row">
          <span class="ow-row-text"><span class="ow-row-title">{t('out_lt_size')}</span></span>
          <input class="ow-input ow-num" type="number" min="0" max="25" step="0.5" value={current.lower_third.size} onchange={(e) => changeLt({ size: Number(e.currentTarget.value) || 0 })} />
        </div>
        <div class="ow-row">
          <span class="ow-row-text"><span class="ow-row-title">{t('out_lt_lines')}</span></span>
          <input class="ow-input ow-num" type="number" min="0" max="12" value={current.lower_third.lines} onchange={(e) => changeLt({ lines: Math.round(Number(e.currentTarget.value) || 0) })} />
        </div>
        <label class="ow-row ow-row-click">
          <span class="ow-row-text"><span class="ow-row-title">{t('out_lt_box')}</span></span>
          <input type="checkbox" class="ow-switch" checked={current.lower_third.box} onchange={(e) => changeLt({ box: e.currentTarget.checked })} />
        </label>
        <label class="ow-row ow-row-click">
          <span class="ow-row-text"><span class="ow-row-title">{t('out_lt_ref')}</span></span>
          <input type="checkbox" class="ow-switch" checked={current.lower_third.ref} onchange={(e) => changeLt({ ref: e.currentTarget.checked })} />
        </label>
      {:else}
        <div class="ow-row">
          <span class="ow-row-text"><span class="ow-row-title">{t('out_aspect')}</span></span>
          <select class="ow-input ow-select" value={current.aspect} onchange={(e) => change({ aspect: e.currentTarget.value })} data-field="aspect">
            <option value="auto">{t('out_aspect_auto')}</option>
            <option value="16:9">16:9</option>
            <option value="16:10">16:10</option>
            <option value="4:3">4:3</option>
          </select>
        </div>
      {/if}
      <div class="ow-row">
        <span class="ow-row-text">
          <span class="ow-row-title">{t('out_resolution')}</span>
          <span class="ow-row-hint">{t('out_resolution_hint')}</span>
        </span>
        <input class="ow-input ow-select-sm" value={current.resolution} placeholder="1920x1080" onchange={(e) => change({ resolution: e.currentTarget.value })} />
      </div>
      {#if !isMain}
        <div class="ow-row">
          <span></span>
          <Button variant="danger" size="sm" class="danger" onclick={remove} data-delete-output>{t('out_delete')}</Button>
        </div>
      {/if}
    </div>
  {/key}
{/if}
<h4 class="ow-sec">{t('out_pages')}</h4>
<div class="ow-card">
  {#each PAGES as p (p)}
    <div class="ow-row" data-page={p}>
      <span class="ow-row-text">
        <span class="ow-row-title">{t(`out_page_${p}`)}</span>
        <span class="ow-row-hint">{t(`out_page_${p}_hint`)}</span>
        <code class="out-url">{origin}/{p}</code>
      </span>
      <span class="out-actions">
        <Button variant="secondary" size="sm" onclick={() => copy({ id: `/${p}` }, `${origin}/${p}`)}>{copied === `/${p}` ? t('out_copied') : t('out_copy')}</Button>
        <Button variant="secondary" size="sm" onclick={() => window.open(`/${p}`, '_blank')}>{t('out_open')}</Button>
      </span>
    </div>
    {#if p === 'obs'}
      <details class="out-obs">
        <summary>{t('out_obs_more')}</summary>
        <div class="out-obs-local">
          <span>{t('obs_url_this_pc')}</span>
          <code class="out-url">{localObs}</code>
          <Button variant="secondary" size="xs" onclick={() => copy({ id: 'local-obs' }, localObs)}>{copied === 'local-obs' ? t('out_copied') : t('out_copy')}</Button>
        </div>
        <p class="ow-note">{t('obs_options_hint')}</p>
        <div class="out-obs-opts">
          <code>box=1</code><span>{t('obs_opt_box')}</span>
          <code>pos=top</code><span>{t('obs_opt_pos')} <code>pos=middle</code></span>
          <code>align=left</code><span>{t('obs_opt_align')} <code>align=right</code></span>
          <code>size=6</code><span>{t('obs_opt_size')}</span>
          <code>ref=0</code><span>{t('obs_opt_ref')}</span>
          <code>lines=2</code><span>{t('obs_opt_lines')}</span>
        </div>
        <p class="ow-note">{t('obs_css_hint')}</p>
      </details>
    {/if}
  {/each}
</div>

{#if err}<p class="ow-note out-err" role="alert">{err}</p>{:else if msg}<p class="ow-note" role="status">{msg}</p>{/if}

<style>
  .out-intro {
    margin: 0 var(--sp-1) var(--sp-2);
  }
  .out-url {
    font-size: var(--text-xs);
    color: var(--accent-hover);
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .out-obs {
    padding: 0 var(--sp-4) var(--sp-3);
    font-size: var(--text-xs);
    color: var(--text-2);
  }
  .out-obs summary {
    cursor: pointer;
  }
  .out-obs-local {
    display: flex;
    align-items: center;
    gap: var(--sp-2);
    margin: var(--sp-2) 0;
  }
  .out-obs-opts {
    margin: var(--sp-2) 0;
    display: grid;
    grid-template-columns: auto 1fr;
    gap: var(--sp-1) var(--sp-3);
  }
  .out-obs-opts code {
    color: var(--accent-hover);
  }
  .out-tag {
    margin-left: var(--sp-2);
    font-size: var(--text-xs);
    color: var(--text-2);
    border: 1px solid var(--line-strong);
    border-radius: var(--r-sm);
    padding: 0 var(--sp-1);
  }
  .out-actions,
  .out-inline {
    display: inline-flex;
    align-items: center;
    gap: var(--sp-2);
    flex-shrink: 0;
  }
  .out-add {
    margin: var(--sp-2) 0 var(--sp-1);
  }
  .out-layers {
    display: flex;
    flex-wrap: wrap;
    gap: var(--sp-2) var(--sp-4);
  }
  .out-layers label {
    display: inline-flex;
    align-items: center;
    gap: var(--sp-2);
    font-size: var(--text-md);
    cursor: pointer;
  }
  .out-color {
    width: 36px;
    height: 24px;
    padding: 0;
    border: 1px solid var(--line-strong);
    border-radius: var(--r-sm);
    background: transparent;
  }
  .out-main-note {
    margin: 0;
    padding: var(--sp-2) var(--sp-4);
    border-bottom: 1px solid var(--line);
  }
  .out-err {
    color: var(--live-text);
  }
</style>
