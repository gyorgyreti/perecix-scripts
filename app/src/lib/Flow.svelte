<script lang="ts">
  // The picture of a script's steps, and in a run how each of them stands.
  import { over, type Node, type Run, type Step } from './api';
  import { data } from './data.svelte';
  import { span, who } from './format';
  import Icon, { type Name } from './Icon.svelte';
  import { t } from './info.svelte';

  let { steps, run, picked = '', onpick }: { steps: Node[]; run?: Run | null; picked?: string; onpick?: (node: string) => void } = $props();

  const ended = $derived(!!run && over(run.state));
  const of = (n: Node) => (run?.steps ?? []).filter((s) => s.node === n.id);
  const reached = (n: Node): boolean => of(n).length > 0 || [...(n.children ?? []), ...(n.otherwise ?? [])].some(reached);

  interface Look {
    cls: string;
    icon: Name | '';
    lines: string[];
    bad?: string;
  }
  function look(n: Node): Look {
    const all = of(n), s: Step | undefined = all.at(-1);
    const icon: Name = n.kind === 'ai' ? 'ai' : n.kind === 'you' ? 'person' : n.secret ? 'lock' : n.scripts?.length ? 'arrow' : 'arrow';
    if (!s) {
      const plain = n.kind === 'ai' ? [t('aiNext')] : n.kind === 'you' ? [t('youNext')] : [n.scripts?.length ? t('callsScript') : '', n.secret ? t('withPassword') : ''].filter(Boolean);
      return { cls: run ? 'ahead' : '', icon, lines: ended ? [t('stSkipped')] : plain };
    }
    const time = span((s.ended || (ended ? run!.ended : data.now)) - s.started);
    const more = [all.length > 1 ? t('times', all.length) : s.tries > 1 ? t('tries', s.tries) : '', n.secret ? t('withPassword') : ''].filter(Boolean);
    if (s.state === 'done') return { cls: 'done', icon: 'check', lines: [t('stDone'), time, s.by ? (s.by === 'you' ? t('byYou') : t('byAi', who(s.by))) : '', ...more].filter(Boolean) };
    if (s.state === 'failed') return { cls: 'failed', icon: 'x', bad: t('stFailed'), lines: [time, ...more] };
    if (s.state === 'skipped') return { cls: 'ahead', icon, lines: [t('stSkipped')] };
    const w = s.turn;
    if (w?.why === 'failed') return { cls: 'failed now', icon: w.who === 'ai' ? 'ai' : 'person', bad: t('stFailed'), lines: [w.who === 'ai' ? t('stAiTook') : t('stYou'), span(data.now - w.since)] };
    if (w) return { cls: `now ${w.who}`, icon: w.who === 'ai' ? 'ai' : w.why === 'hold' ? (w.text === 'page' ? 'screen' : 'lock') : 'person', lines: [w.who === 'you' ? t('stYou') : w.by ? t('stAiWorks') : t('stAi'), span(data.now - w.since)] };
    if (s.keeps) return { cls: 'now', icon, lines: [t('stOpen')] };
    return { cls: 'now', icon, lines: [t('stRunning'), time, ...more] };
  }
  const forks = (n: Node) => n.kind === 'together' || n.kind === 'first';
  const LABEL = { together: 'together', first: 'first', later: 'later' } as const;
</script>

