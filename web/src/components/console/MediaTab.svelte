<script>
  import { untrack } from 'svelte';
  import { api } from '../../lib/api.js';
  import { MPV_FILES, bundledMissingText, missingDeviceText } from '../../lib/media.js';
  import { isAudioFile, volumeOf } from '../../lib/player.js';
  import { MEDIA_KINDS } from '../../lib/console/library.svelte.js';
  import { useConsole } from '../../lib/console/console.svelte.js';
  import Button from '../../lib/ui/Button.svelte';
  import Segmented from '../../lib/ui/Segmented.svelte';
  import FolderLibrary from '../FolderLibrary.svelte';
  import NotPlayed from '../NotPlayed.svelte';
  import PresentationSupport from '../PresentationSupport.svelte';
  import PlaylistsPanel from './PlaylistsPanel.svelte';
  import YouTubeDownload from './YouTubeDownload.svelte';

  const { t, server, library, media, serviceList, drag, youtube } = useConsole();
  let files = $state(null);
  let tree = $state({ folders: [], items: [] });
  const fadeSecs = $derived(server.settings?.fade_out_secs ?? 3);
  // Of what plays, else of what is chosen here.
  const volume = $derived.by(() => {
    const { mpv } = server;
    const chosen = media.path.trim() ? media.audioOnly || isAudioFile(media.path.trim()) : mpv?.audio_only;
    return volumeOf(mpv, mpv?.playing ? mpv.audio_only : chosen);
  });
  // A video from YouTube is in the library now; selected for the console that asked for it.
  $effect(() => {
    const got = youtube.arrived;
    if (!got || !files) return;
    youtube.arrived = null;
    untrack(() => files.reload(got.mine ? got.path : null));
  });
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
  <div class="mpv-trouble"><NotPlayed mpv={server.mpv} {t} /></div>
  <PlaylistsPanel />
{:else if library.mediaKind === 'images'}
  <FolderLibrary kind="images" {t} startDrag={drag.start} endDrag={drag.end} addToService={serviceList.add} textLive={server.liveHasText} />
{:else if library.mediaKind === 'presentations'}
  {#snippet presHeader()}
    <PresentationSupport {t} />
  {/snippet}
  <FolderLibrary kind="presentations" {t} startDrag={drag.start} endDrag={drag.end} addToService={serviceList.add} header={presHeader} />
{:else}
<div class="mpv-trouble">
  {#if server.mpv && !server.mpv.available && !server.mpv.error}
    <div class="hint error-text">{bundledMissingText(t, 'mpv_missing_help', server.mpv.expected_files, MPV_FILES)}</div>
  {/if}
  {#if server.mpv?.error}<div class="hint error-text">{server.mpv.error}</div>{/if}
  {#if server.mpv?.audio_device_missing}
    <div class="hint error-text">{missingDeviceText(t, server.mpv.audio_device_missing)}</div>
  {/if}
  <NotPlayed mpv={server.mpv} item={server.live?.item} {t} />
  {#if server.mpv?.options_failed}<div class="hint error-text">{t('mpv_options_failed')}</div>{/if}
</div>
{#snippet youtubeButton()}
  <Button variant="ghost" size="sm" aria-expanded={youtube.open} onclick={() => (youtube.open = !youtube.open)}>YouTube…</Button>
{/snippet}
{#snippet youtubeDownload()}
  <div class="panel-pad yt-box"><YouTubeDownload /></div>
{/snippet}
<FolderLibrary
  tools={youtubeButton}
  header={youtubeDownload}
  bind:this={files}
  bind:tree
  kind="media"
  itemOf={media.item}
  {t}
  startDrag={drag.start}
  endDrag={drag.end}
  addToService={serviceList.add}
  videoPlaying={!!server.mpv?.playing && !server.mpv.audio_only}
  openLive={!!server.settings?.double_click_to_live}
  onSelect={(m) => (media.path = m.path)}
  onOpen={(m, live) => { media.path = m.path; return media.open(m.path, live); }}
/>
<div class="panel-pad col-gap">
  <div class="row-gap">
    <input class="input" placeholder={t('media_path')} bind:value={media.path} />
    <Button variant="secondary" size="sm"
      class="btn"
      title={t('media_add_to_library')}
      disabled={!media.path.trim() || tree.items.some((m) => m.path === media.path.trim())}
      onclick={async () => {
        try {
          const r = await api.mediaAdd([media.path.trim()]);
          await files.reload();
          media.status = r.added ? t('media_added').replace('{n}', String(r.added)) : t('media_not_added');
        } catch (e) { media.status = e.message; }
      }}
    >+</Button>
  </div>
  {#if media.status}<div class="hint" role="status">{media.status}</div>{/if}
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
    <Button variant="secondary" size="sm" class="btn" title={t('pl_fade_hint').replace('{n}', fadeSecs)} onclick={() => api.mpvFadeOut(fadeSecs * 1000)}>{t('media_fade_out')}</Button>
    <Button variant="danger" size="sm" class="btn danger" onclick={() => api.mpvStop()}>■ {t('media_stop')}</Button>
    <Button variant="secondary" size="sm" class="btn" disabled={!media.path.trim()} onclick={() => serviceList.add(media.item(media.path))}>+ {t('add_to_service')}</Button>
  </div>
  <label class="col-gap">
    <span class="sub-label">{t(volume.label)}: {volume.value}%</span>
    <input
      type="range"
      min="0"
      max="100"
      value={volume.value}
      oninput={(e) => api.mpvVolume(Number(e.target.value), volume.kind)}
    />
  </label>
</div>
{/if}

<style>
  @import './console.css';

  .error-text {
    color: #f87171;
  }
  .mpv-trouble:has(> :global(*)) {
    padding: 8px;
  }
  .yt-box {
    display: flex;
    flex-direction: column;
    gap: 8px;
  }
  .yt-box:not(:has(> :global(*))) {
    display: none;
  }

  /* The Media tab's switch: videos and audio | images | presentations. */
  .media-kinds {
    margin: 8px 8px 0;
    flex-shrink: 0;
  }
</style>
