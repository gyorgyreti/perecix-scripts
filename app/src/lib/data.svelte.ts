import { api, on, over, type Listed, type Proposal, type Run } from './api';

// The scripts and their runs, kept fresh in the windows that show them.
let scripts = $state.raw<Listed[]>([]);
let proposals = $state.raw<Proposal[]>([]);
let runs = $state.raw<Run[]>([]);
let now = $state(Date.now());
let loaded = $state(false);

export const data = {
  get scripts() {
    return scripts;
  },
  get proposals() {
    return proposals;
  },
  /** The newest first. */
  get runs() {
    return runs;
  },
  /** The time in seconds, going on. */
  get now() {
    return now / 1000;
  },
  get loaded() {
    return loaded;
  },
  /** What was started by itself, and is not over. */
  get going() {
    return runs.filter((r) => !over(r.state) && !r.parent);
  },
};

/** The runs that a script has started, and what those have. */
export const inside = (r: Run): Run[] => runs.filter((c) => r.steps.some((s) => s.child === c.id)).flatMap((c) => [c, ...inside(c)]);

export async function loadScripts() {
  [scripts, proposals] = await Promise.all([api.scripts(), api.proposals()]);
  loaded = true;
}
export async function loadRuns() {
  runs = (await api.runs()).sort((a, b) => b.started - a.started || (a.id < b.id ? 1 : -1));
}

/** One run with its log and its picture, kept fresh. */
export function watchRun(id: () => string | undefined) {
  let r = $state.raw<Run | null>(null), looked = $state('');
  $effect(() => {
    void runs;
    const wanted = id();
    if (wanted) void api.run(wanted).then((v) => wanted === id() && ((r = v), (looked = wanted)));
  });
  return {
    get run() {
      return r && r.id === id() ? r : null;
    },
    /** There is no such run any more. */
    get gone() {
      return looked === id() && !r;
    },
  };
}

/** Many changes come one after another while a script runs: one reading is enough for them. */
function calm(f: () => Promise<void>) {
  let busy = false, again = false;
  return async () => {
    if (busy) {
      again = true;
      return;
    }
    busy = true;
    do {
      again = false;
      await f().catch(() => {});
      await new Promise((r) => setTimeout(r, 120));
    } while (again);
    busy = false;
  };
}

export function startData(withScripts = true): () => void {
  const readRuns = calm(loadRuns), readScripts = calm(loadScripts);
  void readRuns();
  if (withScripts) void readScripts();
  const timer = setInterval(() => (now = Date.now()), 1000);
  const off = on({ run: () => void readRuns(), scripts: () => ((withScripts && void readScripts()), void readRuns()) });
  return () => (clearInterval(timer), off());
}
