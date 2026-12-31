<script lang="ts">
  // One field of a form that is drawn from a JSON Schema, with everything in it.
  import { api, type Json, type Values } from './api';
  import Self from './Field.svelte';
  import Icon from './Icon.svelte';
  import { t } from './info.svelte';
  import { choices, fits, isObject, kindOf, resolve, start, typeOf, type Problem, type Schema } from './schema';

  interface Props {
    schema: Schema;
    root: Schema;
    value: Json | undefined;
    onchange: (v: Json | undefined) => void;
    name?: string;
    path?: string;
    needed?: boolean;
    problems?: Problem[];
    /** The entries of the Safe the script may use. */
    entries?: string[];
    /** Without its label: the one above has it. */
    bare?: boolean;
  }
  let { schema, root, value, onchange, name = '', path = '', needed = false, problems = [], entries = [], bare = false }: Props = $props();

  const id = $props.id();
  const s = $derived(resolve(schema, root)), kind = $derived(kindOf(s, root));
  const label = $derived<string>(s.title ?? name), hint = $derived<string>(s.format === 'safe-entry' ? t('safeHint') : (s.description ?? ''));
  const problem = $derived(problems.find((p) => p.at === path));
  const wide = $derived(['group', 'either', 'some', 'list', 'json'].includes(kind) || s.format === 'multiline');
  const parts = $derived<Schema[]>((s.oneOf ?? s.anyOf ?? []).map((p: Schema) => resolve(p, root)));
  const list = $derived(Array.isArray(value) ? value : []);
  const INPUT: Record<string, string> = { date: 'date', time: 'time', email: 'email', uri: 'url' };

  const set = (k: string, v: Json | undefined) => {
    const next: Values = { ...(isObject(value) ? value : {}) };
    if (v === undefined) delete next[k];
    else next[k] = v;
    onchange(next);
  };
  const text = (v: string) => onchange(v === '' ? undefined : s.format === 'time' && v.length === 5 ? `${v}:00Z` : v);

  // Which part of a `oneOf` is open: the values may not tell it yet.
  let picked = $state(-1);
  const chosen = $derived(picked >= 0 && picked < parts.length ? picked : value === undefined ? -1 : parts.findIndex((p) => fits(value, p, root)));
  function pick(i: number) {
    picked = i;
    onchange(start(parts[i], root, true));
  }
  // The parts of an `anyOf` that are switched on.
  const has = (p: Schema) => isObject(value) && Object.keys(p.properties ?? {}).some((k) => k in (value as Values)) && fits(value, p, root);
  function toggle(p: Schema, on: boolean) {
    const now: Values = { ...(isObject(value) ? value : {}) };
    for (const k of Object.keys(p.properties ?? {})) if (!on) delete now[k];
    const next = on ? { ...(start(p, root, true) as Values), ...now } : now;
    // Its fields have to be there for it to stay switched on.
    if (on) for (const k of p.required ?? []) next[k] ??= '';
    onchange(Object.keys(next).length ? next : undefined);
  }

  let typed = $state('');
  function addTag() {
    const v = typed.trim();
    if (v && !(s.uniqueItems && list.includes(v))) onchange([...list, v]);
    typed = '';
  }
  const tagChoices = $derived(kind === 'tags' ? choices(resolve(s.items ?? {}, root), root) : []);

  let raw = $state<string>();
  function json(v: string) {
    raw = v;
    if (!v.trim()) return onchange(undefined);
    try {
      onchange(JSON.parse(v));
    } catch {
      // As text it does not pass the check, and the field says so.
      onchange(v);
    }
  }
  async function browse() {
    const p = await api.choosePath(s.format === 'folder');
    if (p) onchange(p);
  }
</script>

