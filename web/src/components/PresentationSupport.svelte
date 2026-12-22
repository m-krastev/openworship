<script>
  // What this computer can show in the Presentations tab: PDF support (PDFium, which comes in
  // the OpenWorship package next to the program) and which office program converts PowerPoint /
  // Impress files.
  import { onMount } from 'svelte';
  import { api } from '../lib/api.js';
  import { bundledMissingText, PDFIUM_FILES } from '../lib/media.js';

  let { t = (k) => k } = $props();

  let caps = $state(null);
  let error = $state('');

  async function load() {
    try {
      caps = await api.presStatus();
    } catch (e) {
      error = e.message;
    }
  }
  onMount(load);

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
      <div class="line warn">{bundledMissingText(t, 'pres_pdf_missing_help', caps.pdfium.expected_files, PDFIUM_FILES)}</div>
    {/if}
    {#if caps.pdfium.error}<div class="line err">{caps.pdfium.error}</div>{/if}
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
    font-size: var(--text-xs);
    color: var(--muted);
    line-height: 1.35;
  }
  .warn {
    color: #fbbf24;
  }
  .err {
    color: #f87171;
  }
</style>
