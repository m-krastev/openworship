<script>
  // The player in the Live panel: what plays, a timeline to drag, and play/pause, stop, loop and
  // volume. A song's own audio gets one row less (it sits above the lyrics).
  import { api } from '../lib/api.js';
  import { tr } from '../lib/i18n.js';
  import { formatSecs } from '../lib/timers.js';
  import { playerPosition, playerSubject, playerTime, volumeOf } from '../lib/player.js';
  import { useConsole } from '../lib/console/console.svelte.js';
  import Icon from './Icon.svelte';
  import NotPlayed from './NotPlayed.svelte';
  import { Button } from '../lib/ui/index.js';
  import * as icons from '../lib/icons.js';

  let { mpv, item = null, clockOffset = 0, lang = 'en' } = $props();
  const t = (k) => tr(lang, k);
  const { server } = useConsole();

  let subject = $derived(playerSubject(mpv, item));
  let playing = $derived(!!mpv?.playing);
  let running = $derived(playing && !mpv.paused);
  let volume = $derived(volumeOf(mpv, playing ? mpv.audio_only : subject?.audio));
  let duration = $derived(playing ? mpv.duration || 0 : 0);

  let now = $state(Date.now());
  $effect(() => {
    // Also after every change from the server (a jump, pause), not only on the next tick.
    void mpv;
    now = Date.now();
    if (!running) return;
    const timer = setInterval(() => (now = Date.now()), 500);
    return () => clearInterval(timer);
  });

  // While the handle is dragged the bar shows where it would go; mpv jumps once, on release.
  let dragged = $state(null);
  let position = $derived(dragged ?? playerPosition(mpv, now + clockOffset));

  async function seekTo(value) {
    dragged = value;
    try {
      await api.mpvSeekTo(value);
    } finally {
      dragged = null;
    }
  }

  // Not playing: as the live item will be when it is started again.
  let loops = $derived(!!(playing || !subject?.replay ? mpv?.loop_file : item?.play?.loop));

  let fading = $state(false);
  let fadeSecs = $derived(server.settings?.fade_out_secs ?? 3);
  async function fadeOut() {
    fading = true;
    try {
      await api.mpvFadeOut(fadeSecs * 1000);
    } finally {
      fading = false;
    }
  }

  // After a click or drag the arrow keys belong to the slides again; reached with Tab, they
  // move the handle.
  const release = (e) => {
    const el = e.currentTarget;
    setTimeout(() => el.blur(), 0);
  };
</script>

