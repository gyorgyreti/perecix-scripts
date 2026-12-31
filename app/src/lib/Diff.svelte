<script lang="ts">
  // The code to be read before it is approved. Every letter of it is shown: also those that could hide something.
  import { diff } from './diff';

  let { before, now }: { before: string | null; now: string } = $props();
  const rows = $derived(diff(before, now));

  // Letters that have no picture, or turn the direction of the text around, so that something else is seen than what runs.
  const HIDDEN = /[\u0000-\u0008\u000b-\u001f\u007f-\u009f\u00ad\u061c\u115f\u1160\u180e\u200b-\u200f\u2028-\u202e\u2060-\u206f\u3164\ufe00-\ufe0f\ufeff\uffa0\u{e0000}-\u{e007f}]/gu;
  const WORDS = /(#.*$)|("""|'''|"(?:[^"\\]|\\.)*"|'(?:[^'\\]|\\.)*')|\b(from|import|with|as|for|in|if|elif|else|while|def|return|not|and|or|try|except|finally|raise|class|lambda|True|False|None|break|continue|pass|global|nonlocal|yield|async|await|del|assert|is)\b/g;

  function pieces(text: string): { cls: string; text: string }[] {
    const out: { cls: string; text: string }[] = [];
    let at = 0;
    for (const m of text.matchAll(WORDS)) {
      if (m.index > at) out.push({ cls: '', text: text.slice(at, m.index) });
      out.push({ cls: m[1] ? 'note' : m[2] ? 'str' : 'word', text: m[0] });
      at = m.index + m[0].length;
    }
    if (at < text.length) out.push({ cls: '', text: text.slice(at) });
    return out.flatMap((p) => {
      const parts: { cls: string; text: string }[] = [];
      let i = 0;
      for (const m of p.text.matchAll(HIDDEN)) {
        if (m.index > i) parts.push({ cls: p.cls, text: p.text.slice(i, m.index) });
        parts.push({ cls: 'hidden', text: `U+${m[0].codePointAt(0)!.toString(16).toUpperCase().padStart(4, '0')}` });
        i = m.index + m[0].length;
      }
      if (i < p.text.length) parts.push({ cls: p.cls, text: p.text.slice(i) });
      return parts;
    });
  }
</script>

<div class="box diff mono">
  {#each rows as r}
    <div class="row" class:new={r.kind === '+'} class:gone={r.kind === '-'}><i>{r.kind || r.n}</i><code>{#each pieces(r.text) as p}<span class={p.cls}>{p.text}</span>{/each}</code></div>
  {/each}
</div>

<style>
  .diff {
    padding: 8px 0;
    line-height: 20px;
  }
  .row {
    display: flex;
    min-height: 20px;
  }
  i {
    flex: none;
    width: 44px;
    padding-right: 10px;
    text-align: right;
    font-style: normal;
    color: var(--faint);
    user-select: none;
  }
  code {
    font: inherit;
    /* Nothing may be out of sight to the right. */
    white-space: pre-wrap;
    overflow-wrap: anywhere;
    min-width: 0;
    padding-right: 12px;
  }
  .new {
    background: var(--ok-bg);
  }
  .new i {
    color: var(--ok-ink);
  }
  .gone {
    background: var(--danger-bg);
    text-decoration: line-through;
    text-decoration-color: color-mix(in srgb, var(--danger) 45%, transparent);
  }
  .gone i {
    color: var(--danger);
  }
  .word {
    color: var(--code-word);
  }
  .str {
    color: var(--code-text);
  }
  .note {
    margin: 0;
    font-size: inherit;
    line-height: inherit;
  }
  .hidden {
    padding: 0 4px;
    border-radius: 4px;
    background: var(--danger);
    color: var(--surface);
  }
</style>
