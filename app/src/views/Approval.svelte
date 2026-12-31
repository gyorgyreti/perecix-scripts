<script lang="ts">
  // What wants to run: the user reads its exact content, and allows it or not. An AI can't get here.
  import Dialog from 'perecix-common/Dialog.svelte';
  import EmptyState from 'perecix-common/EmptyState.svelte';
  import MessageBar from 'perecix-common/MessageBar.svelte';
  import { api, errText, type Content, type Looked, type StartError, type Whole } from '../lib/api';
  import Back from '../lib/Back.svelte';
  import Diff from '../lib/Diff.svelte';
  import { SYSTEM, systems, when, whyNot } from '../lib/format';
  import Icon from '../lib/Icon.svelte';
  import { app, t } from '../lib/info.svelte';
  import { here } from '../lib/look';
  import { describe, group } from '../lib/uses';

  /** `what`: `proposal/<id>` or `review/<script>`. */
  let { kind, id, go }: { kind: 'proposal' | 'review'; id: string; go: (route: string) => void } = $props();

  let content = $state.raw<Content | null>(null), before = $state.raw<Content | null>(null), looked = $state.raw<Looked | null>(null), script = $state(''), by = $state(''), note = $state(''), at = $state(0), isNew = $state(false);
  let lock = $state<string | null>(null), error = $state(''), busy = $state(false), asking = $state(false), gone = $state(false);

  // Read once: what is on the screen is what will be approved, even if its file changes in the meantime.
  $effect.pre(() => {
    void load(kind, id);
  });
  async function load(kind: string, id: string) {
    let old: Whole | null;
    [content, before, looked, lock, error, busy, asking, gone] = [null, null, null, null, '', false, false, false];
    if (kind === 'proposal') {
      const p = (await api.proposals()).find((p) => p.id === id);
      if (!p) return void (gone = true);
      [script, by, note, at] = [p.script, p.by, p.note, p.at];
      old = await api.script(p.script);
      content = { source: p.source, schema: p.schema };
    } else {
      old = await api.script(id);
      if (!old) return void (gone = true);
      [script, by, note, at] = [id, '', '', 0];
      content = old.content;
    }
    // Its own approved content, not what is in the file.
    before = old && old.standing !== 'new' ? (old.approved ?? old.content) : null;
    isNew = !before;
    looked = await api.look(script, content);
    if (!looked.meta?.packages.length) lock = '';
    else
      try {
        lock = await api.lock(script, content);
      } catch (e) {
        error = errText(e);
      }
  }
  let old = $state<string[]>([]);
  $effect(() => {
    old = [];
    if (before) void api.look(script, before).then((l) => (old = l.meta?.uses ?? []));
  });

  const uses = $derived(group(looked?.meta?.uses ?? [], true));
  const added = $derived((looked?.meta?.uses ?? []).filter((u) => !old.includes(u)));
  const wrong = $derived(looked && (looked.meta_error || looked.schema_error || looked.flow.error));
  const versions = $derived((lock ?? '').split('\n').filter((l) => /^[A-Za-z0-9]/.test(l)).map((l) => l.replace(/\s*\\?$/, '').split(' ;')[0]));

  async function approve() {
    busy = true;
    error = '';
    try {
      await api.approve(script, content!, lock!, kind === 'proposal' ? id : null);
      go(`script/${script}`);
    } catch (e) {
      error = errText(e);
      busy = false;
    }
  }
  async function trial() {
    asking = false;
    try {
      go(`run/${await api.tryOut(script, content!, {})}`);
    } catch (e) {
      error = whyNot(e as StartError);
    }
  }
</script>

