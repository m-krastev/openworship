<script>
  // /login: a phone, tablet or other computer logs in once with the network password (or the
  // one-time code in the console's QR code) and is then remembered by a cookie.
  import { onDestroy, onMount } from 'svelte';
  import { tr } from '../lib/i18n.js';
  import { authApi, safeNext, waitSeconds } from '../lib/auth.js';

  const params = new URLSearchParams(location.search);
  const mobile = /Mobi|Android|iPhone|iPad/i.test(navigator.userAgent || '');
  const next = safeNext(params.get('next'), mobile ? '/remote' : '/control');
  const pairCode = params.get('pair');

  let lang = $state((navigator.language || '').toLowerCase().startsWith('bg') ? 'bg' : 'en');
  const t = (k) => tr(lang, k);

  let password = $state('');
  let show = $state(false);
  let busy = $state(false);
  let pairing = $state(false);
  let error = $state('');
  let waitLeft = $state(0);
  let input = $state(null);
  let timer = null;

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
      if (st.language === 'bg' || st.language === 'en') lang = st.language;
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
      <button type="button" class:on={lang === 'bg'} onclick={() => (lang = 'bg')}>Български</button>
      <button type="button" class:on={lang === 'en'} onclick={() => (lang = 'en')}>English</button>
    </div>
  </form>
</main>

<style>
  .login {
    min-height: 100%;
    display: flex;
    align-items: center;
    justify-content: center;
    padding: 20px 16px;
  }
  .card {
    width: min(380px, 100%);
    background: var(--panel);
    border: 1px solid var(--border);
    border-radius: var(--r-md);
    padding: 22px 20px 16px;
    display: flex;
    flex-direction: column;
    gap: 12px;
  }
  .brand {
    font-size: var(--text-sm);
    font-weight: 600;
    letter-spacing: 0.06em;
    text-transform: uppercase;
    color: var(--accent-2);
  }
  h1 {
    margin: 0;
    font-size: 1.25rem;
  }
  .intro,
  .hint {
    margin: 0;
    color: var(--muted);
    font-size: var(--text-md);
    line-height: 1.4;
  }
  .hint {
    font-size: var(--text-sm);
  }
  .field {
    display: flex;
    flex-direction: column;
    gap: 6px;
    font-size: var(--text-sm);
    color: var(--muted);
  }
  .pw {
    display: flex;
    gap: 6px;
  }
  .pw input {
    flex: 1;
    min-width: 0;
    background: var(--bg);
    border: 1px solid var(--border);
    border-radius: var(--r-sm);
    padding: 11px 12px;
    font-size: var(--text-lg); /* 16px: phones don't zoom in on focus */
    color: var(--text);
  }
  .pw input:focus {
    outline: 2px solid var(--accent);
    outline-offset: -1px;
  }
  .toggle {
    background: var(--panel-2);
    border: 1px solid var(--border);
    border-radius: var(--r-sm);
    padding: 0 12px;
    font-size: var(--text-sm);
  }
  .primary {
    background: var(--accent);
    border: none;
    border-radius: var(--r-sm);
    padding: 12px;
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
    padding: 8px 10px;
    border-radius: var(--r-sm);
    background: var(--live-tint);
    border: 1px solid var(--live-line);
    color: #fca5a5;
    font-size: var(--text-md);
  }
  .langs {
    display: flex;
    gap: 4px;
    justify-content: center;
  }
  .langs button {
    background: transparent;
    border: none;
    color: var(--muted);
    font-size: var(--text-sm);
    padding: 4px 8px;
    border-radius: var(--r-xs);
  }
  .langs button.on {
    color: var(--text);
    background: var(--panel-2);
  }
</style>
