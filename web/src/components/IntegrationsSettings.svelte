<script>
  // Settings > Integrations: Stream Deck / Companion (control API, OpenLP's remote API, keys),
  // OBS scene switching, MIDI and OSC triggers. The dialog calls saveIfChanged() after every
  // change: this lives in the app-data folder, not in the settings draft, and only the
  // computer running OpenWorship may change it (the server refuses it from anywhere else).
  import { onMount } from 'svelte';
  import { tr } from '../lib/i18n.js';
  import {
    integrationsApi,
    parseMidiLines,
    formatMidiLines,
    parseOscLines,
    formatOscLines,
    parseAddressList
  } from '../lib/integrations.js';
  import Button from '../lib/ui/Button.svelte';

  let { lang = 'en', info = null } = $props();
  const t = (k) => tr(lang, k);
  const fill = (k, vars) => Object.entries(vars).reduce((s, [a, b]) => s.replace(`{${a}}`, String(b)), t(k));

  const isLocal = ['127.0.0.1', 'localhost', '[::1]', '::1'].includes(location.hostname);

  let data = $state(null); // GET /api/integrations
  let cfg = $state(null); // the config being edited
  let obsPassword = $state('');
  let obsClear = $state(false);
  let midiText = $state('');
  let oscText = $state('');
  let allowText = $state('');
  let busy = $state(false);
  let msg = $state('');
  let msgBad = $state(false);
  let scenes = $state([]);
  let obsMsg = $state('');
  let obsBad = $state(false);
  let midiPorts = $state([]);
  let keyLabel = $state('');
  let newKey = $state('');
  let copied = $state(false);

  const SCENE_KINDS = ['song', 'bible', 'custom', 'video', 'image', 'presentation', 'web', 'blank'];

  let st = $derived(data?.status ?? {});
  let controlUrl = $derived((info?.urls?.control || location.origin).replace(/\/control$/, '') + '/api/control');
  let midiParsed = $derived(parseMidiLines(midiText));
  let oscParsed = $derived(parseOscLines(oscText));
  let lineErrors = $derived([
    ...(cfg?.midi.enabled ? midiParsed.errors.map((e) => ['MIDI', e]) : []),
    ...(cfg?.osc.enabled ? oscParsed.errors.map((e) => ['OSC', e]) : [])
  ]);

  function errorText(e) {
    const why =
      e.error === 'unknown'
        ? fill('int_map_unknown_action', { name: e.name })
        : e.error === 'arg'
          ? fill('int_map_needs_arg', { name: e.name })
          : t('int_map_bad');
    return fill('int_map_error', { line: e.line, msg: why });
  }

  // What a save would send, to know whether anything changed.
  let loaded = '';
  function editedJson() {
    return JSON.stringify([$state.snapshot(cfg), midiText, oscText, allowText, obsPassword, obsClear]);
  }

  /** Save when something here changed; false when it can't be saved (the reason is shown). One
      save at a time, and never `busy`: a press on a button may be what ended the typing. */
  let saveRun = null;
  /** A MIDI device plugged in meanwhile: list it, and connect to it (saving opens it anew). */
  async function lookForMidi() {
    await loadMidiPorts();
    await saveIfChanged(true);
  }
  export async function saveIfChanged(anyway = false) {
    if (saveRun) await saveRun;
    if (!cfg || !isLocal || (editedJson() === loaded && !anyway)) return true;
    if (lineErrors.length) return false;
    saveRun = save().finally(() => (saveRun = null));
    return saveRun;
  }

  function take(d) {
    data = d;
    cfg = structuredClone(d.config);
    midiText = formatMidiLines(cfg.midi.mappings);
    oscText = formatOscLines(cfg.osc.mappings);
    allowText = (cfg.osc.allow_from || []).join(', ');
    obsPassword = '';
    obsClear = false;
    loaded = editedJson();
  }

  onMount(async () => {
    try {
      take(await integrationsApi.get());
    } catch (e) {
      msg = e.message;
      msgBad = true;
    }
  });

  // (Only while MIDI is on: until then the system's MIDI isn't asked for anything.)
  $effect(() => {
    if (cfg?.midi.enabled && data?.features.midi) loadMidiPorts();
  });

  async function loadMidiPorts() {
    try {
      midiPorts = (await integrationsApi.midiPorts()).ports || [];
    } catch {
      midiPorts = [];
    }
  }

  async function save() {
    const sent = editedJson();
    try {
      const out = structuredClone($state.snapshot(cfg));
      delete out.obs.password_set;
      out.midi.mappings = midiParsed.mappings;
      out.osc.mappings = oscParsed.mappings;
      out.osc.allow_from = parseAddressList(allowText);
      out.openlp_api.port = Number(out.openlp_api.port) || 4316;
      out.obs.port = Number(out.obs.port) || 4455;
      out.osc.port = Number(out.osc.port) || 8000;
      const pw = obsClear ? '' : obsPassword ? obsPassword : undefined;
      const saved = await integrationsApi.save(out, pw);
      if (editedJson() === sent) take(saved);
      else data = saved; // something was typed meanwhile: it stays, and is saved with the next change
      msg = '';
      msgBad = false;
      return true;
    } catch (e) {
      msg = e.message;
      msgBad = true;
      return false;
    }
  }

  async function testObs() {
    obsMsg = '';
    busy = true;
    try {
      const pw = obsClear ? '' : obsPassword || undefined;
      const r = await integrationsApi.obsTest(cfg.obs.host, Number(cfg.obs.port) || 4455, pw);
      if (r.ok) {
        scenes = r.scenes || [];
        obsMsg = fill('int_obs_test_ok', { version: r.obs_websocket_version || '5', n: scenes.length });
        obsBad = false;
      } else {
        obsMsg = fill('int_obs_test_fail', { msg: r.error });
        obsBad = true;
      }
    } catch (e) {
      obsMsg = fill('int_obs_test_fail', { msg: e.message });
      obsBad = true;
    } finally {
      busy = false;
    }
  }

  async function makeKey() {
    busy = true;
    try {
      newKey = (await integrationsApi.makeKey(keyLabel)).key;
      keyLabel = '';
    } catch (e) {
      msg = e.message;
      msgBad = true;
    } finally {
      busy = false;
    }
  }

  async function copyKey() {
    try {
      await navigator.clipboard.writeText(newKey);
    } catch {
      const ta = document.createElement('textarea');
      ta.value = newKey;
      document.body.appendChild(ta);
      ta.select();
      document.execCommand('copy');
      ta.remove();
    }
    copied = true;
    setTimeout(() => (copied = false), 1500);
  }

  // The scenes to choose from: the tested list, plus whatever is saved (OBS may be off now).
  function sceneChoices(current) {
    const list = [...scenes];
    if (current && !list.includes(current)) list.unshift(current);
    return list;
  }
