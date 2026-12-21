<script>
  // Settings > Network access: the password for other devices, whether the read-only screens
  // need it, and the devices that are logged in. Only on the computer running OpenWorship.
  // Everything here is saved at once (not with OK / Apply), and none of it is part of the
  // settings draft, so state updates from the server never touch what is being typed.
  import { onDestroy, onMount } from 'svelte';
  import { tr } from '../lib/i18n.js';
  import { authApi } from '../lib/auth.js';
  import { api } from '../lib/api.js';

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

  let minLen = $derived(info?.min_password ?? 6);

  // Port: GET /api/server/port ({ running, saved, default, fixed, problem }) and this computer's
  // address on the network (for the example address).
  let port = $state(null);
  let portText = $state('');
  let ip = $state('');
  let portMsg = $state('');
  let portBad = $state(false);
  const portErrors = { port_low: 'net_port_low', port_blocked: 'net_port_blocked', port_in_use: 'net_port_in_use' };

  function baseUrl(host, p) {
    return p === 80 ? `http://${host}` : `http://${host}:${p}`;
  }

  async function loadPort() {
    port = await authApi.port().catch(() => null);
    if (port) portText = String(port.saved ?? port.default);
    const i = await api.info().catch(() => null);
    ip = i?.local_ip || location.hostname;
  }

  async function savePort(value) {
    portMsg = '';
    portBad = false;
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
      portMsg = portErrors[e.message] ? t(portErrors[e.message]) : t('error_msg').replace('{msg}', e.message);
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
    if (!confirm(t('net_confirm_remove'))) return;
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
    if (!confirm(t('net_confirm_remove_all'))) return;
    await run(() => authApi.removeAllDevices());
  }

  function when(iso) {
    if (!iso) return '';
    const d = new Date(iso);
    if (isNaN(d)) return iso;
    return d.toLocaleString(lang === 'bg' ? 'bg-BG' : 'en-GB', { dateStyle: 'medium', timeStyle: 'short' });
  }
</script>

