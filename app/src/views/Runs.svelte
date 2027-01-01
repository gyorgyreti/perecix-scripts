<script lang="ts">
  // Runs in a list: those that go on now, those that wait for the user, or all of them.
  import EmptyState from 'perecix-common/EmptyState.svelte';
  import { over, type Run } from '../lib/api';
  import { data, inside } from '../lib/data.svelte';
  import { RUN_STATE, span, when, who } from '../lib/format';
  import { errorText } from '../lib/errors';
  import Icon, { type Name } from '../lib/Icon.svelte';
  import { t } from '../lib/info.svelte';
  import { counts } from '../lib/look';
  import TurnCard from '../lib/TurnCard.svelte';

  let { which, go }: { which: 'now' | 'you' | 'runs'; go: (route: string) => void } = $props();

  const list = $derived(which === 'runs' ? data.runs.filter((r) => !r.parent) : data.going);
  const turns = $derived(data.going.flatMap((r) => [r, ...inside(r)]).flatMap((r) => r.steps.filter((s) => s.turn?.who === 'you').map((step) => ({ run: r, step }))));
  const ICON: Record<Run['state'], Name> = { running: 'play', paused: 'pause', ai: 'ai', you: 'hand', done: 'check', failed: 'x', stopped: 'stop', interrupted: 'x' };
  const cls = (r: Run) => (r.state === 'done' ? 'ok' : ['you', 'failed', 'interrupted'].includes(r.state) ? 'warn' : '');
</script>

<div class="head"><div><h1>{t(which === 'now' ? 'runningNow' : which === 'you' ? 'waitingYou' : 'runs')}</h1></div></div>
{#if which === 'you'}
  {#if turns.length}
    <div class="cards">{#each turns as x (x.run.id + x.step.id + x.step.turn!.since)}<TurnCard run={x.run} step={x.step} title open={go} />{/each}</div>
  {:else}<EmptyState text={t('emptyWaiting')} />{/if}
{:else if list.length}
  <div class="box rows">
    {#each list as r (r.id)}
      <button onclick={() => go(`run/${r.id}`)}>
        <span class="sign {cls(r)}"><Icon name={ICON[r.state]} /></span>
        <span class="what"><b>{r.name}</b><small>{[t(RUN_STATE[r.state]), over(r.state) ? errorText(r.error) : counts(r), r.stepwise ? t('trial') : ''].filter(Boolean).join(' · ')}</small></span>
        <small>{t('startedBy', who(r.by))}<br />{when(r.started)} · {span(r.work_ms / 1000)}</small>
      </button>
    {/each}
  </div>
{:else}
  <EmptyState text={t(which === 'now' ? 'emptyRunning' : 'emptyRuns')} />
{/if}

<style>
  .cards {
    display: grid;
    grid-template-columns: repeat(auto-fill, minmax(min(100%, 380px), 1fr));
    gap: 12px;
    align-items: start;
  }
  button {
    width: 100%;
    border: 0;
    background: none;
    text-align: left;
  }
  button:hover {
    background: var(--accent-softer);
  }
  button > small {
    text-align: right;
    flex: none;
  }
</style>