</script>

{#if cfg}
  {#if !isLocal}
    <div class="ow-card ow-card-pad"><p class="ow-note" style="margin: 0;">{t('int_local_only')}</p></div>
  {/if}

  <h4 class="ow-sec">{t('int_deck_title')}</h4>
  <div class="ow-card">
    <div class="ow-row ow-stack">
      <p class="ow-note" style="margin: 0;" data-api-url>{fill('int_deck_hint', { url: controlUrl })}</p>
    </div>
    <label class="ow-row ow-row-click">
      <span class="ow-row-text">
        <span class="ow-row-title">{t('int_openlp_api')}</span>
        {#if cfg.openlp_api.enabled}<span class="ow-row-hint">{t('int_openlp_api_hint')}</span>{/if}
        {#if st.openlp_api_listening}
          <span class="ow-row-hint ok">{fill('int_openlp_listening', { port: st.openlp_api_listening })}</span>
        {/if}
        {#if st.openlp_api_error}<span class="ow-row-hint bad">{st.openlp_api_error}</span>{/if}
      </span>
      <input class="ow-switch" type="checkbox" disabled={!isLocal} bind:checked={cfg.openlp_api.enabled} />
    </label>
    {#if cfg.openlp_api.enabled}
      <div class="ow-row">
        <span class="ow-row-text"><span class="ow-row-title">{t('int_port')}</span></span>
        <input class="ow-input" style="width: 7em; flex: none;" type="number" min="1024" max="65535" disabled={!isLocal} bind:value={cfg.openlp_api.port} />
      </div>
    {/if}
    {#if isLocal}
      <div class="ow-row ow-stack">
        <div class="ow-row-text">
          <span class="ow-row-title">{t('int_key_title')}</span>
          <span class="ow-row-hint">{t('int_key_hint')}</span>
        </div>
        <div class="ow-actions">
          <input class="ow-input" style="flex: 1; width: auto; min-width: 12em;" placeholder={t('int_key_label_ph')} aria-label={t('int_key_label')} bind:value={keyLabel} />
          <Button variant="secondary" size="sm" disabled={busy} onclick={makeKey}>{t('int_key_make')}</Button>
        </div>
        {#if newKey}
          <div class="ow-actions">
            <code class="key">{newKey}</code>
            <Button variant="secondary" size="sm" onclick={copyKey}>{copied ? t('obs_copied') : t('obs_copy')}</Button>
          </div>
          <p class="ow-note" style="margin: 0;">{t('int_key_shown_once')}</p>
        {/if}
      </div>
    {/if}
  </div>

  <h4 class="ow-sec">{t('int_obs_title')}</h4>
  <div class="ow-card">
    <label class="ow-row ow-row-click">
      <span class="ow-row-text">
        <span class="ow-row-title">{t('int_obs_enable')}</span>
        {#if cfg.obs.enabled}<span class="ow-row-hint">{t('int_obs_hint')}</span>{/if}
        {#if st.obs_scene}<span class="ow-row-hint ok">{fill('int_obs_current', { scene: st.obs_scene })}</span>{/if}
        {#if st.obs_error}<span class="ow-row-hint bad">{st.obs_error}</span>{/if}
      </span>
      <input class="ow-switch" type="checkbox" disabled={!isLocal} bind:checked={cfg.obs.enabled} />
    </label>
    {#if cfg.obs.enabled}
      <div class="ow-row ow-stack">
        <div class="grid">
          <span>{t('int_obs_host')}</span>
          <span class="ow-actions">
            <input class="ow-input" style="flex: 1; width: auto;" disabled={!isLocal} bind:value={cfg.obs.host} />
            <input class="ow-input" style="width: 7em; flex: none;" type="number" min="1" max="65535" aria-label={t('int_port')} disabled={!isLocal} bind:value={cfg.obs.port} />
          </span>
          <span>{t('int_obs_password')}</span>
          <span class="ow-actions">
            <input
              class="ow-input"
              type="password"
              autocomplete="off"
              disabled={!isLocal || obsClear}
              placeholder={cfg.obs.password_set ? t('int_obs_password_saved') : ''}
              bind:value={obsPassword}
            />
            {#if cfg.obs.password_set}
              <label class="inline"><input type="checkbox" disabled={!isLocal} bind:checked={obsClear} /> {t('int_obs_password_clear')}</label>
            {/if}
          </span>
        </div>
        {#if isLocal}
          <div class="ow-actions">
            <Button variant="secondary" size="sm" disabled={busy} onclick={testObs}>{t('int_obs_test')}</Button>
          </div>
        {/if}
        {#if obsMsg}<p class="ow-banner {obsBad ? 'err' : 'ok'}" style="margin: 0;">{obsMsg}</p>{/if}
        <div class="grid">
          {#each SCENE_KINDS as kind (kind)}
            <span>{t(`int_obs_scene_${kind}`)}</span>
            {#if scenes.length}
              <select class="ow-input ow-select" disabled={!isLocal} bind:value={cfg.obs.scenes[kind]}>
                <option value="">{t('int_obs_scene_none')}</option>
                {#each sceneChoices(cfg.obs.scenes[kind]) as s (s)}<option value={s}>{s}</option>{/each}
              </select>
            {:else}
              <input class="ow-input" disabled={!isLocal} placeholder={t('int_obs_scene_none')} bind:value={cfg.obs.scenes[kind]} />
            {/if}
          {/each}
        </div>
      </div>
    {/if}
  </div>

  <h4 class="ow-sec">{t('int_midi_title')}</h4>
  <div class="ow-card">
    <label class="ow-row ow-row-click">
      <span class="ow-row-text">
        <span class="ow-row-title">{t('int_midi_enable')}</span>
        {#if !data.features.midi}<span class="ow-row-hint">{fill('int_not_built', { feature: 'midi' })}</span>{/if}
        {#if st.midi_port}<span class="ow-row-hint ok">{fill('int_midi_listening', { port: st.midi_port })}</span>{/if}
        {#if st.midi_error && data.features.midi}<span class="ow-row-hint bad">{st.midi_error}</span>{/if}
      </span>
      <input class="ow-switch" type="checkbox" disabled={!isLocal || !data.features.midi} bind:checked={cfg.midi.enabled} />
    </label>
    {#if cfg.midi.enabled && data.features.midi}
      <div class="ow-row ow-stack">
        <div class="ow-actions">
          <span class="lbl">{t('int_midi_port')}</span>
          <select class="ow-input ow-select" disabled={!isLocal} bind:value={cfg.midi.port}>
            <option value="">{t('int_midi_port_any')}</option>
            {#each midiPorts.includes(cfg.midi.port) || !cfg.midi.port ? midiPorts : [cfg.midi.port, ...midiPorts] as p (p)}
              <option value={p}>{p}</option>
            {/each}
          </select>
          <Button variant="secondary" size="sm" onclick={lookForMidi}>{t('int_midi_refresh')}</Button>
        </div>
        <p class="ow-note" style="margin: 0;">{t('int_midi_map_hint')}</p>
        <textarea class="ow-input map" rows="6" spellcheck="false" disabled={!isLocal} bind:value={midiText}></textarea>
      </div>
    {/if}
  </div>

  <h4 class="ow-sec">{t('int_osc_title')}</h4>
  <div class="ow-card">
    <label class="ow-row ow-row-click">
      <span class="ow-row-text">
        <span class="ow-row-title">{t('int_osc_enable')}</span>
        {#if !data.features.osc}<span class="ow-row-hint">{fill('int_not_built', { feature: 'osc' })}</span>
        {:else if cfg.osc.enabled}<span class="ow-row-hint">{t('int_osc_hint')}</span>{/if}
        {#if st.osc_listening}<span class="ow-row-hint ok">{fill('int_osc_listening', { port: st.osc_listening })}</span>{/if}
        {#if st.osc_error && data.features.osc}<span class="ow-row-hint bad">{st.osc_error}</span>{/if}
      </span>
      <input class="ow-switch" type="checkbox" disabled={!isLocal || !data.features.osc} bind:checked={cfg.osc.enabled} />
    </label>
    {#if cfg.osc.enabled && data.features.osc}
      <div class="ow-row ow-stack">
        <div class="ow-actions">
          <span class="lbl">{t('int_port')}</span>
          <input class="ow-input" style="width: 7em; flex: none;" type="number" min="1024" max="65535" disabled={!isLocal} bind:value={cfg.osc.port} />
        </div>
        <span class="ow-row-title">{t('int_osc_allow')}</span>
        <input class="ow-input" disabled={!isLocal} placeholder="192.168.1.20" bind:value={allowText} />
        <p class="ow-note" style="margin: 0;">{t('int_osc_allow_hint')}</p>
        <p class="ow-note" style="margin: 0;">{t('int_osc_map_hint')}</p>
        <textarea class="ow-input map" rows="4" spellcheck="false" disabled={!isLocal} bind:value={oscText}></textarea>
      </div>
    {/if}
  </div>

  {#if cfg.midi.enabled || cfg.osc.enabled}
    <details class="ow-details">
      <summary>{t('int_actions')}</summary>
      <p class="ow-note"><code>{data.actions.join(' · ')}</code></p>
    </details>
  {/if}

  {#each lineErrors as [what, e] (`${what}${e.line}`)}
    <p class="ow-banner err">{what}: {errorText(e)}</p>
  {/each}

{/if}
{#if msg}
  <p class="ow-banner {msgBad ? 'err' : 'ok'}">{msg}</p>
{/if}

<style>
  .grid {
    display: grid;
    grid-template-columns: max-content 1fr;
    gap: var(--sp-2) var(--sp-3);
    align-items: center;
    width: 100%;
    font-size: var(--text-md);
  }
  .lbl {
    font-size: var(--text-md);
  }
  .map {
    width: 100%;
    font-family: ui-monospace, Consolas, monospace;
    font-size: var(--text-md);
  }
  .key {
    font-size: var(--text-xs);
    word-break: break-all;
    user-select: all;
  }
  .inline {
    display: inline-flex;
    gap: var(--sp-1);
    align-items: center;
    font-size: var(--text-md);
    white-space: nowrap;
  }
  .ok {
    color: var(--ok);
  }
  .bad {
    color: var(--live);
  }
</style>
