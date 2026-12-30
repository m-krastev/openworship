<script>
  // Settings > General: how slides change on the projector (lib/slideTransition.js), with a small
  // slide that shows it.
  import Segmented from '../lib/ui/Segmented.svelte';
  import { DIRECTIONS, SPEEDS, TRANSITIONS, enter, leave, slideTransition, speedOf } from '../lib/slideTransition.js';

  let { draft = $bindable(), t, commit } = $props();

  const kindOf = () => (draft.slide_transitions ? draft.transition : 'none');
  function setKind(kind) {
    draft.slide_transitions = kind !== 'none';
    if (kind !== 'none') draft.transition = kind;
    play();
  }

  let step = $state(0);
  const play = () => (step += 1);
  // A click on the sample out of the time's box also ends the typing there: once is enough.
  let typed = 0;
  function timeTyped() {
    typed = performance.now();
    play();
  }
  const clicked = () => performance.now() - typed > 300 && play();
  let how = $derived(slideTransition(draft));
</script>

<div class="ow-row" class:ow-disabled={draft.low_power}>
  <div class="ow-row-text">
    <span class="ow-row-title">{t('settings_transition')}</span>
    {#if draft.low_power}<span class="ow-row-hint">{t('settings_transition_low_power')}</span>{/if}
  </div>
  <select class="ow-input ow-select" aria-label={t('settings_transition')} disabled={draft.low_power} bind:value={kindOf, setKind}>
    {#each ['none', ...Object.keys(TRANSITIONS)] as kind (kind)}<option value={kind}>{t(`transition_${kind}`)}</option>{/each}
  </select>
</div>
{#if how}
  {#if TRANSITIONS[how.kind]}
    <div class="ow-row">
      <div class="ow-row-text">
        <span class="ow-row-title">{t('settings_transition_direction')}</span>
      </div>
      <Segmented
        ariaLabel={t('settings_transition_direction')}
        value={draft.transition_direction}
        items={Object.keys(DIRECTIONS).map((value) => ({ value, label: t(`transition_${value}`) }))}
        onValueChange={(direction) => {
          draft.transition_direction = direction;
          play();
          commit();
        }}
      />
    </div>
  {/if}
  <div class="ow-row">
    <div class="ow-row-text">
      <span class="ow-row-title">{t('settings_transition_time')}</span>
    </div>
    <Segmented
      ariaLabel={t('settings_transition_time')}
      value={speedOf(draft.transition_ms)}
      items={Object.keys(SPEEDS).map((value) => ({ value, label: t(`transition_${value}`) }))}
      onValueChange={(speed) => {
        draft.transition_ms = SPEEDS[speed];
        play();
        commit();
      }}
    />
    <input class="ow-input ow-num" type="number" min="50" max="3000" step="50" aria-label={t('settings_transition_ms')} bind:value={draft.transition_ms} onchange={timeTyped} />
    <span class="ow-row-hint">{t('unit_ms')}</span>
  </div>
  <div class="ow-row">
    <div class="ow-row-text">
      <span class="ow-row-title">{t('settings_transition_sample')}</span>
      <span class="ow-row-hint">{t('settings_transition_sample_hint')}</span>
    </div>
    <button type="button" class="sample" aria-label={t('settings_transition_sample')} onclick={clicked}>
      <span class="screen">
        <span class="stage">
          {#key step}
            <span class="words" in:enter={{ how }} out:leave={{ how }}>{t(step % 2 ? 'transition_sample_1' : 'transition_sample_2')}</span>
          {/key}
        </span>
      </span>
    </button>
  </div>
{/if}

<style>
  .sample {
    flex-shrink: 0;
    padding: 0;
    border: 1px solid var(--line-strong);
    border-radius: var(--r-sm);
    background: #000;
    cursor: pointer;
  }
  .screen {
    position: relative;
    display: block;
    width: 192px;
    height: 108px;
    overflow: hidden;
  }
  /* The projector's 1920x1080, a tenth of it. */
  .stage {
    position: absolute;
    left: 0;
    top: 0;
    width: 1920px;
    height: 1080px;
    transform: scale(0.1);
    transform-origin: 0 0;
  }
  .words {
    position: absolute;
    inset: 0;
    display: grid;
    place-items: center;
    text-align: center;
    font-size: 170px;
    font-weight: 600;
    color: var(--text-1);
  }
</style>
