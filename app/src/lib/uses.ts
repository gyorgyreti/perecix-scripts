import type { Name } from './Icon.svelte';
import { app, t } from './info.svelte';

export interface Use {
  kind: string;
  icon: Name;
  title: string;
  what: string[];
}

const KINDS: [string, Name, () => string][] = [
  ['run', 'terminal', () => t('runUse')],
  ['net', 'globe', () => t('netUse')],
  ['safe', 'lock', () => t('safeUse')],
  ['ui', 'pointer', () => t('uiUse')],
  ['password-window', 'lock', () => t('passwordUse')],
  ['clipboard', 'clipboard', () => t('clipboardUse')],
  ['script', 'arrow', () => t('scriptUse')],
];

/** What a script says it uses, by kinds; `all`: also those it does not ask for, but could on this system. */
export function group(uses: string[], all = false): Use[] {
  return KINDS.map(([kind, icon, title]) => {
    const what = uses.filter((u) => u === kind || u.startsWith(`${kind}:`)).map((u) => u.slice(kind.length + 1)).map((w) => (w === '*' ? t('anything') : w));
    return { kind, icon, title: title(), what };
  }).filter((u) => u.what.length || (all && (u.kind !== 'password-window' || app.info.platform === 'windows')));
}

export function describe(u: Use): string {
  const list = u.what.filter(Boolean).join(', ');
  return u.kind === 'safe' ? t('safeEntry', list) : u.kind === 'ui' ? t('uiWindow', list) : list;
}
