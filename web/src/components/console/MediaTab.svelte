<script>
  import { api } from '../../lib/api.js';
  import * as icons from '../../lib/icons.js';
  import { mediaItem } from '../../lib/items.js';
  import { MPV_FILES, bundledMissingText, missingDeviceText } from '../../lib/media.js';
  import { MEDIA_KINDS } from '../../lib/console/library.svelte.js';
  import { useConsole } from '../../lib/console/console.svelte.js';
  import Button from '../../lib/ui/Button.svelte';
  import Field from '../../lib/ui/Field.svelte';
  import Segmented from '../../lib/ui/Segmented.svelte';
  import FolderLibrary from '../FolderLibrary.svelte';
  import PresentationSupport from '../PresentationSupport.svelte';
  import PlaylistsPanel from './PlaylistsPanel.svelte';
  import YouTubeDownload from './YouTubeDownload.svelte';

  const { t, server, library, media, serviceList, drag, youtube } = useConsole();
</script>

<!-- One tab for everything that isn't text: videos and audio (mpv), music playlists, pictures, presentations. -->
<div class="media-kinds">
  <Segmented
    fullWidth
    class="tight"
    ariaLabel={t('media_tab')}
    value={library.mediaKind}
    items={MEDIA_KINDS.map((k) => ({ value: k.id, label: t(k.label) }))}
    onValueChange={library.setMediaKind}
  />
</div>
{#if library.mediaKind === 'music'}
  <PlaylistsPanel />
{:else if library.mediaKind === 'images'}
  <FolderLibrary kind="images" {t} startDrag={drag.start} endDrag={drag.end} addToService={serviceList.add} textLive={server.liveHasText} />
{:else if library.mediaKind === 'presentations'}
  {#snippet presHeader()}
    <PresentationSupport {t} />
  {/snippet}
  <FolderLibrary kind="presentations" {t} startDrag={drag.start} endDrag={drag.end} addToService={serviceList.add} header={presHeader} />
{:else}
<div class="panel-pad col-gap">
  {#if server.mpv && !server.mpv.available && !server.mpv.error}
    <div class="hint error-text">{bundledMissingText(t, 'mpv_missing_help', server.mpv.expected_files, MPV_FILES)}</div>
  {/if}
  {#if server.mpv?.error}<div class="hint error-text">{server.mpv.error}</div>{/if}
  {#if server.mpv?.audio_device_missing}
    <div class="hint error-text">{missingDeviceText(t, server.mpv.audio_device_missing)}</div>
  {/if}
  <div class="row-gap add-row">
    <Button variant="secondary" size="sm" class="btn" onclick={media.pickFiles}>{t('media_add_files')}</Button>
    <Button variant="secondary" size="sm" class="btn" aria-expanded={youtube.open} onclick={() => (youtube.open = !youtube.open)}>YouTube…</Button>
  </div>
  {#if media.status}<div class="hint">{media.status}</div>{/if}
  <YouTubeDownload />
  <Field size="sm" icon={icons.mdiMagnify} type="search" placeholder={t('media_filter')} bind:value={media.query} />
</div>
<div class="list compact-list media-list">
  {#each media.shown as m (m.id)}
    <button
      class="compact-row"
      class:selected={media.path === m.path}
      class:missing={!m.exists}
      draggable="true"
      title={m.exists ? m.path : `${t('media_missing_file')}: ${m.path}`}
      onclick={() => (media.path = m.path)}
      ondblclick={() => { media.path = m.path; media.open(m.path, !!server.settings?.double_click_to_live); }}
      ondragstart={(e) => drag.start(e, { type: 'built', build: () => mediaItem(m.path) })}
      ondragend={drag.end}
      oncontextmenu={(e) => { e.preventDefault(); media.path = m.path; }}
    >
      <span>{m.kind === 'audio' ? '♪' : '▶'}</span>
      {#if m.folder}<span class="row-muted">{m.folder} / </span>{/if}{m.name}
    </button>
  {/each}
  {#if media.list.length === 0}
    <div class="empty-hint">{t('media_empty')}</div>
  {/if}
</div>
<div class="panel-pad col-gap">
  <div class="row-gap">
    <input class="input" placeholder={t('media_path')} bind:value={media.path} />
    <Button variant="secondary" size="sm"
      class="btn"
      title={t('media_add_to_library')}
      disabled={!media.path.trim() || media.list.some((m) => m.path === media.path.trim())}
      onclick={async () => {
        try {
          const r = await api.mediaAdd([media.path.trim()]);
          media.list = await api.mediaLibrary();
          media.status = r.added ? t('media_added').replace('{n}', String(r.added)) : t('media_not_added');
        } catch (e) { media.status = e.message; }
      }}
    >+</Button>
  </div>
  <div class="row-gap">
    <label class="check"><input type="checkbox" bind:checked={media.audioOnly} /> {t('media_audio_only')}</label>
    <label class="check"><input type="checkbox" bind:checked={media.loop} /> {t('media_loop')}</label>
  </div>
  <div class="row-gap wrap">
    <Button variant="primary" size="sm" class="btn primary" disabled={!media.path.trim()} onclick={() => media.open(media.path, true)}>▶ {t('media_play')}</Button>
    <Button variant="secondary" size="sm" class="btn" disabled={!media.path.trim()} onclick={() => media.open(media.path, false)}>{t('preview')}</Button>
    <Button variant="secondary" size="sm" class="btn" onclick={() => api.mpvTogglePause()}>⏯ {t('mpv_pause')}</Button>
    <Button variant="secondary" size="sm" class="btn" onclick={() => api.mpvSeek(-10)}>-10s</Button>
    <Button variant="secondary" size="sm" class="btn" onclick={() => api.mpvSeek(10)}>+10s</Button>
    <Button variant="secondary" size="sm" class="btn" onclick={() => api.mpvFadeOut(1500)}>{t('media_fade_out')}</Button>
    <Button variant="danger" size="sm" class="btn danger" onclick={() => api.mpvStop()}>■ {t('media_stop')}</Button>
    <Button variant="secondary" size="sm" class="btn" disabled={!media.path.trim()} onclick={() => serviceList.add(mediaItem(media.path))}>+ {t('add_to_service')}</Button>
  </div>
  <label class="col-gap">
    <span class="sub-label">{t('media_volume')}: {Math.round(server.mpv?.volume ?? 100)}%</span>
    <input
      type="range"
      min="0"
      max="100"
      value={server.mpv?.volume ?? 100}
      oninput={(e) => api.mpvVolume(Number(e.target.value))}
    />
  </label>
</div>
{/if}

<style>
  @import './console.css';

  .error-text {
    color: #f87171;
  }
  .compact-row.missing {
    opacity: 0.5;
  }
  .media-list {
    max-height: 40vh;
  }
  .add-row > :global(.btn) {
    flex: 1;
  }

  /* The Media tab's switch: videos and audio | images | presentations. */
  .media-kinds {
    margin: 8px 8px 0;
    flex-shrink: 0;
  }
</style>
