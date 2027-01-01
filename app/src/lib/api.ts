import { invoke } from '@tauri-apps/api/core';
import { getCurrentWebviewWindow } from '@tauri-apps/api/webviewWindow';

export type Json = null | boolean | number | string | Json[] | { [key: string]: Json };
export type Values = { [key: string]: Json };

export interface Program {
  name: string;
  version: string;
  url: string;
  winget: string;
  systems: string[];
}
export interface Meta {
  name: string;
  description: string;
  icon: string;
  version: number;
  systems: string[];
  uses: string[];
  programs: Program[];
  python: string;
  packages: string[];
}
export interface Prefs {
  ai_start: boolean;
  ai_on_error: boolean;
  favorite: boolean;
  hotkey: string;
  /** It does not go to Google Drive. Changed by `localOnly`. */
  local_only: boolean;
  paths: Record<string, string>;
  last_inputs: Values | null;
}
export interface Script {
  id: string;
  meta: Meta;
  error: string | null;
  standing: 'approved' | 'new' | 'changed';
  has_inputs: boolean;
  prefs: Prefs;
}
export interface Listed extends Script {
  /** How many of the programs it needs are not there. */
  missing: number;
  /** Not said yet whether it may go to Google Drive. */
  ask_drive: boolean;
}
export interface Content {
  source: string;
  schema: string;
}
export interface Need {
  name: string;
  version: string;
  elsewhere: boolean;
  ok: boolean;
  found: string;
  url: string;
  host: string;
}
/** A step, or what has steps in it (python/perecix/_flow.py). */
export interface Node {
  id: string;
  kind: 'step' | 'ai' | 'you' | 'together' | 'first' | 'background' | 'later' | 'if' | 'loop';
  name?: string;
  line: number;
  children?: Node[];
  otherwise?: Node[];
  secret?: boolean;
  scripts?: string[];
}
export interface Flow {
  steps: Node[];
  error?: string;
  line?: number;
}
export interface Whole extends Script {
  content: Content;
  approved: Content | null;
  needs: Need[];
  flow: Flow;
  file: string;
  ask_drive: boolean;
}
export interface Looked {
  meta: Meta | null;
  meta_error: string | null;
  schema_error: string | null;
  flow: Flow;
}
export interface Proposal extends Content {
  id: string;
  script: string;
  by: string;
  note: string;
  at: number;
}

export type RunState = 'running' | 'paused' | 'ai' | 'you' | 'done' | 'failed' | 'stopped' | 'interrupted';
export interface Turn {
  who: 'ai' | 'you';
  why: 'turn' | 'failed' | 'hold';
  text: string;
  error: string;
  returns: Record<string, string>;
  can_retry: boolean;
  since: number;
  by: string;
}
export interface Step {
  id: string;
  node: string;
  name: string;
  parent: string | null;
  state: 'running' | 'done' | 'failed' | 'skipped';
  turn: Turn | null;
  child: string | null;
  secret: boolean;
  by: string;
  keeps: boolean;
  tries: number;
  error: string;
  result: Json;
  started: number;
  ended: number;
}
export interface Line {
  at: number;
  level: string;
  text: string;
  data?: string;
  step: string | null;
}
export interface Run {
  id: string;
  script: string;
  name: string;
  version: number;
  by: string;
  parent: string | null;
  inputs: Values;
  /** Not in the list of the runs, and neither is the log. */
  flow: Node[] | null;
  ai_on_error: boolean;
  stepwise: boolean;
  state: RunState;
  paused: boolean;
  steps: Step[];
  log: Line[];
  result: Json;
  error: string;
  started: number;
  ended: number;
  work_ms: number;
  ai_ms: number;
  you_ms: number;
}
export interface Entry {
  script: string;
  name: string;
  at: number;
  work_ms: number;
  wait_ms: number;
}
export interface Wrong {
  at: string;
  text: string;
}
/** Why a script does not start. */
export interface StartError {
  code: 'no-such-script' | 'not-approved' | 'broken' | 'other-system' | 'missing' | 'inputs' | 'already-running' | 'python';
  text?: string;
  systems?: string[];
  needs?: Need[];
  wrong?: Wrong[];
}

export type Edge = 'left' | 'right' | 'top' | 'bottom';
export interface Client {
  name: string;
  allowed: boolean | null;
  last: number;
}
export interface Settings {
  language: 'system' | 'hu' | 'en';
  theme: 'system' | 'light' | 'dark';
  folder: string;
  hotkey_stop: string;
  hotkey_open: string;
  tab: { visible: boolean; edge: Edge; monitor: string; ratio: number; moved: number };
  bar: boolean;
  mcp: boolean;
  clients: Client[];
  ai_minutes: number;
}
export interface Info {
  version: string;
  platform: 'windows' | 'macos' | 'linux';
  lang: 'hu' | 'en';
  hotkeys_taken: string[];
  settings: Settings;
  folder: string;
  python: { ready: boolean; busy: boolean; error: string };
  python_version: string;
  mcp_command: string;
}
export interface SyncStatus {
  /** This build can sign in. */
  available: boolean;
  signed_in: boolean;
  need_relogin: boolean;
  email: string;
  /** The user has said which scripts may go. */
  chosen: boolean;
  /** Another computer shows the code that opens what is on Drive. */
  need_code: boolean;
  busy: boolean;
  error: string;
  last: number;
}
export interface UpdateInfo {
  version: string;
}

/** How this app stands with Perecix Safe (crates/scripts-desk/src/reader.rs). */
export interface SafeState {
  state: 'missing' | 'old' | 'stopped' | 'off' | 'no-vault' | 'locked' | 'free' | 'expired' | 'connected' | 'declined' | 'cancelled' | 'error';
  text?: string;
  /** In milliseconds, 0: it does not end */
  expires?: number;
  reads?: { script: string | null; entry: string; fields: string[]; expires: number; last_used: number }[];
}

