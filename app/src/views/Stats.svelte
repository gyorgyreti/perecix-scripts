<script lang="ts">
  // How long the scripts have run. Three have a colour of their own, the rest is together.
  import EmptyState from 'perecix-common/EmptyState.svelte';
  import { api, type Entry } from '../lib/api';
  import { data } from '../lib/data.svelte';
  import { span, when } from '../lib/format';
  import { app, t } from '../lib/info.svelte';

  const PERIODS = [[7, 'days7'], [14, 'days14'], [90, 'days90'], [0, 'daysAll']] as const;
  const DAY = 86_400_000;
  let days = $state(14), entries = $state.raw<Entry[]>([]), loaded = $state(false);
  $effect(() => {
    void data.scripts;
    const wanted = days;
    void api.stats(wanted).then((e) => wanted === days && ((entries = e), (loaded = true)));
  });

  interface Total {
    key: string;
    name: string;
    starts: number;
    work: number;
    wait: number;
    last: number;
  }
  const totals = $derived.by(() => {
    const by = new Map<string, Total>();
    for (const e of entries) {
      const o = by.get(e.script) ?? { key: e.script, name: e.name, starts: 0, work: 0, wait: 0, last: 0 };
      by.set(e.script, { ...o, starts: o.starts + 1, work: o.work + e.work_ms, wait: o.wait + e.wait_ms, name: e.at >= o.last ? e.name : o.name, last: Math.max(o.last, e.at) });
    }
    return [...by.values()].sort((a, b) => b.work - a.work);
  });
  const shown = $derived.by(() => {
    if (totals.length <= 4) return totals;
    const rest = totals.slice(3);
    return [...totals.slice(0, 3), rest.reduce((a, b) => ({ key: '', name: t('others'), starts: a.starts + b.starts, work: a.work + b.work, wait: a.wait + b.wait, last: Math.max(a.last, b.last) }))].map((o, i) => (i === 3 ? { ...o, key: '', name: t('others') } : o));
  });
  const place = (script: string) => {
    const i = shown.findIndex((o) => o.key === script);
    return i < 0 ? shown.length - 1 : i;
  };

  const oldest = $derived(entries.reduce((a, e) => Math.min(a, e.at * 1000), Date.now()));
  const step = $derived(days === 7 || days === 14 ? 'day' : days === 90 || Date.now() - oldest < 200 * DAY ? 'week' : 'month');
  function begin(at: number): number {
    const d = new Date(at);
    d.setHours(0, 0, 0, 0);
    if (step === 'week') d.setDate(d.getDate() - ((d.getDay() + 6) % 7));
    if (step === 'month') d.setDate(1);
    return d.getTime();
  }
  function after(at: number): number {
    const d = new Date(at);
    if (step === 'month') d.setMonth(d.getMonth() + 1);
    else d.setDate(d.getDate() + (step === 'week' ? 7 : 1));
    return d.getTime();
  }
  const bars = $derived.by(() => {
    const out: { at: number; parts: number[]; sum: number }[] = [];
    for (let at = begin(days ? Date.now() - (days - 1) * DAY : oldest); at <= Date.now(); at = after(at)) out.push({ at, parts: shown.map(() => 0), sum: 0 });
    const where = new Map(out.map((b) => [b.at, b]));
    for (const e of entries) {
      const b = where.get(begin(e.at * 1000));
      if (!b) continue;
      b.parts[place(e.script)] += e.work_ms / 60_000;
      b.sum += e.work_ms / 60_000;
    }
    return out;
  });
  /** A round step, so that there are four or five lines. */
  const unit = $derived.by(() => {
    const most = Math.max(...bars.map((b) => b.sum), 0.01), raw = most / 4, p = 10 ** Math.floor(Math.log10(raw));
    return [1, 2, 5, 10].map((n) => n * p).find((n) => n >= raw)!;
  });
  const top = $derived(Math.ceil(Math.max(...bars.map((b) => b.sum), 0.01) / unit) * unit);
  const lines = $derived(Array.from({ length: Math.round(top / unit) + 1 }, (_, i) => i * unit));
  const number = (n: number) => n.toLocaleString(app.info.lang, { maximumFractionDigits: 2 });
  const label = (at: number) => new Date(at).toLocaleDateString(app.info.lang, step === 'day' ? (days === 7 || days === 14 ? { weekday: 'narrow' } : { day: 'numeric' }) : step === 'week' ? { month: 'short', day: 'numeric' } : { month: 'short' });
  const full = (at: number) => new Date(at).toLocaleDateString(app.info.lang, step === 'month' ? { year: 'numeric', month: 'long' } : { month: 'long', day: 'numeric' });
</script>

