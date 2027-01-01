<script lang="ts">
  // One run: how its steps stand, whose turn it is, and its log.
  import EmptyState from 'perecix-common/EmptyState.svelte';
  import MessageBar from 'perecix-common/MessageBar.svelte';
  import { api, over, type StartError } from '../lib/api';
  import { data, inside, watchRun } from '../lib/data.svelte';
  import Flow from '../lib/Flow.svelte';
  import { clock, line, span, when, who, whyNot } from '../lib/format';
  import { errorText } from '../lib/errors';
  import Icon from '../lib/Icon.svelte';
  import { app, t } from '../lib/info.svelte';
  import { counts } from '../lib/look';
  import TurnCard from '../lib/TurnCard.svelte';

  let { id, go }: { id: string; go: (route: string) => void } = $props();

  let error = $state(''), node = $state('');
  const watched = watchRun(() => id), run = $derived(watched.run);
  $effect(() => {
    void id;
    error = node = '';
  });

  const all = $derived(run ? [run, ...inside(run)] : []);
  const turns = $derived(all.flatMap((r) => r.steps.filter((s) => s.turn).map((step) => ({ run: r, step }))));
  const ended = $derived(!!run && over(run.state));
  const steps = $derived(node ? run!.steps.filter((s) => s.node === node).map((s) => s.id) : []);
  const log = $derived((run?.log ?? []).filter((l) => !node || (l.step !== null && steps.includes(l.step))).slice(-600));
  const next = $derived(run?.log.findLast((l) => l.level === 'event' && l.text === 'next')?.data ?? '');
  const failed = $derived(turns.some((x) => x.step.turn!.why === 'failed'));
  const secret = $derived(run?.steps.some((s) => s.secret) || JSON.stringify(run?.flow ?? []).includes('"secret":true'));
  const facts = $derived(!run ? [] : [
    ...Object.entries(run.inputs ?? {}).filter(([, v]) => typeof v === 'string' || typeof v === 'number').slice(0, 2).map(([k, v]) => `${k}: ${v}`),
    t('startedAt', when(run.started)), t('startedBy', who(run.by)), t('work', span(run.work_ms / 1000)), run.ai_ms + run.you_ms > 999 ? t('waiting', span((run.ai_ms + run.you_ms) / 1000)) : '', run.stepwise ? t('trial') : '',
  ].filter(Boolean));

  let box = $state<HTMLElement>(), stay = true;
  $effect.pre(() => {
    void log.length;
    stay = !box || box.scrollHeight - box.scrollTop - box.clientHeight < 30;
  });
  $effect(() => {
    void log.length;
    if (stay && box) box.scrollTop = box.scrollHeight;
  });

  async function again() {
    const s = data.scripts.find((s) => s.id === run!.script);
    if (s?.has_inputs) return go(`start/${run!.script}`);
    try {
      go(`run/${await api.start(run!.script, {})}`);
    } catch (e) {
      error = whyNot(e as StartError);
    }
  }
</script>

