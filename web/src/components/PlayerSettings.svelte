<script>
  // Settings > General: how mpv plays videos and music. The first two are settings like the others,
  // saved by the dialog; mpv's own options are this computer's alone and are saved here.
  import { api } from '../lib/api.js';
  import { optionText } from '../lib/extraOptions.js';
  import { isLocalConsole } from '../lib/screens.js';
  import { useConsole } from '../lib/console/console.svelte.js';
  import ExtraOptions from './ExtraOptions.svelte';

  let { decoding = $bindable(), fadeSecs = $bindable(), info = null } = $props();
  const { t, server } = useConsole();

  const HWDEC = { auto: 'auto-safe', dxva2: 'dxva2-copy', software: 'no' };
  const choices = $derived(Object.keys(HWDEC).filter((d) => d !== 'dxva2' || info?.windows || decoding === d));

  let saved = null;
  let refused = null; // not tried again as long as it is the same
  let options = $state(null);
  let checking = $state(false);
  let problem = $state(null);
  if (isLocalConsole) api.mpvOptions().then((r) => (options = saved = r.options)).catch(() => {});

  /** The dialog calls this after every change and before it closes; false when they were refused. */
  export async function saveIfChanged() {
    const value = options;
    if (value === saved) problem = refused = null;
    else if (value === refused) return false;
    // One at a time: the dialog may ask again while mpv is still trying them.
    while (saving) await saving;
    if (value === saved) return !problem;
    saving = save(value).finally(() => (saving = null));
    return saving;
  }
  let saving = null;
  async function save(value) {
    checking = true;
    problem = null;
    try {
      await api.setMpvOptions(value);
      saved = value;
    } catch (e) {
      problem = optionText(t, e.message);
      refused = value;
    }
    checking = false;
    return !problem;
  }

  const failed = $derived(server.mpv?.options_failed ? { said: t('mpv_options_failed'), these: [] } : null);
</script>

<h4 class="ow-sec">{t('settings_player')}</h4>
<div class="ow-card" data-player>
  <label class="ow-row">
    <span class="ow-row-text">
      <span class="ow-row-title">{t('video_decoding')}</span>
      <span class="ow-row-hint">
        {t(info?.mpv_hwdec_env ? 'video_decoding_env' : 'video_decoding_hint')} (hwdec={info?.mpv_hwdec_env ?? HWDEC[decoding]})
      </span>
    </span>
    <select class="ow-input ow-select" style="max-width: 330px" disabled={!!info?.mpv_hwdec_env} bind:value={decoding}>
      {#each choices as d (d)}<option value={d}>{t(`video_decoding_${d}`)}</option>{/each}
    </select>
  </label>
  <label class="ow-row">
    <span class="ow-row-title">{t('fade_out_time')}</span>
    <input class="ow-input ow-num" type="number" min="0" max="10" bind:value={fadeSecs} />
  </label>
  {#if options != null}
    <ExtraOptions title={t('mpv_options')} hint={t(checking ? 'opt_checking' : 'mpv_options_hint')} bind:value={options} problem={problem ?? failed} />
  {/if}
</div>
