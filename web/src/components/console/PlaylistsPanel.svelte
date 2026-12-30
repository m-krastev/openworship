<script>
  // Media tab > Music: playlists for before and after the service. A click on ▶ starts one; the
  // player in the Live panel then has the track, next / previous and "Fade out".
  import { mdiDotsHorizontal } from '@mdi/js';
  import * as icons from '../../lib/icons.js';
  import { api } from '../../lib/api.js';
  import { isLocalConsole } from '../../lib/screens.js';
  import { useConsole } from '../../lib/console/console.svelte.js';
  import Icon from '../Icon.svelte';
  import Button from '../../lib/ui/Button.svelte';
  import Dialog from '../../lib/ui/Dialog.svelte';
  import Field from '../../lib/ui/Field.svelte';
  import Menu from '../../lib/ui/Menu.svelte';
  import MenuItem from '../../lib/ui/MenuItem.svelte';

  const { t, playlists, media } = useConsole();

  let menu = $state(null); // { x, y, p }
  const at = $derived(playlists.selected?.tracks.findIndex((x) => x.id === playlists.track) ?? -1);

  function openMenu(e, p) {
    e.preventDefault();
    playlists.select(p.id);
    const box = e.currentTarget.getBoundingClientRect();
    menu = e.type === 'contextmenu' ? { x: e.clientX, y: e.clientY, p } : { x: box.left, y: box.bottom + 2, p };
  }
</script>

