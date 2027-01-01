<script lang="ts">
  // Settings → Safe: connecting this app to Perecix Safe, and which script may read what there. The user decides in the Safe.
  import SettingsCard from 'perecix-common/SettingsCard.svelte';
  import SettingsRow from 'perecix-common/SettingsRow.svelte';
  import { api, type SafeState } from './api';
  import { app, t } from './info.svelte';

  let { run }: { run: (what: string, f: () => Promise<unknown>) => Promise<void> } = $props();

  let now = $state.raw<SafeState | null>(null), connecting = $state(false), declined = $state(false);

  // It changes in another program, so it is asked again and again while this page is seen. The question goes away with the page.
  $effect(() => {
    let there = true, n = 0;
    const look = async () => {
      const s = await api.safeState().catch(() => null);
      if (!there) return;
      if (s) now = s;
      n = setTimeout(look, 1500);
    };
    void look();
    return () => {
      there = false;
      clearTimeout(n);
      void api.safeCancel();
    };
  });

  function connect() {
    connecting = true;
    declined = false;
    void run('', async () => {
      try {
        const s = await api.safeConnect();
        declined = s.state === 'declined';
        if (!declined && s.state !== 'cancelled') now = s;
      } finally {
        connecting = false;
      }
    });
  }

  const ends = (ms: number) => (ms ? t('safeUntil', new Date(ms).toLocaleDateString(app.info.lang, { dateStyle: 'medium' })) : t('safeNoEnd'));
  const field = (f: string) => (f === 'password' ? t('safePassword') : f === 'username' ? t('safeUsername') : f === 'code' ? t('safeCode') : f);

  const title = $derived(
    !now ? '' : now.state === 'missing' ? t('safeMissing') : now.state === 'old' ? t('safeOld') : now.state === 'stopped' ? t('safeStopped') : now.state === 'no-vault' ? t('safeNoVault')
    : now.state === 'locked' ? t('safeLocked') : now.state === 'connected' ? t('safeConnected') : now.state === 'expired' ? t('safeExpired') : t('safeNot'),
  );
  const hint = $derived(
    !now ? '' : now.state === 'missing' ? t('safeMissingHint') : now.state === 'old' ? t('safeOldHint') : now.state === 'stopped' ? t('safeStoppedHint') : now.state === 'no-vault' ? t('safeNoVaultHint')
    : now.state === 'locked' ? t(connecting ? 'safeUnlockToConnect' : 'safeLockedHint') : now.state === 'connected' ? ends(now.expires ?? 0)
    : connecting ? t('safeAnswer') : declined ? t('safeDeclined') : now.state === 'off' ? t('safeOffHint') : t('safeNotHint'),
  );
  const can = $derived(now && ['off', 'free', 'expired'].includes(now.state));
</script>

{#if now}
  <SettingsCard>
    <SettingsRow text={title} {hint} error={now.state === 'error' ? now.text : ''} buttons>
      {#if connecting}<button class="btn small" onclick={() => api.safeCancel()}>{t('cancel')}</button>
      {:else if can}<button class="btn small primary" onclick={connect}>{t('safeConnect')}</button>{/if}
      {#if now.state === 'missing'}<button class="btn small" onclick={() => api.openLink('https://perecix.hu/safe/')}>{t('safeDownload')}</button>
      {:else if !can || connecting}<button class="btn small" class:primary={now.state !== 'connected'} onclick={() => api.showSafe()}>{t('openSafe')}</button>{/if}
    </SettingsRow>
  </SettingsCard>
  {#if now.reads?.length}
    <SettingsCard title={t('safeReads')}>
      {#each now.reads as r}
        <SettingsRow text={r.script ? `${r.script} → ${r.entry}` : r.entry} hint="{r.fields.map(field).join(', ')} · {ends(r.expires)}" buttons>{''}</SettingsRow>
      {/each}
    </SettingsCard>
  {/if}
{/if}
{#if now?.state === 'connected' && !now.reads?.length}<p class="note">{t('safeReadsNone')}</p>{/if}
<p class="note">{t(now?.state === 'connected' ? 'safeManage' : 'safeIntro')}</p>
