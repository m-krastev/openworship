<script>
  // Planning Center Services: connecting, and syncing a plan into the service.
  import { api } from '../../lib/api.js';
  import { useConsole } from '../../lib/console/console.svelte.js';
  import Button from '../../lib/ui/Button.svelte';
  import Dialog from '../../lib/ui/Dialog.svelte';

  const { t, layout, library, pco } = useConsole();
</script>

{#if pco.open}
  <Dialog open title="Planning Center Services" width="620px" closeLabel={t('close')} onClose={() => (pco.open = false)}>
    {#if !pco.status?.configured}
      <p class="hint">
        {t('pco_token_hint')}
        <a href="https://api.planningcenteronline.com/oauth/applications" target="_blank" style="color: var(--accent-hover);">
          api.planningcenteronline.com/oauth/applications
        </a>
        {t('pco_enter_creds')}
      </p>
      {#if pco.status?.shared_with_openlp}
        <p class="hint">{t('pco_shared_openlp')}</p>
      {/if}
      <input class="input" placeholder={t('pco_application_id')} bind:value={pco.appId} />
      <input class="input" type="password" placeholder={t('pco_secret')} bind:value={pco.secret} />
    {:else}
      <div class="hint">
        {t('pco_connected')} (App ID: <code>{pco.status.app_id_hint}</code>)
        {#if pco.status.linked_plan}
          · {t('pco_last_plan')}: <strong>{pco.status.linked_plan.title}</strong> ({pco.status.linked_plan.last_synced})
        {/if}
        · <Button variant="ghost" size="sm" class="btn subtle" onclick={() => { pco.open = false; if (layout.mode !== 'show' && !layout.showLibrary) layout.toggle('show_library'); library.tab = 'pco'; }}>{t('pco_browse_in_library')}</Button>
      </div>

      <div class="row-gap">
        <select
          class="input"
          bind:value={pco.selectedType}
          onchange={() => pco.loadPlans(pco.selectedType)}
        >
          {#each pco.types as st}
            <option value={st.id}>{st.name}</option>
          {/each}
        </select>
        <Button variant="secondary" size="sm" class="btn" disabled={pco.busy} onclick={pco.loadTypes}>↻</Button>
      </div>

      <div class="pco-plans">
        {#each pco.plans as plan (plan.id)}
          <div class="pco-plan-row">
            <div class="pco-plan-info">
              <strong>{plan.dates || plan.title}</strong>
              <span>{plan.title} · {t('items_count').replace('{n}', String(plan.items_count))}</span>
            </div>
            <div class="row-gap">
              <Button variant="primary" size="sm" class="btn primary" disabled={pco.busy} onclick={() => pco.sync(plan, true)}>
                {t('sync')}
              </Button>
              <Button variant="ghost" size="sm" class="btn subtle" disabled={pco.busy} onclick={() => pco.sync(plan, false)}>
                {t('append')}
              </Button>
            </div>
          </div>
        {/each}
        {#if pco.plans.length === 0 && !pco.busy}
          <div class="empty-hint">{t('pco_no_plans')}</div>
        {/if}
      </div>

    {/if}

    {#if pco.msg}
      <div class="hint" style="color: var(--accent-hover);">{pco.msg}</div>
    {/if}
    {#snippet footer()}
      {#if !pco.status?.configured}
        <Button variant="ghost" size="sm" class="btn subtle" onclick={() => (pco.open = false)}>{t('cancel')}</Button>
        <Button variant="primary" size="sm" class="btn primary" disabled={pco.busy} onclick={pco.saveConfig}>
          {pco.busy ? t('connecting') : t('connect')}
        </Button>
      {:else}
        <Button variant="ghost" size="sm" class="foot-left" onclick={pco.disconnect}>{t('disconnect')}</Button>
        <Button variant="secondary" size="sm" class="btn" onclick={() => (pco.open = false)}>{t('close')}</Button>
      {/if}
    {/snippet}
  </Dialog>
{/if}

<style>
  @import './console.css';

  .pco-plans {
    display: flex;
    flex-direction: column;
    gap: var(--sp-2);
    max-height: 45vh;
    overflow-y: auto;
  }
  .pco-plan-row {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: var(--sp-2);
    background: var(--bg);
    border: 1px solid var(--line-strong);
    border-radius: var(--r-md);
    padding: var(--sp-2) var(--sp-3);
  }
  .pco-plan-info {
    display: flex;
    flex-direction: column;
    gap: var(--sp-1);
    min-width: 0;
  }
  .pco-plan-info span {
    font-size: var(--text-xs);
    color: var(--text-2);
  }
</style>