{#snippet fields(of: Schema, v: Json | undefined, change: (k: string, v: Json | undefined) => void)}
  <div class="grid">
    {#each Object.entries<Schema>(of.properties ?? {}) as [k, p] (k)}
      {#if kindOf(resolve(p, root), root) !== 'const'}
        <Self schema={p} {root} name={k} path="{path}/{k}" needed={!!of.required?.includes(k)} value={isObject(v) ? v[k] : undefined} onchange={(n) => change(k, n)} {problems} {entries} />
      {/if}
    {/each}
  </div>
{/snippet}

{#if kind === 'group' && bare}
  {@render fields(s, value, set)}
{:else if kind !== 'const'}
  <div class="field" class:wide class:bad={problem} role="group" aria-label={label}>
    {#if !bare && kind !== 'check'}
      <label for={id}>{label}{#if needed}<i>*</i>{/if}
        {#if kind === 'either'}<small>{t('exactlyOne')}</small>{:else if kind === 'some'}<small>{t('oneOrMore')}</small>{/if}
      </label>
    {/if}

    {#if kind === 'choice'}
      {@const all = choices(s, root)}
      {#if all.length <= 3 && all.reduce((n, c) => n + c.text.length, 0) < 34}
        <div class="segments" role="radiogroup">
          {#each all as c}<button type="button" role="radio" aria-checked={value === c.value} class:on={value === c.value} onclick={() => onchange(c.value)}>{c.text}</button>{/each}
        </div>
      {:else}
        <select {id} class="input" value={all.findIndex((c) => c.value === value)} onchange={(e) => onchange(all[Number(e.currentTarget.value)]?.value)}>
          <option value={-1}>{t('choose')}</option>
          {#each all as c, i}<option value={i}>{c.text}</option>{/each}
        </select>
      {/if}
    {:else if kind === 'check'}
      <label class="check"><input {id} type="checkbox" checked={value === true} onchange={(e) => onchange(e.currentTarget.checked)} />{label}</label>
    {:else if kind === 'number'}
      <input {id} class="input" type="number" value={value as number} min={s.minimum} max={s.maximum} step={typeOf(s) === 'integer' ? 1 : 'any'} oninput={(e) => onchange(e.currentTarget.value === '' ? undefined : e.currentTarget.valueAsNumber)} />
    {:else if kind === 'text' && s.format === 'multiline'}
      <textarea {id} class="input" value={(value as string) ?? ''} oninput={(e) => text(e.currentTarget.value)}></textarea>
    {:else if kind === 'text' && s.format === 'safe-entry'}
      <select {id} class="input" value={value ?? ''} onchange={(e) => text(e.currentTarget.value)}>
        <option value="">{t('choose')}</option>
        {#each entries as e}<option value={e}>{e}</option>{/each}
      </select>
    {:else if kind === 'text' && (s.format === 'file' || s.format === 'folder')}
      <div class="path">
        <input {id} class="input" value={(value as string) ?? ''} oninput={(e) => text(e.currentTarget.value)} />
        <button type="button" class="btn small" onclick={browse}>{t('browse')}</button>
      </div>
    {:else if kind === 'text'}
      <input {id} class="input" type={INPUT[s.format] ?? 'text'} value={s.format === 'time' ? ((value as string) ?? '').slice(0, 5) : ((value as string) ?? '')} placeholder={s.examples?.[0] ?? ''} oninput={(e) => text(e.currentTarget.value)} />
    {:else if kind === 'tags' && tagChoices.length}
      <div class="many">
        {#each tagChoices as c}
          <label class="check"><input type="checkbox" checked={list.includes(c.value)} onchange={(e) => onchange(e.currentTarget.checked ? [...list, c.value] : list.filter((v) => v !== c.value))} />{c.text}</label>
        {/each}
      </div>
    {:else if kind === 'tags'}
      <div class="tags">
        {#each list as v, i}<span>{v}<button type="button" aria-label="{t('remove')}: {v}" onclick={() => onchange(list.filter((_, n) => n !== i))}><Icon name="x" size={10} /></button></span>{/each}
        <input {id} placeholder={t('addMore')} bind:value={typed} onblur={addTag} onkeydown={(e) => (e.key === 'Enter' || e.key === ',') && (e.preventDefault(), addTag())} />
      </div>
    {:else if kind === 'list'}
      {#each list as v, i}
        <div class="one">
          <div><Self schema={s.items} {root} path="{path}/{i}" value={v} onchange={(n) => onchange(list.map((o, k) => (k === i ? (n ?? null) : o)))} {problems} {entries} bare /></div>
          <button type="button" class="icon-btn" aria-label={t('remove')} onclick={() => onchange(list.filter((_, k) => k !== i))}><Icon name="trash" /></button>
        </div>
      {/each}
      <button type="button" class="btn small" onclick={() => onchange([...list, start(s.items, root, true) ?? null])}><Icon name="plus" size={14} />{t('add')}</button>
    {:else if kind === 'either'}
      {#each parts as p, i}
        <label class="check"><input type="radio" name={id} checked={chosen === i} onchange={() => pick(i)} />{p.title ?? p.const ?? typeOf(p)}</label>
        {#if chosen === i && !('const' in p)}
          <div class="inside"><Self schema={p} {root} {path} {value} {onchange} {problems} {entries} bare /></div>
        {/if}
      {/each}
    {:else if kind === 'some'}
      {#each parts as p}
        <label class="check"><input type="checkbox" checked={has(p)} onchange={(e) => toggle(p, e.currentTarget.checked)} />{p.title ?? Object.keys(p.properties ?? {})[0]}</label>
        {#if has(p)}<div class="inside">{@render fields(p, value, (k, v) => set(k, v ?? (p.required?.includes(k) ? '' : undefined)))}</div>{/if}
      {/each}
    {:else if kind === 'group'}
      <div class="inside">{@render fields(s, value, set)}</div>
    {:else}
      <textarea {id} class="input mono" spellcheck="false" value={raw ?? (value === undefined ? '' : JSON.stringify(value, null, 2))} oninput={(e) => json(e.currentTarget.value)}></textarea>
    {/if}

    {#if problem}<p class="error" role="alert">{problem.text}</p>{:else if hint || kind === 'json'}<p class="hint">{hint || t('jsonHint')}</p>{/if}
  </div>
{/if}

<style>
  .grid {
    display: grid;
    grid-template-columns: repeat(auto-fit, minmax(min(100%, 220px), 1fr));
    gap: 14px 16px;
    align-items: start;
  }
  .field {
    display: flex;
    flex-direction: column;
    align-items: stretch;
    gap: 5px;
    min-width: 0;
  }
  .wide {
    grid-column: 1 / -1;
  }
  .field > label:not(.check) {
    font-size: 13px;
    font-weight: 600;
    line-height: 18px;
  }
  i {
    margin-left: 3px;
    font-style: normal;
    color: var(--danger);
  }
  label small {
    margin-left: 8px;
    font-weight: 400;
    color: var(--muted);
  }
  .input {
    width: 100%;
  }
  .bad > .input,
  .bad > .tags,
  .bad > .path > .input,
  .bad > .segments {
    border-color: var(--danger);
  }
  p {
    margin: 0;
    font-size: 13px;
    line-height: 18px;
  }
  .hint {
    color: var(--muted);
  }
  .check {
    display: flex;
    align-items: center;
    gap: 8px;
    min-height: 28px;
  }
  .segments {
    display: flex;
    height: 38px;
    padding: 3px;
    border: 1px solid transparent;
    border-radius: 9px;
    background: var(--accent-soft);
  }
  .segments button {
    flex: 1;
    border: 0;
    border-radius: 7px;
    background: none;
    color: var(--accent-ink);
    white-space: nowrap;
  }
  .segments .on {
    background: var(--surface);
    color: var(--text);
    font-weight: 600;
  }
  .path {
    position: relative;
  }
  .path .input {
    padding-right: 92px;
  }
  .path .btn {
    position: absolute;
    right: 4px;
    top: 4px;
  }
  .many {
    display: flex;
    flex-wrap: wrap;
    gap: 2px 16px;
  }
  .tags {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 5px;
    min-height: 38px;
    padding: 5px 8px;
    border: 1px solid var(--border-strong);
    border-radius: 9px;
    background: var(--surface);
  }
  .tags span {
    display: inline-flex;
    align-items: center;
    gap: 4px;
    height: 24px;
    padding: 0 4px 0 9px;
    border-radius: 12px;
    background: var(--accent-soft);
    color: var(--accent-ink);
    font-size: 13px;
  }
  .tags button {
    display: grid;
    place-items: center;
    width: 18px;
    height: 18px;
    padding: 0;
    border: 0;
    border-radius: 50%;
    background: none;
  }
  .tags input {
    flex: 1;
    min-width: 80px;
    border: 0;
    outline: 0;
    background: none;
  }
  .tags:focus-within {
    outline: 2px solid var(--accent-line);
    outline-offset: 1px;
  }
  .one {
    display: flex;
    align-items: flex-start;
    gap: 8px;
  }
  .one > div {
    flex: 1;
    min-width: 0;
  }
  .field > .btn {
    align-self: flex-start;
  }
  .inside {
    margin-left: 8px;
    padding: 2px 0 4px 18px;
    border-left: 2px solid var(--accent-soft);
  }
</style>