{#snippet playStop()}
  {#if playing}
    <Button variant="ghost" size="sm" iconOnly class="pb-play" icon={mpv.paused ? icons.mdiPlay : icons.mdiPause} title={mpv.paused ? t('remote_play') : t('remote_pause')} onclick={() => api.mpvTogglePause()} />
  {:else}
    <Button variant="ghost" size="sm" iconOnly class="pb-play" icon={icons.mdiPlay} title={t('remote_play')} disabled={!subject.replay} onclick={() => api.replayLiveMedia()} />
  {/if}
  <Button variant="ghost" size="sm" iconOnly class="pb-stop" icon={icons.mdiStop} title={t('remote_stop')} disabled={!playing} onclick={() => api.mpvStop()} />
{/snippet}

{#if subject || mpv?.not_played}
  <div class="player-bar" role="group" aria-label={t('player_label')}>
    <NotPlayed {mpv} {item} {t} />
    {#if subject}
    <div class="pb-row">
      <Icon path={subject.audio ? icons.mdiMusicNote : icons.mdiFilmstrip} size={15} />
      <span class="pb-name" title={subject.title}>{subject.name}{#if subject.more}<span class="pb-more">{` (+${subject.more})`}</span>{/if}</span>
      <span class="pb-time">{playing ? playerTime(position, duration) : ''}</span>
      {#if subject.song}{@render playStop()}{/if}
    </div>
    {#if subject.playlist}
      <div class="pb-row">
        <span class="pb-name pb-list" title={subject.playlist.name}>{subject.playlist.name}</span>
        <span class="pb-time pb-place">{subject.playlist.position} / {subject.playlist.count}</span>
        <Button variant="secondary" size="xs" class="pb-fade" title={t('pl_fade_hint').replace('{n}', fadeSecs)} disabled={fading} onclick={fadeOut}>{t('pl_fade')}</Button>
      </div>
    {/if}
    <input
      class="pb-seek"
      type="range"
      min="0"
      max={duration || 1}
      step="any"
      style="--done: {duration ? (position / duration) * 100 : 0}%;"
      value={duration ? position : 0}
      disabled={!duration}
      aria-label={t('player_position')}
      aria-valuetext={playerTime(position, duration)}
      title={dragged != null ? formatSecs(dragged) : t('player_position')}
      oninput={(e) => (dragged = Number(e.currentTarget.value))}
      onchange={(e) => seekTo(Number(e.currentTarget.value))}
      onkeydown={(e) => {
        // Five seconds a press: "any" would move by 1% of the file.
        const by = { ArrowLeft: -5, ArrowDown: -5, ArrowRight: 5, ArrowUp: 5, PageDown: -30, PageUp: 30 }[e.key];
        if (!by) return;
        e.preventDefault();
        seekTo(Math.min(Math.max(position + by, 0), Math.max(duration - 1, 0)));
      }}
      onpointerup={release}
    />
    {#if !subject.song}
      <div class="pb-row">
        {#if subject.playlist}
          {@const pl = subject.playlist}
          <Button variant="ghost" size="sm" iconOnly class="pb-prev" icon={icons.mdiSkipPrevious} title={t('pl_previous')} onclick={() => api.playlistPrevious()} />
          {@render playStop()}
          <Button variant="ghost" size="sm" iconOnly class="pb-next" icon={icons.mdiSkipNext} title={t('pl_next')} disabled={!pl.repeat && pl.position >= pl.count} onclick={() => api.playlistNext()} />
          <Button variant="ghost" size="sm" iconOnly class="pb-repeat" icon={icons.mdiRepeat} title={t('pl_repeat_list')} active={pl.repeat} aria-pressed={pl.repeat} onclick={() => api.playlistChange(pl.id, { repeat: !pl.repeat })} />
        {:else}
          {@render playStop()}
          <Button variant="ghost" size="sm" iconOnly class="pb-loop" icon={icons.mdiRepeat} title={t('media_loop')} active={loops} aria-pressed={loops} onclick={() => api.mpvLoop(!loops)} />
        {/if}
        <span class="pb-gap"></span>
        <Icon path={icons.mdiVolumeHigh} size={16} />
        <input
          class="pb-volume"
          type="range"
          min="0"
          max="100"
          value={volume.value}
          aria-label={t(volume.label)}
          title={`${t(volume.label)}: ${volume.value}%`}
          oninput={(e) => api.mpvVolume(Number(e.currentTarget.value), volume.kind)}
          onpointerup={release}
        />
      </div>
    {/if}
    {/if}
  </div>
{/if}

<style>
  .player-bar {
    display: flex;
    flex-direction: column;
    gap: 4px;
    flex-shrink: 0;
    margin: 6px;
    padding: 6px 8px;
    border: 1px solid var(--line);
    border-radius: var(--r-md);
    background: var(--surface-2);
    font-size: var(--text-sm);
  }
  .pb-row {
    display: flex;
    align-items: center;
    gap: 6px;
    min-width: 0;
  }
  .pb-name {
    flex: 1;
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .pb-list,
  .pb-more {
    color: var(--text-2);
  }
  .pb-time {
    flex-shrink: 0;
    color: var(--text-2);
    font-variant-numeric: tabular-nums;
  }
  .pb-gap {
    flex: 1;
  }
  input[type='range'] {
    margin: 0;
    accent-color: var(--accent);
    cursor: pointer;
  }
  input[type='range']:disabled {
    cursor: default;
    opacity: 0.45;
  }
  .pb-seek {
    width: 100%;
    height: 20px;
  }
  .pb-volume {
    width: 96px;
    min-width: 0;
  }
</style>