{#if run}
  <div class="head">
    <div><h1>{run.name}</h1><p>{facts.join(' · ')}</p></div>
    {#if ended}
      {#if !run.stepwise && !run.parent}<button class="btn" onclick={again}><Icon name="repeat" />{t('again')}</button>{/if}
    {:else}
      {#if !run.stepwise}<button class="btn" onclick={() => api.pause(run!.id, !run!.paused)}><Icon name={run.paused ? 'play' : 'pause'} />{t(run.paused ? 'goOn' : 'pause')}</button>{/if}
      <button class="btn danger" onclick={() => api.stop(run!.id)}><Icon name="stop" />{t('stop')}</button>
    {/if}
  </div>

  {#if error}<MessageBar kind="bad">{error}</MessageBar>{/if}
  {#if run.state === 'done'}<MessageBar kind="ok"><b>{t('barDone')}</b></MessageBar>
  {:else if run.state === 'failed'}<MessageBar kind="bad"><b>{t('barFailed')}</b> {errorText(run.error)}</MessageBar>
  {:else if run.state === 'stopped'}<MessageBar kind="warn"><b>{t('barStopped')}</b></MessageBar>
  {:else if run.state === 'interrupted'}<MessageBar kind="warn"><b>{t('barInterrupted')}</b></MessageBar>
  {:else if run.state === 'you'}<MessageBar kind="warn"><b>{t('barYou')}</b> {t('barYouMore')}</MessageBar>
  {:else if run.state === 'ai' && failed}<MessageBar kind="warn"><b>{t('barAiFailed')}</b> {t('barAiFailedMore')}</MessageBar>
  {:else if run.state === 'ai'}<MessageBar><b>{t('barAi')}</b> {t('barAiMore', app.info.settings.ai_minutes)}</MessageBar>
  {:else if run.paused && run.stepwise}
    <MessageBar><b>{t('barStep')}</b> {next}{#snippet buttons()}<button class="btn small primary" onclick={() => api.pause(run!.id, false)}><Icon name="play" size={14} />{t('nextStep')}</button>{/snippet}</MessageBar>
  {:else if run.paused}<MessageBar><b>{t('barPaused')}</b> {t('barPausedMore')}</MessageBar>{/if}

  <div class="two">
    <section>
      <h2>{t('steps')}<small>{counts(run)}</small></h2>
      <div class="box"><Flow steps={run.flow ?? []} {run} picked={node} onpick={(n) => (node = node === n ? '' : n)} /></div>
    </section>
    <aside>
      {#if turns.length}
        <section>
          <h2>{t('handover')}</h2>
          <div class="cards">{#each turns as x (x.run.id + x.step.id + x.step.turn!.since)}<TurnCard run={x.run} step={x.step} title={x.run.id !== run.id} open={go} />{/each}</div>
        </section>
      {/if}
      {#if secret && !ended}
        <section>
          <h2>{t('neverAi')}</h2>
          <div class="box rows"><div><span class="sign"><Icon name="lock" /></span><span class="what"><b>{t('passwordStep')}</b><small>{t('passwordStepHint')}</small></span></div></div>
        </section>
      {/if}
      {#if run.state === 'done' && run.result && Object.keys(run.result).length}
        <section>
          <h2>{t('result')}</h2>
          <dl class="box">{#each Object.entries(run.result) as [k, v]}<dt>{k}</dt><dd>{typeof v === 'string' ? v : JSON.stringify(v)}</dd>{/each}</dl>
        </section>
      {/if}
      <section>
        <h2>{t('log')}<small>{node ? t('onlyThis') : t('logHint')}</small>{#if node}<button class="link" onclick={() => (node = '')}>{t('showAll')}</button>{/if}</h2>
        <!-- svelte-ignore a11y_no_noninteractive_tabindex -->
        <div class="box log mono" bind:this={box} tabindex="0" role="log">
          {#each log as l}<div class={l.level} class:bad={l.level === 'error' || ['failed', 'step-failed', 'retry'].includes(l.text) && l.level === 'event'}><time>{clock(l.at, true)}</time><span>{line(l)}</span></div>{/each}
        </div>
      </section>
    </aside>
  </div>
{:else if watched.gone}
  <EmptyState text={t('emptyRuns')} />
{/if}

<style>
  .two {
    margin-top: 14px;
    display: grid;
    grid-template-columns: minmax(0, 1.65fr) minmax(280px, 1fr);
    gap: 16px;
    align-items: start;
  }
  aside {
    display: flex;
    flex-direction: column;
    gap: 20px;
    min-width: 0;
  }
  .cards {
    display: flex;
    flex-direction: column;
    gap: 10px;
  }
  dl {
    margin: 0;
    padding: 12px 14px;
    display: grid;
    grid-template-columns: auto 1fr;
    gap: 5px 14px;
    font-size: 13px;
    line-height: 19px;
  }
  dt {
    color: var(--muted);
  }
  dd {
    margin: 0;
    white-space: pre-wrap;
    overflow-wrap: anywhere;
  }
  .log {
    max-height: 420px;
    overflow-y: auto;
    padding: 12px 14px;
    line-height: 20px;
    user-select: text;
  }
  .log div {
    display: flex;
    gap: 10px;
  }
  .log span {
    white-space: pre-wrap;
    overflow-wrap: anywhere;
    min-width: 0;
  }
  time {
    flex: none;
    color: var(--muted);
  }
  .output {
    color: var(--muted);
  }
  .bad {
    color: var(--danger);
  }
  .link {
    margin-left: 8px;
    padding: 0;
    border: 0;
    background: none;
    color: var(--accent-ink);
    font-size: 13px;
    font-weight: 400;
    text-decoration: underline;
  }
</style>
