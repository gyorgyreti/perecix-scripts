<script lang="ts">
  // Settings → Sync: signing in with Google, and which scripts go to Drive.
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
  <SettingsCard title={t('syncWhich')} hint={t(s.chosen ? 'syncWhichHint' : 'syncChoose')}>
    {#each data.scripts as x (x.id)}
      {@const local = off(x.id, x.prefs.local_only)}
      <SettingsRow text={x.meta.name} hint={[local ? t('localOnly') : '', systems(x.meta.systems)].filter(Boolean).join(' · ')}>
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
  <p class="note">{t('syncApprove')}</p>
{/if}
