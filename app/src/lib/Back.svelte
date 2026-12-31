<script lang="ts">
  // To the page this one was opened from, by its name.
  import Icon from './Icon.svelte';

  let { text, onclick }: { text: string; onclick: () => void } = $props();
</script>

<button {onclick}><Icon name="back" size={14} />{text}</button>

<style>
  button {
    display: inline-flex;
    align-items: center;
    gap: 6px;
    padding: 0;
    border: 0;
    background: none;
    color: var(--muted);
    font-size: 13px;
  }
  button:hover {
    color: var(--text);
  }
</style>
