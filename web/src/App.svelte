<script>
  import { onMount } from 'svelte';
  import { connectWs, snapshot } from './lib/ws.js';
  import { applyLowPower } from './lib/integrations.js';
  import { pageLanguage } from './lib/locales.js';
  import Control from './views/Control.svelte';
  import Display from './views/Display.svelte';
  import Stage from './views/Stage.svelte';
  import Obs from './views/Obs.svelte';
  import Remote from './views/Remote.svelte';
  import Login from './views/Login.svelte';

  let route = $state(normalizePath(location.pathname));

  function normalizePath(p) {
    const clean = (p || '/').replace(/\/+$/, '') || '/';
    if (clean === '/display' || /^\/display\/[a-z0-9][a-z0-9-]*$/.test(clean)) return 'display';
    if (clean === '/__ui') return 'uikit';
    if (clean === '/stage') return 'stage';
    if (clean === '/chords') return 'chords';
    if (clean === '/obs') return 'obs';
    if (clean === '/remote') return 'remote';
    if (clean === '/login') return 'login';
    return 'control';
  }

  // Low-power mode (Settings > General) on every page: console, projector, stage, OBS, phone.
  $effect(() => applyLowPower($snapshot?.settings));

  $effect(() => {
    const lang = $snapshot?.settings?.language;
    if (lang) document.documentElement.lang = pageLanguage(lang);
  });

  onMount(() => {
    // The login page has no access to the live state yet; the UI kit page doesn't need it.
    if (route !== 'login' && route !== 'uikit') connectWs();
    const onPop = () => {
      route = normalizePath(location.pathname);
    };
    window.addEventListener('popstate', onPop);
    return () => window.removeEventListener('popstate', onPop);
  });
</script>

{#if route === 'uikit'}
  {#await import('./views/UiKit.svelte') then { default: UiKit }}<UiKit />{/await}
{:else if route === 'login'}
  <Login />
{:else if route === 'display'}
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
