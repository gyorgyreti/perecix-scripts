// Changes the head of a script (`# /// script`), and leaves everything else in it as it is.

const q = (s: string) => JSON.stringify(s);

/** The lines of the head: from the first one to the closing `# ///`. */
function find(lines: string[]): [number, number] | null {
  const a = lines.findIndex((l) => l.trim() === '# /// script');
  const b = lines.findIndex((l, i) => i > a && l.trim() === '# ///');
  return a >= 0 && b > a ? [a, b] : null;
}

function change(source: string, f: (head: string[]) => string[]): string {
  const lines = source.split('\n');
  const at = find(lines);
  if (!at) return change(`# /// script\n# requires-python = ">=3.13"\n# dependencies = []\n#\n# [tool.perecix]\n# ///\n\n${source}`, f);
  return [...lines.slice(0, at[0] + 1), ...f(lines.slice(at[0] + 1, at[1])), ...lines.slice(at[1])].join('\n');
}

/** Puts a list into a table of the head; one that takes more lines is replaced as a whole. */
function setList(head: string[], table: string, key: string, values: string[]): string[] {
  const text = `# ${key} = [${values.map(q).join(', ')}]`;
  const from = table ? head.findIndex((l) => l.trim() === `# [${table}]`) : -1;
  if (table && from < 0) return [...head, '#', `# [${table}]`, text];
  let to = head.findIndex((l, i) => i > from && /^#\s*\[/.test(l));
  if (to < 0) to = head.length;
  const at = head.findIndex((l, i) => i > from && i < to && new RegExp(`^#\\s*${key}\\s*=`).test(l));
  if (at < 0) {
    let end = table ? to : from + 1;
    while (table && end > from + 1 && head[end - 1].trim() === '#') end--;
    return [...head.slice(0, end), text, ...head.slice(end)];
  }
  let end = at;
  while (end < to - 1 && !/\]\s*(#.*)?$/.test(head[end])) end++;
  return [...head.slice(0, at), text, ...head.slice(end + 1)];
}

export const setSystems = (source: string, systems: string[]) => change(source, (h) => setList(h, 'tool.perecix', 'systems', systems));
export const setPackages = (source: string, packages: string[]) => change(source, (h) => setList(h, '', 'dependencies', packages));
export const addProgram = (source: string, name: string, version: string, url: string) =>
  change(source, (h) => [...h, '#', '# [[tool.perecix.programs]]', `# name = ${q(name)}`, ...(version ? [`# version = ${q(`>=${version}`)}`] : []), ...(url ? [`# url = ${q(url)}`] : [])]);
