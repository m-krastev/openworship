<script>
  import { onMount } from 'svelte';
  import { connectWs } from './lib/ws.js';
  import Control from './views/Control.svelte';
  import Display from './views/Display.svelte';
  import Stage from './views/Stage.svelte';
  import Obs from './views/Obs.svelte';
  import Remote from './views/Remote.svelte';

  let route = $state(normalizePath(location.pathname));

  function normalizePath(p) {
    const clean = (p || '/').replace(/\/+$/, '') || '/';
    if (clean === '/display') return 'display';
    if (clean === '/stage') return 'stage';
    if (clean === '/chords') return 'chords';
    if (clean === '/obs') return 'obs';
    if (clean === '/remote') return 'remote';
    return 'control';
  }

  onMount(() => {
    connectWs();
    const onPop = () => {
      route = normalizePath(location.pathname);
    };
    window.addEventListener('popstate', onPop);
    return () => window.removeEventListener('popstate', onPop);
  });
</script>

{#if route === 'display'}
  <Display />
{:else if route === 'stage'}
  <Stage />
{:else if route === 'chords'}
  <Stage chordsPage />
{:else if route === 'obs'}
  <Obs />
{:else if route === 'remote'}
  <Remote />
{:else}
  <Control />
{/if}
