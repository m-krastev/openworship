<script>
  // Pause (or Continue), Stop and Fade out: the same in the player bar and in the Media tab.
  import { api } from '../lib/api.js';
  import { mdiPause, mdiPlay, mdiStop } from '../lib/icons.js';
  import { useConsole } from '../lib/console/console.svelte.js';
  import Button from '../lib/ui/Button.svelte';

  /** `what`: 'pause' | 'stop' | 'fade'. The rest goes to the button; `iconOnly` puts the word in its title. */
  let { what, iconOnly = false, ...rest } = $props();
  const { t, server } = useConsole();
  const secs = $derived(server.settings?.fade_out_secs ?? 3);
  const button = $derived(
    {
      pause: server.mpv?.paused
        ? { icon: mdiPlay, text: 'player_continue', act: api.mpvTogglePause }
        : { icon: mdiPause, text: 'remote_pause', act: api.mpvTogglePause },
      stop: { icon: mdiStop, text: 'remote_stop', act: api.mpvStop },
      fade: { text: server.mpv?.fading ? 'player_fading' : 'pl_fade', hint: t('pl_fade_hint').replace('{n}', secs), act: () => api.mpvFadeOut(secs * 1000) }
    }[what]
  );
</script>

<Button
  size="sm"
  icon={button.icon}
  {iconOnly}
  title={iconOnly ? t(button.text) : button.hint}
  disabled={!server.mpv?.playing || (what === 'fade' && server.mpv.fading)}
  onclick={() => button.act()}
  {...rest}
  children={iconOnly ? undefined : label}
/>

{#snippet label()}{t(button.text)}{/snippet}
