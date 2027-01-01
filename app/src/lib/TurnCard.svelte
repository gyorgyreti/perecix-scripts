<script lang="ts">
  import { errorText } from './errors';
  // What has to be done now in a run, by the user or by an AI, and the buttons of the user for it.
  import { api, errText, type Run, type Step, type Values } from './api';
  import Icon from './Icon.svelte';
  import { app, t } from './info.svelte';

  let { run, step, open, title = false }: { run: Run; step: Step; open: (route: string) => void; title?: boolean } = $props();
  const turn = $derived(step.turn!), mine = $derived(turn.who === 'you'), returns = $derived(Object.entries(turn.returns));

  // An AI can't be called from here: it comes when the user tells it, or when it waits for the run it has started.
  const clients = $derived(app.info.settings.clients), nobody = $derived(!clients.some((c) => c.allowed)), asks = $derived(clients.some((c) => c.allowed === null));
  const untold = $derived(!mine && !turn.by && (nobody ? !asks : ['you', 'hotkey'].includes(run.by)));

  let values = $state<Values>({}), error = $state(''), busy = $state(false), copied = $state(false);
  const ready = $derived(returns.every(([k]) => String(values[k] ?? '').trim()));

  async function go(f: () => Promise<unknown>) {
    error = '';
    busy = true;
    try {
      await f();
    } catch (e) {
      error = errText(e);
    }
    busy = false;
  }
  async function copy() {
    await navigator.clipboard.writeText(t('takeMessage', run.name, run.id, step.name));
    copied = true;
    setTimeout(() => (copied = false), 2500);
  }
  const HOLD = { safe: 'holdSafe', 'safe-allow': 'holdSafeAllow', mouse: 'holdMouse', locked: 'holdLocked', accessibility: 'holdTrust', page: 'holdPage' } as const;
</script>

<div class="box card" class:mine>
  {#if turn.why === 'hold'}
    <h3>{t(HOLD[turn.text as keyof typeof HOLD] ?? 'stYou')}</h3>
    <p>{title ? `${run.name} · ` : ''}{step.name} · {t(turn.text === 'mouse' ? 'holdMouseMore' : 'holdAfter')}</p>
  {:else}
    <h3>{title ? `${run.name}: ` : ''}{step.name}</h3>
    <dl>
      {#if turn.text}<dt>{t('task')}</dt><dd>{turn.text}</dd>{/if}
      {#if turn.error}<dt>{t('error')}</dt><dd class="bad">{errorText(turn.error)}</dd>{/if}
      {#if !mine && returns.length}<dt>{t('givesBack')}</dt><dd>{returns.map(([k, v]) => v || k).join(', ')}</dd>{/if}
    </dl>
    {#if untold}<p>{t(nobody ? 'noAi' : 'tellAi')}</p>{/if}
    {#if mine}
      {#each returns as [k, v]}
        <label>{v || k}<input class="input" value={String(values[k] ?? '')} oninput={(e) => (values[k] = e.currentTarget.value)} /></label>
      {/each}
    {/if}
  {/if}
  {#if error}<p class="error" role="alert">{error}</p>{/if}
  <div class="btns">
    {#if turn.why === 'hold'}
      {#if turn.text === 'safe' || turn.text === 'safe-allow'}<button class="btn small primary" onclick={() => api.showSafe()}>{t('openSafe')}</button>{/if}
      {#if turn.text === 'page'}<button class="btn small primary" onclick={() => api.showPage(run.id)}><Icon name="screen" size={14} />{t('showPage')}</button>{/if}
      {#if turn.text === 'accessibility'}<button class="btn small primary" onclick={() => api.askForTrust()}>{t('allowIt')}</button>{/if}
      {#if turn.text === 'mouse'}<button class="btn small primary" disabled={busy} onclick={() => go(() => api.answer(run.id, step.id, 'done'))}><Icon name="play" size={14} />{t('goOn')}</button>{/if}
    {:else}
      {#if mine}
        <button class="btn small primary" disabled={busy || !ready} onclick={() => go(() => api.answer(run.id, step.id, 'done', values))}><Icon name="check" size={14} />{t('doneGoOn')}</button>
      {:else}
        {#if untold && nobody}<button class="btn small primary" onclick={() => open('settings/ai')}><Icon name="ai" size={14} />{t('connectAi')}</button>
        {:else if untold}<button class="btn small primary" onclick={() => go(copy)}><Icon name={copied ? 'check' : 'copy'} size={14} />{t(copied ? 'copied' : 'messageForAi')}</button>{/if}
        <button class="btn small" disabled={busy} onclick={() => go(() => api.take(run.id, step.id))}><Icon name="person" size={14} />{t('takeIt')}</button>
      {/if}
      {#if turn.can_retry}<button class="btn small" disabled={busy} onclick={() => go(() => api.answer(run.id, step.id, 'retry'))}><Icon name="play" size={14} />{t('withScript')}</button>{/if}
      {#if !step.secret && app.info.settings.mcp && (mine || turn.by)}<button class="btn small" disabled={busy} onclick={() => go(() => api.handOver(run.id, step.id))}><Icon name="ai" size={14} />{t(mine ? 'toAi' : 'toOtherAi')}</button>{/if}
      {#if mine}<button class="btn small danger" disabled={busy} onclick={() => go(() => api.answer(run.id, step.id, 'give-up'))}>{t('cantDo')}</button>{/if}
    {/if}
  </div>
</div>

<style>
  .card {
    padding: 14px;
    border-color: var(--accent-line);
    display: flex;
    flex-direction: column;
    gap: 10px;
  }
  .card.mine {
    border-color: var(--warn-ink);
  }
  h3 {
    margin: 0;
    font-size: 14px;
    line-height: 20px;
  }
  p,
  dl {
    margin: 0;
  }
  p,
  dd {
    color: var(--muted);
  }
  dl {
    display: grid;
    grid-template-columns: auto 1fr;
    gap: 5px 14px;
    font-size: 13px;
    line-height: 19px;
  }
  dl:empty {
    display: none;
  }
  dt {
    color: var(--faint);
  }
  dd {
    margin: 0;
    white-space: pre-wrap;
    overflow-wrap: anywhere;
    max-height: 220px;
    overflow-y: auto;
    color: var(--text);
  }
  .bad {
    color: var(--danger);
  }
  label {
    display: flex;
    flex-direction: column;
    gap: 4px;
    font-size: 13px;
    font-weight: 600;
  }
  .btns {
    display: flex;
    flex-wrap: wrap;
    gap: 8px;
  }
  .btns:empty {
    display: none;
  }
</style>
