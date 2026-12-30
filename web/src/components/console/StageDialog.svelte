<script>
  // Tools > Stage, timers and macros.
  import { api } from '../../lib/api.js';
  import { macroName } from '../../lib/macros.js';
  import { useConsole } from '../../lib/console/console.svelte.js';
  import Button from '../../lib/ui/Button.svelte';
  import Dialog from '../../lib/ui/Dialog.svelte';
  import TimersPanel from '../TimersPanel.svelte';

  const { t, server, dialogs } = useConsole();

  // Stage & Props controls
  let stageMsg = $state('');
  let alertInput = $state('');
  const bgPresets = [
    {
      name: 'Deep Navy',
      kind: 'gradient',
      value: 'radial-gradient(ellipse at 30% 20%, #1b2a4a 0%, #0b1020 65%, #05070e 100%)'
    },
    {
      name: 'Warm Dusk',
      kind: 'gradient',
      value: 'linear-gradient(155deg, #2d1b36 0%, #141225 55%, #090a12 100%)'
    },
    {
      name: 'Emerald Night',
      kind: 'gradient',
      value: 'radial-gradient(ellipse at 70% 20%, #103731 0%, #09161b 65%, #05090d 100%)'
    },
    {
      name: 'Pure Slate',
      kind: 'gradient',
      value: 'linear-gradient(160deg, #161822 0%, #090b10 100%)'
    }
  ];
  // Stage / Props helpers
  async function sendStageMessage() {
    await api.updateStage({
      ...server.stage,
      message: stageMsg.trim() ? stageMsg.trim() : null
    });
  }
  async function toggleStageChords() {
    await api.updateStage({ ...server.stage, show_chords: !server.stage?.show_chords });
  }
  async function setAlert() {
    await api.showAlert(alertInput.trim() ? alertInput.trim() : null);
  }
  async function applyBgPreset(preset) {
    await api.updateMediaLayer({
      ...server.layers.media,
      kind: preset.kind,
      value: preset.value
    });
  }
  async function updateDim(e) {
    const dim = Number(e.target.value) / 100;
    await api.updateMediaLayer({ ...server.layers.media, dim });
  }
</script>

{#if dialogs.stageOpen}
  <Dialog open title={t('stage_modal_title')} width="560px" closeLabel={t('close')} closeOnOutsideClick onClose={() => (dialogs.stageOpen = false)}>
    <div class="row-gap spread">
      <div class="sub-label">{t('macros_label')}</div>
      <Button variant="ghost" size="xs" class="btn subtle" onclick={() => { dialogs.stageOpen = false; dialogs.macrosOpen = true; }}>{t('manage_macros')}</Button>
    </div>
    <div class="row-gap wrap">
      {#each server.macros as m}
        <button class="macro-btn" style="--mc: {m.color};" onclick={() => api.runMacro(m.id)}>
          {macroName(m, server.lang)}
        </button>
      {/each}
    </div>

    <div class="sub-label">{t('clear_layers_label')}</div>
    <div class="row-gap wrap">
      <Button variant="ghost" size="sm" class="btn subtle" onclick={() => api.clearLayer('text')}>{t('clear_text')}</Button>
      <Button variant="ghost" size="sm" class="btn subtle" onclick={() => api.clearLayer('props')}>{t('clear_props')}</Button>
      <Button variant="danger" size="sm" class="btn danger" onclick={() => api.clearLayer('all')}>{t('clear_all')}</Button>
    </div>

    <div class="row-gap spread">
      <div class="sub-label">{t('stage_label')} (/stage)</div>
      <Button variant="secondary" size="xs" active={server.stage?.show_chords} class="btn" onclick={toggleStageChords}>{t('chords')}</Button>
    </div>
    <div class="row-gap">
      <input
        class="input"
        placeholder={t('stage_msg_placeholder')}
        bind:value={stageMsg}
        onkeydown={(e) => e.key === 'Enter' && sendStageMessage()}
      />
      <Button variant="secondary" size="sm" class="btn" onclick={sendStageMessage}>{t('send')}</Button>
      <Button variant="ghost" size="sm" class="btn subtle" onclick={() => { stageMsg = ''; sendStageMessage(); }}>×</Button>
    </div>

    <!-- Stage timer (countdown, until a time, elapsed) and the projector's countdown -->
    <TimersPanel stage={server.stage} props={server.layers?.props} lang={server.lang} />

    <div class="sub-label">{t('display_label')} (/display)</div>

    <div class="row-gap">
      <input
        class="input"
        placeholder={t('screen_alert_placeholder')}
        bind:value={alertInput}
        onkeydown={(e) => e.key === 'Enter' && setAlert()}
      />
      <Button variant="secondary" size="sm" class="btn" onclick={setAlert}>{t('alert_display')}</Button>
      <Button variant="ghost" size="sm" class="btn subtle" onclick={() => { alertInput = ''; setAlert(); }}>×</Button>
    </div>

    <div class="sub-label">{t('default_bg_label')}</div>
    <div class="chip-wrap">
      {#each bgPresets as preset}
        <button class="chip" onclick={() => applyBgPreset(preset)}>{t(`bg_preset_${preset.name}`)}</button>
      {/each}
    </div>
    <label class="row-gap">
      <span class="sub-label">{t('dim')}: {Math.round((server.layers?.media?.dim ?? 0.25) * 100)}%</span>
      <input
        type="range"
        min="0"
        max="80"
        value={Math.round((server.layers?.media?.dim ?? 0.25) * 100)}
        oninput={updateDim}
      />
    </label>
  </Dialog>
{/if}

<style>
  @import './console.css';

  .spread {
    justify-content: space-between;
  }
  .macro-btn {
    background: color-mix(in srgb, var(--mc) 20%, var(--surface-3));
    border: 1px solid color-mix(in srgb, var(--mc) 55%, var(--line-strong));
    color: var(--text-1);
    padding: var(--sp-1) var(--sp-3);
    border-radius: var(--r-full);
    font-size: var(--text-md);
    font-weight: 600;
    white-space: nowrap;
  }
  .macro-btn:hover {
    background: color-mix(in srgb, var(--mc) 38%, var(--surface-3));
  }
</style>
