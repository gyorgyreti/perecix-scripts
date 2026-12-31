<script lang="ts">
  import Logo from 'perecix-common/Logo.svelte';

  let { size = 16 }: { size?: number } = $props();
</script>

<Logo app="Scripts" {size} view="56 40 104 120" dot={[110, 75]} path="M84 60.7L66 50V150L150 100L132 89.3" />
