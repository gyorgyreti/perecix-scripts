<script lang="ts">
  // The inputs of a script, filled in before it starts.
  import MessageBar from 'perecix-common/MessageBar.svelte';
  import { api, type StartError, type Values, type Whole } from '../lib/api';
  import Field from '../lib/Field.svelte';
  import { whyNot } from '../lib/format';
  import Icon from '../lib/Icon.svelte';
  import { t } from '../lib/info.svelte';
  import { explain, kindOf, parse, resolve, start, type Problem, type Schema } from '../lib/schema';

  let { id, go }: { id: string; go: (route: string) => void } = $props();

  let s = $state.raw<Whole | null>(null), values = $state.raw<Values>({}), problems = $state.raw<Problem[]>([]), shown = $state(false), error = $state(''), busy = $state(false), version = $state(0);
  // By what was approved: that is what starts.
  const schema = $derived(s ? parse(s.approved?.schema ?? s.content.schema) : null);
  $effect.pre(() => {
    void api.script(id).then((v) => {
      s = v;
      const root = v && parse(v.approved?.schema ?? v.content.schema);
      if (root) values = (start(root, root, true) ?? {}) as Values;
    });
  });
  const entries = $derived((s?.meta.uses ?? []).filter((u) => u.startsWith('safe:')).map((u) => u.slice(5)));

  // The objects at the top are groups of their own, the others come together before them.
  const groups = $derived.by(() => {
    if (!schema) return [];
    const own: Schema = { type: 'object', required: schema.required, properties: {} }, out: { title: string; schema: Schema; key: string }[] = [];
    for (const [k, p] of Object.entries<Schema>(schema.properties ?? {})) {
      const r = resolve(p, schema);
      if (kindOf(r, schema) === 'group') out.push({ title: r.title ?? k, schema: r, key: k });
      else own.properties[k] = p;
    }
    if (Object.keys(own.properties).length || !out.length) out.unshift({ title: '', schema: own, key: '' });
    return out;
  });

  async function check(v: Values): Promise<Problem[]> {
    return schema ? explain(schema, v, await api.check(s!.approved?.schema ?? s!.content.schema, v)) : [];
  }
  async function change(v: Values) {
    values = v;
    const mine = ++version, found = await check(v);
    if (mine === version) problems = found;
  }
  async function begin() {
    busy = true;
    error = '';
    problems = await check(values);
    shown = true;
    if (!problems.length) {
      try {
        go(`run/${await api.start(id, values)}`);
        return;
      } catch (e) {
        error = whyNot(e as StartError);
      }
    }
    busy = false;
  }
  const gaps = $derived(problems.filter((p) => p.missing)), bad = $derived(problems.filter((p) => !p.missing));
  const summary = $derived(!shown ? '' : [gaps.length && t('someMissing', gaps.length, gaps.map((p) => p.name).join(', ')), bad.length && (bad.length === 1 && !bad[0].at ? bad[0].text : t('someWrong', bad.length))].filter(Boolean).join(' · '));
</script>

{#if s}
  <button class="back" onclick={() => go(`script/${id}`)}><Icon name="back" size={14} />{s.meta.name}</button>
  <div class="head">
    <div><h1>{t('startOf', s.meta.name)}</h1><p>{t('startHint')}</p></div>
    {#if s.prefs.last_inputs}<button class="btn" onclick={() => change(structuredClone(s!.prefs.last_inputs!))}><Icon name="clock" />{t('lastValues')}</button>{/if}
  </div>
  {#if error}<MessageBar kind="bad">{error}</MessageBar>{/if}
  <form novalidate onsubmit={(e) => (e.preventDefault(), begin())}>
    {#each groups as g (g.key)}
      {#if g.title}<h2 class="section">{g.title}</h2>{/if}
      <div class="box pad">
        <Field schema={g.schema} root={schema!} bare path={g.key ? `/${g.key}` : ''} value={g.key ? values[g.key] : values} onchange={(v) => change(g.key ? { ...values, [g.key]: v! } : ((v ?? {}) as Values))} problems={shown ? problems : []} {entries} />
      </div>
    {/each}
    <div class="foot">
      <p class="error" role="alert">{summary}</p>
      <button type="button" class="btn" onclick={() => go(`script/${id}`)}>{t('cancel')}</button>
      <button class="btn primary" disabled={busy || s.standing !== 'approved'}><Icon name="play" />{t(busy ? 'starting' : 'start')}</button>
    </div>
  </form>
{/if}

<style>
  form {
    margin-top: 14px;
  }
  .back {
    display: inline-flex;
    align-items: center;
    gap: 6px;
    padding: 0;
    border: 0;
    background: none;
    color: var(--muted);
    font-size: 13px;
  }
  .back:hover {
    color: var(--text);
  }
  .pad {
    padding: 16px;
  }
  .foot {
    display: flex;
    align-items: center;
    gap: 10px;
    margin-top: 24px;
    padding-top: 14px;
    border-top: 1px solid var(--border);
  }
  .foot p {
    flex: 1;
    margin: 0;
  }
</style>
