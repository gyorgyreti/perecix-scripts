import type { Line, Run, StartError } from './api';
import { app, t } from './info.svelte';
import type { Key } from './i18n';

/** `6 mp`, `3 p 10 mp`, `1 ó 26 p` */
export function span(seconds: number): string {
  const s = Math.max(0, Math.round(seconds)), hu = app.info.lang === 'hu';
  const [h, m, sec] = hu ? ['ó', 'p', 'mp'] : ['h', 'min', 's'];
  if (s < 60) return `${s} ${sec}`;
  if (s < 3600) return `${Math.floor(s / 60)} ${m}${s % 60 ? ` ${s % 60} ${sec}` : ''}`;
  return `${Math.floor(s / 3600)} ${h}${Math.floor((s % 3600) / 60) ? ` ${Math.floor((s % 3600) / 60)} ${m}` : ''}`;
}

export const clock = (at: number, seconds = false) => new Date(at * 1000).toLocaleTimeString(app.info.lang, { hour: 'numeric', minute: '2-digit', second: seconds ? '2-digit' : undefined, hourCycle: 'h23' });

/** `Ma 9:12`, `Tegnap 16:20`, `Hétfő 8:40`, `dec. 3.` */
export function when(at: number): string {
  const d = new Date(at * 1000), today = new Date();
  const days = Math.round((new Date(today).setHours(0, 0, 0, 0) - new Date(d).setHours(0, 0, 0, 0)) / 86_400_000);
  const lang = app.info.lang;
  if (days > 6) return d.toLocaleDateString(lang, { year: d.getFullYear() === today.getFullYear() ? undefined : 'numeric', month: 'short', day: 'numeric' });
  const day = days < 2 ? new Intl.RelativeTimeFormat(lang, { numeric: 'auto' }).format(-days, 'day') : d.toLocaleDateString(lang, { weekday: 'long' });
  return `${day[0].toLocaleUpperCase(lang)}${day.slice(1)} ${clock(at)}`;
}

export const SYSTEM: Record<string, string> = { windows: 'Windows', macos: 'Mac' };
export const systems = (list: string[]) => list.map((s) => SYSTEM[s] ?? s).join(', ');

export const who = (by: string) => (by === 'you' ? t('you') : by === 'hotkey' ? t('byHotkey') : by);

export const keys = (combo: string) => combo.split('+').map((p) => p[0].toUpperCase() + p.slice(1)).join('+');

const EVENTS: Record<string, Key> = {
  started: 'evStarted', next: 'evNext', retry: 'evRetry', 'turn-ai': 'evTurnAi', 'turn-you': 'evTurnYou', 'to-ai': 'evToAi', 'to-you': 'evToYou', 'ai-late': 'evAiLate', taken: 'evTaken', answered: 'evAnswered',
  again: 'evAgain', 'given-up': 'evGivenUp', 'step-done': 'evStepDone', 'step-failed': 'evStepFailed', 'step-skipped': 'evStepSkipped', done: 'evDone', failed: 'evFailed', stopped: 'evStopped', 'mouse-taken': 'evMouseTaken',
};
const HOLDS: Record<string, Key> = { safe: 'evHoldSafe', mouse: 'evHoldMouse', locked: 'evHoldLocked' };
const PEOPLE = ['started', 'answered', 'again', 'given-up'];

export function line(l: Line): string {
  if (l.level !== 'event') return l.text;
  const key = l.text === 'hold' ? HOLDS[l.data ?? ''] : EVENTS[l.text];
  return key ? t(key, PEOPLE.includes(l.text) ? who(l.data ?? '') : (l.data ?? '')) : l.text;
}

export const RUN_STATE: Record<Run['state'], Key> = { running: 'stRunning', paused: 'stPaused', ai: 'stAi', you: 'stYou', done: 'stDone', failed: 'stFailed', stopped: 'stStopped', interrupted: 'stInterrupted' };

export function whyNot(e: StartError): string {
  switch (e?.code) {
    case 'no-such-script': return t('eGone');
    case 'not-approved': return t('notApprovedBar');
    case 'already-running': return t('eAlreadyRunning');
    case 'other-system': return t('otherSystem', systems(e.systems ?? []));
    case 'missing': return t('missingBar', (e.needs ?? []).map((n) => n.name).join(', '));
    case 'inputs': return t('eInputs', (e.wrong ?? []).map((w) => `${w.at} ${w.text}`.trim()).join('; '));
    case 'python': return t('ePython', e.text ?? '');
    case 'broken': return `${t('brokenBar')} ${e.text}`;
    default: return String(e);
  }
}
