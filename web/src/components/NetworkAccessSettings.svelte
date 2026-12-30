<script>
  // Settings > Network access: the password for other devices, whether the read-only screens
  // need it, and the devices that are logged in. Only on the computer running OpenWorship.
  // Everything here is saved at once, and none of it is part of the settings draft, so state
  // updates from the server never touch what is being typed.
  import { onDestroy, onMount } from 'svelte';
  import { tr } from '../lib/i18n.js';
  import { languageTag } from '../lib/locales.js';
  import { ask } from '../lib/ask.js';
  import { authApi, portError } from '../lib/auth.js';
  import { api } from '../lib/api.js';
  import Button from '../lib/ui/Button.svelte';

  let { lang = 'en' } = $props();
  const t = (k) => tr(lang, k);

  let info = $state(null); // GET /api/auth/settings
  let localOnly = $state(false);
  let pw1 = $state('');
  let pw2 = $state('');
  let logoutAll = $state(false);
  let busy = $state(false);
  let msg = $state('');
  let msgBad = $state(false);
  let editing = $state(null); // device id being renamed
  let editLabel = $state('');
  let timer = null;

  // With a password, each picture carries its own one-time code (5 minutes): a new picture when
  // the password is set or removed.
  let passwordSet = $derived(!!info?.password_set);
  let qrKey = $derived((passwordSet, Date.now()));

  let minLen = $derived(info?.min_password ?? 6);

  // Port: GET /api/server/port ({ running, saved, default, fixed, problem: { port, message } }) and
  // this computer's address on the network (for the phone remote).
  let port = $state(null);
  let portText = $state('');
  let remoteUrl = $state('');
  let lyricsUrl = $state('');
  let portMsg = $state('');
  let portBad = $state(false);
  let portSuggest = $state(null); // a port to use instead of a taken one
  const portErrors = { port_low: 'net_port_low', port_blocked: 'net_port_blocked', port_in_use: 'net_port_in_use' };
  let portNext = $derived(port?.saved ?? port?.default);
  // The wanted port could not be used at the start (and no other was chosen since).
  let portElsewhere = $derived(!port?.fixed && !!port?.problem && port.problem.port === portNext);
  // The port is at the bottom of the page: its message must not stay out of sight.
  const reveal = (el) => el.scrollIntoView({ block: 'nearest' });

  async function loadPort() {
    port = await authApi.port().catch(() => null);
    if (port) portText = String(port.saved ?? port.default);
    const i = await api.info().catch(() => null);
    remoteUrl = i?.urls?.remote || '';
    lyricsUrl = i?.urls?.lyrics || '';
  }

  async function savePort(value) {
    portMsg = '';
    portBad = false;
    portSuggest = null;
    const n = value == null ? null : Number(value);
    if (n != null && !(Number.isInteger(n) && n >= 1 && n <= 65535)) {
      portMsg = t('net_port_low');
      portBad = true;
      return;
    }
    busy = true;
    try {
      port = await authApi.setPort(n);
      portText = String(port.saved ?? port.default);
      portMsg = t('net_port_saved').replace('{n}', String(port.saved ?? port.default));
    } catch (e) {
      const { code, suggest } = portError(e.message);
      portSuggest = suggest;
      const text = suggest ? 'net_port_in_use_try' : portErrors[code];
      portMsg = text
        ? t(text).replace('{p}', String(n ?? port.default)).replace('{n}', String(suggest))
        : t('error_msg').replace('{msg}', e.message);
      portBad = true;
    } finally {
      busy = false;
    }
  }

  async function load() {
    const r = await authApi.settings().catch(() => null);
    if (!r) return;
    if (r.status === 403) {
      localOnly = true;
      return;
    }
    if (r.ok) info = r.body;
  }

  onMount(() => {
    load();
    loadPort();
    // Keep "last seen" fresh while the tab is open.
    timer = setInterval(() => {
      if (!editing) load();
    }, 15000);
  });
  onDestroy(() => clearInterval(timer));

  function say(text, bad = false) {
    msg = text;
    msgBad = bad;
  }

  async function run(fn, okText) {
    busy = true;
    say('');
    try {
      info = await fn();
      if (okText) say(okText);
      return true;
    } catch (e) {
      say(t('error_msg').replace('{msg}', e.message), true);
      return false;
    } finally {
      busy = false;
    }
  }

  async function savePassword() {
    if (pw1.length < minLen) return say(t('net_too_short').replace('{n}', String(minLen)), true);
    if (pw1 !== pw2) return say(t('net_mismatch'), true);
    if (await run(() => authApi.setPassword(pw1, logoutAll), t('net_password_saved'))) {
      pw1 = '';
      pw2 = '';
      logoutAll = false;
    }
  }

  async function removePassword() {
    if (!(await ask(t('net_confirm_remove'), t('net_remove_password')))) return;
    await run(() => authApi.setPassword(null, logoutAll), t('net_password_removed'));
    logoutAll = false;
  }

  function startRename(d) {
    editing = d.id;
    editLabel = d.label;
  }

  async function saveRename() {
    const id = editing;
    if (!editLabel.trim()) return;
    if (await run(() => authApi.renameDevice(id, editLabel))) editing = null;
  }

  async function removeAll() {
    if (!(await ask(t('net_confirm_remove_all'), t('net_logout_all')))) return;
    await run(() => authApi.removeAllDevices());
  }

  function when(iso) {
    if (!iso) return '';
    const d = new Date(iso);
    if (isNaN(d)) return iso;
    return d.toLocaleString(languageTag(lang), { dateStyle: 'medium', timeStyle: 'short' });
  }
