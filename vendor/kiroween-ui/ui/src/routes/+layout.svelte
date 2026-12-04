<script lang="ts">
  // One connection and one Frame for every surface: the top bar with the pull-down model picker,
  // the collapsible chat box and the nav row persist while the page underneath changes.
  import '../lib/comic/comic.css';
  import { onMount } from 'svelte';
  import { page } from '$app/state';
  import Frame from '../lib/shell/Frame.svelte';
  import { connect } from '../lib/app/connect';
  let { children } = $props();
  // The design pages (demo, gallery, preview) keep their own layout.
  const framed = $derived(!/^\/(demo|gallery|preview)(\/|$)/.test(page.url.pathname));
  onMount(() => {
    if (framed) void connect().catch(() => {});
  });
</script>

{#if framed}
  <Frame>{@render children()}</Frame>
{:else}
  {@render children()}
{/if}
