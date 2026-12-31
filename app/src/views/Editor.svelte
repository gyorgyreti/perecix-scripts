<script lang="ts">
  // The code of a script and the schema of its inputs, with what the app reads out of them.
  import { onMount, untrack } from 'svelte';
  import Dialog from 'perecix-common/Dialog.svelte';
  import MessageBar from 'perecix-common/MessageBar.svelte';
  import { api, errText, type Content, type Json, type Looked, type Prefs, type StartError, type Whole } from '../lib/api';
  import Back from '../lib/Back.svelte';
  import Code from '../lib/Code.svelte';
  import { data } from '../lib/data.svelte';
  import Field from '../lib/Field.svelte';
  import { keys, SYSTEM, whyNot } from '../lib/format';
  import { addProgram, setPackages, setSystems } from '../lib/head';
  import Icon from '../lib/Icon.svelte';
  import { app, t } from '../lib/info.svelte';
  import { syncStatus } from '../lib/sync.svelte';
  import { flat } from '../lib/look';
  import { explain, parse, start, type Problem } from '../lib/schema';
  import { describe, group } from '../lib/uses';

  let { id, go, dirty = $bindable(false) }: { id: string; go: (route: string) => void; dirty?: boolean } = $props();

  let s = $state.raw<Whole | null>(null), source = $state(''), schema = $state(''), looked = $state.raw<Looked | null>(null);
  let page = $state<'code' | 'inputs'>('code'), error = $state(''), message = $state(''), busy = $state(''), asking = $state<'' | 'remove' | 'program' | 'package'>('');
  // Whether what was opened here is what the user has approved: then everything new in it is theirs.
  let mine = false;

  // The editor works with simple line ends; the file keeps its own.
  const plain = (c: Content): Content => ({ source: c.source.replace(/\r\n/g, '\n'), schema: c.schema.replace(/\r\n/g, '\n') });
  const ends = (now: string, before: string) => (before.includes('\r\n') ? now.replace(/\n/g, '\r\n') : now);
  const written = (): Content => ({ source: ends(source, s!.content.source), schema: ends(schema, s!.content.schema || s!.content.source) });

  onMount(async () => {
    s = await api.script(id);
    if (!s) return;
    ({ source, schema } = plain(s.content));
    mine = s.standing === 'approved';
    looked = { meta: s.error ? null : s.meta, meta_error: s.error, schema_error: null, flow: s.flow };
  });
  // Another program, such as VS Code, has saved it. What is unsaved here is not lost by that.
  $effect(() => {
    void data.scripts;
    untrack(async () => {
      const v = await api.script(id);
      if (!v || !s) return;
      const outside = v.content.source !== s.content.source || v.content.schema !== s.content.schema;
      if (outside && !dirty) {
        ({ source, schema } = plain(v.content));
        mine = v.standing === 'approved';
      }
      s = v;
    });
  });
  $effect(() => {
    const saved = s && plain(s.content);
    dirty = !!saved && (source !== saved.source || schema !== saved.schema);
  });
  $effect(() => {
    const content = { source, schema };
    if (!s) return;
    const timer = setTimeout(async () => (looked = await api.look(id, content)), 350);
    return () => clearTimeout(timer);
  });

  async function save() {
    busy = 'save';
    error = message = '';
    try {
      const content = written();
      await api.save(id, content);
      s = { ...s!, content };
      const l = await api.look(id, content), ok = !l.meta_error && !l.schema_error && !l.flow.error;
      if (mine && ok) {
        await api.approve(id, content, l.meta!.packages.length ? await api.lock(id, content) : '', null);
        message = t('saved');
      } else if (ok) return go(`review/${id}`);
    } catch (e) {
      error = errText(e);
    } finally {
      busy = '';
    }
  }
  async function trial() {
    busy = 'try';
    error = '';
    try {
      const run = await api.tryOut(id, written(), (value ?? {}) as any);
      go(`run/${run}`);
    } catch (e) {
      error = whyNot(e as StartError);
    }
    busy = '';
  }

  const meta = $derived(looked?.meta), steps = $derived(flat(looked?.flow.steps ?? []));
  const prefs = (patch: Partial<Prefs>) => api.prefs(id, { ...s!.prefs, ...patch }).then(async () => (s = await api.script(id)));
  const HOTKEYS = [...Array.from({ length: 9 }, (_, i) => `win+alt+${i + 1}`), ...Array.from({ length: 7 }, (_, i) => `ctrl+shift+f${i + 1}`)];
  const usedKeys = $derived(data.scripts.filter((o) => o.id !== id && o.prefs.hotkey).map((o) => o.prefs.hotkey));

  // The form beside the schema.
  const root = $derived(parse(schema));
  let value = $state.raw<Json | undefined>(), problems = $state.raw<Problem[]>([]);
  $effect(() => {
    const r = root;
    untrack(() => {
      value = r ? start(r, r, true) : undefined;
      problems = [];
    });
  });
  async function fill(v: Json | undefined) {
    value = v;
    problems = root ? explain(root, (v ?? {}) as any, await api.check(schema, (v ?? {}) as any)) : [];
  }

  let name = $state(''), version = $state(''), url = $state('');
  function ask(what: 'program' | 'package') {
    [name, version, url, asking] = ['', '', '', what];
  }
  function add() {
    source = asking === 'program' ? addProgram(source, name.trim(), version.trim(), url.trim()) : setPackages(source, [...(meta?.packages ?? []), name.trim()]);
    asking = '';
  }
