<script lang="ts">
  // A script: its steps, live if it runs, what it can use and what it needs.
  import EmptyState from 'perecix-common/EmptyState.svelte';
  import MessageBar from 'perecix-common/MessageBar.svelte';
  import { api, over, type StartError, type Whole } from '../lib/api';
  import { data, watchRun } from '../lib/data.svelte';
  import Flow from '../lib/Flow.svelte';
  import { systems, SYSTEM, whyNot } from '../lib/format';
  import Icon from '../lib/Icon.svelte';
  import { app, t } from '../lib/info.svelte';
  import { counts, here } from '../lib/look';
  import { syncStatus } from '../lib/sync.svelte';
  import { describe, group } from '../lib/uses';

  let { id, go }: { id: string; go: (route: string) => void } = $props();

  let s = $state.raw<Whole | null>(null), gone = $state(false), error = $state(''), busy = $state(false);
  // Read again when anything has changed.
  $effect(() => {
    void data.scripts;
    const wanted = id;
    void api.script(wanted).then((v) => wanted === id && ((s = v), (gone = !v)));
  });
  $effect(() => {
    void id;
    error = '';
  });

  const going = $derived(data.runs.find((r) => r.script === id && !over(r.state)));
  const live = watchRun(() => going?.id), run = $derived(live.run);
  const missing = $derived((s?.needs ?? []).filter((n) => !n.ok));
  const can = $derived(!!s && s.standing === 'approved' && !s.error && !missing.length && here(s.meta) && !going);
  const broken = $derived(s?.flow.error);

  async function start() {
    if (s!.has_inputs) return go(`start/${id}`);
    busy = true;
    error = '';
    try {
      go(`run/${await api.start(id, {})}`);
    } catch (e) {
      error = whyNot(e as StartError);
    }
    busy = false;
  }
</script>

