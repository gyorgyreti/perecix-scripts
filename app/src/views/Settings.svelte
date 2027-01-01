<script lang="ts">
  import { onMount } from 'svelte';
  import AboutCard from 'perecix-common/AboutCard.svelte';
  import SettingsCard from 'perecix-common/SettingsCard.svelte';
  import SettingsPage from 'perecix-common/SettingsPage.svelte';
  import SettingsRow from 'perecix-common/SettingsRow.svelte';
  import { api, errText, type Settings } from '../lib/api';
  import { data } from '../lib/data.svelte';
  import { keys, openKeys, stopKeys, when } from '../lib/format';
  import Icon from '../lib/Icon.svelte';
  import { app, t } from '../lib/info.svelte';
  import SafePage from '../lib/SafePage.svelte';
  import SyncPage from '../lib/SyncPage.svelte';

  let { page, go }: { page: string; go: (route: string) => void } = $props();

  const PAGES = ['general', 'ai', 'security', 'safe', 'keys', 'sync', 'python', 'about'] as const;
  const STOP = stopKeys(), OPEN = openKeys(), mac = app.info.platform === 'macos';
  const s = $derived(app.info.settings);

  let autostart = $state(false), error = $state(''), message = $state(''), busy = $state(''), copied = $state(''), moved = $state(false);
  onMount(() => void api.autostart().then((v) => (autostart = v)));
  // It is turned on in the System Settings, so it is looked at again and again while it is seen.
  let trusted = $state(true);
  $effect(() => {
    if (!mac || page !== 'security') return;
    const look = () => void api.trusted().then((v) => (trusted = v));
    look();
    const n = setInterval(look, 1500);
    return () => clearInterval(n);
  });
  $effect(() => {
    void page;
    error = message = '';
  });

  async function run(what: string, f: () => Promise<unknown>) {
    error = message = '';
    busy = what;
    try {
      await f();
    } catch (e) {
      error = errText(e);
    }
    busy = '';
  }
  const set = (patch: Partial<Settings>) => run('', () => api.settings(patch));
  // Works without the `claude` and `codex` commands too, which the desktop apps don't put on the PATH.
  const message4ai = $derived(t('aiMessage', app.info.mcp_command));
  const COMMANDS = $derived([
    ['Claude Code', `claude mcp add --scope user perecix-scripts -- "${app.info.mcp_command}"`],
    ['Codex', `codex mcp add perecix-scripts -- "${app.info.mcp_command}"`],
  ]);
  async function copy(name: string, text: string) {
    await navigator.clipboard.writeText(text);
    copied = name;
    setTimeout(() => (copied = ''), 2500);
  }
  const withKeys = $derived(data.scripts.filter((x) => x.prefs.hotkey));
</script>