</script>

{#if portElsewhere}
  <p class="ow-banner warn">
    {t(port.problem.message ? 'net_port_problem' : 'net_port_taken')
      .replace('{saved}', String(port.problem.port)).replace('{msg}', port.problem.message).replace('{n}', String(port.running))}
  </p>
{/if}

<h4 class="ow-sec">{t('qr_title')}</h4>
<div class="ow-card ow-card-pad qr-row">
  <img src={`/api/qr.svg?k=${qrKey}`} alt={t('qr_code')} class="qr-small" />
  <div class="qr-text">
    <span>{t('qr_hint')}</span>
    {#if remoteUrl}<code class="ow-kv-code">{remoteUrl}</code>{/if}
    {#if info?.password_set}<span class="ow-note">{t('qr_pair_hint')}</span>{/if}
  </div>
</div>

<h4 class="ow-sec">{t('net_access')}</h4>
{#if localOnly}
  <div class="ow-card ow-card-pad">
    <p class="ow-note" style="margin: 0;">{t('net_local_only')}</p>
  </div>
{:else if info}
  {#if info.unreadable}
    <p class="ow-banner warn">{t('net_unreadable')}</p>
  {:else if info.password_set}
    <p class="ow-banner ok">{t('net_protected')}</p>
  {:else}
    <p class="ow-banner warn">{t('net_open_warning')}</p>
  {/if}

  <div class="ow-card">
    <div class="ow-row ow-stack">
      <div class="ow-row-text">
        <span class="ow-row-title">{t('net_password')}</span>
        <span class="ow-row-hint">{t('net_password_hint').replace('{n}', String(minLen))}</span>
      </div>
      <form class="pw-form" onsubmit={(e) => { e.preventDefault(); savePassword(); }}>
        <div class="pw-inputs">
          <input class="ow-input" type="password" autocomplete="new-password" placeholder={t('net_new_password')} bind:value={pw1} />
          <input class="ow-input" type="password" autocomplete="new-password" placeholder={t('net_confirm_password')} bind:value={pw2} />
        </div>
        {#if info.password_set}
          <label class="pw-logout-check">
            <input class="ow-switch" type="checkbox" bind:checked={logoutAll} />
            <span>{t('net_logout_all')}</span>
          </label>
        {/if}
        <div class="ow-actions">
          <Button variant="primary" size="sm" class="primary" type="submit" disabled={busy || !pw1}>
            {info.password_set ? t('net_change_password') : t('net_set_password')}
          </Button>
          {#if info.password_set}
            <Button variant="secondary" size="sm" disabled={busy} onclick={removePassword}>{t('net_remove_password')}</Button>
          {/if}
        </div>
      </form>
    </div>

    <label class="ow-row ow-row-click">
      <span class="ow-row-text">
        <span class="ow-row-title">{t('net_viewers')}</span>
        <span class="ow-row-hint">{t('net_viewers_hint')}</span>
      </span>
      <input
        class="ow-switch"
        type="checkbox"
        checked={info.allow_viewers}
        disabled={busy}
        onchange={(e) => run(() => authApi.setViewers(e.currentTarget.checked))}
      />
    </label>

    {#if port}
      <div class="ow-row net-port-block">
        <div class="ow-row-text">
          <span class="ow-row-title">{t('net_port')}</span>
          <span class="ow-row-hint">{t('net_port_now').replace('{n}', String(port.running))} {t('net_port_hint')}</span>
        </div>
        <form class="port-form" onsubmit={(e) => { e.preventDefault(); savePort(portText); }}>
          <input class="ow-input port-num" type="number" min="1" max="65535" inputmode="numeric" aria-label={t('net_port')} bind:value={portText} />
          <Button variant="primary" size="sm" class="primary" type="submit" disabled={busy || String(portText) === String(port.saved ?? port.default)}>{t('net_port_save')}</Button>
          {#if port.saved != null}
            <Button variant="secondary" size="sm" disabled={busy} onclick={() => savePort(null)}>{t('net_port_default').replace('{n}', String(port.default))}</Button>
          {/if}
        </form>
      </div>
    {/if}
  </div>

  {#if port?.fixed}
    <p class="ow-banner warn">{t('net_port_fixed').replace('{n}', String(port.fixed))}</p>
  {:else if port && !portElsewhere && portNext !== port.running && !portMsg}
    <p class="ow-banner ok">{t('net_port_pending').replace('{n}', String(portNext))}</p>
  {/if}
  {#if portMsg}
    <p class="ow-banner" class:warn={portBad} class:ok={!portBad} role="status" use:reveal>
      {portMsg}
      {#if portSuggest}
        <Button variant="secondary" size="sm" disabled={busy} onclick={() => savePort(portSuggest)}>{t('net_port_use').replace('{n}', String(portSuggest))}</Button>
      {/if}
    </p>
  {/if}

  <h4 class="ow-sec">{t('lyr_title')}</h4>
  {#if info.lyrics && !info.password_set}
    <p class="ow-banner warn">{t('lyr_no_password')}</p>
  {/if}
  <div class="ow-card">
    <label class="ow-row ow-row-click">
      <span class="ow-row-text">
        <span class="ow-row-title">{t('lyr_switch')}</span>
        <span class="ow-row-hint">{t('lyr_switch_hint')}</span>
      </span>
      <input
        class="ow-switch"
        type="checkbox"
        checked={info.lyrics}
        disabled={busy}
        data-testid="lyrics-switch"
        onchange={(e) => run(() => authApi.setLyrics(e.currentTarget.checked))}
      />
    </label>
    {#if info.lyrics}
      <div class="ow-row qr-row lyrics-qr">
        <img src="/api/qr.svg?page=lyrics" alt={t('qr_code')} class="qr-small" />
        <div class="qr-text">
          <span>{t('lyr_qr_hint')}</span>
          {#if lyricsUrl}<code class="ow-kv-code">{lyricsUrl}</code>{/if}
        </div>
      </div>
    {/if}
  </div>

  <h4 class="ow-sec">{t('net_devices')}</h4>
  <div class="ow-card">
    {#if info.devices.length === 0}
      <div class="ow-row">
        <span class="ow-row-hint">{t('net_devices_none')}</span>
      </div>
    {:else}
      {#each info.devices as d (d.id)}
        <div class="ow-row">
          {#if editing === d.id}
            <form class="rename" onsubmit={(e) => { e.preventDefault(); saveRename(); }}>
              <!-- svelte-ignore a11y_autofocus -->
              <input class="ow-input" maxlength="60" bind:value={editLabel} autofocus />
              <Button variant="primary" size="sm" class="primary" type="submit" disabled={busy}>{t('net_save_name')}</Button>
              <Button variant="secondary" size="sm" onclick={() => (editing = null)}>{t('cancel')}</Button>
            </form>
          {:else}
            <div class="ow-row-text">
              <span class="ow-row-title" style="font-weight: 600;">{d.label}</span>
              <span class="ow-row-hint">
                {t('net_device_created')}: {when(d.created)} · {t('net_device_seen')}: {when(d.last_seen)}{d.last_ip ? ` · ${d.last_ip}` : ''}
              </span>
            </div>
            <div class="dev-btns">
              <Button variant="secondary" size="sm" disabled={busy} onclick={() => startRename(d)}>{t('net_rename')}</Button>
              <Button variant="danger" size="sm" class="danger" disabled={busy} onclick={() => run(() => authApi.removeDevice(d.id))}>{t('net_remove')}</Button>
            </div>
          {/if}
        </div>
      {/each}
      <div class="ow-row">
        <span class="ow-row-hint"></span>
        <Button variant="danger" size="sm" class="danger" disabled={busy} onclick={removeAll}>{t('net_remove_all')}</Button>
      </div>
    {/if}
  </div>

  {#if msg}
    <p class="ow-banner" class:warn={msgBad} class:ok={!msgBad} role="status">{msg}</p>
  {/if}

  {#if info.store_path}
    <details class="ow-details">
      <summary>{t('settings_storage_details')}</summary>
      <code>{info.store_path}</code>
    </details>
  {/if}
{/if}

<style>
  .qr-row {
    display: flex;
    align-items: center;
    gap: var(--sp-4);
  }
  .lyrics-qr {
    justify-content: flex-start;
  }
  .qr-small {
    width: 116px;
    height: 116px;
    flex-shrink: 0;
    border-radius: var(--r-sm);
    background: #fff;
  }
  .qr-text {
    display: flex;
    flex-direction: column;
    gap: var(--sp-2);
    min-width: 0;
    font-size: var(--text-md);
  }
  .pw-form {
    display: flex;
    flex-direction: column;
    gap: var(--sp-2);
  }
  .pw-inputs {
    display: grid;
    grid-template-columns: 1fr 1fr;
    gap: var(--sp-2);
  }
  .pw-logout-check {
    display: inline-flex;
    align-items: center;
    gap: var(--sp-2);
    font-size: var(--text-md);
    color: var(--text-1);
    cursor: pointer;
  }
  .net-port-block {
    flex-wrap: wrap;
  }
  .port-form {
    display: flex;
    gap: var(--sp-2);
    align-items: center;
    flex-shrink: 0;
  }
  .port-num {
    width: 96px;
  }
  .dev-btns {
    display: flex;
    gap: var(--sp-2);
    flex-shrink: 0;
  }
  .rename {
    flex: 1;
    display: flex;
    gap: var(--sp-2);
  }
</style>
