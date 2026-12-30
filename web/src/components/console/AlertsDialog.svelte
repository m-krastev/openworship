<script>
  // Alerts (OpenLP Tools > Alert, F7).
  import { api } from '../../lib/api.js';
  import * as icons from '../../lib/icons.js';
  import { useConsole } from '../../lib/console/console.svelte.js';
  import Button from '../../lib/ui/Button.svelte';
  import Dialog from '../../lib/ui/Dialog.svelte';
  import Icon from '../Icon.svelte';

  const { t, server, alerts } = useConsole();
</script>

{#if alerts.open}
  <Dialog open class="alerts-modal" title={t('alerts')} width="560px" closeLabel={t('close')} onClose={() => (alerts.open = false)}>
    <div class="alerts-body">
      <div class="list alerts-list">
        {#each alerts.saved as a (a.id)}
          <div class="list-row" class:selected={alerts.draft.id === a.id}>
            <button class="row-main" onclick={() => (alerts.draft = { id: a.id, text: a.text })} ondblclick={() => { alerts.draft = { id: a.id, text: a.text }; alerts.display(); }}>
              <div class="row-title">{a.text}</div>
            </button>
            <button class="icon-btn" title={t('delete')} onclick={() => alerts.remove(a)}><Icon path={icons.mdiDeleteOutline} size={16} /></button>
          </div>
        {/each}
        {#if alerts.saved.length === 0}
          <div class="empty-hint">{t('alerts_none')}</div>
        {/if}
      </div>
      <label class="col-gap">
        <span class="sub-label">{t('alert_text')}</span>
        <input class="input" bind:value={alerts.draft.text} placeholder={t('alert_text_hint')} onkeydown={(e) => { if (e.key === 'Enter') alerts.display(); }} />
      </label>
      {#if alerts.draft.text.includes('<>')}
        <label class="col-gap">
          <span class="sub-label">{t('alert_param')}</span>
          <input class="input" bind:value={alerts.param} onkeydown={(e) => { if (e.key === 'Enter') alerts.display(); }} />
        </label>
      {/if}
      <div class="row-gap wrap">
        <Button variant="secondary" size="sm" class="btn" onclick={() => (alerts.draft = { id: null, text: '' })}>{t('new')}</Button>
        <Button variant="secondary" size="sm" class="btn" onclick={alerts.saveDraft} disabled={!alerts.draft.text.trim()}>{t('save')}</Button>
        {#if alerts.active}
          <span class="hint" style="margin-left: auto;">{t('alert_showing')}: “{alerts.active}”</span>
        {/if}
      </div>
      <div class="alert-settings">
        <label>{t('alert_location')}
          <select class="input" value={server.settings?.alert_location || 'bottom'} onchange={(e) => api.saveSettings({ alert_location: e.target.value })}>
            <option value="top">{t('loc_top')}</option>
            <option value="middle">{t('loc_middle')}</option>
            <option value="bottom">{t('loc_bottom')}</option>
          </select>
        </label>
        <label>{t('alert_timeout')}
          <input class="input num-in" type="number" min="0" max="600" value={server.settings?.alert_timeout_secs ?? 5} onchange={(e) => api.saveSettings({ alert_timeout_secs: Math.max(0, Number(e.target.value) || 0) })} />
        </label>
        <label>{t('alert_bg')}
          <input type="color" value={server.settings?.alert_background_color || '#660000'} onchange={(e) => api.saveSettings({ alert_background_color: e.target.value })} />
        </label>
        <label>{t('alert_fg')}
          <input type="color" value={server.settings?.alert_font_color || '#ffffff'} onchange={(e) => api.saveSettings({ alert_font_color: e.target.value })} />
        </label>
      </div>
    </div>
    {#snippet footer()}
      <Button variant="ghost" size="sm" class="btn subtle" onclick={() => api.showAlert(null)} disabled={!alerts.active}>{t('alert_clear')}</Button>
      <Button variant="ghost" size="sm" class="btn subtle" onclick={() => (alerts.open = false)}>{t('close')}</Button>
      <Button variant="secondary" size="sm" class="btn" onclick={() => alerts.display(false)} disabled={!alerts.draft.text.trim()}>{t('alert_display')}</Button>
      <Button variant="primary" size="sm" class="btn primary" onclick={() => alerts.display(true)} disabled={!alerts.draft.text.trim()}>{t('alert_display_close')}</Button>
    {/snippet}
  </Dialog>
{/if}

<style>
  @import './console.css';

  .num-in {
    width: 68px;
  }
  .alerts-body {
    display: flex;
    flex-direction: column;
    gap: var(--sp-2);
  }
  .alerts-list {
    max-height: 200px;
    overflow-y: auto;
    border: 1px solid var(--line-strong);
    border-radius: var(--r-sm);
  }
  .list-row.selected {
    background: var(--accent-tint);
  }
  .alert-settings {
    display: grid;
    grid-template-columns: 1fr 1fr;
    gap: var(--sp-2) var(--sp-3);
    font-size: var(--text-md);
    color: var(--text-2);
  }
  .alert-settings label {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: var(--sp-2);
  }
</style>