</script>

<svelte:window onkeydown={(e) => e.ctrlKey && e.key === 's' && (e.preventDefault(), dirty && !busy && save())} />

{#if s}
  <Back text={t('back')} onclick={() => go(`script/${id}`)} />
  <div class="head">
    <div><h1>{meta?.name ?? s.meta.name}</h1><p>{id}{page === 'code' ? '.py' : '.schema.json'} · {t('version', meta?.version ?? s.meta.version)}</p></div>
    <div class="segments" role="tablist">
      <button role="tab" aria-selected={page === 'code'} class:on={page === 'code'} onclick={() => (page = 'code')}>{t('code')}</button>
      <button role="tab" aria-selected={page === 'inputs'} class:on={page === 'inputs'} onclick={() => (page = 'inputs')}>{t('inputs')}</button>
    </div>
    <button class="btn" onclick={() => api.openEditor(id)}><Icon name="link" />{t('vsCode')}</button>
    <button class="btn" disabled={!!busy || !!looked?.meta_error || !!looked?.flow.error} onclick={trial}><Icon name="play" />{t('tryStepwise')}</button>
    <button class="btn primary" disabled={!!busy || !dirty} onclick={save}>{t(busy === 'save' ? 'approving' : 'save')}</button>
  </div>
  {#if error}<MessageBar kind="bad">{error}</MessageBar>{/if}
  {#if message && !dirty}<MessageBar kind="ok">{message}{#snippet buttons()}<button class="btn small" onclick={() => go(`script/${id}`)}>{t('open')}</button>{/snippet}</MessageBar>{/if}
  {#if looked?.meta_error}<MessageBar kind="bad"><b>{t('brokenBar')}</b> {looked.meta_error}</MessageBar>
  {:else if looked?.flow.error}<MessageBar kind="bad"><b>{t('syntaxBar', looked.flow.line ?? 0)}</b> {looked.flow.error}</MessageBar>{/if}
  {#if s.standing !== 'approved' && !dirty}<MessageBar kind="warn">{t(s.standing === 'new' ? 'notApprovedBar' : 'changedBar')}{#snippet buttons()}<button class="btn small" onclick={() => go(`review/${id}`)}>{t('review')}</button>{/snippet}</MessageBar>{/if}

  {#if page === 'code'}
    <div class="two">
      <section>
        <div class="editor"><Code value={source} onchange={(v) => (source = v)} label={t('code')} /></div>
        <p class="note">{t('tryHint')}</p>
        <h2 class="section">{t('whereRuns')}<small>{t('inHead')}</small></h2>
        <div class="box rows">
          <div>
            <span class="what"><b>{t('system')}</b><small>{t('systemHint')}</small></span>
            {#each ['windows', 'macos'] as o}
              <label class="check"><input type="checkbox" checked={meta?.systems.includes(o)} disabled={!meta || (meta.systems.length === 1 && meta.systems[0] === o)} onchange={(e) => (source = setSystems(source, e.currentTarget.checked ? [...meta!.systems, o] : meta!.systems.filter((x) => x !== o)))} />{SYSTEM[o]}</label>
            {/each}
          </div>
          <div><span class="what"><b>{t('programs')}</b><small>{meta?.programs.map((p) => `${p.name}${p.version ? ` ${p.version}` : ''}`).join(', ') || t('none')}</small></span><button class="btn small" disabled={!meta} onclick={() => ask('program')}><Icon name="plus" size={14} />{t('add')}</button></div>
          <div><span class="what"><b>{t('packages')}</b><small>{meta?.packages.join(', ') || t('none')}</small></span><button class="btn small" disabled={!meta} onclick={() => ask('package')}><Icon name="plus" size={14} />{t('add')}</button></div>
        </div>
      </section>
      <aside>
        <h2>{t('readOut')}</h2>
        <div class="box rows">
          <div><span class="what"><b>{t('roInputs')}</b><small>{root ? t('roFields', Object.keys(root.properties ?? {}).length) : t('roNone')}</small></span></div>
          <div><span class="what"><b>{t('roSteps', steps.length)}</b><small>{steps.map((n) => n.name).join(', ')}</small></span></div>
          {#if meta?.uses.some((u) => u.startsWith('ui:') || u === 'password-window')}<div><span class="what"><b>{t('roMouse')}</b><small>{t('roMouseHint')}</small></span></div>{/if}
        </div>
        <h2 class="section">{t('uses')}</h2>
        <div class="box rows">
          {#each group(meta?.uses ?? []) as u}
            <div><span class="sign"><Icon name={u.icon} /></span><span class="what"><b>{u.title}</b>{#if describe(u)}<small>{describe(u)}</small>{/if}</span></div>
          {:else}<div><span class="what"><small>{t('usesNothing')}</small></span></div>{/each}
        </div>
        <h2 class="section">{t('launch')}</h2>
        <div class="box rows">
          <label><span class="what"><b>{t('aiCanStart')}</b><small>{t('throughMcp')}</small></span><input type="checkbox" checked={s.prefs.ai_start} onchange={(e) => prefs({ ai_start: e.currentTarget.checked })} /></label>
          <label><span class="what"><b>{t('aiTakes')}</b><small>{t('neverPassword')}</small></span><input type="checkbox" checked={s.prefs.ai_on_error} onchange={(e) => prefs({ ai_on_error: e.currentTarget.checked })} /></label>
          <label>
            <span class="what"><b>{t('hotkey')}</b>{#if app.info.hotkeys_taken.includes(id)}<small class="bad">{t('taken')}</small>{/if}</span>
            <select class="input" value={s.prefs.hotkey} onchange={(e) => prefs({ hotkey: e.currentTarget.value })}>
              <option value="">{t('none')}</option>
              {#each HOTKEYS.filter((k) => !usedKeys.includes(k)) as k}<option value={k}>{keys(k)}</option>{/each}
            </select>
          </label>
          {#if syncStatus()?.chosen}<label><span class="what"><b>{t('onDrive')}</b><small>{t('onDriveHint')}</small></span><input type="checkbox" checked={!s.prefs.local_only} onchange={(e) => api.localOnly(id, !e.currentTarget.checked).then(async () => (s = await api.script(id)))} /></label>{/if}
          <div><span class="what"></span><button class="btn small danger" onclick={() => (asking = 'remove')}><Icon name="trash" size={14} />{t('remove')}</button></div>
        </div>
      </aside>
    </div>
  {:else}
    <div class="two even">
      <section>
        <h2>{t('schemaTitle')}<small>{t('schemaHint')}</small></h2>
        <div class="editor"><Code value={schema} onchange={(v) => (schema = v)} language="json" label={t('schemaTitle')} /></div>
        {#if looked?.schema_error}<p class="error">{looked.schema_error}</p>{:else if schema.trim()}<p class="note ok"><Icon name="check" size={14} />{t('schemaOk')}</p>{/if}
      </section>
      <section>
        <h2>{t('form')}<small>{t('formHint')}</small></h2>
        <div class="box pad">
          {#if root}
            {#key schema}<Field schema={root} {root} bare {value} onchange={fill} {problems} entries={(meta?.uses ?? []).filter((u) => u.startsWith('safe:')).map((u) => u.slice(5))} />{/key}
          {:else if !schema.trim()}
            <p>{t('noSchema')}</p>
            <button class="btn" onclick={() => (schema = '{\n  "type": "object",\n  "required": ["name"],\n  "properties": {\n    "name": { "type": "string", "title": "Név" }\n  }\n}\n')}>{t('beginSchema')}</button>
          {/if}
        </div>
        <p class="note">{t('formMore')}</p>
      </section>
    </div>
  {/if}
{/if}

{#if asking === 'remove'}
  <Dialog title={s!.meta.name} onclose={() => (asking = '')}>
    <p>{t('removeAsk')}</p>
    {#snippet buttons()}<button class="btn" onclick={() => (asking = '')}>{t('cancel')}</button><button class="btn danger" onclick={() => api.remove(id).then(() => ((dirty = false), go('scripts')))}>{t('remove')}</button>{/snippet}
  </Dialog>
{:else if asking}
  <Dialog title={t(asking === 'program' ? 'programs' : 'packages')} onclose={() => (asking = '')}>
    <div class="ask">
      <label>{t(asking === 'program' ? 'programName' : 'packageName')}<input class="input" bind:value={name} /></label>
      {#if asking === 'program'}
        <label>{t('programVersion')}<input class="input" placeholder="1.0" bind:value={version} /></label>
        <label>{t('programUrl')}<input class="input" placeholder="https://" bind:value={url} /></label>
      {/if}
    </div>
    {#snippet buttons()}<button class="btn" onclick={() => (asking = '')}>{t('cancel')}</button><button class="btn primary" disabled={!name.trim()} onclick={add}>{t('add')}</button>{/snippet}
  </Dialog>
{/if}

<style>
  .two {
    margin-top: 14px;
    display: grid;
    grid-template-columns: minmax(0, 2fr) minmax(270px, 1fr);
    gap: 16px;
    align-items: start;
  }
  .even {
    grid-template-columns: minmax(0, 1.15fr) minmax(300px, 1fr);
  }
  .editor {
    height: clamp(340px, calc(100vh - 330px), 900px);
  }
  .segments {
    display: flex;
    height: 36px;
    padding: 3px;
    border-radius: 9px;
    background: var(--accent-soft);
  }
  .segments button {
    padding: 0 12px;
    border: 0;
    border-radius: 7px;
    background: none;
    color: var(--accent-ink);
  }
  .segments .on {
    background: var(--surface);
    color: var(--text);
    font-weight: 600;
  }
  .check {
    display: flex;
    align-items: center;
    gap: 7px;
  }
  .rows select {
    height: 32px;
    max-width: 150px;
  }
  .rows .bad {
    color: var(--danger);
  }
  .pad {
    padding: 16px;
  }
  .pad p {
    margin: 0 0 12px;
    color: var(--muted);
  }
  .note.ok {
    display: flex;
    align-items: center;
    gap: 6px;
    color: var(--ok-ink);
  }
  .ask {
    display: flex;
    flex-direction: column;
    gap: 12px;
  }
  .ask label {
    display: flex;
    flex-direction: column;
    gap: 5px;
    font-size: 13px;
    font-weight: 600;
  }
</style>
