<script>
  // What this computer can show in the Presentations tab: PDF support (PDFium, downloadable
  // from here like mpv) and which office program converts PowerPoint / Impress files.
  import { onMount } from 'svelte';
  import { api } from '../lib/api.js';

  let { t = (k) => k } = $props();

  let caps = $state(null);
  let downloading = $state(false);
  let error = $state('');

  async function load() {
    try {
      caps = await api.presStatus();
    } catch (e) {
      error = e.message;
    }
  }
  onMount(load);

  async function download() {
    downloading = true;
    error = '';
    try {
      await api.pdfiumDownload();
    } catch (e) {
      error = e.message;
    }
    downloading = false;
    await load();
  }

  let office = $derived.by(() => {
    if (!caps) return '';
    const names = [];
    if (caps.powerpoint) names.push('Microsoft PowerPoint');
    if (caps.libreoffice) names.push('LibreOffice');
    return names.join(', ');
  });
</script>

{#if caps}
  <div class="pres-support">
    {#if !caps.pdfium.available}
      <div class="line warn">{t('pres_pdf_missing')}</div>
      {#if caps.pdfium.downloadable}
        <button class="dl" disabled={downloading || caps.pdfium.downloading} onclick={download}>
          {downloading || caps.pdfium.downloading ? t('pres_pdf_downloading') : t('pres_pdf_download')}
        </button>
      {/if}
      {#if caps.pdfium.error}<div class="line err">{caps.pdfium.error}</div>{/if}
    {/if}
    <div class="line" title={caps.libreoffice || ''}>
      {office ? t('pres_office_found').replace('{names}', office) : t('pres_office_missing')}
    </div>
    {#if error}<div class="line err">{error}</div>{/if}
  </div>
{/if}

<style>
  .pres-support {
    padding: 6px 10px;
    border-bottom: 1px solid var(--border);
    display: flex;
    flex-direction: column;
    gap: 5px;
    font-size: 0.76rem;
    color: var(--muted);
    line-height: 1.35;
  }
  .warn {
    color: #fbbf24;
  }
  .err {
    color: #f87171;
  }
  .dl {
    align-self: flex-start;
    background: var(--accent);
    border: none;
    color: #fff;
    border-radius: 6px;
    padding: 5px 10px;
    font-size: 0.8rem;
    font-weight: 600;
  }
  .dl:disabled {
    opacity: 0.6;
  }
</style>