{#if gone}
  <EmptyState text={t('emptyApproval')} />
{:else if content && looked}
  <Back text={t('back')} onclick={() => go(kind === 'proposal' ? 'approval' : `script/${script}`)} />
  <div class="head">
    <div>
      <h1>{looked.meta?.name ?? script}</h1>
      <p>{by ? t('proposedBy', by, when(at)) : t(isNew ? 'fileNew' : 'fileChanged')} · {script}.py · {t(isNew ? 'newOne' : 'change')}</p>
    </div>
    {#if kind === 'proposal'}<button class="btn danger" onclick={() => (api.dropProposal(id), go('approval'))}>{t('reject')}</button>{:else}<button class="btn" onclick={() => go(`edit/${id}`)}><Icon name="edit" />{t('edit')}</button>{/if}
    <button class="btn" disabled={!!wrong || lock === null} onclick={() => (asking = true)}><Icon name="play" />{t('tryIt')}</button>
    <button class="btn primary" disabled={!!wrong || lock === null || busy} onclick={approve}><Icon name="check" />{t(busy ? 'approving' : 'approve')}</button>
  </div>
  {#if error}<MessageBar kind="bad">{error}</MessageBar>{/if}
  {#if wrong}<MessageBar kind="bad"><b>{looked.flow.error ? t('syntaxBar', looked.flow.line ?? 0) : t('brokenBar')}</b> {wrong}</MessageBar>{/if}
  <MessageBar kind="warn"><b>{t('approvalBar')}</b> {t('approvalBarMore')}</MessageBar>

  <div class="two">
    <section>
      {#if note}<h2>{t('itsNote')}</h2><p class="box said">{note}</p>{/if}
      <h2>{t('code')}{#if before}<small>{t('diffHint')}</small>{/if}</h2>
      <Diff before={before?.source ?? null} now={content.source} />
      {#if content.schema || before?.schema}
        <h2 class="section">{t('inputs')}<small>{script}.schema.json</small></h2>
        <Diff before={before ? before.schema : null} now={content.schema} />
      {/if}
      <p class="note">{t('exactly')}</p>
    </section>
    <aside>
      <h2>{t('wouldUse')}</h2>
      <div class="box rows">
        {#each uses as u}
          {@const fresh = !!before && added.some((a) => a === u.kind || a.startsWith(`${u.kind}:`))}
          <div><span class="sign" class:warn={fresh}><Icon name={u.icon} /></span><span class="what"><b>{u.title}</b><small>{u.what.length ? [describe(u), fresh ? t('newRight') : ''].filter(Boolean).join(' · ') : t('asksNot')}</small></span></div>
        {/each}
      </div>
      <p class="note">{t('ownWords')}</p>
      {#if looked.meta}
        <h2 class="section">{t('systemsTitle')}</h2>
        <div class="box rows"><div><span class="sign" class:warn={!here(looked.meta)}><Icon name="screen" /></span><span class="what"><b>{systems(looked.meta.systems)}</b><small>{t('thisSystem', SYSTEM[app.info.platform] ?? app.info.platform)}</small></span></div></div>
      {/if}
      {#if looked.meta?.packages.length}
        <h2 class="section">{t('packages')}<small>{t(lock === null ? 'packagesWait' : 'packagesExact')}</small></h2>
        <div class="box said mono">{#each versions.length ? versions : looked.meta.packages as v}<div>{v}</div>{/each}</div>
      {/if}
    </aside>
  </div>
{/if}

{#if asking}
  <Dialog title={t('tryIt')} onclose={() => (asking = false)}>
    <p>{t('tryAsk')}</p>
    {#snippet buttons()}<button class="btn" onclick={() => (asking = false)}>{t('cancel')}</button><button class="btn primary" onclick={trial}>{t('tryIt')}</button>{/snippet}
  </Dialog>
{/if}

<style>
  .two {
    margin-top: 14px;
    display: grid;
    grid-template-columns: minmax(0, 1.65fr) minmax(280px, 1fr);
    gap: 16px;
    align-items: start;
  }
  .said {
    margin: 0 0 16px;
    padding: 11px 14px;
    white-space: pre-wrap;
    overflow-wrap: anywhere;
  }
</style>
