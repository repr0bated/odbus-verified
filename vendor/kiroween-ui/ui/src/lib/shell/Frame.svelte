<script lang="ts">
  // The frame every surface shares, laid out by the sealed Shell skeleton. It lives in the root
  // layout, so it persists across /chat, /models and /grpc. Shared by all of them:
  // - the top bar: links to the sealed ui_surfaces, and the model and chat-mode picker (the
  //   /models surface) as a pull-down drawer;
  // - the collapsible chat box in the bottom-right corner (minimize, normal, full screen);
  // - the nav row at the bottom, showing only what the chatbot renders there.
  // There is no canvas: what the chatbot renders is the chatbot surface's own background. The UI
  // only sets the chat mode and the model for the backend; everything else is the backend's.
  import type { Snippet } from 'svelte';
  import { page } from '$app/state';
  import TopBar from './TopBar.svelte';
  import ModelModePicker from './ModelModePicker.svelte';
  import ChatDock, { type DockSize } from './ChatDock.svelte';
  import ChatPanel from '../app/ChatPanel.svelte';
  import ChatbotRender from './ChatbotRender.svelte';
  import { builtInSkeleton, builtInSurfaces, pageSurfaces, splitSpec, type Skeleton, type Slot, type Surface } from './skeleton';
  import { chatbotState, chatbotView, sealedSurfaces, session } from '../app/connect';
  import { foldState } from '../chat/state-stream';

  let { children }: { children: Snippet } = $props();

  let skeleton = $state<Skeleton>(builtInSkeleton);
  let surfaces = $state<Surface[]>(builtInSurfaces);
  $effect(() => {
    const s = $session;
    if (!s) return;
    void sealedSurfaces(s).then((r) => {
      skeleton = r.skeleton;
      surfaces = r.surfaces;
    });
  });

  const current = $derived(page.url.pathname === '/' ? '/chat' : page.url.pathname.replace(/\/$/, ''));
  type Drawer = Extract<Slot, { kind: 'drawer' }>;
  type Row = Extract<Slot, { kind: 'row' }>;
  const drawer = $derived(skeleton.slots.find((s): s is Drawer => s.kind === 'drawer'));
  const nav = $derived(skeleton.slots.find((s): s is Row => s.kind === 'row'));
  // The picker drawer is the /models surface; on /models itself the page already is the picker.
  const showPicker = $derived(!!drawer && current !== drawer.surface);
  const navSpec = $derived(nav ? (splitSpec($chatbotView, [nav.id]).slots[nav.id] ?? null) : null);
  const components = $derived($session?.components ?? []);

  let open = $state(false);
  let size = $state<DockSize>('normal');
  let topHeight = $state(0);
  let navHeight = $state(0);
  let seeded = false;
  $effect(() => {
    if (seeded || !drawer) return;
    seeded = true;
    open = drawer.open;
  });
</script>

{#snippet pickerView()}<ModelModePicker session={$session} />{/snippet}
<div class="frame" style:--frame-top="{topHeight}px" style:--nav-h="{navSpec ? navHeight : 0}px">
  <div bind:clientHeight={topHeight}>
    <TopBar bind:open surfaces={pageSurfaces(surfaces)} {current} children={showPicker ? pickerView : undefined} />
  </div>
  <div class="body">{@render children()}</div>
  <ChatDock bind:size title="Chat" top="var(--frame-top)" bottom="var(--nav-h)">
    {#if $session}
      <ChatPanel session={$session} onview={(s) => chatbotView.set(s)} onstate={(c) => chatbotState.update((t) => foldState(t, c))} />
    {:else}
      <p class="placeholder display">Connecting…</p>
    {/if}
  </ChatDock>
  {#if navSpec}
    <nav class="nav-row" aria-label="Navigation" bind:clientHeight={navHeight}>
      <ChatbotRender spec={navSpec} {components} label="Navigation" />
    </nav>
  {/if}
</div>

<style>
  .frame {
    height: 100vh;
    display: flex;
    flex-direction: column;
    background: var(--paper);
  }
  .body {
    flex: 1;
    min-height: 0;
    position: relative;
    padding-bottom: var(--nav-h);
  }
  .nav-row {
    position: fixed;
    left: 0;
    right: 0;
    bottom: 0;
    z-index: 4;
    background: var(--ink);
    border-top: var(--outline);
    padding: 0.45rem 0.5rem;
    max-height: 30vh;
    overflow: auto;
  }
  .nav-row :global(button) {
    border: 3px solid var(--ink);
    box-shadow: 0 3px 0 var(--paper);
  }
  .placeholder {
    margin: 1rem;
    font-weight: 700;
  }
</style>
