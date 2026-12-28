<script lang="ts" module>
  const paths = {
    plus: 'M12 5v14M5 12h14',
    search: 'M11 4a7 7 0 1 0 0 14 7 7 0 0 0 0-14ZM20 20l-4-4',
    inbox: 'M4 13l2.5-8h11L20 13v6H4zM4 13h5l1 3h4l1-3h5',
    today: 'M5 6h14v14H5zM5 10h14M9 3v4M15 3v4M10 15h4',
    calendar: 'M5 6h14v14H5zM5 10h14M9 3v4M15 3v4',
    user: 'M12 4a4 4 0 1 0 0 8 4 4 0 0 0 0-8ZM5 20c.5-4 3-6 7-6s6.500 2 7 6',
    users: 'M9 5a3.500 3.500 0 1 0 0 7 3.500 3.500 0 0 0 0-7ZM3 19c.4-3.500 2.500-5 6-5s5.600 1.500 6 5M16 5.500a3.500 3.500 0 0 1 0 6M18 14.500c1.800.7 2.800 2.200 3 4.500',
    check: 'M5 12.500l4.500 4.500L19 7.500',
    done: 'M12 4a8 8 0 1 0 0 16 8 8 0 0 0 0-16ZM8.500 12.500l2.500 2.500 4.500-5',
    flag: 'M6 21V4M6 5h11l-2 4 2 4H6',
    repeat: 'M5 11V9a2 2 0 0 1 2-2h11l-3-3M19 13v2a2 2 0 0 1-2 2H6l3 3',
    comment: 'M5 5h14v11h-7l-4 4v-4H5z',
    subtasks: 'M6 4v11a2 2 0 0 0 2 2h4M6 9h6M15 9h4M15 17h4',
    label: 'M4 5v6l9 9 7-7-9-9H5zM8.500 8.500h.01',
    more: 'M6 12h.01M12 12h.01M18 12h.01',
    close: 'M6 6l12 12M18 6L6 18',
    trash: 'M5 7h14M10 7V4h4v3M7 7l1 13h8l1-13',
    edit: 'M5 19l1-4L16 5l3 3L9 18z',
    star: 'M12 4l2.500 5.200 5.500.8-4 4 1 5.600-5-2.700-5 2.700 1-5.600-4-4 5.500-.8z',
    archive: 'M4 5h16v4H4zM6 9v10h12V9M10 13h4',
    list: 'M9 6h11M9 12h11M9 18h11M4.500 6h.01M4.500 12h.01M4.500 18h.01',
    board: 'M5 5h4v14H5zM15 5h4v9h-4z',
    sort: 'M8 5v14l-3-3M16 19V5l3 3',
    copy: 'M9 9h10v10H9zM15 9V5H5v10h4',
    sidebar: 'M4 5h16v14H4zM10 5v14',
    sun: 'M12 8a4 4 0 1 0 0 8 4 4 0 0 0 0-8ZM12 3v1.500M12 19.500V21M3 12h1.500M19.500 12H21M5.600 5.600l1.100 1.100M17.300 17.300l1.100 1.100M5.600 18.400l1.100-1.100M17.300 6.700l1.100-1.100',
    menu: 'M4 7h16M4 12h16M4 17h16',
    settings: 'M4 8h9M17 8h3M4 16h3M11 16h9M15 6v4M9 14v4',
    logout: 'M10 4H5v16h5M14 8l4 4-4 4M18 12H9',
    left: 'M14 6l-6 6 6 6',
    right: 'M10 6l6 6-6 6',
    down: 'M6 10l6 6 6-6',
    link: 'M10 14a4 4 0 0 0 5.700 0l3-3A4 4 0 0 0 13 5.300l-1 1M14 10a4 4 0 0 0-5.700 0l-3 3a4 4 0 0 0 5.700 5.700l1-1',
    help: 'M12 4a8 8 0 1 0 0 16 8 8 0 0 0 0-16ZM9.500 10a2.500 2.500 0 1 1 3.500 2.300c-.7.300-1 .7-1 1.400M12 16.500h.01',
    shield: 'M12 4l7 2.500V12c0 4-3 6.500-7 8-4-1.500-7-4-7-8V6.500z',
  }
  export type IconName = keyof typeof paths
</script>

<script lang="ts">
  let { name, size = 18, fill = false }: { name: IconName; size?: number; fill?: boolean } = $props()
</script>

<svg width={size} height={size} viewBox="0 0 24 24" fill={fill ? 'currentColor' : 'none'} stroke="currentColor"
  stroke-width={name === 'more' ? 3 : 1.8} stroke-linecap="round" stroke-linejoin="round" aria-hidden="true">
  <path d={paths[name]} />
</svg>
