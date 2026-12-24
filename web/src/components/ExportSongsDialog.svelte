<script>
  import { api } from '../lib/api.js';
  import { tr } from '../lib/i18n.js';
  import * as icons from '../lib/icons.js';
  import Button from '../lib/ui/Button.svelte';
  import Dialog from '../lib/ui/Dialog.svelte';
  import Segmented from '../lib/ui/Segmented.svelte';

  let { open = false, songCount = 0, lang = 'en', onClose = () => {} } = $props();

  const t = (k) => tr(lang, k);
  let format = $state('openlyrics'); // 'openlyrics' | 'chordpro'

  let formatItems = $derived([
    { value: 'openlyrics', label: t('export_fmt_openlyrics') },
    { value: 'chordpro', label: t('export_fmt_chordpro') }
  ]);

  let zipUrl = $derived(api.songsExportZipUrl(format));
  let hint = $derived(format === 'chordpro' ? t('export_hint_chordpro') : t('export_hint_openlyrics'));
</script>

{#if open}
  <Dialog
    open
    title={t('export_songs_title')}
    width="520px"
    closeLabel={t('close')}
    {onClose}
  >
    <div class="es-body">
      <p class="es-intro">{t('export_songs_intro').replace('{n}', String(songCount))}</p>

      <div class="es-field">
        <span class="es-label">{t('export_songs_format')}</span>
        <Segmented bind:value={format} items={formatItems} size="md" fullWidth />
      </div>

      <p class="es-hint">{hint}</p>
    </div>

    {#snippet footer()}
      <Button variant="secondary" size="sm" onclick={onClose}>{t('cancel')}</Button>
      <a class="es-dl" href={zipUrl} download onclick={() => setTimeout(onClose, 150)}>
        <Button variant="primary" size="sm" icon={icons.mdiExport}>{t('export_download_zip')}</Button>
      </a>
    {/snippet}
  </Dialog>
{/if}

<style>
  .es-body {
    display: flex;
    flex-direction: column;
    gap: 14px;
  }
  .es-intro {
    margin: 0;
    font-size: var(--text-md);
    color: var(--text-1);
  }
  .es-field {
    display: flex;
    flex-direction: column;
    gap: 6px;
  }
  .es-label {
    font-size: var(--text-sm);
    font-weight: 500;
    color: var(--text-2);
  }
  .es-hint {
    margin: 0;
    font-size: var(--text-sm);
    color: var(--text-2);
    line-height: 1.45;
  }
  .es-dl {
    text-decoration: none;
  }
</style>