<div class="head">
  <div><h1>{t('stats')}</h1></div>
  <div class="periods" role="tablist">{#each PERIODS as [d, key]}<button role="tab" aria-selected={days === d} class:on={days === d} onclick={() => (days = d)}>{t(key)}</button>{/each}</div>
</div>

{#if entries.length}
  <div class="box chart">
    <div class="top"><h2>{t(step === 'day' ? 'perDay' : step === 'week' ? 'perWeek' : 'perMonth')}<small>{t('minutesHint')}</small></h2>
      <span class="legend">{#each shown as o, i}<span><i class="c{i}"></i>{o.name}</span>{/each}</span></div>
    <div class="plot">
      {#each lines as l}<div class="line" style:bottom="{(l / top) * 100}%"><span>{number(l)}</span></div>{/each}
      <div class="bars">
        {#each bars as b}
          <div class="bar" title={[full(b.at), ...shown.map((o, i) => (b.parts[i] ? `${o.name}: ${span(b.parts[i] * 60)}` : '')).filter(Boolean)].join('\n')}>
            {#each b.parts as p, i}{#if p}<i class="c{i}" style:height="{(p / top) * 100}%"></i>{/if}{/each}
          </div>
        {/each}
      </div>
    </div>
    <div class="days">{#each bars as b, i}<span>{bars.length > 16 && i % Math.ceil(bars.length / 12) ? '' : label(b.at)}</span>{/each}</div>
  </div>
  <div class="box table">
    <table>
      <thead><tr><th>{t('thScript')}</th><th>{t('thStarts')}</th><th>{t('thTime')}</th><th>{t('thOne')}</th><th>{t('thWait')}</th><th>{t('thLast')}</th></tr></thead>
      <tbody>
        {#each shown as o, i}
          <tr><th scope="row"><i class="c{i}"></i>{o.name}</th><td>{o.starts}</td><td>{span(o.work / 1000)}</td><td>{span(o.work / o.starts / 1000)}</td><td>{o.wait >= 1000 ? span(o.wait / 1000) : '–'}</td><td>{when(o.last)}</td></tr>
        {/each}
      </tbody>
    </table>
  </div>
  <p class="note">{t('staysHere')}</p>
{:else if loaded}
  <EmptyState text={t('emptyStats')} hint={t('staysHere')} />
{/if}

<style>
  .periods {
    display: flex;
    gap: 4px;
  }
  .periods button {
    height: 34px;
    padding: 0 12px;
    border: 0;
    border-radius: 9px;
    background: none;
    color: var(--muted);
  }
  .periods .on {
    background: var(--accent-soft);
    color: var(--accent-ink);
    font-weight: 600;
  }
  .chart {
    --c0: #2f8f6b;
    --c1: #d08a1d;
    --c2: #3a6fc4;
    --c3: #a4508b;
    padding: 14px 16px 12px;
  }
  .table {
    --c0: #2f8f6b;
    --c1: #d08a1d;
    --c2: #3a6fc4;
    --c3: #a4508b;
    margin-top: 14px;
    overflow-x: auto;
  }
  :global([data-theme='dark']) :is(.chart, .table) {
    --c0: #45a881;
    --c1: #d99a35;
    --c2: #6b95e0;
    --c3: #c274ab;
  }
  .c0 {
    background: var(--c0);
  }
  .c1 {
    background: var(--c1);
  }
  .c2 {
    background: var(--c2);
  }
  .c3 {
    background: var(--c3);
  }
  .top {
    display: flex;
    flex-wrap: wrap;
    justify-content: space-between;
    gap: 4px 16px;
  }
  .legend {
    display: flex;
    flex-wrap: wrap;
    gap: 4px 14px;
    font-size: 12.5px;
    color: var(--muted);
  }
  .legend i,
  th i {
    display: inline-block;
    width: 10px;
    height: 10px;
    margin-right: 7px;
    border-radius: 3px;
  }
  .plot {
    position: relative;
    height: 180px;
    margin: 14px 0 0 44px;
  }
  .line {
    position: absolute;
    left: 0;
    right: 0;
    border-top: 1px solid var(--border);
  }
  .line span {
    position: absolute;
    right: calc(100% + 10px);
    top: -8px;
    font-size: 11.5px;
    line-height: 16px;
    color: var(--muted);
  }
  .bars,
  .days {
    display: flex;
  }
  .bars {
    position: absolute;
    inset: 0;
  }
  .bar {
    flex: 1;
    display: flex;
    flex-direction: column-reverse;
    align-items: center;
  }
  .bar i {
    width: min(26px, 70%);
    border-top: 2px solid var(--surface);
    border-radius: 3px 3px 0 0;
    background-clip: padding-box;
  }
  .bar:hover {
    background: var(--accent-softer);
  }
  .days {
    margin: 6px 0 0 44px;
  }
  .days span {
    flex: 1;
    min-width: 0;
    text-align: center;
    white-space: nowrap;
    font-size: 11.5px;
    color: var(--muted);
  }
  table {
    width: 100%;
    border-collapse: collapse;
    font-size: 13.5px;
  }
  th,
  td {
    height: 41px;
    padding: 0 16px;
    text-align: right;
    font-weight: 400;
    white-space: nowrap;
  }
  thead th {
    font-size: 12.5px;
    color: var(--muted);
  }
  th:first-child {
    text-align: left;
    white-space: normal;
  }
  tbody th {
    font-weight: 600;
  }
  tbody tr {
    border-top: 1px solid var(--border);
  }
</style>