{#snippet link(on: boolean, label = '', arrow = true)}
  <div class="link" class:on class:arrow>{#if label}<span title={label}>{label}</span>{/if}</div>
{/snippet}

{#snippet box(n: Node, aside = false)}
  {@const l = look(n)}
  <button type="button" class="node {l.cls}" class:aside class:picked={picked === n.id} data-node={n.id} disabled={!onpick} onclick={() => onpick?.(n.id)}>
    <span class="round">{#if l.icon}<Icon name={l.icon} size={14} />{/if}</span>
    <span class="text"><b>{n.name}</b>{#if l.bad || l.lines.length || aside}<small>{#if l.bad}<em>{l.bad}</em>{l.lines.length ? ' · ' : ''}{/if}{(aside && !run ? [t('notWaited')] : l.lines).join(' · ')}</small>{/if}</span>
  </button>
{/snippet}

{#snippet column(list: Node[], aside = false)}
  <div class="column">
    {#each list as n, i (n.id)}
      {#if n.kind === 'background'}
        <div class="oneway"><div class="line" class:on={reached(n)}></div><div class="off"><span>{t('background')}</span>{@render column(n.children ?? [], true)}</div></div>
      {:else}
        {#if i > 0}{@render link(reached(n), '', !forks(n))}{/if}
        {@render one(n, aside)}
      {/if}
    {/each}
  </div>
{/snippet}

{#snippet one(n: Node, aside: boolean)}
  {#if n.kind === 'together' || n.kind === 'first'}
    {@const on = reached(n)}
    <div class="fork" class:on>
      <span class="label">{t(LABEL[n.kind])}</span>
      <div class="parts">
        {#each n.children ?? [] as c (c.id)}
          <div class="part" class:on={reached(c)}>{@render link(reached(c))}{@render one(c, aside)}<div class="rest"></div></div>
        {/each}
      </div>
    </div>
  {:else if n.kind === 'later'}
    <div class="frame"><span class="label">{t('later')}</span>{@render column(n.children ?? [], aside)}</div>
  {:else if n.kind === 'loop'}
    <div class="frame"><span class="label" title={n.name}>{t('loop', n.name ?? '')}</span>{@render column(n.children ?? [], aside)}</div>
  {:else if n.kind === 'if'}
    <div class="frame">
      <span class="label" title={n.name}>{t('ifIs', n.name ?? '')}</span>
      {#if n.children?.length}{@render column(n.children, aside)}{/if}
      {#if n.otherwise?.length}<span class="label">{t('ifNot')}</span>{@render column(n.otherwise, aside)}{/if}
    </div>
  {:else}
    {@render box(n, aside)}
    {#if n.children?.length}<div class="frame inner">{@render column(n.children, aside)}</div>{/if}
  {/if}
{/snippet}

<div class="flow">
  {#if steps.length}
    <span class="end start" class:on={true}>{t('begin')}</span>
    {@render link(!!run, '', !forks(steps[0]))}
    {@render column(steps)}
    {@render link(run?.state === 'done')}
    <span class="end" class:on={run?.state === 'done'}>{t('end')}</span>
  {:else}
    <p class="muted">{t('noSteps')}</p>
  {/if}
</div>

<style>
  .flow {
    --line: var(--border-strong);
    display: flex;
    flex-direction: column;
    align-items: center;
    padding: 14px 16px 16px;
    overflow-x: auto;
  }
  .flow > :global(.column) {
    width: 100%;
  }
  p {
    margin: 8px 0;
  }
  .column {
    display: flex;
    flex-direction: column;
    align-items: center;
    width: 100%;
    min-width: 0;
  }
  .end {
    flex: none;
    min-width: 90px;
    height: 26px;
    padding: 0 14px;
    display: grid;
    place-items: center;
    border: 1px solid var(--border-strong);
    border-radius: 13px;
    font-size: 13px;
  }
  .end.on {
    border-color: var(--accent);
    background: var(--accent);
    color: var(--on-accent);
    font-weight: 600;
  }
  .link {
    position: relative;
    flex: none;
    width: 2px;
    height: 24px;
    background: var(--line);
  }
  .link.on,
  .line.on {
    --line: var(--accent-line);
  }
  .link.arrow::after {
    content: '';
    position: absolute;
    left: -3px;
    bottom: 1px;
    width: 6px;
    height: 6px;
    border: solid var(--line);
    border-width: 0 2px 2px 0;
    transform: rotate(45deg);
  }
  .node {
    display: flex;
    align-items: center;
    gap: 10px;
    width: 300px;
    max-width: 100%;
    min-height: 54px;
    padding: 7px 14px 7px 12px;
    border: 1px solid var(--border-strong);
    border-radius: 12px;
    background: var(--surface);
    text-align: left;
    cursor: default;
  }
  .node:not(:disabled) {
    cursor: pointer;
  }
  .node:not(:disabled):hover,
  .node.picked {
    background: var(--accent-softer);
  }
  .text {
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
    font-weight: 600;
  }
  small {
    font-size: 12.5px;
    line-height: 17px;
    color: var(--muted);
  }
  em {
    font-style: normal;
    color: var(--danger);
  }
  .round {
    position: relative;
    flex: none;
    width: 26px;
    height: 26px;
    display: grid;
    place-items: center;
    border: 2px solid var(--border);
    border-radius: 50%;
    color: var(--muted);
  }
  .done {
    border-color: var(--accent-line);
  }
  .done .round {
    border-color: transparent;
    background: var(--ok-bg);
    color: var(--ok-ink);
  }
  .failed {
    border-color: var(--danger);
  }
  .failed .round {
    color: var(--danger);
  }
  .now {
    border-width: 2px;
    border-color: var(--accent-line);
    background: var(--accent-softer);
  }
  .now.failed {
    border-color: var(--danger);
    background: var(--surface);
  }
  .now.you {
    border-color: var(--warn-ink);
    background: var(--warn-bg);
  }
  .now .round::after {
    content: '';
    position: absolute;
    inset: -2px;
    border: 2px solid transparent;
    border-top-color: var(--accent-line);
    border-radius: 50%;
    animation: turn 1.4s linear infinite;
  }
  .now.you .round::after {
    animation: none;
    border-color: transparent;
  }
  @keyframes turn {
    to {
      transform: rotate(360deg);
    }
  }
  @media (prefers-reduced-motion: reduce) {
    .now .round::after {
      animation: none;
    }
  }
  .ahead b {
    color: var(--muted);
  }
  .aside {
    width: 100%;
    border-style: dashed;
  }

  /* Side by side: a line above with a branch to each, and one below that gathers them. */
  .fork {
    position: relative;
    width: 100%;
  }
  .label {
    display: block;
    max-width: 100%;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
    font-size: 12px;
    line-height: 16px;
    color: var(--muted);
  }
  .fork > .label {
    position: absolute;
    top: -9px;
    left: calc(50% + 8px);
    padding: 0 5px;
    background: var(--surface);
    z-index: 1;
  }
  .parts {
    display: flex;
    justify-content: center;
  }
  .part {
    position: relative;
    flex: 1 1 0;
    min-width: 0;
    padding: 0 8px;
    display: flex;
    flex-direction: column;
    align-items: center;
  }
  .part.on {
    --line: var(--accent-line);
  }
  .part::before,
  .part::after {
    content: '';
    position: absolute;
    left: 0;
    right: 0;
    height: 2px;
    background: var(--line);
  }
  .part::before {
    top: 0;
  }
  .part::after {
    bottom: 0;
  }
  .part:first-child::before,
  .part:first-child::after {
    left: calc(50% - 1px);
  }
  .part:last-child::before,
  .part:last-child::after {
    right: calc(50% - 1px);
  }
  .part:only-child::before,
  .part:only-child::after {
    display: none;
  }
  .rest {
    flex: 1;
    width: 2px;
    min-height: 14px;
    background: var(--line);
  }

  .oneway {
    display: grid;
    grid-template-columns: 1fr 2px 1fr;
    width: 100%;
  }
  .line {
    grid-column: 2;
    background: var(--line);
  }
  .off {
    position: relative;
    grid-column: 3;
    min-width: 0;
    padding: 26px 0 8px 26px;
  }
  .off::before {
    content: '';
    position: absolute;
    left: 0;
    top: 11px;
    width: 50%;
    height: 16px;
    border: dashed var(--border-strong);
    border-width: 1.5px 1.5px 0 0;
    border-top-right-radius: 8px;
  }
  .off > span {
    position: absolute;
    top: 3px;
    left: 20px;
    padding: 0 5px;
    background: var(--surface);
    font-size: 12px;
    line-height: 16px;
    color: var(--muted);
  }

  .frame {
    display: flex;
    flex-direction: column;
    align-items: center;
    gap: 8px;
    width: 100%;
    max-width: 640px;
    padding: 8px 12px 12px;
    border: 1px dashed var(--border-strong);
    border-radius: 12px;
  }
  .inner {
    width: calc(100% - 24px);
    padding-top: 12px;
    border-top: 0;
    border-radius: 0 0 12px 12px;
  }
</style>
