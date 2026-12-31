<script module lang="ts">
  const paths = {
    plus: 'M12 5v14M5 12h14',
    check: 'm5 12 5 5 9-10',
    x: 'M6 6l12 12M18 6 6 18',
    trash: 'M4 7h16M10 11v6M14 11v6M6 7l1 13h10l1-13M9 7V4h6v3',
    settings: 'M4 6h10M18 6h2M16 4v4M4 12h2M10 12h10M8 10v4M4 18h8M16 18h4M14 16v4',
    grid: 'M4 4h7v7H4zM13 4h7v7h-7zM4 13h7v7H4zM13 13h7v7h-7z',
    play: 'M7 5l12 7-12 7z',
    stop: 'M6 6h12v12H6z',
    pause: 'M8 5v14M16 5v14',
    hand: 'M8 12V6a1.5 1.5 0 0 1 3 0v5M11 11V4.5a1.5 1.5 0 0 1 3 0V11M14 11V6a1.5 1.5 0 0 1 3 0v8a7 7 0 0 1-7 7c-3 0-4.500-2-6-5l-1-2.500a1.500 1.500 0 0 1 2.600-1.500L8 15',
    shield: 'M12 3l7 3v5c0 5-3 8-7 10-4-2-7-5-7-10V6z',
    list: 'M9 6h11M9 12h11M9 18h11M4 6h1M4 12h1M4 18h1',
    chart: 'M4 4v16h16M8 16v-4M12 16V8M16 16v-6',
    search: 'M11 18a7 7 0 1 0 0-14 7 7 0 0 0 0 14zM16 16l4.500 4.500',
    edit: 'M4 20l1-4L16 5l3 3L8 19z',
    arrow: 'M4 12h15M13 6l6 6-6 6',
    back: 'M20 12H5M11 6l-6 6 6 6',
    globe: 'M12 21a9 9 0 1 0 0-18 9 9 0 0 0 0 18zM3 12h18M12 3c3 3 3 15 0 18M12 3c-3 3-3 15 0 18',
    screen: 'M3 5h18v11H3zM9 20h6M12 16v4',
    terminal: 'M3 5h18v14H3zM7 10l3 2.500L7 15M12 15h4',
    folder: 'M3 6h6l2 2h10v11H3z',
    clock: 'M12 21a9 9 0 1 0 0-18 9 9 0 0 0 0 18zM12 7v5l3 2',
    lock: 'M6 11h12v9H6zM9 11V8a3 3 0 0 1 6 0v3',
    pointer: 'M5 4l14 6-6 2-2 6z',
    ai: 'M12 4v4M12 16v4M4 12h4M16 12h4M6.500 6.500l2.500 2.500M15 15l2.500 2.500M17.500 6.500L15 9M9 15l-2.500 2.500',
    person: 'M12 12a4 4 0 1 0 0-8 4 4 0 0 0 0 8zM5 20c0-4 3-6 7-6s7 2 7 6',
    plug: 'M9 3v5M15 3v5M7 8h10v3a5 5 0 0 1-10 0zM12 16v5',
    link: 'M14 4h6v6M20 4l-9 9M18 14v6H4V6h6',
    copy: 'M9 9h11v11H9zM5 15H4V4h11v1',
    clipboard: 'M8 5H5v16h14V5h-3M9 3h6v4H9z',
    star: 'M12 4l2.500 5.200 5.700.800-4.100 4 1 5.700L12 17l-5.100 2.700 1-5.700-4.100-4 5.700-.800z',
    mail: 'M3 6h18v13H3zM3 7l9 7 9-7',
    file: 'M6 3h8l4 4v14H6zM14 3v4h4',
    repeat: 'M4 11a7 7 0 0 1 12-4l3 3M19 5v5h-5M20 13a7 7 0 0 1-12 4l-3-3M5 19v-5h5',
  };
  export type Name = keyof typeof paths;
  export const known = (n: string): n is Name => n in paths;
</script>

<script lang="ts">
  let { name, size = 16 }: { name: Name; size?: number } = $props();
</script>

<svg viewBox="0 0 24 24" width={size} height={size} aria-hidden="true"><path d={paths[name]} fill={name === 'star' ? 'var(--star, none)' : 'none'} /></svg>

<style>
  svg {
    flex: none;
  }
  path {
    stroke: currentColor;
    stroke-width: 1.8;
    stroke-linecap: round;
    stroke-linejoin: round;
  }
</style>
