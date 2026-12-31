import { over, type Listed, type Meta, type Node, type Run } from './api';
import { data } from './data.svelte';
import { RUN_STATE, span, systems, when } from './format';
import { known, type Name } from './Icon.svelte';
import { app, t } from './info.svelte';

export function iconOf(m: Meta): Name {
  if (known(m.icon)) return m.icon;
  const has = (k: string) => m.uses.some((u) => u.startsWith(k));
  return has('script:') ? 'arrow' : has('ui:') ? 'screen' : has('run:') ? 'terminal' : has('net:') ? 'globe' : has('safe:') ? 'lock' : 'play';
}

export const here = (m: Meta) => m.systems.includes(app.info.platform);

/** The line under a script's name in the list. */
export function lineOf(s: Listed): { text: string; warn: boolean } {
  if (s.error) return { text: s.error, warn: true };
  if (!here(s.meta)) return { text: t('otherSystem', systems(s.meta.systems)), warn: false };
  const last = data.runs.find((r) => r.script === s.id);
  if (last && !over(last.state)) return { text: t(RUN_STATE[last.state]), warn: last.state === 'you' };
  if (s.standing !== 'approved') return { text: t(s.standing === 'new' ? 'notApproved' : 'changedOutside'), warn: true };
  if (s.missing) return { text: t('missingShort'), warn: true };
  if (last) return { text: `${when(last.started)} · ${last.state === 'done' ? span(last.work_ms / 1000) : t(RUN_STATE[last.state])}`, warn: last.state === 'failed' };
  return { text: s.meta.description, warn: false };
}

/** The steps themselves, without what holds them together. */
export const flat = (list: Node[]): Node[] => list.flatMap((n) => [...(['step', 'ai', 'you'].includes(n.kind) ? [n] : []), ...flat(n.children ?? []), ...flat(n.otherwise ?? [])]);

/** `2 kész, 1 fut, 3 hátravan` */
export function counts(r: Run): string {
  let done = 0, going = 0, failed = 0, left = 0;
  // Without its picture only what has begun can be counted.
  for (const node of new Set([...(r.flow ? flat(r.flow).map((n) => n.id) : []), ...r.steps.map((s) => s.node)])) {
    const s = r.steps.filter((s) => s.node === node).at(-1);
    if (!s) left++;
    else if (s.state === 'done') done++;
    else if (s.state === 'running') going++;
    else if (s.state === 'failed') failed++;
  }
  return [done && t('countDone', done), going && t('countRunning', going), failed && t('countFailed', failed), left && !over(r.state) && t('countLeft', left)].filter(Boolean).join(', ');
}