export const api = {
  info: () => invoke<Info>('get_info'),
  settings: (patch: Partial<Settings>) => invoke<void>('set_settings', { patch }),
  chooseFolder: () => invoke<string | null>('choose_folder'),
  client: (name: string, allowed: boolean | null) => invoke<void>('set_client', { name, allowed }),
  autostart: () => invoke<boolean>('get_autostart'),
  setAutostart: (on: boolean) => invoke<void>('set_autostart', { on }),

  scripts: () => invoke<Listed[]>('list_scripts'),
  script: (id: string) => invoke<Whole | null>('get_script', { id }),
  look: (id: string, content: Content) => invoke<Looked>('look_at', { id, content }),
  create: (name: string, content: Content) => invoke<string>('new_script', { name, content }),
  save: (id: string, content: Content) => invoke<void>('save_script', { id, content }),
  remove: (id: string) => invoke<void>('delete_script', { id }),
  lock: (id: string, content: Content) => invoke<string>('lock_packages', { id, content }),
  approve: (id: string, content: Content, lock: string, proposal: string | null) => invoke<void>('approve_script', { id, content, lock, proposal }),
  prefs: (id: string, prefs: Prefs) => invoke<void>('set_prefs', { id, prefs }),
  chooseProgram: (id: string, program: string) => invoke<string | null>('choose_program', { id, program }),
  choosePath: (folder: boolean) => invoke<string | null>('choose_path', { folder }),
  proposals: () => invoke<Proposal[]>('list_proposals'),
  dropProposal: (id: string) => invoke<void>('drop_proposal', { id }),
  check: (schema: string, inputs: Values) => invoke<Wrong[]>('check_inputs', { schema, inputs }),

  start: (id: string, inputs: Values) => invoke<string>('start_script', { id, inputs }),
  tryOut: (id: string, content: Content, inputs: Values) => invoke<string>('try_script', { id, content, inputs }),
  runs: () => invoke<Run[]>('list_runs'),
  run: (id: string) => invoke<Run | null>('get_run', { id }),
  stop: (id: string) => invoke<void>('stop_run', { id }),
  stopAll: () => invoke<void>('stop_all'),
  pause: (id: string, on: boolean) => invoke<void>('pause_run', { id, on }),
  answer: (id: string, step: string, how: 'done' | 'retry' | 'give-up', result: Values | null = null) => invoke<void>('answer_run', { id, step, how, result }),
  take: (id: string, step: string) => invoke<void>('take_run', { id, step }),
  handOver: (id: string, step: string) => invoke<void>('hand_over_run', { id, step }),
  stats: (days: number) => invoke<Entry[]>('get_stats', { days }),

  sync: () => invoke<SyncStatus>('get_sync'),
  signIn: () => invoke<void>('sign_in'),
  signOut: () => invoke<void>('sign_out'),
  syncNow: () => invoke<void>('sync_now'),
  chooseSync: (stay: string[]) => invoke<void>('choose_sync', { stay }),
  syncCode: () => invoke<string>('get_sync_code'),
  useCode: (code: string) => invoke<void>('use_sync_code', { code }),
  restartSync: () => invoke<void>('restart_sync'),
  localOnly: (id: string, on: boolean) => invoke<void>('set_local_only', { id, on }),

  python: () => invoke<void>('prepare_python'),
  openFolder: () => invoke<void>('open_folder'),
  openEditor: (id: string) => invoke<void>('open_editor', { id }),
  openLink: (url: string) => invoke<void>('open_link', { url }),
  showSafe: () => invoke<void>('show_safe'),
  showPage: (run: string) => invoke<void>('show_page', { run }),
  safeState: () => invoke<SafeState>('get_safe'),
  /** Until the user has answered in the Safe, or `safeCancel`. */
  safeConnect: () => invoke<SafeState>('connect_safe'),
  safeCancel: () => invoke<void>('cancel_safe'),
  /** Whether it may use other programs: only a Mac asks the user about that. */
  trusted: () => invoke<boolean>('get_trusted'),
  askForTrust: () => invoke<void>('ask_for_trust'),
  openMain: (route: string) => invoke<void>('open_main', { route }),
  updateCheck: () => invoke<UpdateInfo | null>('update_check'),
  updatePending: () => invoke<UpdateInfo | null>('update_pending'),
  updateInstall: () => invoke<void>('update_install'),
  quit: () => invoke<void>('quit'),

  barHeight: (h: number) => invoke<void>('bar_height', { h }),
  tabLook: () => invoke<{ edge: Edge; dragging: boolean }>('tab_look'),
  tabDragStart: () => invoke<void>('tab_drag_start'),
  tabDragEnd: () => invoke<void>('tab_drag_end'),
  tabToggle: () => invoke<void>('tab_toggle'),
  tabClose: () => invoke<void>('tab_close'),
  tabHeight: (h: number) => invoke<void>('tab_height', { h }),
};

/** Subscribes to the app's events; the returned function unsubscribes. */
export function on(events: Record<string, (payload: any) => void>): () => void {
  const win = getCurrentWebviewWindow();
  const subs = Object.entries(events).map(([name, f]) => win.listen(name, (e) => f(e.payload)));
  return () => subs.forEach((s) => s.then((un) => un()));
}

export const errText = (e: unknown) => (e instanceof Error ? e.message : typeof e === 'object' && e ? ((e as StartError).text ?? (e as StartError).code) : String(e));
export const over = (s: RunState) => s === 'done' || s === 'failed' || s === 'stopped' || s === 'interrupted';
