<script>
  // OpenLP's "Play Slides in Loop" / "Play Slides to End" and "Delay between slides".
  import { api } from '../../lib/api.js';
  import * as icons from '../../lib/icons.js';
  import { useConsole } from '../../lib/console/console.svelte.js';
  import Icon from '../Icon.svelte';
  import LoopDelay from './LoopDelay.svelte';

  const { t, server, serviceList } = useConsole();
</script>

<!-- OpenLP's "Play Slides in Loop" / "Play Slides to End" and "Delay between slides" -->
<button
  class="icon-btn"
  class:active-ico={server.autoLoop.enabled && !server.autoLoop.once}
  title={t('auto_loop_hint')}
  onclick={() => api.setAutoLoop(!(server.autoLoop.enabled && !server.autoLoop.once), serviceList.loopInterval, false)}
>
  <Icon path={icons.mdiRepeat} size={16} />
</button>
<button
  class="icon-btn"
  class:active-ico={server.autoLoop.enabled && server.autoLoop.once}
  title={t('play_to_end_hint')}
  onclick={() => api.setAutoLoop(!(server.autoLoop.enabled && server.autoLoop.once), serviceList.loopInterval, true)}
>
  <Icon path={icons.mdiRepeatOnce} size={16} />
</button>
<LoopDelay />

<style>
  @import './console.css';
</style>
