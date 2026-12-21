<script>
  // Settings → General: the audio output mpv plays videos and song audio through. Saved right
  // away and only from the computer running OpenWorship (the server refuses it from anywhere
  // else, like the OBS and backup folders); other consoles see what was chosen. A chosen output
  // that is unplugged falls back to the system default, and this says so.
  import { AUTO_DEVICE, deviceOptions, isThisComputer, mediaApi, missingDeviceText } from '../lib/media.js';
  import { tr } from '../lib/i18n.js';

  let {
    lang = 'en',
    settings = null,
    /** The chosen output mpv couldn't find (the state snapshot's mpv.audio_device_missing):
        null when it is there, undefined when there is no snapshot yet. */
    missing = undefined
  } = $props();
  const t = (k) => tr(lang, k);

  const isLocal = isThisComputer(location.hostname);
  let info = $state(null);
  let loading = $state(false);
  let saving = $state(false);
  let err = $state('');

  async function load() {
    if (!isLocal) return;
    loading = true;
    err = '';
    try {
      info = await mediaApi.audioDevices();
    } catch (e) {
      err = e.message;
    }
    loading = false;
  }
  // Listing the outputs starts mpv in the background, so it happens only when the operator
  // asks to change the output, not every time Settings opens (the X200s pays for each start).
  let listing = $state(false);
  function startChanging() {
    listing = true;
    load();
  }

  let selected = $derived(info?.selected ?? settings?.audio_device ?? AUTO_DEVICE);
  let selectedDescription = $derived(info?.selected_description ?? settings?.audio_device_description ?? '');
  let options = $derived(deviceOptions(info?.devices ?? null, selected, selectedDescription, t));
  // The live state wins over what was read when the outputs were listed.
  let missingName = $derived(missing !== undefined ? missing : (info?.missing ?? null));
  let chosenLabel = $derived(options.find((o) => o.value === selected)?.label ?? selected);

  async function choose(e) {
    const el = e.currentTarget;
    const name = el.value;
    if (name === selected) return;
    const opt = options.find((o) => o.value === name);
    saving = true;
    err = '';
    try {
      const res = await mediaApi.setAudioDevice(name, opt?.description ?? '');
      info = { ...res, devices: info?.devices ?? null };
    } catch (e2) {
      err = e2.message;
      el.value = selected; // still the saved choice
    }
    saving = false;
  }
</script>

<h4>{t('settings_audio_output')}</h4>
{#if isLocal}
  {#if info && !info.available}
    <p class="hint">{t('audio_device_no_mpv')}</p>
  {:else}
    {#if listing}
      <div class="ao-row">
        <select class="ao-select" disabled={loading || saving} onchange={choose}>
          {#each options as o (o.value)}
            <option value={o.value} selected={o.value === selected}>{o.label}</option>
          {/each}
        </select>
        <button class="btn-sm" disabled={loading || saving} onclick={load}>{t('audio_device_refresh')}</button>
      </div>
    {:else}
      <div class="ao-row">
        <span class="ao-current">{chosenLabel}</span>
        <button class="btn-sm" onclick={startChanging}>{t('audio_device_change')}</button>
      </div>
    {/if}
    {#if loading}<p class="hint">{t('audio_device_loading')}</p>{/if}
  {/if}
{:else}
  <p class="hint">{t('audio_device_current').replace('{name}', chosenLabel)}</p>
  <p class="hint">{t('audio_device_local_only')}</p>
{/if}
{#if missingName}<p class="hint ao-error" data-audio-missing>{missingDeviceText(t, missingName)}</p>{/if}
{#if info?.error}<p class="hint ao-error">{info.error}</p>{/if}
{#if err}<p class="hint ao-error">{t('error_msg').replace('{msg}', err)}</p>{/if}
<p class="hint">{t('audio_device_hint')}</p>

<style>
  /* The settings dialog's look (its styles are scoped to its own markup). */
  h4 {
    margin: 8px 0 2px;
    font-size: 0.86rem;
    color: #cbd5e1;
    border-bottom: 1px solid #232c40;
    padding-bottom: 4px;
  }
  .hint {
    font-size: 0.82rem;
    color: #94a3b8;
    margin: 4px 0 0;
  }
  .ao-row {
    display: flex;
    gap: 8px;
    align-items: center;
  }
  .ao-select {
    flex: 1;
    max-width: 360px;
    min-width: 0;
    background: #0b0e14;
    border: 1px solid #2b364d;
    border-radius: 5px;
    padding: 6px 8px;
    font-size: 0.84rem;
    color: #fff;
  }
  .btn-sm {
    background: #232c40;
    border: 1px solid #334155;
    border-radius: 5px;
    padding: 5px 12px;
    font-size: 0.82rem;
    font-weight: 600;
    color: #e2e8f0;
    white-space: nowrap;
  }
  .btn-sm:hover:not(:disabled) {
    background: #2d3852;
  }
  .btn-sm:disabled {
    opacity: 0.55;
  }
  .ao-current {
    font-size: 0.86rem;
    color: #e2e8f0;
  }
  .ao-error {
    color: #fca5a5;
  }
</style>
