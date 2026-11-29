<script lang="ts" module>
  // Einfache Liniensymbole (24er Raster), eigens fuer dieses Werkzeug gezeichnet.
  const paths = {
    home: "M3 11.5 12 4l9 7.5M5.5 10v9.5h13V10M10 19.5v-5h4v5",
    topology: "M9.5 3.5h5v4.5h-5zM3.5 16h5v4.5h-5zM15.5 16h5v4.5h-5zM12 8v4M6 16v-4h12v4",
    area: "M4 5h16v14H4zM4 10h16M9 10v9",
    line: "M3 12h18M7 8.5v7M12 8.5v7M17 8.5v7",
    device: "M4.5 4.5h15v15h-15zM8 9h8M8 12h8M8 15h8",
    groups: "M4.5 3.5h5v5h-5zM14.5 3.5h5v5h-5zM9.5 15.5h5v5h-5zM7 8.5v3.5h10V8.5M12 12v3.5",
    group: "M7 4.5h10v15H7zM10 9h4M10 12h4M10 15h4",
    catalog: "M12 3.5 21 8l-9 4.5L3 8zM3 12.5l9 4.5 9-4.5M3 16.5 12 21l9-4.5",
    folder: "M3.5 6.5h6l2 2h9v10h-17z",
    product: "M4.5 7.5 12 4l7.5 3.5v9L12 20l-7.5-3.5zM4.5 7.5 12 11l7.5-3.5M12 11v9",
    search: "M10.5 4.5a6 6 0 1 0 0 12a6 6 0 0 0 0-12zM19.5 19.5l-4.7-4.7",
    right: "M9.5 6l6 6-6 6",
    down: "M6 9.5l6 6 6-6",
    refresh: "M19.5 11.5a7.5 7.5 0 1 0-2.2 5.3M19.5 5v6.5H13",
    sources: "M3.5 7.5h6l2 2h9v9h-17zM3.5 7.5v-2h6l2 2",
    edit: "M4.5 19.5h4L19 9l-4-4L4.5 15.5zM13 7l4 4",
    save: "M5 4.5h11l3.5 3.5v11.5H5zM8 4.5v5h7v-5M8 19.5v-6h8v6",
    sun: "M12 8a4 4 0 1 0 0 8a4 4 0 0 0 0-8zM12 2.5v2M12 19.5v2M2.5 12h2M19.5 12h2M5.3 5.3l1.4 1.4M17.3 17.3l1.4 1.4M18.7 5.3l-1.4 1.4M6.7 17.3l-1.4 1.4",
    moon: "M19.5 14.5A8 8 0 0 1 9.5 4.5a8 8 0 1 0 10 10z",
    system: "M3.5 5h17v11h-17zM8.5 20h7M12 16v4",
    check: "M5 12.5l4.5 4.5L19 7",
    filter: "M4 5.5h16l-6 7.5v5.5l-4-2V13z",
    info: "M12 3.5a8.5 8.5 0 1 0 0 17a8.5 8.5 0 0 0 0-17zM12 11v5.5M12 7.5v.6",
    list: "M4.5 5h15v14h-15zM8 9h8M8 12h8M8 15h5",
    send: "M4 12h13M12 6.5l5.5 5.5-5.5 5.5",
    listen: "M20 12H7M12 6.5 6.5 12l5.5 5.5",
  } as const;
  export type IconName = keyof typeof paths;
</script>

<script lang="ts">
  let { name, size = 16 }: { name: IconName; size?: number } = $props();
</script>

<svg width={size} height={size} viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.6" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true">
  <path d={paths[name]} />
</svg>

<style>
  svg {
    flex: none;
    display: block;
  }
</style>
