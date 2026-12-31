export interface Row {
  kind: '' | '+' | '-';
  text: string;
  /** Its number in the new one. */
  n: number;
}

/** The lines of `now`, with what has come and what has gone since `before`. */
export function diff(before: string | null, now: string): Row[] {
  const b = now.replace(/\r?\n$/, '').split(/\r?\n/);
  if (before === null) return b.map((text, i) => ({ kind: '', text, n: i + 1 }));
  const a = before.replace(/\r?\n$/, '').split(/\r?\n/);
  let from = 0, enda = a.length, endb = b.length;
  while (from < enda && from < endb && a[from] === b[from]) from++;
  while (enda > from && endb > from && a[enda - 1] === b[endb - 1]) (enda--, endb--);
  const same = (i: number): Row => ({ kind: '', text: b[i], n: i + 1 });
  const out: Row[] = [];
  for (let i = 0; i < from; i++) out.push(same(i));
  const h = enda - from, w = endb - from;
  // The longest common part. For something enormous it is enough that everything between is new.
  if (h * w > 4_000_000) {
    for (let i = from; i < enda; i++) out.push({ kind: '-', text: a[i], n: 0 });
    for (let j = from; j < endb; j++) out.push({ kind: '+', text: b[j], n: j + 1 });
  } else {
    const best = Array.from({ length: h + 1 }, () => new Uint32Array(w + 1));
    for (let i = h - 1; i >= 0; i--) for (let j = w - 1; j >= 0; j--) best[i][j] = a[from + i] === b[from + j] ? best[i + 1][j + 1] + 1 : Math.max(best[i + 1][j], best[i][j + 1]);
    let i = 0, j = 0;
    while (i < h || j < w) {
      if (i < h && j < w && a[from + i] === b[from + j]) (out.push(same(from + j)), i++, j++);
      else if (i < h && (j >= w || best[i + 1][j] >= best[i][j + 1])) (out.push({ kind: '-', text: a[from + i], n: 0 }), i++);
      else (out.push({ kind: '+', text: b[from + j], n: from + j + 1 }), j++);
    }
  }
  for (let j = endb; j < b.length; j++) out.push(same(j));
  return out;
}