{#snippet key(name: 'hotkey_stop' | 'hotkey_open', list: string[])}
  <select class="input" value={s[name]} onchange={(e) => set({ [name]: e.currentTarget.value })}>
    {#each list as c}<option value={c}>{keys(c)}</option>{/each}
    <option value="">{t('off')}</option>
  </select>
{/snippet}

<SettingsPage title={t('settings')} pages={PAGES.map((id) => ({ id, text: t(id) }))} page={page as (typeof PAGES)[number]} onpage={(p) => go(`settings/${p}`)}>
  {#if error}<p class="error" role="alert">{error}</p>{/if}

  {#if page === 'general'}
    <SettingsCard>
      <SettingsRow text={t('language')}>
        <select class="input" value={s.language} onchange={(e) => set({ language: e.currentTarget.value as Settings['language'] })}>
          <option value="system">{t('bySystem')}</option><option value="hu">Magyar</option><option value="en">English</option>
        </select>
      </SettingsRow>
      <SettingsRow text={t('theme')}>
        <select class="input" value={s.theme} onchange={(e) => set({ theme: e.currentTarget.value as Settings['theme'] })}>
          <option value="system">{t('bySystem')}</option><option value="light">{t('light')}</option><option value="dark">{t('dark')}</option>
        </select>
      </SettingsRow>
      <SettingsRow text={t('autostart')} hint={t('autostartHint')}>
        <input type="checkbox" checked={autostart} onchange={(e) => { const box = e.currentTarget, on = box.checked; run('', async () => { try { await api.setAutostart(on); autostart = on; } catch (x) { box.checked = autostart; throw x; } }); }} />
      </SettingsRow>
      <SettingsRow text={t('barSetting')} hint={t('barHint')}>
        <input type="checkbox" checked={s.bar} onchange={(e) => set({ bar: e.currentTarget.checked })} />
      </SettingsRow>
      <SettingsRow text={t('folder')} hint={moved ? t('folderRestart') : app.info.folder} buttons>
        <button class="btn small" onclick={() => api.openFolder()}>{t('open')}</button>
        <button class="btn small" onclick={async () => (moved = !!(await api.chooseFolder()) || moved)}>{t('otherFolder')}</button>
      </SettingsRow>
    </SettingsCard>
  {:else if page === 'ai'}
    <SettingsCard>
      <SettingsRow text={t('mcpOn')} hint={t('mcpOnHint')}><input type="checkbox" checked={s.mcp} onchange={(e) => set({ mcp: e.currentTarget.checked })} /></SettingsRow>
    </SettingsCard>
    <SettingsCard title={t('connected')}>
      {#each s.clients as c (c.name)}
        <SettingsRow text={c.name} hint={c.allowed === null ? t('wantsIn') : c.allowed ? t('lastSeen', when(c.last)) : t('keptOut')} buttons>
          {#if c.allowed === null}<button class="btn small" onclick={() => api.client(c.name, false)}>{t('deny')}</button>{/if}
          {#if !c.allowed}<button class="btn small primary" onclick={() => api.client(c.name, true)}>{t('allow')}</button>{/if}
          {#if c.allowed !== null}<button class="btn small" onclick={() => api.client(c.name, null)}>{t(c.allowed ? 'disconnect' : 'remove')}</button>{/if}
        </SettingsRow>
      {/each}
      <SettingsRow text={t('addAi')} hint={t('addAiHint')} buttons>
        <button class="btn small" title={message4ai} onclick={() => copy('message', message4ai)}><Icon name={copied === 'message' ? 'check' : 'copy'} size={14} />{t(copied === 'message' ? 'copied' : 'messageForAi')}</button>
      </SettingsRow>
      <SettingsRow text={t('addByCommand')} hint={t('addByCommandHint')} buttons>
        {#each COMMANDS as [name, text]}<button class="btn small" title={text} onclick={() => copy(name, text)}><Icon name={copied === name ? 'check' : 'copy'} size={14} />{copied === name ? t('copied') : name}</button>{/each}
      </SettingsRow>
    </SettingsCard>
    <SettingsCard title={t('aiMay')}>
      <SettingsRow text={t('aiMayStart')} hint={t('aiMayStartHint')} buttons><small class="muted">{t('always')}</small></SettingsRow>
      <SettingsRow text={t('aiMayPropose')} hint={t('aiMayProposeHint')} buttons><small class="muted">{t('always')}</small></SettingsRow>
      <SettingsRow text={t('aiMaySee')} hint={t('aiMaySeeHint')} buttons><small class="muted">{t('always')}</small></SettingsRow>
      <SettingsRow text={t('aiLate')} hint={t('aiLateHint')}>
        <select class="input" value={s.ai_minutes} onchange={(e) => set({ ai_minutes: Number(e.currentTarget.value) })}>
          {#each [...new Set([5, 10, 30, 60, 120, s.ai_minutes])].sort((a, b) => a - b) as m}<option value={m}>{t('minutes', m)}</option>{/each}
        </select>
      </SettingsRow>
    </SettingsCard>
  {:else if page === 'security'}
    <SettingsCard>
      <SettingsRow text={t('secAdmin')} hint={t('secAdminHint')} buttons>{''}</SettingsRow>
      {#if mac}<SettingsRow text={t('secTrust')} hint={t(trusted ? 'secTrustOn' : 'secTrustOff')} buttons>{#if trusted}<Icon name="check" />{:else}<button class="btn small" onclick={() => api.askForTrust()}>{t('allowIt')}</button>{/if}</SettingsRow>{/if}
      <SettingsRow text={t('secExact')} hint={t('secExactHint')} buttons>{''}</SettingsRow>
      <SettingsRow text={t('secPassword')} hint={t('secPasswordHint')} buttons>{''}</SettingsRow>
    </SettingsCard>
    <SettingsCard title={t('secStop')}>
      <SettingsRow text={t('secStop')} hint={t('secStopHint')} error={app.info.hotkeys_taken.includes('stop') ? t('taken') : ''}>{@render key('hotkey_stop', STOP)}</SettingsRow>
      <SettingsRow text={t('stopNow')} buttons><button class="btn small danger" disabled={!data.going.length} onclick={() => api.stopAll()}><Icon name="stop" size={14} />{t('stopShort')}</button></SettingsRow>
    </SettingsCard>
  {:else if page === 'keys'}
    <SettingsCard>
      <SettingsRow text={t('edgeTab')} hint={t('edgeTabHint')}><input type="checkbox" checked={s.tab.visible} onchange={(e) => set({ tab: { ...s.tab, visible: e.currentTarget.checked } })} /></SettingsRow>
      <SettingsRow text={t('keyOpen')} error={app.info.hotkeys_taken.includes('open') ? t('taken') : ''}>{@render key('hotkey_open', OPEN)}</SettingsRow>
      <SettingsRow text={t('secStop')} hint={t('secStopHint')} error={app.info.hotkeys_taken.includes('stop') ? t('taken') : ''}>{@render key('hotkey_stop', STOP)}</SettingsRow>
    </SettingsCard>
    <SettingsCard title={t('ownKeys')} hint={withKeys.length ? '' : t('ownKeysNone')}>
      {#each withKeys as x (x.id)}
        <SettingsRow text={x.meta.name} hint={keys(x.prefs.hotkey)} error={app.info.hotkeys_taken.includes(x.id) ? t('taken') : ''} buttons><button class="btn small" onclick={() => go(`edit/${x.id}`)}>{t('edit')}</button></SettingsRow>
      {/each}
    </SettingsCard>
  {:else if page === 'safe'}
    <SafePage {run} />
  {:else if page === 'sync'}
    <SyncPage {run} {busy} />
  {:else if page === 'python'}
    <SettingsCard>
      <SettingsRow text="Python {app.info.python_version}" hint={t(app.info.python.busy ? 'pyBusy' : app.info.python.ready ? 'pyReady' : 'pyBad')} error={app.info.python.error} buttons>
        {#if !app.info.python.ready && !app.info.python.busy}<button class="btn small" onclick={() => api.python()}>{t('retry')}</button>{/if}
      </SettingsRow>
      <SettingsRow text={t('pyPackages')} hint={t('pyPackagesHint')} buttons>{''}</SettingsRow>
    </SettingsCard>
    <p class="note">{t('pyHint')}</p>
  {:else}
    <AboutCard
      app="Perecix Scripts" version="{t('appVersion')} {app.info.version}" license={t('license')} result={message}
      checkLabel={t(busy === 'update' ? 'checking' : 'checkUpdate')} busy={busy === 'update'} quitLabel={t('quit')}
      oncheck={() => run('update', async () => { if (!(await api.updateCheck())) message = t('upToDate'); })} onquit={api.quit}
    />
  {/if}
</SettingsPage>
