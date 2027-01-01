<script lang="ts">
  // The bar at the top of the screen: a script waits for the user, or has something to say.
  import { onMount } from 'svelte';
  import { api, on, type Run, type Step } from '../lib/api';
  import { data, inside, startData } from '../lib/data.svelte';
  import { errorText } from '../lib/errors';
  import Icon, { type Name } from '../lib/Icon.svelte';
  import { t } from '../lib/info.svelte';

  let box = $state<HTMLElement>(), told = $state<{ id: number; name: string; text: string }[]>([]), hidden = $state<string[]>([]), count = 0;

  const keyOf = (r: Run, s: Step) => `${r.id}/${s.id}/${s.turn!.since}`;
  const turns = $derived(
    data.going.flatMap((top) => [top, ...inside(top)].flatMap((run) => run.steps.filter((s) => s.turn?.who === 'you' && !(s.turn.why === 'hold' && s.turn.text === 'page')).map((step) => ({ top, run, step, key: keyOf(run, step) })))).filter((x) => !hidden.includes(x.key)),
  );

  onMount(() => {
    const end = startData(false);
    const off = on({
      tell: ([name, text]: [string, string]) => {
        const id = ++count;
        told = [...told, { id, name, text }];
        setTimeout(() => (told = told.filter((x) => x.id !== id)), 9000);
      },
    });
    const o = new ResizeObserver(() => void api.barHeight(turns.length + told.length ? box!.offsetHeight : 0));
    o.observe(box!);
    return () => (end(), off(), o.disconnect());
  });

  const HOLD: Record<string, { icon: Name; text: 'holdSafe' | 'holdSafeAllow' | 'holdMouse' | 'holdLocked' | 'holdTrust'; more: 'holdAfter' | 'holdMouseMore' }> = {
    safe: { icon: 'lock', text: 'holdSafe', more: 'holdAfter' },
    'safe-allow': { icon: 'lock', text: 'holdSafeAllow', more: 'holdAfter' },
    mouse: { icon: 'pointer', text: 'holdMouse', more: 'holdMouseMore' },
    locked: { icon: 'screen', text: 'holdLocked', more: 'holdAfter' },
    accessibility: { icon: 'shield', text: 'holdTrust', more: 'holdAfter' },
  };
</script>

<div class="bars" bind:this={box}>
  {#each turns.slice(0, 3) as x (x.key)}
    {@const hold = x.step.turn!.why === 'hold' ? HOLD[x.step.turn!.text] : undefined}
    <div class="bar" role="alert">
      <span class="sign warn"><Icon name={hold?.icon ?? 'hand'} /></span>
      <span class="what"><b>{t('stYou')}: {hold ? t(hold.text) : x.step.name}</b><small>{x.run.name} · {hold ? t(hold.more) : errorText(x.step.turn!.error) || x.step.turn!.text}</small></span>
      {#if x.step.turn!.text.startsWith('safe') && hold}<button class="btn small primary" onclick={() => api.showSafe()}>{t('openSafe')}</button>
      {:else if x.step.turn!.text === 'accessibility' && hold}<button class="btn small primary" onclick={() => api.askForTrust()}>{t('allowIt')}</button>
      {:else if x.step.turn!.text === 'mouse' && hold}<button class="btn small primary" onclick={() => api.answer(x.run.id, x.step.id, 'done')}>{t('goOn')}</button>
      {:else if !hold}<button class="btn small primary" onclick={() => ((hidden = [...hidden, x.key]), api.openMain(`run/${x.top.id}`))}>{t('open')}</button>{/if}
      <button class="btn small danger" onclick={() => api.stop(x.top.id)}><Icon name="stop" size={13} />{t('stopShort')}</button>
    </div>
  {/each}
  {#each told as x (x.id)}
    <div class="bar" role="status">
      <span class="sign"><Icon name="play" /></span><span class="what"><b>{x.name}</b><small>{x.text}</small></span>
      <button class="icon-btn" aria-label={t('close')} onclick={() => (told = told.filter((o) => o.id !== x.id))}><Icon name="x" /></button>
    </div>
  {/each}
</div>

<style>
  .bars {
    display: flex;
    flex-direction: column;
    gap: 6px;
  }
  .bar {
    display: flex;
    align-items: center;
    gap: 12px;
    min-height: 62px;
    padding: 10px 12px 10px 16px;
    border: 1px solid var(--border-strong);
    border-radius: 14px;
    background: var(--surface);
  }
  .what {
    flex: 1;
    min-width: 0;
  }
  b,
  small {
    display: block;
    overflow: hidden;
    text-overflow: ellipsis;
  }
  b {
    font-size: 13.5px;
    line-height: 19px;
    white-space: nowrap;
  }
  small {
    max-height: 36px;
    font-size: 12.5px;
    line-height: 18px;
    color: var(--muted);
  }
</style>
