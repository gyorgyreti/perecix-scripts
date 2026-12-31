<script lang="ts">
  // What opens from the tab: what runs now, the favourite scripts, and the button that stops everything.
  import { onMount } from 'svelte';
  import PanelCard from 'perecix-common/PanelCard.svelte';
  import PanelRow from 'perecix-common/PanelRow.svelte';
  import { api } from '../lib/api';
  import { data, startData } from '../lib/data.svelte';
  import { keys, RUN_STATE } from '../lib/format';
  import Icon from '../lib/Icon.svelte';
  import { app, t } from '../lib/info.svelte';
  import Logo from '../lib/Logo.svelte';
  import { iconOf } from '../lib/look';

  onMount(() => startData());

  const favorites = $derived(data.scripts.filter((s) => s.prefs.favorite && !data.going.some((r) => r.script === s.id)));
  const stopKey = $derived(app.info.hotkeys_taken.includes('stop') ? '' : app.info.settings.hotkey_stop);

  async function start(id: string, asks: boolean) {
    if (asks) return api.openMain(`start/${id}`);
    // If it can't start now, its page tells why.
    await api.start(id, {}).catch(() => api.openMain(`script/${id}`));
  }
</script>

<PanelCard label="Perecix Scripts" openLabel={t('openMain')} onopen={() => void api.openMain('')} onclose={() => void api.tabClose()} onheight={(h) => void api.tabHeight(h)}>
  {#snippet logo()}<Logo size={15} />{/snippet}
  {#snippet openIcon()}<Icon name="link" />{/snippet}
  {#each data.going as r (r.id)}
    <PanelRow text={r.name} keys={t(RUN_STATE[r.state])} tip={r.name} onclick={() => void api.openMain(`run/${r.id}`)}>{#snippet icon()}<Icon name={r.state === 'you' ? 'hand' : r.state === 'ai' ? 'ai' : 'play'} size={18} />{/snippet}</PanelRow>
  {/each}
  {#each favorites as s (s.id)}
    <PanelRow text={s.meta.name} keys={app.info.hotkeys_taken.includes(s.id) || !s.prefs.hotkey ? '' : keys(s.prefs.hotkey)} tip={s.meta.description} onclick={() => void start(s.id, s.has_inputs)}>{#snippet icon()}<Icon name={iconOf(s.meta)} size={18} />{/snippet}</PanelRow>
  {:else}{#if data.loaded && !data.going.length}<p>{t('noFavorites')}</p>{/if}{/each}
  {#snippet footer()}
    <div class="foot"><span>{stopKey ? t('stopAllKey', keys(stopKey)) : t('stopNow')}</span><button class="btn small danger" disabled={!data.going.length} onclick={() => void api.stopAll()}>{t('stopShort')}</button></div>
  {/snippet}
</PanelCard>

<style>
  p {
    margin: 4px 10px 10px;
    font-size: 13px;
    color: var(--muted);
  }
  .foot {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 10px;
    padding: 9px 12px 9px 16px;
    border-top: 1px solid var(--border);
    font-size: 12.5px;
    color: var(--muted);
  }
</style>
