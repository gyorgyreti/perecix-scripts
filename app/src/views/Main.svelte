<script lang="ts">
  import { onMount, untrack } from 'svelte';
  import AppWindow from 'perecix-common/AppWindow.svelte';
  import Dialog from 'perecix-common/Dialog.svelte';
  import EmptyState from 'perecix-common/EmptyState.svelte';
  import MessageBar from 'perecix-common/MessageBar.svelte';
  import NavItem from 'perecix-common/NavItem.svelte';
  import NavTitle from 'perecix-common/NavTitle.svelte';
  import { api, errText, on, type StartError, type UpdateInfo } from '../lib/api';
  import { data, startData } from '../lib/data.svelte';
  import { systems, when, whyNot } from '../lib/format';
  import Icon, { type Name } from '../lib/Icon.svelte';
  import { app, t } from '../lib/info.svelte';
  import type { Key } from '../lib/i18n';
  import Logo from '../lib/Logo.svelte';
  import { here, iconOf, lineOf } from '../lib/look';
  import { template, TEMPLATES, type Template } from '../lib/templates';
  import Approval from './Approval.svelte';
  import Editor from './Editor.svelte';
  import RunPage from './RunPage.svelte';
  import Runs from './Runs.svelte';
  import ScriptPage from './ScriptPage.svelte';
  import Settings from './Settings.svelte';
  import Start from './Start.svelte';
  import Stats from './Stats.svelte';

  let { route = '' }: { route?: string } = $props();

  let at = $state(untrack(() => route) || 'scripts'), dirty = $state(false), wanted = $state('');
  const view = $derived(at.split('/')[0]), id = $derived(at.split('/').slice(1).join('/'));

  function go(to: string) {
    // What is written in the editor is not lost by a click elsewhere.
    if (view === 'edit' && dirty && to !== at) return void (wanted = to);
    at = to;
    query = '';
  }
  function leave() {
    dirty = false;
    at = wanted;
    wanted = '';
  }

  let query = $state(''), error = $state(''), stopped = $state(false);
  let update = $state<UpdateInfo | null>(null), later = $state(false), progress = $state<number | null | undefined>(undefined), updateError = $state('');

  const list = $derived(data.scripts.filter((s) => `${s.meta.name} ${s.meta.description}`.toLocaleLowerCase().includes(query.trim().toLocaleLowerCase())));
  const unapproved = $derived(data.scripts.filter((s) => s.standing !== 'approved' && !s.error));
  const waiting = $derived(data.going.filter((r) => r.state === 'you').length), approvals = $derived(data.proposals.length + unapproved.length);
  const asks = $derived(app.info.settings.mcp ? app.info.settings.clients.filter((c) => c.allowed === null) : []);
  const NAV: { id: string; text: Key; icon: Name; own: string[] }[] = [
    { id: 'scripts', text: 'scripts', icon: 'grid', own: ['scripts', 'script', 'start', 'edit'] },
    { id: 'now', text: 'runningNow', icon: 'play', own: ['now'] },
    { id: 'you', text: 'waitingYou', icon: 'hand', own: ['you'] },
    { id: 'approval', text: 'forApproval', icon: 'shield', own: ['approval', 'proposal', 'review'] },
  ];
  const count = $derived<Record<string, number>>({ scripts: data.scripts.length, now: data.going.length, you: waiting, approval: approvals });
  const running = $derived(view === 'run' && data.going.some((r) => r.id === id));
  const withList = $derived(view === 'scripts' || view === 'script');

  // With nothing chosen, the first one is open.
  $effect(() => {
    if (view === 'scripts' && data.scripts.length) at = `script/${data.scripts[0].id}`;
  });

  async function start(s: (typeof data.scripts)[number]) {
    error = '';
    if (s.has_inputs) return go(`start/${s.id}`);
    try {
      go(`run/${await api.start(s.id, {})}`);
    } catch (e) {
      error = whyNot(e as StartError);
    }
  }

  let creating = $state(false), name = $state(''), kind = $state<Template>('tplEmpty');
  async function create() {
    error = '';
    try {
      const content = template(kind, name.trim()), made = await api.create(name.trim(), content);
      // Our own template: nothing in it that the user has to look through.
      await api.approve(made, content, '', null);
      creating = false;
      go(`edit/${made}`);
    } catch (e) {
      creating = false;
      error = errText(e);
    }
  }
  function ask() {
    [name, kind, creating] = ['', 'tplEmpty', true];
  }

  async function install() {
    updateError = '';
    progress = null;
    try {
      await api.updateInstall();
    } catch (e) {
      updateError = errText(e);
      progress = undefined;
    }
  }
  onMount(() => {
    const end = startData();
    void api.updatePending().then((u) => (update = u));
    const off = on({
      navigate: (r: string) => go(r),
      'stopped-all': () => ((stopped = true), setTimeout(() => (stopped = false), 5000)),
      update: (u: UpdateInfo) => ((update = u), (later = false)),
      'update-progress': (p: number | null) => (progress = p),
    });
    return () => (end(), off());
  });
