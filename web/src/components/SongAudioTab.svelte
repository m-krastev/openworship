<script>
  // The song editor's "Audio" tab (OpenLP's "Linked Audio"). `audio`: lib/songAudio.svelte.js.
  import { mdiMusicNote } from '../lib/icons.js';
  import { isLocalConsole } from '../lib/screens.js';
  import Button from '../lib/ui/Button.svelte';
  import Chip from '../lib/ui/Chip.svelte';
  import Icon from './Icon.svelte';

  let { audio, t } = $props();
</script>

<p class="hint">{t('sa_hint')}</p>
<div class="add">
  {#if isLocalConsole}
    <Button size="sm" class="sa-pick" disabled={!audio.ready} onclick={audio.pick}>{t('sa_from_disk')}</Button>
  {/if}
  <Button size="sm" class="sa-library" active={!!audio.library} disabled={!audio.ready} onclick={audio.toggleLibrary}>{t('sa_from_library')}</Button>
  {#if !isLocalConsole}<span class="hint sa-remote">{t('sa_remote_hint')}</span>{/if}
</div>
{#if audio.error}<p class="wrong" role="alert">{audio.error}</p>{/if}

{#if audio.library}
  <div class="library">
    {#each audio.library as m (m.id)}
      <button disabled={!m.exists} title={m.exists ? m.name : t('media_missing_file')} onclick={() => audio.addFromLibrary(m)}>
        <span aria-hidden="true">+</span>
        <span class="name">{m.folder ? `${m.folder} / ` : ''}{m.name}</span>
      </button>
    {:else}
      <p class="hint">{t('sa_library_empty')}</p>
    {/each}
  </div>
{/if}

<ol class="files">
  {#each audio.items as f, i (f.key)}
    <li class="file">
      <Icon path={mdiMusicNote} size={16} />
      <span class="name" title={f.name}>{f.name}</span>
      {#if f.reason}
        <span class="wrong">{t(`sa_why_${f.reason}`)}</span>
      {:else if f.missing}
        <span title={t('sa_missing_title')}><Chip tone="warn">{t('sa_missing')}</Chip></span>
      {:else if f.id == null}
        <Chip>{t('sa_new')}</Chip>
      {/if}
      <Button size="xs" title={t('move_up')} disabled={i === 0} onclick={() => audio.move(i, -1)}>↑</Button>
      <Button size="xs" title={t('move_down')} disabled={i === audio.items.length - 1} onclick={() => audio.move(i, 1)}>↓</Button>
      <Button variant="danger" size="xs" title={t('sa_remove')} onclick={() => audio.remove(i)}>×</Button>
    </li>
  {/each}
</ol>
{#if audio.ready && !audio.items.length}<p class="hint empty">{t('sa_empty')}</p>{/if}
{#if audio.items.length > 1}<p class="hint">{t('sa_openlp_one')}</p>{/if}
{#if audio.removed.length}<p class="hint sa-removed">{t('sa_remove_hint')}</p>{/if}

<style>
  .hint,
  .wrong {
    margin: 0;
    font-size: var(--text-md);
    color: var(--text-2);
  }
  .wrong {
    color: var(--live-text);
  }
  .empty {
    padding: var(--sp-4) 0;
    text-align: center;
  }
  .add {
    display: flex;
    align-items: center;
    flex-wrap: wrap;
    gap: var(--sp-2);
  }
  .library {
    flex-shrink: 0;
    max-height: 190px;
    overflow-y: auto;
    border: 1px solid var(--line-strong);
    border-radius: var(--r-sm);
    padding: var(--sp-1);
  }
  .library button {
    display: flex;
    gap: var(--sp-2);
    width: 100%;
    padding: var(--sp-1) var(--sp-2);
    background: transparent;
    border: 0;
    border-radius: var(--r-sm);
    color: var(--text-1);
    font-size: var(--text-md);
    text-align: left;
  }
  .library button:hover:not(:disabled) {
    background: var(--surface-2);
  }
  .library button:disabled {
    opacity: 0.5;
  }
  .library .hint {
    padding: var(--sp-1) var(--sp-2);
  }
  .files {
    display: flex;
    flex-direction: column;
    gap: var(--sp-2);
    margin: 0;
    padding: 0;
    list-style: none;
  }
  .file {
    display: flex;
    align-items: center;
    gap: var(--sp-2);
    padding: var(--sp-1) var(--sp-2);
    background: var(--bg);
    border: 1px solid var(--line);
    border-radius: var(--r-sm);
    font-size: var(--text-md);
  }
  .name {
    flex: 1;
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .file .wrong {
    flex-shrink: 0;
  }
</style>
