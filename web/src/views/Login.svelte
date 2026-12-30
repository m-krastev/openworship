<script>
  // /login: a phone, tablet or other computer logs in once with the network password (or the
  // one-time code in the console's QR code) and is then remembered by a cookie.
  import { onDestroy, onMount } from 'svelte';
  import { tr } from '../lib/i18n.js';
  import { LANGUAGES, loadLocale, startLanguage } from '../lib/locales.js';
  import { authApi, safeNext, waitSeconds } from '../lib/auth.js';

  const params = new URLSearchParams(location.search);
  const mobile = /Mobi|Android|iPhone|iPad/i.test(navigator.userAgent || '');
  const next = safeNext(params.get('next'), mobile ? '/remote' : '/control');
  const pairCode = params.get('pair');

  let lang = $state(startLanguage());
  const t = (k) => tr(lang, k);

  let password = $state('');
  let show = $state(false);
  let busy = $state(false);
  let pairing = $state(false);
  let error = $state('');
  let waitLeft = $state(0);
  let input = $state(null);
  let timer = null;

  let wanted = '';
  async function setLanguage(id) {
    wanted = id;
    await loadLocale(id);
    // Another one was chosen while this one was on its way.
    if (wanted === id) lang = id;
  }

  function go() {
    location.replace(next);
  }

  function startWait(s) {
    waitLeft = s;
    clearInterval(timer);
    if (s <= 0) return;
    timer = setInterval(() => {
      waitLeft = Math.max(0, waitLeft - 1);
      if (waitLeft === 0) {
        clearInterval(timer);
        error = '';
      }
    }, 1000);
  }

  function explain(r) {
    if (r.status === 429) {
      startWait(waitSeconds(r.body));
      return 'wait';
    }
    if (r.body?.error === 'wrong_password') {
      startWait(waitSeconds(r.body));
      return t('login_wrong');
    }
    if (r.body?.error === 'bad_code') return t('login_pair_bad');
    return t('login_failed').replace('{msg}', r.body?.message || `HTTP ${r.status}`);
  }

  async function submit(e) {
    e?.preventDefault();
    if (!password || busy || waitLeft > 0) return;
    busy = true;
    error = '';
    try {
      const r = await authApi.login(password);
      if (r.ok) return go();
      error = explain(r);
      password = '';
      input?.focus();
    } catch {
      error = t('login_offline');
    } finally {
      busy = false;
    }
  }

  onMount(async () => {
    try {
      const st = await authApi.status();
      // Nothing to do here (no password, this computer, or already logged in).
      if (st.logged_in) return go();
    } catch {
      error = t('login_offline');
    }
    if (pairCode) {
      pairing = true;
      try {
        const r = await authApi.pair(pairCode);
        if (r.ok) return go();
        error = explain(r);
      } catch {
        error = t('login_offline');
      }
      pairing = false;
      // Don't try the same code again on reload.
      history.replaceState(null, '', `/login?next=${encodeURIComponent(next)}`);
    }
    input?.focus();
  });
  onDestroy(() => clearInterval(timer));
</script>

<main class="login">
  <form class="card" onsubmit={submit}>
    <div class="brand">OpenWorship</div>
    <h1>{t('login_title')}</h1>

    {#if pairing}
      <p class="intro">{t('login_pairing')}</p>
    {:else}
      <p class="intro">{t('login_intro')}</p>

      <label class="field">
        <span>{t('login_password')}</span>
        <div class="pw">
          <input
            bind:this={input}
            type={show ? 'text' : 'password'}
            bind:value={password}
            autocomplete="current-password"
            autocapitalize="off"
            autocorrect="off"
            spellcheck="false"
            enterkeyhint="go"
            disabled={busy}
          />
          <button type="button" class="toggle" onclick={() => (show = !show)}>{show ? t('login_hide') : t('login_show')}</button>
        </div>
      </label>

      <button class="primary" type="submit" disabled={busy || !password || waitLeft > 0}>
        {busy ? t('login_working') : t('login_button')}
      </button>
    {/if}

    {#if waitLeft > 0}
      <p class="error" role="alert">{t('login_wait').replace('{s}', String(waitLeft))}</p>
    {:else if error && error !== 'wait'}
      <p class="error" role="alert">{error}</p>
    {/if}

    <p class="hint">{t('login_hint_where')}</p>
    <div class="langs">
      <select aria-label="Language" value={lang} onchange={(e) => setLanguage(e.currentTarget.value)}>
        {#each LANGUAGES as l (l.id)}<option value={l.id}>{l.name}</option>{/each}
      </select>
    </div>
  </form>
</main>

<style>
  .login {
    min-height: 100%;
    display: flex;
    align-items: center;
    justify-content: center;
    padding: var(--sp-4) var(--sp-4);
  }
  .card {
    width: min(380px, 100%);
    background: var(--surface-1);
    border: 1px solid var(--line-strong);
    border-radius: var(--r-md);
    padding: var(--sp-6) var(--sp-6) var(--sp-4);
    display: flex;
    flex-direction: column;
    gap: var(--sp-3);
  }
  .brand {
    font-size: var(--text-md);
    font-weight: 600;
    color: var(--accent-hover);
  }
  h1 {
    margin: 0;
    font-size: var(--text-xl);
  }
  .intro,
  .hint {
    margin: 0;
    color: var(--text-2);
    font-size: var(--text-md);
    line-height: var(--lh-md);
  }
  .hint {
    font-size: var(--text-md);
  }
  .field {
    display: flex;
    flex-direction: column;
    gap: var(--sp-2);
    font-size: var(--text-md);
    color: var(--text-2);
  }
  .pw {
    display: flex;
    gap: var(--sp-2);
  }
  .pw input {
    flex: 1;
    min-width: 0;
    background: var(--bg);
    border: 1px solid var(--line-strong);
    border-radius: var(--r-sm);
    padding: var(--sp-3) var(--sp-3);
    font-size: var(--text-lg); /* 16px: phones don't zoom in on focus */
    color: var(--text-1);
  }
  .pw input:focus {
    outline: 2px solid var(--accent);
    outline-offset: -1px;
  }
  .toggle {
    background: var(--surface-3);
    border: 1px solid var(--line-strong);
    border-radius: var(--r-sm);
    padding: 0 var(--sp-3);
    font-size: var(--text-md);
  }
  .primary {
    background: var(--accent);
    border: none;
    border-radius: var(--r-sm);
    padding: var(--sp-3);
    font-size: var(--text-lg);
    font-weight: 600;
    color: var(--on-accent);
  }
  .primary:disabled {
    opacity: 0.55;
    cursor: default;
  }
  .error {
    margin: 0;
    padding: var(--sp-2) var(--sp-3);
    border-radius: var(--r-sm);
    background: var(--live-tint);
    border: 1px solid var(--live-line);
    color: var(--live-text);
    font-size: var(--text-md);
  }
  .langs {
    display: flex;
    justify-content: center;
  }
  .langs select {
    background: var(--surface-3);
    border: 1px solid var(--line-strong);
    border-radius: var(--r-sm);
    padding: var(--sp-2) var(--sp-3);
    font-size: var(--text-lg);
    color: var(--text-1);
  }
</style>
