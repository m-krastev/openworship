<script>
  // What this computer can show in the Presentations tab: PDF support (OS built-in on Windows/macOS,
  // pdftoppm on Linux) and which office program converts PowerPoint / Impress files.
  import { onMount } from 'svelte';
  import { api } from '../lib/api.js';
  import { bundledMissingText } from '../lib/media.js';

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
    {#if caps.pdf && !caps.pdf.available}
      <div class="line warn">{bundledMissingText(t, 'pres_pdf_missing_help', caps.pdf.expected_files, 'pdftoppm (poppler-utils)')}</div>
    {/if}
    {#if caps.pdf?.error}<div class="line err">{caps.pdf.error}</div>{/if}
    <div class="line" title={caps.libreoffice || ''}>
      {office ? t('pres_office_found').replace('{names}', office) : t('pres_office_missing')}
    </div>
    {#if error}<div class="line err">{error}</div>{/if}
  </div>
{/if}

<style>
  .pres-support {
    padding: var(--sp-1) var(--sp-3);
    border-bottom: 1px solid var(--line);
    display: flex;
    flex-direction: column;
    gap: var(--sp-1);
    font-size: var(--text-xs);
    color: var(--text-2);
    line-height: var(--lh-xs);
  }
  .warn {
    color: var(--warn-text);
  }
  .err {
    color: var(--live-text);
  }
</style>
