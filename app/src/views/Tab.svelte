<script lang="ts">
  // The tab at the edge of the screen, the same as in the other Perecix apps, with this app's sign on it.
  import EdgeTab from 'perecix-common/EdgeTab.svelte';
  import { onMount } from 'svelte';
  import { api, on } from '../lib/api';
  import { app, t } from '../lib/info.svelte';

  let look = $state<{ edge: string; dragging: boolean }>({ edge: 'right', dragging: false }), open = $state(false);

  onMount(() => {
    void api.tabLook().then((v) => (look = v));
    return on({ tab: (v: typeof look) => (look = v), 'tab-panel': (v: boolean) => (open = v) });
  });

  const menu = () => [
    { id: 'tab-open', text: t('openMain'), action: () => void api.openMain('') },
    { id: 'tab-settings', text: t('settings'), action: () => void api.openMain('settings/keys') },
    { id: 'tab-hide', text: t('hideTab'), action: () => void api.settings({ tab: { ...app.info.settings.tab, visible: false } }) },
  ];
</script>

<EdgeTab {...look} {open} {menu} label={t('edgeTab')} tip={t('edgeTabTip')} ondragstart={() => void api.tabDragStart()} ondragend={() => void api.tabDragEnd()} ontoggle={() => void api.tabToggle()}>
  <svg viewBox="50 42 116 116" aria-hidden="true"><path d="M66 50V150L150 100Z" /></svg>
</EdgeTab>

<style>
  svg {
    width: 13px;
    height: 13px;
  }
  path {
    fill: none;
    stroke: currentColor;
    stroke-width: 16;
    stroke-linecap: round;
    stroke-linejoin: round;
  }
</style>