<h4>{t('settings_tab_network')}</h4>
{#if localOnly}
  <p class="hint">{t('net_local_only')}</p>
{:else if info}
  <p class="hint">{t('net_intro')}</p>
  {#if info.unreadable}
    <p class="banner warn">{t('net_unreadable')}</p>
  {:else if info.password_set}
    <p class="banner ok">{t('net_protected')}</p>
  {:else}
    <p class="banner warn">{t('net_open_warning')}</p>
  {/if}

  <h4>{t('net_password')}</h4>
  <form class="pw-form" onsubmit={(e) => { e.preventDefault(); savePassword(); }}>
    <input class="dlg-input" type="password" autocomplete="new-password" placeholder={t('net_new_password')} bind:value={pw1} />
    <input class="dlg-input" type="password" autocomplete="new-password" placeholder={t('net_confirm_password')} bind:value={pw2} />
    <p class="hint">{t('net_password_hint').replace('{n}', String(minLen))}</p>
    {#if info.password_set}
      <label class="field-check">
        <input type="checkbox" bind:checked={logoutAll} />
        <span>{t('net_logout_all')}</span>
      </label>
      <p class="hint indent">{t('net_logout_all_hint')}</p>
    {/if}
    <div class="row">
      <button class="btn-sm primary" type="submit" disabled={busy || !pw1}>
        {info.password_set ? t('net_change_password') : t('net_set_password')}
      </button>
      {#if info.password_set}
        <button class="btn-sm" type="button" disabled={busy} onclick={removePassword}>{t('net_remove_password')}</button>
      {/if}
    </div>
  </form>

  <label class="field-check">
    <input
      type="checkbox"
      checked={info.allow_viewers}
      disabled={busy}
      onchange={(e) => run(() => authApi.setViewers(e.currentTarget.checked))}
    />
    <span>{t('net_viewers')}</span>
  </label>
  <p class="hint indent">{t('net_viewers_hint')}</p>

  {#if port}
    <h4>{t('net_port')}</h4>
    <p class="hint">{t('net_port_intro').replace('{url}', baseUrl(ip, port.running) + '/remote')}</p>
    {#if port.fixed}
      <p class="banner warn">{t('net_port_fixed').replace('{n}', String(port.fixed))}</p>
    {:else if port.problem}
      <p class="banner warn">
        {t('net_port_problem').replace('{saved}', String(port.saved)).replace('{msg}', port.problem).replace('{n}', String(port.running))}
      </p>
    {:else if (port.saved ?? port.default) !== port.running && !portMsg}
      <p class="banner ok">{t('net_port_pending').replace('{n}', String(port.saved ?? port.default))}</p>
    {/if}
    <form class="port-form" onsubmit={(e) => { e.preventDefault(); savePort(portText); }}>
      <input class="dlg-input port" type="number" min="1" max="65535" inputmode="numeric" aria-label={t('net_port')} bind:value={portText} />
      <button class="btn-sm primary" type="submit" disabled={busy || String(portText) === String(port.saved ?? port.default)}>{t('net_port_save')}</button>
      {#if port.saved != null}
        <button class="btn-sm" type="button" disabled={busy} onclick={() => savePort(null)}>{t('net_port_default').replace('{n}', String(port.default))}</button>
      {/if}
    </form>
    {#if portMsg}
      <p class="banner" class:warn={portBad} class:ok={!portBad} role="status">{portMsg}</p>
    {/if}
    <p class="hint">{t('net_port_hint').replace('{ip}', ip)}</p>
  {/if}

  <h4>{t('net_devices')}</h4>
  {#if info.devices.length === 0}
    <p class="hint">{t('net_devices_none')}</p>
  {:else}
    <div class="devices">
      {#each info.devices as d (d.id)}
        <div class="device">
          {#if editing === d.id}
            <form class="rename" onsubmit={(e) => { e.preventDefault(); saveRename(); }}>
              <!-- svelte-ignore a11y_autofocus -->
              <input class="dlg-input" maxlength="60" bind:value={editLabel} autofocus />
              <button class="btn-sm primary" type="submit" disabled={busy}>{t('net_save_name')}</button>
              <button class="btn-sm" type="button" onclick={() => (editing = null)}>{t('cancel')}</button>
            </form>
          {:else}
            <div class="dev-main">
              <strong>{d.label}</strong>
              <span class="dev-meta">
                {t('net_device_created')}: {when(d.created)} · {t('net_device_seen')}: {when(d.last_seen)}{d.last_ip ? ` · ${d.last_ip}` : ''}
              </span>
            </div>
            <div class="dev-btns">
              <button class="btn-sm" disabled={busy} onclick={() => startRename(d)}>{t('net_rename')}</button>
              <button class="btn-sm danger" disabled={busy} onclick={() => run(() => authApi.removeDevice(d.id))}>{t('net_remove')}</button>
            </div>
          {/if}
        </div>
      {/each}
    </div>
    <div class="row">
      <button class="btn-sm danger" disabled={busy} onclick={removeAll}>{t('net_remove_all')}</button>
    </div>
  {/if}

  {#if msg}
    <p class="banner" class:warn={msgBad} class:ok={!msgBad} role="status">{msg}</p>
  {/if}
  <p class="hint small">
    {t('net_saves_at_once')}
    {#if info.store_path}{t('net_saved_at')} <code>{info.store_path}</code>{/if}
  </p>
{/if}

<style>
  h4 {
    margin: 8px 0 2px;
    font-size: 0.86rem;
    color: #cbd5e1;
    border-bottom: 1px solid #232c40;
    padding-bottom: 4px;
  }
  h4:first-child {
    margin-top: 0;
  }
  .hint {
    font-size: 0.82rem;
    color: #94a3b8;
    margin: 0;
  }
  .hint.indent {
    margin-left: 26px;
  }
  .hint.small {
    font-size: 0.76rem;
  }
  .hint code {
    word-break: break-all;
    color: #93c5fd;
  }
  .banner {
    margin: 0;
    padding: 8px 10px;
    border-radius: 6px;
    font-size: 0.84rem;
  }
  .banner.warn {
    background: rgba(245, 158, 11, 0.12);
    border: 1px solid rgba(245, 158, 11, 0.45);
    color: #fcd34d;
  }
  .banner.ok {
    background: rgba(16, 185, 129, 0.1);
    border: 1px solid rgba(16, 185, 129, 0.4);
    color: #6ee7b7;
  }
  .pw-form {
    display: flex;
    flex-direction: column;
    gap: 8px;
    max-width: 380px;
  }
  .dlg-input {
    width: 100%;
    background: #0b0e14;
    border: 1px solid #2b364d;
    border-radius: 5px;
    padding: 6px 8px;
    font-size: 0.84rem;
    color: #fff;
  }
  .field-check {
    display: flex;
    align-items: center;
    gap: 8px;
    font-size: 0.85rem;
    color: #e2e8f0;
  }
  .row {
    display: flex;
    gap: 6px;
  }
  .port-form {
    display: flex;
    gap: 6px;
    align-items: center;
  }
  .dlg-input.port {
    width: 110px;
  }
  .devices {
    display: flex;
    flex-direction: column;
    gap: 4px;
  }
  .device {
    display: flex;
    align-items: center;
    gap: 10px;
    padding: 6px 8px;
    background: #0e121a;
    border: 1px solid #1f2738;
    border-radius: 5px;
  }
  .dev-main {
    flex: 1;
    min-width: 0;
    display: flex;
    flex-direction: column;
    gap: 2px;
    font-size: 0.84rem;
  }
  .dev-meta {
    font-size: 0.74rem;
    color: #94a3b8;
  }
  .dev-btns {
    display: flex;
    gap: 4px;
    flex-shrink: 0;
  }
  .rename {
    flex: 1;
    display: flex;
    gap: 6px;
  }
  .btn-sm {
    background: #232c40;
    border: 1px solid #334155;
    border-radius: 5px;
    padding: 5px 12px;
    font-size: 0.82rem;
    font-weight: 600;
    color: #e2e8f0;
    white-space: nowrap;
  }
  .btn-sm:hover {
    background: #2d3852;
  }
  .btn-sm:disabled {
    opacity: 0.55;
  }
  .btn-sm.primary {
    background: #2563eb;
    border-color: #2563eb;
    color: #fff;
  }
  .btn-sm.danger {
    color: #fca5a5;
  }
</style>
