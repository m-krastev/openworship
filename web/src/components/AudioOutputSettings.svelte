<script>
  // Settings → General: the audio output mpv plays videos and song audio through. Saved right
  // away and only from the computer running OpenWorship (the server refuses it from anywhere
  // else, like the OBS and backup folders); other consoles see what was chosen. A chosen output
  // that is unplugged falls back to the system default, and this says so.
  import { AUTO_DEVICE, deviceOptions, isThisComputer, mediaApi, missingDeviceText } from '../lib/media.js';
  import { tr } from '../lib/i18n.js';
  import Button from '../lib/ui/Button.svelte';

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

<h4 class="ow-sec">{t('settings_audio_output')}</h4>
<div class="ow-card">
  <div class="ow-row">
    <div class="ow-row-text">
      <span class="ow-row-title">{chosenLabel}</span>
      <span class="ow-row-hint">
        {#if !isLocal}
          {t('audio_device_local_only')}
        {:else if info && !info.available}
          {t('audio_device_no_mpv')}
        {:else if loading}
          {t('audio_device_loading')}
        {:else}
          {t('audio_device_hint')}
        {/if}
      </span>
    </div>
    {#if isLocal && !(info && !info.available)}
      {#if listing}
        <div class="ao-controls">
          <select class="ow-input ao-select" disabled={loading || saving} onchange={choose}>
            {#each options as o (o.value)}
              <option value={o.value} selected={o.value === selected}>{o.label}</option>
            {/each}
          </select>
          <Button variant="secondary" size="sm" disabled={loading || saving} onclick={load}>{t('audio_device_refresh')}</Button>
        </div>
      {:else}
        <Button variant="secondary" size="sm" onclick={startChanging}>{t('audio_device_change')}</Button>
      {/if}
    {/if}
  </div>
</div>
{#if missingName}<p class="ow-banner err" data-audio-missing>{missingDeviceText(t, missingName)}</p>{/if}
{#if info?.error}<p class="ow-banner err">{info.error}</p>{/if}
{#if err}<p class="ow-banner err">{t('error_msg').replace('{msg}', err)}</p>{/if}

<style>
  .ao-controls {
    display: flex;
    gap: var(--sp-2);
    align-items: center;
    flex-shrink: 0;
  }
  .ao-select {
    width: 220px;
  }
</style>
