<script>
  // OpenLP theme files (.otz): Theme Manager > Import Theme / Export Theme.
  // Import: on the computer running OpenWorship the system file dialog (several files at once);
  // on other computers the browser's file chooser uploads them. A theme that already exists is
  // asked about one at a time, like OpenLP ("Theme X already exists. Do you want to replace
  // it?"), with a third choice to import it under another name. The result is a toast that
  // lists every file that failed and why.
  // Export: each selected theme downloads as <name>.otz, the zip OpenLP itself writes.
  import { tr } from '../lib/i18n.js';
  import Button from '../lib/ui/Button.svelte';
  import Dialog from '../lib/ui/Dialog.svelte';

  // asking: true while the "theme already exists" question is up, so the console treats it as an
  // open dialog (no live shortcuts behind it; its F5 and Ctrl+P guards still apply).
  let { lang = 'en', isLocal = false, onImported = () => {}, asking = $bindable(false) } = $props();
  const t = (k) => tr(lang, k);

  let busy = $state(false);
  let toasts = $state([]); // { id, kind: 'ok'|'error', lines: string[] }
  let conflict = $state(null); // { theme, suggested, newName, nameError, resolve }
  let toastSeq = 0;

  function toast(kind, lines) {
    if (!lines.length) return;
    const id = ++toastSeq;
    toasts = [...toasts, { id, kind, lines }];
    // Errors stay until dismissed; good news goes away by itself.
    if (kind === 'ok') setTimeout(() => dismiss(id), 6000);
  }
  function dismiss(id) {
    toasts = toasts.filter((x) => x.id !== id);
  }

  async function postJson(url, body) {
    const res = await fetch(url, {
      method: 'POST',
      headers: { 'Content-Type': 'application/json' },
      body: body === undefined ? undefined : JSON.stringify(body)
    });
    if (!res.ok) throw new Error((await res.text().catch(() => '')) || `HTTP ${res.status}`);
    return res.json();
  }

  async function upload(file, onConflict = 'ask', newName = '') {
    const qs = new URLSearchParams({ file: file.name, on_conflict: onConflict });
    if (newName) qs.set('new_name', newName);
    const res = await fetch(`/api/otz/upload?${qs}`, { method: 'POST', body: file });
    if (!res.ok) {
      return { file: file.name, status: 'error', error: (await res.text().catch(() => '')) || `HTTP ${res.status}` };
    }
    return res.json();
  }

  /** The browser's own chooser (consoles on other computers, or when no system dialog exists). */
  function chooseInBrowser() {
    return new Promise((resolve) => {
      const input = document.createElement('input');
      input.type = 'file';
      input.accept = '.otz';
      input.multiple = true;
      input.onchange = () => resolve([...(input.files || [])]);
      input.oncancel = () => resolve([]);
      input.click();
    });
  }

  /** Ask about one existing theme. Resolves to { mode: 'replace'|'rename'|'skip', newName }. */
  function ask(theme, suggested, nameTaken = false) {
    return new Promise((resolve) => {
      conflict = { theme, suggested, newName: suggested || '', nameError: nameTaken ? t('otz_name_taken') : '', resolve };
    });
  }
  function answer(mode) {
    const c = conflict;
    if (!c) return;
    if (mode === 'rename' && !c.newName.trim()) return;
    conflict = null;
    c.resolve({ mode, newName: c.newName.trim() });
  }

  export async function importThemes() {
    if (busy) return;
    // Pick first: the dialog can stay open for a while.
    let paths = null;
    let files = null;
    if (isLocal) {
      try {
        paths = (await postJson('/api/otz/pick')).paths || [];
      } catch (e) {
        console.warn('System file dialog unavailable, using the browser one', e);
        paths = null;
      }
    }
    if (paths === null) files = await chooseInBrowser();
    if (!(paths?.length || files?.length)) return;

    busy = true;
    const done = [];
    try {
      // First pass: everything that doesn't clash goes in; clashes come back as "conflict".
      let first;
      if (paths) {
        first = (await postJson('/api/otz/import', { files: paths.map((path) => ({ path })) })).results;
        first.forEach((r) => (r.source = r.path));
      } else {
        first = [];
        for (const f of files) first.push({ ...(await upload(f)), source: f });
      }
      for (let r of first) {
        let renamed = false;
        while (r.status === 'conflict') {
          // A name typed in that is taken too comes back as a conflict on that name.
          const { mode, newName } = await ask(renamed ? r.original : r.theme, r.suggested_name, renamed);
          renamed = mode === 'rename';
          const onConflict = mode === 'rename' ? 'rename' : mode;
          const again = paths
            ? (await postJson('/api/otz/import', { files: [{ path: r.source, on_conflict: onConflict, new_name: newName }] })).results[0]
            : await upload(r.source, onConflict, newName);
          r = { ...again, source: r.source, file: r.file, original: renamed ? (r.original ?? r.theme) : r.theme };
        }
        done.push(r);
      }
    } catch (e) {
      done.push({ file: '', status: 'error', error: e.message });
    } finally {
      busy = false;
      conflict = null;
    }
    report(done);
    const last = [...done].reverse().find((r) => r.status === 'imported' || r.status === 'replaced');
    if (last || done.length) onImported(last?.theme ?? null);
  }

  function report(results) {
    const names = (st) => results.filter((r) => st.includes(r.status)).map((r) => r.theme);
    const ok = [];
    const imported = names(['imported']);
    const replaced = names(['replaced']);
    const converted = results.filter((r) => r.converted && (r.status === 'imported' || r.status === 'replaced')).map((r) => r.theme);
    if (imported.length) ok.push(t('otz_imported').replace('{names}', imported.join(', ')));
    if (replaced.length) ok.push(t('otz_replaced').replace('{names}', replaced.join(', ')));
    if (converted.length) ok.push(t('otz_converted').replace('{names}', converted.join(', ')));
    const skipped = names(['skipped']);
    const errors = results
      .filter((r) => r.status === 'error')
      .map((r) => `${t('otz_import_error').replace('{file}', r.file || '?')} (${r.error})`);
    if (errors.length) {
      toast('error', [...ok, ...(skipped.length ? [t('otz_skipped').replace('{names}', skipped.join(', '))] : []), ...errors]);
    } else {
      if (skipped.length) ok.push(t('otz_skipped').replace('{names}', skipped.join(', ')));
      toast('ok', ok);
    }
  }

  export async function exportThemes(names) {
    const list = (names || []).filter(Boolean);
    if (!list.length) {
      toast('error', [t('otz_none_selected')]);
      return;
    }
    const errors = [];
    let lastFile = '';
    for (const name of list) {
      try {
        const res = await fetch(`/api/themes/${encodeURIComponent(name)}/export.otz`);
        if (!res.ok) throw new Error((await res.text().catch(() => '')) || `HTTP ${res.status}`);
        const url = URL.createObjectURL(await res.blob());
        const a = document.createElement('a');
        a.href = url;
        a.download = lastFile = `${name}.otz`;
        document.body.appendChild(a);
        a.click();
        a.remove();
        setTimeout(() => URL.revokeObjectURL(url), 10000);
        // Browsers drop downloads started in the same instant.
        if (list.length > 1) await new Promise((r) => setTimeout(r, 300));
      } catch (e) {
        errors.push(t('otz_export_failed').replace('{name}', name).replace('{err}', e.message));
      }
    }
    const okCount = list.length - errors.length;
    const ok = okCount === 1 && list.length === 1
      ? [t('otz_exported_one').replace('{file}', lastFile)]
      : okCount > 0 ? [t('otz_exported_many').replace('{n}', String(okCount))] : [];
    if (errors.length) toast('error', [...ok, ...errors]);
    else toast('ok', ok);
  }

  // While the question is up the console sees it as an open dialog (asking), so its live
  // shortcuts (Space = next slide, Enter = go live, ...) don't fire behind it, and its guards
  // (F5 from a clicker never reloads, Ctrl+P never prints the page) keep working. Escape skips.
  let nameInput = $state(null);
  $effect(() => {
    asking = !!conflict;
  });
  $effect(() => {
    if (nameInput) {
      nameInput.focus();
      nameInput.select();
    }
  });
