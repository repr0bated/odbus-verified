<script lang="ts">
  // The page: a top bar with the model and chat-mode picker as a pull-down drawer, the canvas, and
  // the AI SDK chat beside it.
  import Canvas from '../canvas/Canvas.svelte';
  import ChatPanel from '../app/ChatPanel.svelte';
  import TopBar from './TopBar.svelte';
  import ModelModePicker from './ModelModePicker.svelte';
  import type { Session } from '../app/session';
  import { toStateTree } from '../state/reducer';
  import type { Spec } from '@json-render/svelte';
  let { session = null }: { session?: Session | null } = $props();
  let spec = $state<Spec | null>(null);
  let feeds = $state<Record<string, unknown>>({});
  $effect(() => {
    const s = session;
    if (!s) return;
    feeds = toStateTree(s.feeds);
    return s.onFeeds((state) => (feeds = toStateTree(state)));
  });
  const components = $derived(session?.components ?? []);
  let pickerOpen = $state(false);
</script>
{#snippet pickerView()}<ModelModePicker {session} />{/snippet}
<div class="page">
  <TopBar bind:open={pickerOpen} children={pickerView} />
  <div class="body">
    <main class="canvas" aria-label="Canvas">
      <Canvas {spec} {components} {feeds} />
    </main>
    <section class="chat" aria-label="Chat">
      {#if session}
        <ChatPanel {session} onview={(s) => (spec = s)} />
      {:else}
        <p class="placeholder">Not connected yet.</p>
      {/if}
    </section>
  </div>
</div>
<style>
  .page { min-height: 100vh; display: flex; flex-direction: column; background: var(--paper); }
  .body { flex: 1; min-height: 0; display: grid; grid-template-columns: 1fr min(28rem, 40vw); }
  .canvas { padding: 1.25rem; overflow: auto; }
  .chat { border-left: var(--outline); min-height: 0; height: calc(100vh - 4rem); position: sticky; top: 4rem; }
  .placeholder { margin: 1rem; font-weight: 700; }
</style>
