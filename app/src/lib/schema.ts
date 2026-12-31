// What a form has to know about a JSON Schema. The inputs themselves are checked by the app (scripts-core, inputs.rs).

import type { Json, Values, Wrong } from './api';
import { t } from './info.svelte';

export type Schema = { [key: string]: any };

export const isObject = (v: unknown): v is Values => typeof v === 'object' && v !== null && !Array.isArray(v);

/** With its `$ref` followed; what is written beside that counts too. */
export function resolve(s: Schema, root: Schema): Schema {
  for (let n = 0; n < 20 && typeof s?.$ref === 'string'; n++) {
    const { $ref, ...own } = s;
    let at: any = root;
    for (const p of $ref.replace(/^#\/?/, '').split('/').filter(Boolean)) at = at?.[decodeURIComponent(p).replace(/~1/g, '/').replace(/~0/g, '~')];
    s = { ...(isObject(at) ? at : {}), ...own };
  }
  if (Array.isArray(s?.allOf)) {
    const { allOf, ...own } = s;
    s = allOf.map((a: Schema) => resolve(a, root)).reduce((a: Schema, b: Schema) => ({ ...a, ...b, properties: { ...a.properties, ...b.properties }, required: [...(a.required ?? []), ...(b.required ?? [])] }), own);
  }
  return s ?? {};
}

export const typeOf = (s: Schema): string => {
  const one = Array.isArray(s.type) ? s.type.find((x: string) => x !== 'null') : s.type;
  return one ?? (s.properties ? 'object' : s.items ? 'array' : 'const' in s ? typeof s.const : '');
};

export type Kind = 'const' | 'choice' | 'either' | 'some' | 'check' | 'number' | 'text' | 'tags' | 'list' | 'group' | 'json';

/** What it looks like on the form. */
export function kindOf(s: Schema, root: Schema): Kind {
  if ('const' in s) return 'const';
  const parts: Schema[] | undefined = s.oneOf ?? s.anyOf;
  if (parts) {
    const all = parts.map((p) => resolve(p, root));
    if (all.every((p) => 'const' in p)) return 'choice';
    return s.anyOf && all.every((p) => typeOf(p) === 'object') ? 'some' : 'either';
  }
  if (s.enum) return 'choice';
  switch (typeOf(s)) {
    case 'boolean': return 'check';
    case 'number':
    case 'integer': return 'number';
    case 'string': return 'text';
    case 'object': return s.properties ? 'group' : 'json';
    case 'array': {
      const item = resolve(s.items ?? {}, root);
      return typeOf(item) === 'string' && !item.oneOf && !['file', 'folder', 'multiline', 'safe-entry'].includes(item.format) ? 'tags' : s.items ? 'list' : 'json';
    }
    default: return 'json';
  }
}

/** The choices of a field, with what is written on them. */
export function choices(s: Schema, root: Schema): { value: Json; text: string }[] {
  if (s.enum) return s.enum.map((v: Json, i: number) => ({ value: v, text: s['x-enumNames']?.[i] ?? String(v) }));
  return (s.oneOf ?? s.anyOf ?? []).map((p: Schema) => resolve(p, root)).map((p: Schema) => ({ value: p.const, text: p.title ?? String(p.const) }));
}

/** The first value of a field. */
export function start(s: Schema, root: Schema, needed: boolean, depth = 0): Json | undefined {
  s = resolve(s, root);
  if (s.default !== undefined) return structuredClone(s.default);
  if ('const' in s) return needed ? s.const : undefined;
  if (depth > 8) return undefined;
  switch (kindOf(s, root)) {
    case 'group': {
      const out: Values = {};
      for (const [k, p] of Object.entries<Schema>(s.properties ?? {})) {
        const v = start(p, root, !!s.required?.includes(k), depth + 1);
        if (v !== undefined) out[k] = v;
      }
      return needed || depth === 0 || Object.keys(out).length ? out : undefined;
    }
    case 'check': return needed ? false : undefined;
    case 'tags':
    case 'list': return needed ? [] : undefined;
    default: return undefined;
  }
}

/** Whether a value belongs to this part of a `oneOf` or `anyOf`. */
export function fits(v: Json | undefined, part: Schema, root: Schema): boolean {
  part = resolve(part, root);
  if ('const' in part) return JSON.stringify(v) === JSON.stringify(part.const);
  switch (typeOf(part)) {
    case 'object': {
      if (!isObject(v)) return false;
      const own = Object.entries<Schema>(part.properties ?? {}).map(([k, p]) => [k, resolve(p, root)] as const);
      const fixed = own.filter(([, p]) => 'const' in p);
      if (fixed.length) return fixed.every(([k, p]) => v[k] === p.const);
      return own.some(([k]) => k in v) || (part.required ?? []).length === 0;
    }
    case 'array': return Array.isArray(v);
    case 'integer':
    case 'number': return typeof v === 'number';
    case 'null': return v === null;
    default: return typeof v === typeOf(part);
  }
}

export interface Problem {
  at: string;
  /** Its label. */
  name: string;
  text: string;
  missing: boolean;
}

const nothing = (v: Json | undefined) => v === undefined || v === null || v === '';
const step = (at: string, k: string) => `${at}/${k.replace(/~/g, '~0').replace(/\//g, '~1')}`;

/** What is missing, in the user's language: the checker of the schema says it only in English. */
export function missing(s: Schema, root: Schema, v: Json | undefined, at = '', out: Problem[] = []): Problem[] {
  s = resolve(s, root);
  const kind = kindOf(s, root);
  if (kind === 'group' && isObject(v)) {
    for (const [k, p] of Object.entries<Schema>(s.properties ?? {})) {
      const part = resolve(p, root);
      if (s.required?.includes(k) && nothing(v[k])) out.push({ at: step(at, k), name: part.title ?? k, text: t(['choice', 'either', 'some'].includes(kindOf(part, root)) ? 'chooseOne' : 'fillIn'), missing: true });
      else if (v[k] !== undefined) missing(part, root, v[k], step(at, k), out);
    }
  } else if (kind === 'either' || kind === 'some') {
    for (const p of (s.oneOf ?? s.anyOf) as Schema[]) if (fits(v, p, root)) missing(p, root, v, at, out);
  } else if (kind === 'list' && Array.isArray(v)) {
    v.forEach((one, i) => missing(s.items, root, one, `${at}/${i}`, out));
  }
  return out;
}

/** Where a path leads in the schema. */
function find(s: Schema, root: Schema, v: Json | undefined, path: string[]): Schema {
  s = resolve(s, root);
  if (!path.length) return s;
  const parts = (s.oneOf ?? s.anyOf) as Schema[] | undefined;
  if (parts) return find(parts.find((p) => fits(v, p, root)) ?? {}, root, v, path);
  const [k, ...rest] = path;
  return find(s.properties?.[k] ?? s.items ?? {}, root, (v as any)?.[k], rest);
}

/** What the checker has found, by fields. */
export function explain(root: Schema, value: Values, wrong: Wrong[]): Problem[] {
  const out = missing(root, root, value);
  // One that says that something is missing has already been told, field by field.
  const told = (at: string) => out.some((p) => p.at === at || p.at.startsWith(`${at}/`));
  for (const w of wrong) {
    if (told(w.at)) continue;
    const path = w.at.split('/').slice(1).map((p) => p.replace(/~1/g, '/').replace(/~0/g, '~'));
    const s = find(root, root, value, path), v = path.reduce<any>((o, k) => o?.[k], value);
    let text = t('notValid');
    if (typeof v === 'number' && v < s.minimum) text = t('atLeast', s.minimum);
    else if (typeof v === 'number' && v > s.maximum) text = t('atMost', s.maximum);
    else if (typeof v === 'string' && v.length < s.minLength) text = t('shortest', s.minLength);
    else if (typeof v === 'string' && v.length > s.maxLength) text = t('longest', s.maxLength);
    else if (typeof v === 'string' && (s.pattern || s.format)) text = t('badFormat');
    out.push({ at: w.at, name: s.title ?? path.at(-1) ?? '', text: w.at ? text : `${text}: ${w.text}`, missing: false });
  }
  return out;
}

export function parse(text: string): Schema | null {
  try {
    const v = JSON.parse(text);
    return isObject(v) && v.type === 'object' ? v : null;
  } catch {
    return null;
  }
}