</script>

{#if conflict}
  <Dialog
    open hideClose
    role="alertdialog" title={t('otz_exists_title')} width="480px"
    onClose={() => answer('skip')}
  >
    <form id="otz-form" class="otz-form" onsubmit={(e) => { e.preventDefault(); answer('rename'); }}>
    <p>{t('otz_exists_text').replace('{name}', conflict.theme)}</p>
    <label class="otz-label" for="otz-new-name">{t('otz_new_name')}</label>
    <input id="otz-new-name" class="otz-input" data-autofocus bind:this={nameInput} bind:value={conflict.newName} />
    {#if conflict.nameError}<div class="otz-err">{conflict.nameError}</div>{/if}
    </form>
    {#snippet footer()}
    <Button variant="ghost" size="sm" onclick={() => answer('skip')}>{t('otz_skip')}</Button>
    <Button variant="secondary" size="sm" type="submit" form="otz-form">{t('otz_import_as')}</Button>
    <Button variant="primary" size="sm" onclick={() => answer('replace')}>{t('otz_replace')}</Button>
    {/snippet}
  </Dialog>
{/if}

{#if busy && !conflict}
  <div class="otz-toasts"><div class="otz-toast" role="status">{t('otz_working')}</div></div>
{:else if toasts.length}
  <div class="otz-toasts">
    {#each toasts as ts (ts.id)}
      <div class={['otz-toast', ts.kind === 'error' && 'error']} role={ts.kind === 'error' ? 'alert' : 'status'}>
        <div class="otz-lines">
          {#each ts.lines as line}<div>{line}</div>{/each}
        </div>
        <button class="otz-x" title={t('close')} onclick={() => dismiss(ts.id)}>×</button>
      </div>
    {/each}
  </div>
{/if}

<style>
  .otz-form {
    display: flex;
    flex-direction: column;
    gap: var(--sp-2);
  }
  .otz-form p {
    margin: 0 0 var(--sp-1);
  }
  .otz-label {
    font-size: var(--text-md);
    color: var(--text-2);
  }
  .otz-input {
    width: 100%;
    background: var(--bg);
    border: 1px solid var(--line-strong);
    border-radius: var(--r-sm);
    padding: var(--sp-2) var(--sp-2);
    font-size: var(--text-md);
    outline: none;
  }
  .otz-input:focus {
    border-color: var(--accent);
  }
  .otz-err {
    color: var(--live-text);
    font-size: var(--text-md);
  }
  .otz-toasts {
    position: fixed;
    left: 16px;
    bottom: 16px;
    z-index: var(--z-toast);
    display: flex;
    flex-direction: column;
    gap: var(--sp-2);
    max-width: min(560px, calc(100vw - 32px));
  }
  .otz-toast {
    display: flex;
    align-items: flex-start;
    gap: var(--sp-2);
    padding: var(--sp-2) var(--sp-3);
    background: color-mix(in srgb, var(--ok) 10%, var(--surface-1));
    border: 1px solid color-mix(in srgb, var(--ok) 55%, var(--line-strong));
    border-radius: var(--r-md);
    box-shadow: var(--shadow-overlay);
    font-size: var(--text-md);
    line-height: var(--lh-md);
  }
  .otz-toast.error {
    background: color-mix(in srgb, var(--live) 10%, var(--surface-1));
    border-color: color-mix(in srgb, var(--live) 55%, var(--line-strong));
  }
  .otz-lines {
    display: flex;
    flex-direction: column;
    gap: var(--sp-1);
    overflow-wrap: anywhere;
  }
  .otz-x {
    background: none;
    border: none;
    color: var(--text-2);
    font-size: var(--text-lg);
    line-height: 1;
    padding: 0 var(--sp-1);
  }
</style>
