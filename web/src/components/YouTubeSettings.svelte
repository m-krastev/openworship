<script>
  // Settings > Integrations: yt-dlp, which downloads videos from YouTube for the Media tab. It is
  // got only with the button here, and only on the computer running OpenWorship.
  import { api } from '../lib/api.js';
  import { isLocalConsole } from '../lib/screens.js';
  import { errorText, optionText } from '../lib/youtube.js';
  import { useConsole } from '../lib/console/console.svelte.js';
  import Button from '../lib/ui/Button.svelte';
  import YouTubeProgress from './console/YouTubeProgress.svelte';

  const { t, youtube } = useConsole();
  let program = $state(null); // { found: { path, version, old, runtime } | null, megabytes, settings }
  let saved = null; // { lines, options }
  let draft = $state(null);
  let problem = $state('');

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
    problem = '';
    // One by one: what is wrong with the options doesn't keep the quality from being saved.
    for (const key of ['lines', 'options']) {
      const value = draft?.[key];
      if (value === saved?.[key]) continue;
      try {
        await api.youtubeChoose({ [key]: value });
        saved = { ...saved, [key]: value };
      } catch (e) {
        problem = key === 'options' && e.status === 400 ? optionText(t, e.message) : errorText(t, 'not_saved');
      }
    }
    return !problem;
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
      <span class="ow-row-title">{t('yt_quality')}</span>
      <select class="ow-input ow-select-sm" bind:value={draft.lines}>
        {#each [1080, 720, 480] as n (n)}<option value={n}>{n}p</option>{/each}
      </select>
    </label>
    <label class="ow-row">
      <span class="ow-row-text">
        <span class="ow-row-title">{t('yt_options')}</span>
        <span class="ow-row-hint" class:warn={problem} role={problem ? 'alert' : undefined}>{problem || t('yt_options_hint')}</span>
      </span>
      <input class="ow-input ow-select" type="text" maxlength="2000" spellcheck="false" autocomplete="off" autocapitalize="off" bind:value={draft.options} />
    </label>
  {/if}
  <div class="yt-state"><YouTubeProgress inSettings /></div>
</div>

<style>
  .warn {
    color: #fbbf24;
  }
  .yt-state:not(:empty) {
    padding: 0 14px;
  }
  .yt-state :global(.yt-job) {
    padding-bottom: 10px;
  }
</style>
