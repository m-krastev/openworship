<script>
  // A web page for the service: its address, what the server found there, its title, and whether it
  // goes into the slides or into a window over them.
  import { useConsole } from '../../lib/console/console.svelte.js';
  import { ZOOMS, verdict } from '../../lib/webPage.js';
  import Button from '../../lib/ui/Button.svelte';
  import Dialog from '../../lib/ui/Dialog.svelte';
  import Field from '../../lib/ui/Field.svelte';
  import Segmented from '../../lib/ui/Segmented.svelte';

  const { t, server, webPages } = useConsole();
  const d = $derived(webPages.draft);
  const known = $derived(!!d?.found && d.url.trim() === d.checked);
  const says = $derived(known ? verdict(d.found) : null);
  const close = () => (webPages.draft = null);

  function onEnter(e) {
    if (e.key !== 'Enter') return;
    e.preventDefault();
    if (!webPages.ready) webPages.check();
    else webPages.finish(d.id ? 'save' : 'service');
  }
</script>

{#if d}
  <Dialog open title={t(d.id ? 'web_edit' : 'web_title')} width="560px" class="web-dialog" closeLabel={t('close')} onClose={close}>
    <div class="web-address">
      <Field label={t('web_address')} placeholder="https://" inputmode="url" spellcheck="false" maxlength="2000" data-autofocus bind:value={d.url} onkeydown={onEnter} />
      <Button variant={webPages.ready ? 'secondary' : 'primary'} class="web-check" disabled={!webPages.canCheck} onclick={webPages.check}>{t('web_check')}</Button>
    </div>
    <div class="web-says" role="status">
      {#if d.checking}{t('web_checking')}
      {:else if d.error}<span class="warn">{d.error}</span>
      {:else if says}<span class={says.tone}>{t(says.key).replace('{status}', d.found.status)}</span>
      {:else}<span class="muted">{t('web_address_hint')}</span>{/if}
    </div>
    <Field label={t('title')} maxlength="150" disabled={!webPages.ready} bind:value={d.title} onkeydown={onEnter} />
    <div class="web-way">
      <span class="ow-field-label">{t('web_way')}</span>
      <Segmented
        ariaLabel={t('web_way')}
        fullWidth
        size="md"
        value={d.window ? 'window' : 'slides'}
        items={[
          { value: 'slides', label: t('web_way_slides'), disabled: !webPages.ready },
          { value: 'window', label: t('web_way_window'), disabled: !webPages.ready }
        ]}
        onValueChange={(v) => (d.window = v === 'window')}
      />
      <div class="hint">{t(d.window ? 'web_way_window_hint' : known && d.found.embeds === false ? 'web_way_slides_refused' : 'web_way_slides_hint')}</div>
    </div>
    <div class="web-way">
      <span class="ow-field-label">{t('web_zoom')}</span>
      <Segmented
        ariaLabel={t('web_zoom')}
        fullWidth
        size="md"
        value={d.zoom}
        items={ZOOMS.map((z) => ({ value: z, label: `${z}%`, disabled: !webPages.ready }))}
        onValueChange={(z) => (d.zoom = z)}
      />
    </div>
    {#snippet footer()}
      <Button variant="ghost" onclick={close}>{t('cancel')}</Button>
      {#if d.id}
        <Button variant="primary" class="web-save" disabled={!webPages.ready || d.saving} onclick={() => webPages.finish('save')}>{t(server.mask === 'normal' && server.live?.item?.id === d.id ? 'save_show' : 'save')}</Button>
      {:else}
        <Button variant="secondary" class="web-preview" disabled={!webPages.ready || d.saving} onclick={() => webPages.finish('preview')}>{t('preview')}</Button>
        <Button variant="primary" class="web-add" disabled={!webPages.ready || d.saving} onclick={() => webPages.finish('service')}>{t('add_to_service')}</Button>
      {/if}
    {/snippet}
  </Dialog>
{/if}

<style>
  .web-address {
    display: flex;
    align-items: flex-end;
    gap: var(--sp-2);
  }
  .web-address :global(.ow-field) {
    flex: 1;
  }
  .web-says {
    /* Two lines, so nothing below moves when the answer comes. */
    min-height: calc(2 * var(--lh-md));
    font-size: var(--text-md);
    line-height: var(--lh-md);
  }
  .web-says .ok {
    color: var(--ok);
  }
  .web-says .warn {
    color: var(--warn);
  }
  .web-says .muted,
  .hint {
    color: var(--text-2);
  }
  .web-way {
    display: flex;
    flex-direction: column;
    gap: var(--sp-2);
  }
  .web-way .ow-field-label {
    font-size: var(--text-md);
    color: var(--text-2);
  }
  .hint {
    min-height: calc(2 * var(--lh-md));
    font-size: var(--text-md);
    line-height: var(--lh-md);
  }
</style>
