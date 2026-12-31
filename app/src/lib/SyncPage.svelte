<script lang="ts">
  // Settings → Sync: signing in with Google, and which scripts go to Drive.
  import Dialog from 'perecix-common/Dialog.svelte';
  import SettingsCard from 'perecix-common/SettingsCard.svelte';
  import SettingsRow from 'perecix-common/SettingsRow.svelte';
  import { api } from './api';
  import { data } from './data.svelte';
  import { systems, when } from './format';
  import Icon from './Icon.svelte';
  import { t } from './info.svelte';
  import { syncStatus } from './sync.svelte';

  let { run, busy }: { run: (what: string, f: () => Promise<unknown>) => Promise<void>; busy: string } = $props();

  const s = $derived(syncStatus());
  // Before it is started, the switches are only here.
  let stay = $state<Record<string, boolean>>({});
  // The code is asked for only when it is shown, and is forgotten with the page.
  let code = $state(''), typed = $state(''), asking = $state(false), copied = $state(false);
  async function copy() {
    await navigator.clipboard.writeText(code);
    copied = true;
    setTimeout(() => (copied = false), 2500);
  }
  const off = (id: string, saved: boolean) => (s?.chosen ? saved : (stay[id] ?? saved));
</script>

{#if s && !s.available}
  <p class="note">{t('syncNoClient')}</p>
{:else if s && !s.signed_in}
  <SettingsCard>
    <SettingsRow text={t('syncTitle')} hint={t('syncIntro')} error={s.need_relogin ? t('syncAgain', s.email) : ''} buttons>
      <button class="btn small primary" disabled={busy === 'google'} onclick={() => run('google', api.signIn)}>{t('signIn')}</button>
    </SettingsRow>
  </SettingsCard>
  {#if busy === 'google'}<p class="note">{t('signInBrowser')}</p>{/if}
  <p class="note">{t('syncHidden')}</p>
{:else if s}
  <SettingsCard>
    <SettingsRow text={s.email} hint={!s.chosen ? t('syncNotYet') : s.busy ? t('syncing') : s.last ? t('syncLast', when(s.last)) : ''} error={s.error} buttons>
      {#if s.chosen}<button class="btn small" disabled={s.busy} onclick={() => api.syncNow()}><Icon name="repeat" size={14} />{t('syncNow')}</button>{/if}
      <button class="btn small" onclick={() => run('out', api.signOut)}>{t('signOut')}</button>
    </SettingsRow>
  </SettingsCard>
  {#if s.need_code}
    <SettingsCard title={t('codeTitle')} hint={t('codeHint')}>
      <form class="code" onsubmit={(e) => { e.preventDefault(); void run('code', () => api.useCode(typed).then(() => (typed = ''))); }}>
        <input class="input" aria-label={t('codeTitle')} placeholder="XXXX-XXXX-XXXX-XXXX-XXXX-XXXX-XXXX" autocomplete="off" spellcheck="false" bind:value={typed} />
        <button class="btn primary" disabled={!typed.trim() || !!busy}>{t('codeUse')}</button>
      </form>
      <SettingsRow text={t('codeLost')} hint={t('codeLostHint')} buttons>
        <button class="btn small" disabled={!!busy} onclick={() => (asking = true)}>{t('codeAgain')}</button>
      </SettingsRow>
    </SettingsCard>
  {:else if s.chosen && s.last}
    <SettingsCard>
      <SettingsRow text={t('syncCode')} hint={t('syncCodeHint')} buttons>
        {#if code}
          <code>{code}</code>
          <button class="btn small" onclick={copy}><Icon name={copied ? 'check' : 'copy'} size={14} />{t(copied ? 'copied' : 'copy')}</button>
        {/if}
        <button class="btn small" onclick={async () => (code = code ? '' : await api.syncCode())}>{t(code ? 'hide' : 'show')}</button>
      </SettingsRow>
    </SettingsCard>
  {/if}
  {#if data.scripts.length || !s.chosen}
  <SettingsCard title={t('syncWhich')} hint={t(s.chosen ? 'syncWhichHint' : 'syncChoose')}>
    {#each data.scripts as x (x.id)}
      {@const local = off(x.id, x.prefs.local_only || x.ask_drive)}
      <SettingsRow text={x.meta.name} hint={[x.ask_drive ? t('notDecided') : local ? t('localOnly') : '', systems(x.meta.systems)].filter(Boolean).join(' · ')}>
        <input
          type="checkbox" checked={!local}
          onchange={(e) => {
            const stays = !e.currentTarget.checked;
            if (s.chosen) void run('', () => api.localOnly(x.id, stays));
            else stay[x.id] = stays;
          }}
        />
      </SettingsRow>
    {/each}
    {#if !s.chosen}
      <SettingsRow text="" buttons>
        <button class="btn primary" disabled={busy === 'choose'} onclick={() => run('choose', () => api.chooseSync(data.scripts.filter((x) => off(x.id, x.prefs.local_only)).map((x) => x.id)))}>{t('syncStart')}</button>
      </SettingsRow>
    {/if}
  </SettingsCard>
  {/if}
  <p class="note">{t('syncApprove')}</p>
{/if}

{#if asking}
  <Dialog title={t('codeAgain')} onclose={() => (asking = false)}>
    <p>{t('codeAgainSure')}</p>
    {#snippet buttons()}<button class="btn" onclick={() => (asking = false)}>{t('cancel')}</button><button class="btn danger" onclick={() => ((asking = false), void run('again', api.restartSync))}>{t('codeAgain')}</button>{/snippet}
  </Dialog>
{/if}

<style>
  .code {
    display: flex;
    flex-wrap: wrap;
    gap: 8px;
    padding: 12px 16px;
  }
  .code .input {
    flex: 1 1 300px;
    font-family: 'Cascadia Mono', Consolas, ui-monospace, monospace;
  }
  code {
    user-select: text;
    overflow-wrap: anywhere;
  }
</style>