{#if gone}
  <EmptyState text={t('eGone')} />
{:else if s}
  <div class="head">
    <div><h1>{s.meta.name}</h1>{#if s.meta.description}<p>{s.meta.description}</p>{/if}</div>
    <button class="icon-btn star" class:on={s.prefs.favorite} aria-pressed={s.prefs.favorite} title={t('favorite')} aria-label={t('favorite')} onclick={() => api.prefs(id, { ...s!.prefs, favorite: !s!.prefs.favorite })}><Icon name="star" size={18} /></button>
    <button class="btn" onclick={() => go(`edit/${id}`)}><Icon name="edit" />{t('edit')}</button>
    {#if going}
      <button class="btn primary" onclick={() => go(`run/${going.id}`)}><Icon name="play" />{t('open')}</button>
    {:else}
      <button class="btn primary" disabled={!can || busy} onclick={start}><Icon name="play" />{t(busy ? 'starting' : s.has_inputs ? 'startForm' : 'start')}</button>
    {/if}
  </div>
  <div class="pills">
    <span class="pill">{t('version', s.meta.version)}</span>
    {#if s.standing === 'approved'}<span class="pill ok"><Icon name="check" size={13} />{t('approved')}</span>{:else}<span class="pill warn"><Icon name="shield" size={13} />{t(s.standing === 'new' ? 'notApproved' : 'changedOutside')}</span>{/if}
    {#if s.prefs.ai_start}<span class="pill on"><Icon name="plug" size={13} />{t('aiCanStart')}</span>{/if}
    {#if s.prefs.ai_on_error}<span class="pill on"><Icon name="ai" size={13} />{t('aiTakes')}</span>{/if}
    {#if s.prefs.local_only && syncStatus()?.chosen}<span class="pill"><Icon name="lock" size={13} />{t('localOnly')}</span>{/if}
    <span class="pill"><Icon name="screen" size={13} />{systems(s.meta.systems)}</span>
  </div>

  {#if error}<MessageBar kind="bad">{error}</MessageBar>{/if}
  {#if s.error}
    <MessageBar kind="bad"><b>{t('brokenBar')}</b> {s.error}</MessageBar>
  {:else if broken}
    <MessageBar kind="bad"><b>{t('syntaxBar', s.flow.line ?? 0)}</b> {broken}</MessageBar>
  {:else if s.standing !== 'approved'}
    <MessageBar kind="warn">{t(s.standing === 'new' ? 'notApprovedBar' : 'changedBar')}{#snippet buttons()}<button class="btn small" onclick={() => go(`review/${id}`)}>{t('review')}</button>{/snippet}</MessageBar>
  {:else if !here(s.meta)}
    <MessageBar kind="warn">{t('otherSystem', systems(s.meta.systems))}</MessageBar>
  {:else if missing.length}
    <MessageBar kind="warn"><b>{t('missingBar', missing.map((n) => n.name).join(', '))}</b> {t('missingAfter')}</MessageBar>
  {/if}

  {#if s.ask_drive}
    <div class="ask"><MessageBar>{t('askDrive')}{#snippet buttons()}<button class="btn small primary" onclick={() => api.localOnly(id, false)}>{t('askDriveYes')}</button><button class="btn small" onclick={() => api.localOnly(id, true)}>{t('askDriveNo')}</button>{/snippet}</MessageBar></div>
  {/if}

  {#if s.has_inputs && can}
    <div class="box rows section"><div><span class="sign"><Icon name="list" /></span><span class="what"><b>{t('inputs')}</b><small>{t('inputsHint')}</small></span><button class="btn small" onclick={() => go(`start/${id}`)}>{t('open')}</button></div></div>
  {/if}

  {#if !broken}
    <h2 class="section">{t('steps')}{#if run}<small>{t('live', counts(run))}</small>{/if}</h2>
    <div class="box"><Flow steps={run?.flow ?? s.flow.steps} {run} /></div>
  {/if}

  <div class="two section">
    <section>
      <h2>{t('uses')}</h2>
      <div class="box rows">
        {#each group(s.meta.uses) as u}
          <div><span class="sign"><Icon name={u.icon} /></span><span class="what"><b>{u.title}</b>{#if describe(u)}<small>{describe(u)}</small>{/if}</span></div>
        {:else}<div><span class="what"><small>{t('usesNothing')}</small></span></div>{/each}
      </div>
    </section>
    <section>
      <h2>{t('needsTitle')}<small>{t(missing.length ? 'checkedEvery' : 'allThere')}</small></h2>
      <div class="box rows">
        <div><span class="sign {here(s.meta) ? 'ok' : 'warn'}"><Icon name={here(s.meta) ? 'check' : 'x'} /></span><span class="what"><b>{systems(s.meta.systems)}</b><small>{t('thisSystem', SYSTEM[app.info.platform] ?? app.info.platform)}</small></span></div>
        {#each s.needs as n}
          <div>
            <span class="sign {n.ok ? 'ok' : 'warn'}"><Icon name={n.ok ? 'check' : 'x'} /></span>
            <span class="what"><b>{n.name}</b><small>{n.elsewhere ? t('elsewhere') : [n.version && t('orNewer', n.version), n.ok ? (n.version ? '' : t('hereIs')) : n.found ? t('tooOld', n.found) : t('notHere')].filter(Boolean).join(' · ')}</small>{#if !n.ok}
              {#if n.host}<small>{n.host}</small>{/if}
              <span class="btns">
                {#if n.url}<button class="btn small" title={n.url} onclick={() => api.openLink(n.url)}><Icon name="link" size={14} />{t('download')}</button>{/if}
                <button class="btn small" onclick={() => api.chooseProgram(id, n.name)}>{t('showWhere')}</button>
              </span>{/if}
            </span>
          </div>
        {/each}
        {#each s.meta.packages as p}
          <div><span class="sign ok"><Icon name="check" /></span><span class="what"><b>{t('package', p)}</b><small>{t('packageHint')}</small></span></div>
        {/each}
      </div>
    </section>
  </div>
{/if}

<style>
  .two {
    display: grid;
    grid-template-columns: repeat(auto-fit, minmax(min(100%, 270px), 1fr));
    gap: 16px;
    align-items: start;
  }
  .ask {
    margin-top: 8px;
  }
  .star.on {
    --star: currentColor;
  }
  .btns {
    display: flex;
    flex-wrap: wrap;
    gap: 6px;
    margin: 6px 0 2px;
  }
  :global(.head) .icon-btn {
    height: 36px;
  }
</style>