<div class="panel-pad col-gap">
  <Button variant="secondary" size="sm" class="pl-new" onclick={() => (playlists.naming = { id: null, name: '' })}>{t('pl_new')}…</Button>
  {#if playlists.status}<div class="hint" role="status">{playlists.status}</div>{/if}
</div>

{#if playlists.list.length}
  <div class="pl-lists">
    {#each playlists.list as p (p.id)}
      <div class="list-row pl-row" class:selected={p.id === playlists.selectedId} oncontextmenu={(e) => openMenu(e, p)} role="group" aria-label={p.name}>
        {#if playlists.playing?.id === p.id}
          <Button variant="ghost" size="sm" iconOnly class="pl-stop" icon={icons.mdiStop} title={t('pl_stop')} onclick={() => api.mpvStop()} />
        {:else}
          <Button variant="ghost" size="sm" iconOnly class="pl-play" icon={icons.mdiPlay} title={t('pl_play')} disabled={!p.tracks.length} onclick={() => playlists.play(p.id)} />
        {/if}
        <button class="pl-name" title={p.name} onclick={() => playlists.select(p.id)}>{p.name}</button>
        <span class="row-muted">{p.tracks.length}</span>
        <Button variant="ghost" size="sm" iconOnly class="pl-more" icon={mdiDotsHorizontal} title={t('pl_more')} aria-haspopup="menu" onclick={(e) => openMenu(e, p)} />
      </div>
    {/each}
  </div>
{:else if playlists.loaded}
  <div class="empty-hint">{t('pl_empty')}</div>
{/if}

{#if playlists.selected}
  {@const p = playlists.selected}
  <div class="pl-tools">
    <Button variant="secondary" size="sm" class="pl-add" onclick={playlists.openPicker}>{t('pl_add')}…</Button>
    <span class="pl-gap"></span>
    <button class="icon-btn" title={t('pl_up')} aria-label={t('pl_up')} disabled={at < 1} onclick={() => playlists.move(-1)}><Icon path={icons.mdiArrowUp} size={16} /></button>
    <button class="icon-btn" title={t('pl_down')} aria-label={t('pl_down')} disabled={at < 0 || at >= p.tracks.length - 1} onclick={() => playlists.move(1)}><Icon path={icons.mdiArrowDown} size={16} /></button>
    <button class="icon-btn" title={t('pl_take_out')} aria-label={t('pl_take_out')} disabled={at < 0} onclick={playlists.takeOut}><Icon path={icons.mdiClose} size={16} /></button>
  </div>
  <div class="list compact-list pl-tracks">
    {#each p.tracks as tr (tr.id)}
      {@const heard = playlists.playing?.track === tr.id}
      <button
        class="compact-row"
        class:selected={tr.id === playlists.track}
        class:missing={!tr.exists}
        title={tr.exists ? tr.name : `${t('pl_missing')}: ${tr.name}`}
        aria-current={heard ? 'true' : undefined}
        onclick={() => (playlists.track = tr.id)}
        ondblclick={() => tr.exists && playlists.play(p.id, tr.id)}
      >
        <span class="pl-mark" class:heard><Icon path={heard ? icons.mdiVolumeHigh : icons.mdiMusicNote} size={16} /></span>
        <span class="pl-file">{tr.name}</span>
      </button>
    {:else}
      <div class="empty-hint">{t('pl_no_tracks')}</div>
    {/each}
  </div>
  <div class="panel-pad pl-options">
    <label class="check"><input type="checkbox" checked={p.shuffle} onchange={(e) => playlists.setOption({ shuffle: e.currentTarget.checked })} /> {t('pl_shuffle')}</label>
    <label class="check"><input type="checkbox" checked={p.repeat} onchange={(e) => playlists.setOption({ repeat: e.currentTarget.checked })} /> {t('pl_repeat')}</label>
    <span class="pl-gap"></span>
    <Button variant="ghost" size="sm" iconOnly class="pl-from" icon={icons.mdiPlay} title={t('pl_play_from')} disabled={at < 0 || !p.tracks[at].exists} onclick={() => playlists.play(p.id, playlists.track)} />
  </div>
{/if}

{#if menu}
  {#key menu}
    <Menu at={menu} onClose={() => (menu = null)}>
      <MenuItem icon={icons.mdiPencilOutline} onclick={() => { const { p } = menu; menu = null; playlists.naming = { id: p.id, name: p.name }; }}>{t('pl_rename')}…</MenuItem>
      <MenuItem icon={icons.mdiDeleteOutline} danger onclick={() => { const { p } = menu; menu = null; playlists.remove(p); }}>{t('pl_delete')}…</MenuItem>
    </Menu>
  {/key}
{/if}

{#if playlists.naming}
  <Dialog open title={playlists.naming.id ? t('pl_rename') : t('pl_new')} width="420px" closeLabel={t('close')} onClose={() => (playlists.naming = null)}>
    <Field label={t('pl_name')} maxlength="100" data-autofocus bind:value={playlists.naming.name} onkeydown={(e) => { if (e.key === 'Enter') { e.preventDefault(); playlists.saveName(); } }} />
    {#snippet footer()}
      <Button variant="ghost" size="sm" onclick={() => (playlists.naming = null)}>{t('cancel')}</Button>
      <Button variant="primary" size="sm" disabled={!playlists.naming.name.trim()} onclick={playlists.saveName}>{t('save')}</Button>
    {/snippet}
  </Dialog>
{/if}

{#if playlists.picking}
  <Dialog open title={t('pl_add')} width="560px" height="520px" flush closeLabel={t('close')} onClose={() => (playlists.picking = null)}>
    <div class="panel-pad">
      <p class="dialog-subject"><span>{playlists.selected?.name}</span></p>
      <Field size="sm" icon={icons.mdiMagnify} type="search" placeholder={t('media_filter')} data-autofocus bind:value={playlists.picking.query} />
      {#if media.status}<div class="hint pl-pick-status" role="status">{media.status}</div>{/if}
    </div>
    <div class="list compact-list pl-pick">
      {#each playlists.audioShown as m (m.id)}
        <label class="compact-row" class:missing={!m.exists} title={m.exists ? m.name : `${t('pl_missing')}: ${m.name}`}>
          <input type="checkbox" checked={playlists.picking.ids.includes(m.id)} onchange={() => playlists.togglePick(m.id)} />
          <span class="pl-file">{#if m.folder}<span class="row-muted">{m.folder} / </span>{/if}{m.name}</span>
        </label>
      {:else}
        {#if !playlists.audio.length}<div class="empty-hint">{t('pl_library_empty')}</div>{/if}
      {/each}
    </div>
    {#snippet footer()}
      <!-- The system's file dialog opens on the OpenWorship computer: no use on a phone. -->
      <span class="foot-left">{#if isLocalConsole}<Button variant="secondary" size="sm" class="pl-files" onclick={playlists.pickFiles}>{t('media_add_files')}</Button>{/if}</span>
      <Button variant="ghost" size="sm" onclick={() => (playlists.picking = null)}>{t('cancel')}</Button>
      <Button variant="primary" size="sm" class="pl-add-picked" disabled={!playlists.picking.ids.length} onclick={playlists.addPicked}>{t('pl_add_n').replace('{n}', playlists.picking.ids.length)}</Button>
    {/snippet}
  </Dialog>
{/if}

<style>
  @import './console.css';

  .pl-lists {
    flex: 0 1 auto;
    max-height: 32%;
    overflow-y: auto;
    padding: 0 var(--sp-2);
  }
  .pl-row {
    padding-right: var(--sp-1);
  }
  .pl-row.selected {
    background: var(--accent-tint);
  }
  .pl-name {
    flex: 1;
    min-width: 0;
    height: 32px;
    padding: 0 var(--sp-1);
    border: 0;
    background: transparent;
    color: var(--text-1);
    text-align: left;
    font-size: var(--text-md);
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .pl-tools {
    display: flex;
    align-items: center;
    gap: var(--sp-1);
    margin-top: var(--sp-2);
    padding: var(--sp-1) var(--sp-2);
    border-top: 1px solid var(--line);
  }
  .pl-gap {
    flex: 1;
  }
  .pl-options {
    display: flex;
    align-items: center;
    gap: var(--sp-3);
    border-top: 1px solid var(--line);
  }
  .pl-file {
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
  }
  .pl-mark {
    display: inline-flex;
    flex-shrink: 0;
    color: var(--text-3);
  }
  .pl-mark.heard {
    color: var(--accent-hover);
  }
  .compact-row.missing {
    opacity: 0.5;
  }
  .pl-pick-status {
    margin-top: var(--sp-2);
  }
  .pl-tracks,
  .pl-pick {
    min-height: 0;
  }
  .pl-pick .compact-row {
    cursor: pointer;
  }
</style>
