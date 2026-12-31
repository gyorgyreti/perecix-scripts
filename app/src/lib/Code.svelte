<script lang="ts">
  // The editor of the code.
  import { json } from '@codemirror/lang-json';
  import { python } from '@codemirror/lang-python';
  import { HighlightStyle, indentUnit, syntaxHighlighting } from '@codemirror/language';
  import { EditorState } from '@codemirror/state';
  import { tags } from '@lezer/highlight';
  import { basicSetup, EditorView } from 'codemirror';
  import { onMount } from 'svelte';

  let { value, onchange, language = 'python', label }: { value: string; onchange: (v: string) => void; language?: 'python' | 'json'; label: string } = $props();

  let host: HTMLElement, view: EditorView;

  const colors = HighlightStyle.define([
    { tag: [tags.keyword, tags.controlKeyword, tags.definitionKeyword, tags.moduleKeyword, tags.operatorKeyword, tags.propertyName, tags.bool, tags.null], class: 'c-word' },
    { tag: [tags.string, tags.special(tags.string)], class: 'c-text' },
    { tag: tags.comment, class: 'c-note' },
    { tag: tags.number, class: 'c-number' },
  ]);
  const theme = EditorView.theme({
    '&': { background: 'transparent', color: 'var(--text)', height: '100%', fontSize: '12.5px' },
    '.cm-scroller': { fontFamily: "'Cascadia Mono', Consolas, ui-monospace, monospace", lineHeight: '20px' },
    '.cm-gutters': { background: 'transparent', color: 'var(--faint)', border: '0' },
    // It lies over the selection, which has to be seen through it.
    '.cm-activeLine, .cm-activeLineGutter': { background: 'color-mix(in srgb, var(--accent) 6%, transparent)' },
    '.cm-content': { caretColor: 'var(--text)', padding: '8px 0' },
    '.cm-cursor': { borderLeftColor: 'var(--text)' },
    '&.cm-focused': { outline: 'none' },
    '&.cm-focused > .cm-scroller > .cm-selectionLayer .cm-selectionBackground, .cm-selectionBackground': { background: 'color-mix(in srgb, var(--accent) 28%, transparent) !important' },
    '.cm-panels, .cm-tooltip': { background: 'var(--surface-2)', color: 'var(--text)', borderColor: 'var(--border)' },
    '.cm-foldPlaceholder': { background: 'var(--surface-2)', color: 'var(--muted)', borderColor: 'var(--border)' },
  });

  onMount(() => {
    view = new EditorView({
      parent: host,
      state: EditorState.create({
        doc: value,
        extensions: [
          basicSetup, language === 'python' ? [python(), indentUnit.of('    ')] : json(), syntaxHighlighting(colors), theme, EditorView.contentAttributes.of({ 'aria-label': label }),
          EditorView.updateListener.of((u) => u.docChanged && onchange(u.state.doc.toString())),
        ],
      }),
    });
    return () => view.destroy();
  });
  // Changed from outside: by a button beside it, or in another program.
  $effect(() => {
    const now = view?.state.doc.toString();
    if (view && value !== now) view.dispatch({ changes: { from: 0, to: now.length, insert: value } });
  });
</script>

<div class="box code" bind:this={host}></div>

<style>
  .code {
    height: 100%;
    min-height: 320px;
    overflow: hidden;
  }
  .code :global(.c-word) {
    color: var(--code-word);
  }
  .code :global(.c-text) {
    color: var(--code-text);
  }
  .code :global(.c-note) {
    color: var(--muted);
  }
  .code :global(.c-number) {
    color: var(--code-number);
  }
</style>