</script>

{#snippet column()}
  <div class="find">
    <label><Icon name="search" /><input class="input" type="search" placeholder={t('search')} aria-label={t('search')} bind:value={query} /></label>
    <button class="btn primary" title={t('newScript')} aria-label={t('newScript')} onclick={ask}><Icon name="plus" /></button>
  </div>
  {#each list as s (s.id)}
    {@const l = lineOf(s)}
    <div class="item" class:open={id === s.id}>
      <button class="main" aria-current={id === s.id} onclick={() => go(`script/${s.id}`)}>
        <span class="sign"><Icon name={iconOf(s.meta)} /></span><span class="what"><b>{s.meta.name}</b><small class:warn={l.warn}>{l.text}</small></span><span class="on" class:elsewhere={!here(s.meta)}>{systems(s.meta.systems)}</span>
      </button>
      {#if s.standing === 'approved' && !s.error && !s.missing && here(s.meta) && !data.going.some((r) => r.script === s.id)}
        <button class="icon-btn" title={t('start')} aria-label="{t('start')}: {s.meta.name}" onclick={() => start(s)}><Icon name="play" /></button>
      {/if}
    </div>
  {:else}{#if query}<p class="muted none">{t('noMatch')}</p>{/if}{/each}
{/snippet}

<AppWindow navLabel={t('views')} list={withList && data.scripts.length ? column : undefined}>
  {#snippet logo()}<Logo />{/snippet}
  {#snippet nav()}
    {#each NAV as n}
      <NavItem text={t(n.text)} count={count[n.id] || ''} warn={n.id === 'you' || n.id === 'approval'} active={n.own.includes(view) || (n.id === 'now' && running)} onclick={() => go(n.id)}>{#snippet icon()}<Icon name={n.icon} />{/snippet}</NavItem>
    {/each}
    <NavTitle text={t('tools')} />
    <NavItem text={t('runs')} active={view === 'runs' || (view === 'run' && !running)} onclick={() => go('runs')}>{#snippet icon()}<Icon name="list" />{/snippet}</NavItem>
    <NavItem text={t('stats')} active={view === 'stats'} onclick={() => go('stats')}>{#snippet icon()}<Icon name="chart" />{/snippet}</NavItem>
  {/snippet}
  {#snippet foot()}
    <NavItem text={t('settings')} active={view === 'settings'} onclick={() => go('settings/general')}>{#snippet icon()}<Icon name="settings" />{/snippet}</NavItem>
  {/snippet}
  {#snippet messages()}
    {#if update && !later}
      <MessageBar><b>{t('updateReady')} {update.version}</b><br />{updateError || t('updateText')}
        {#snippet buttons()}
          {#if progress === undefined}<button class="btn small" onclick={() => (later = true)}>{t('laterOn')}</button>{/if}
          <button class="btn small primary" disabled={progress !== undefined} onclick={install}>{progress === undefined ? t('updateNow') : `${t('updating')} ${progress != null ? progress + '%' : ''}`}</button>
        {/snippet}
      </MessageBar>
    {/if}
    {#if !app.info.python.ready}
      <MessageBar kind={app.info.python.busy ? 'info' : 'bad'}><b>Python {app.info.python_version}.</b> {t(app.info.python.busy ? 'pyBusy' : 'pyBad')} {app.info.python.error}
        {#snippet buttons()}{#if !app.info.python.busy}<button class="btn small" onclick={() => api.python()}>{t('retry')}</button>{/if}{/snippet}
      </MessageBar>
    {/if}
    {#each asks as c (c.name)}
      <MessageBar><b>{t('aiBar', c.name)}</b>
        {#snippet buttons()}<button class="btn small" onclick={() => api.client(c.name, false)}>{t('deny')}</button><button class="btn small primary" onclick={() => api.client(c.name, true)}>{t('allow')}</button>{/snippet}
      </MessageBar>
    {/each}
    {#if stopped}<MessageBar kind="warn">{t('stoppedAll')}</MessageBar>{/if}
    {#if error}<MessageBar kind="bad">{error}{#snippet buttons()}<button class="btn small" onclick={() => (error = '')}>{t('close')}</button>{/snippet}</MessageBar>{/if}
  {/snippet}

  {#if view === 'settings'}
    <Settings page={id || 'general'} {go} />
  {:else if view === 'stats'}
    <Stats />
  {:else if view === 'now' || view === 'you' || view === 'runs'}
    <Runs which={view} {go} />
  {:else if view === 'run'}
    <RunPage {id} {go} />
  {:else if view === 'start'}
    {#key id}<Start {id} {go} />{/key}
  {:else if view === 'edit'}
    {#key id}<Editor {id} {go} bind:dirty />{/key}
  {:else if view === 'proposal' || view === 'review'}
    <Approval kind={view} {id} {go} />
  {:else if view === 'approval'}
    <div class="head"><div><h1>{t('forApproval')}</h1></div></div>
    {#if approvals}
      <div class="box rows">
        {#each data.proposals as p (p.id)}
          <button class="row" onclick={() => go(`proposal/${p.id}`)}><span class="sign warn"><Icon name="shield" /></span><span class="what"><b>{data.scripts.find((s) => s.id === p.script)?.meta.name ?? p.script}</b><small>{t('proposedBy', p.by, when(p.at))}{p.note ? ` · ${p.note}` : ''}</small></span></button>
        {/each}
        {#each unapproved as s (s.id)}
          <button class="row" onclick={() => go(`review/${s.id}`)}><span class="sign warn"><Icon name="shield" /></span><span class="what"><b>{s.meta.name}</b><small>{t(s.standing === 'new' ? 'fileNew' : 'fileChanged')}</small></span></button>
        {/each}
      </div>
    {:else}<EmptyState text={t('emptyApproval')} />{/if}
  {:else if view === 'script'}
    <ScriptPage {id} {go} />
  {:else if data.loaded}
    <EmptyState text={t('emptyScripts')} hint={t('emptyScriptsHint')}>{#snippet buttons()}<button class="btn primary" onclick={ask}><Icon name="plus" />{t('newScript')}</button>{/snippet}</EmptyState>
  {/if}
</AppWindow>

{#if wanted}
  <Dialog title={t('edit')} onclose={() => (wanted = '')}>
    <p>{t('unsaved')}</p>
    {#snippet buttons()}<button class="btn danger" onclick={leave}>{t('discard')}</button><button class="btn primary" onclick={() => (wanted = '')}>{t('back')}</button>{/snippet}
  </Dialog>
{/if}
{#if creating}
  <Dialog title={t('newScript')} onclose={() => (creating = false)}>
    <form id="new" onsubmit={(e) => (e.preventDefault(), name.trim() && create())}>
      <label>{t('name')}<input class="input" bind:value={name} /></label>
      <label>{t('template')}<select class="input" bind:value={kind}>{#each TEMPLATES as k}<option value={k}>{t(k)}</option>{/each}</select></label>
    </form>
    {#snippet buttons()}<button class="btn" onclick={() => (creating = false)}>{t('cancel')}</button><button class="btn primary" form="new" disabled={!name.trim()}>{t('create')}</button>{/snippet}
  </Dialog>
{/if}

<style>
  .find {
    position: sticky;
    top: 0;
    z-index: 1;
    display: flex;
    gap: 8px;
    padding: 14px;
    border-bottom: 1px solid var(--border);
    background: var(--surface);
  }
  .find label {
    position: relative;
    flex: 1;
    min-width: 0;
    color: var(--muted);
  }
  .find label :global(svg) {
    position: absolute;
    left: 11px;
    top: 10px;
  }
  .find .input {
    width: 100%;
    height: 36px;
    padding-left: 34px;
    color: var(--text);
  }
  .find .btn {
    width: 36px;
    padding: 0;
  }
  .item {
    display: flex;
    align-items: center;
    padding-right: 12px;
    border-left: 3px solid transparent;
  }
  .item:hover {
    background: var(--surface-2);
  }
  .item.open {
    border-left-color: var(--accent-line);
    background: var(--accent-softer);
  }
  .open .sign {
    background: var(--accent-soft);
    color: var(--accent-ink);
  }
  .main {
    flex: 1;
    min-width: 0;
    display: flex;
    align-items: center;
    gap: 12px;
    min-height: 58px;
    padding: 6px 6px 6px 11px;
    border: 0;
    background: none;
    text-align: left;
  }
  .main .what {
    min-width: 0;
  }
  .main b,
  .main small {
    display: block;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .main b {
    font-size: 13.5px;
    line-height: 20px;
    font-weight: 600;
  }
  .main small {
    font-size: 12.5px;
    line-height: 18px;
    color: var(--muted);
  }
  .main .warn {
    color: var(--warn-ink);
  }
  .on {
    margin-left: auto;
    flex: none;
    font-size: 11.5px;
    color: var(--muted);
  }
  .on.elsewhere {
    opacity: 0.65;
  }
  .none {
    padding: 0 16px;
  }
  .row {
    width: 100%;
    border: 0;
    background: none;
    text-align: left;
  }
  .row:hover {
    background: var(--accent-softer);
  }
  form {
    display: flex;
    flex-direction: column;
    gap: 12px;
  }
  form label {
    display: flex;
    flex-direction: column;
    gap: 5px;
    font-size: 13px;
    font-weight: 600;
  }
</style>
