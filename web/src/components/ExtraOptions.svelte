<script>
  // One field for a program's own options, as on its command line, at the end of the program's part of
  // Settings. Hardly anybody needs it: it is closed until options are set or something is wrong with
  // them. After a refusal it names the option, and shows the ones that can be used.
  import { useConsole } from '../lib/console/console.svelte.js';

  let { title, hint, value = $bindable(''), /** { said, these } */ problem = null, /** More rows above it, that one of them is set, and that one is wrong. */ children, used = false, wrong = false } = $props();
  const { t } = useConsole();
  let open = $state(!!value || used);
  $effect(() => {
    if (problem || wrong) open = true;
  });
</script>

<details class="advanced" bind:open>
  <summary>{t('settings_advanced')}</summary>
  {@render children?.()}
  <label class="ow-row options">
    <span class="ow-row-text">
      <span class="ow-row-title">{title}</span>
      <span class="ow-row-hint" class:warn={problem} role={problem ? 'alert' : undefined}>{problem?.said ?? hint}</span>
    </span>
    <input class="ow-input ow-select" type="text" maxlength="2000" spellcheck="false" autocomplete="off" autocapitalize="off" bind:value />
    {#if problem?.these.length}<span class="ow-row-hint these">{t('opt_these')}{#each problem.these as o (o)}{' '}<span>{o}</span>{/each}</span>{/if}
  </label>
</details>

<style>
  .advanced summary {
    padding: var(--sp-2) var(--sp-4);
    color: var(--text-2);
    font-size: var(--text-md);
    cursor: pointer;
    user-select: none;
  }
  .advanced summary:hover {
    background: var(--hover);
  }
  .advanced summary:focus-visible {
    outline: 2px solid var(--accent);
    outline-offset: -2px;
  }
  .options .ow-row-hint.warn {
    color: var(--warn-text);
  }
  .options {
    flex-wrap: wrap;
    row-gap: var(--sp-2);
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
