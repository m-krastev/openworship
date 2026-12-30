<script>
  // Settings > Integrations: yt-dlp, which downloads videos from YouTube for the Media tab. It is
  // got only with the button here, and only on the computer running OpenWorship.
  import { api } from '../lib/api.js';
  import { isLocalConsole } from '../lib/screens.js';
  import { optionText } from '../lib/extraOptions.js';
  import { BROWSERS, FORMATS, RATES, errorText, qualities } from '../lib/youtube.js';
  import { useConsole } from '../lib/console/console.svelte.js';
  import Button from '../lib/ui/Button.svelte';
  import ExtraOptions from './ExtraOptions.svelte';
  import YouTubeProgress from './console/YouTubeProgress.svelte';

  const { t, youtube } = useConsole();
  let program = $state(null); // { found: { path, version, old, runtime } | null, megabytes, settings }
  let saved = null; // { format, lines, rate, cookies, ipv4, proxy, options }
  let draft = $state(null);
  let problem = $state(null); // { said, these: the options that can be used }
  let proxyProblem = $state('');

  // When the dialog opens, and again when something has ended.
  $effect(() => {
    if (!isLocalConsole || youtube.running) return;
    api
      .youtubeProgram()
      .then((p) => {
        program = p;
        saved ??= p.settings;
        draft ??= { ...saved };
      })
      .catch(() => {});
  });

  /** The dialog calls this after every change and before it closes; false when something was refused. */
  export async function saveIfChanged() {
    // One after the other: of two changes the last one stays.
    while (saving) await saving;
    saving = save().finally(() => (saving = null));
    return saving;
  }
  let saving = null;
  async function save() {
    problem = null;
    proxyProblem = '';
    // One by one: what is wrong with the options doesn't keep the quality from being saved.
    for (const key of Object.keys(draft ?? {})) {
      const value = draft[key];
      if (value === saved[key]) continue;
      try {
        await api.youtubeChoose({ [key]: value });
        saved = { ...saved, [key]: value };
      } catch (e) {
        if (key === 'proxy' && e.status === 400) proxyProblem = optionText(t, e.message).said;
        else problem = key === 'options' && e.status === 400 ? optionText(t, e.message) : { said: errorText(t, 'not_saved'), these: [] };
      }
    }
    youtube.look(); // the form in the Media tab starts from the quality
    return !problem && !proxyProblem;
  }
  youtube.look();

  const found = $derived(program?.found);
</script>

<h4 class="ow-sec">YouTube</h4>
<div class="ow-card" data-youtube>
  <div class="ow-row">
    <div class="ow-row-text">
      <span class="ow-row-title" title={found?.path}>{program && !found ? t('yt_program_none') : `yt-dlp ${found?.version ?? ''}`}</span>
      {#if found?.old}<span class="ow-row-hint warn">{t(found.version ? 'yt_program_old' : 'yt_err_cannot_run')}</span>{/if}
      {#if found && !found.runtime}<span class="ow-row-hint warn">{t('yt_runtime_none')}</span>{/if}
      <span class="ow-row-hint">{t(!isLocalConsole ? 'yt_local_only' : program && !program.megabytes ? 'yt_by_hand' : 'yt_program_hint')}</span>
    </div>
    {#if program?.megabytes && !youtube.running}
      <Button variant={found && !found.old && found.runtime ? 'secondary' : 'primary'} size="sm" disabled={youtube.asking} onclick={youtube.getProgram}>
        {t(found ? 'yt_update' : 'yt_get').replace('{n}', program.megabytes)}
      </Button>
    {/if}
  </div>
  {#if found && draft}
    <label class="ow-row">
      <span class="ow-row-text">
        <span class="ow-row-title">{t('yt_format')}</span>
        {#if draft.format !== 'h264'}<span class="ow-row-hint">{t('yt_format_hint')}</span>{/if}
      </span>
      <select class="ow-input ow-select" bind:value={draft.format} onchange={() => (draft.lines = Math.min(draft.lines, qualities(draft.format)[0]))}>
        {#each FORMATS as f (f)}<option value={f}>{t(`yt_format_${f}`)}</option>{/each}
      </select>
    </label>
    <label class="ow-row">
      <span class="ow-row-title">{t('yt_quality')}</span>
      <select class="ow-input ow-select-sm" bind:value={draft.lines}>
        {#each qualities(draft.format) as n (n)}<option value={n}>{n}p</option>{/each}
      </select>
    </label>
    <label class="ow-row">
      <span class="ow-row-title">{t('yt_rate')}</span>
      <select class="ow-input ow-select-sm" bind:value={draft.rate}>
        {#each RATES.includes(draft.rate) ? RATES : [...RATES, draft.rate] as n (n)}<option value={n}>{n ? t('yt_rate_mb').replace('{n}', n) : t('yt_rate_none')}</option>{/each}
      </select>
    </label>
    <label class="ow-row">
      <span class="ow-row-text">
        <span class="ow-row-title">{t('yt_cookies')}</span>
        <span class="ow-row-hint">{t('yt_cookies_hint')}</span>
      </span>
      <select class="ow-input ow-select-sm" bind:value={draft.cookies}>
        <option value="">{t('yt_cookies_none')}</option>
        {#each Object.entries(BROWSERS) as [id, name] (id)}<option value={id}>{name}</option>{/each}
      </select>
    </label>
    <ExtraOptions title={t('yt_options')} hint={t('yt_options_hint')} bind:value={draft.options} {problem} used={draft.ipv4 || !!draft.proxy} wrong={!!proxyProblem}>
      <label class="ow-row">
        <span class="ow-row-text">
          <span class="ow-row-title">{t('yt_ipv4')}</span>
          <span class="ow-row-hint">{t('yt_ipv4_hint')}</span>
        </span>
        <input type="checkbox" class="ow-switch" bind:checked={draft.ipv4} />
      </label>
      <label class="ow-row">
        <span class="ow-row-text">
          <span class="ow-row-title">{t('yt_proxy')}</span>
          {#if proxyProblem}<span class="ow-row-hint warn" role="alert">{proxyProblem}</span>{/if}
        </span>
        <input class="ow-input ow-select" type="text" maxlength="300" spellcheck="false" autocomplete="off" autocapitalize="off" placeholder="http://10.0.0.1:8080" bind:value={draft.proxy} />
      </label>
    </ExtraOptions>
  {/if}
  <div class="yt-state"><YouTubeProgress inSettings /></div>
</div>

<style>
  .ow-card .ow-row-hint.warn {
    color: var(--warn-text);
  }
  .yt-state:not(:empty) {
    padding: 0 var(--sp-4);
  }
  .yt-state :global(.yt-job) {
    padding-bottom: var(--sp-2);
  }
</style>
