<script>
  // One field for a program's own options, as on its command line, in the program's part of Settings.
  // After a refusal it names the option, and shows the ones that can be used.
  import { useConsole } from '../lib/console/console.svelte.js';

  let { title, hint, value = $bindable(''), /** { said, these } */ problem = null } = $props();
  const { t } = useConsole();
</script>

<label class="ow-row options">
  <span class="ow-row-text">
    <span class="ow-row-title">{title}</span>
    <span class="ow-row-hint" class:warn={problem} role={problem ? 'alert' : undefined}>{problem?.said ?? hint}</span>
  </span>
  <input class="ow-input ow-select" type="text" maxlength="2000" spellcheck="false" autocomplete="off" autocapitalize="off" bind:value />
  {#if problem?.these.length}<span class="ow-row-hint these">{t('opt_these')}{#each problem.these as o (o)}{' '}<span>{o}</span>{/each}</span>{/if}
</label>

<style>
  .options .ow-row-hint.warn {
    color: #fbbf24;
  }
  .options {
    flex-wrap: wrap;
    row-gap: 6px;
  }
  .options .ow-row-text {
    flex: 1 1 0;
  }
  .these {
    flex-basis: 100%;
  }
  .these span {
    white-space: nowrap;
  }
</style>
