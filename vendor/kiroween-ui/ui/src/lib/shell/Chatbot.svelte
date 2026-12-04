<script lang="ts">
  // The chatbot surface. There is no canvas: what the chatbot renders fills the window as the
  // chatbot's own background. The conversation is the shared collapsible chat box (in the Frame);
  // an element the chatbot keys by the nav slot id goes in the Frame's nav row instead.
  import ChatbotRender from './ChatbotRender.svelte';
  import { builtInSkeleton, splitSpec, type Skeleton, type Slot } from './skeleton';
  import { chatbotState, chatbotView, sealedSurfaces, session } from '../app/connect';

  let skeleton = $state<Skeleton>(builtInSkeleton);
  $effect(() => {
    const s = $session;
    if (s) void sealedSurfaces(s).then((r) => (skeleton = r.skeleton));
  });
  type Row = Extract<Slot, { kind: 'row' }>;
  const nav = $derived(skeleton.slots.find((s): s is Row => s.kind === 'row'));
  const view = $derived(splitSpec($chatbotView, nav ? [nav.id] : []).chatbot);
  const components = $derived($session?.components ?? []);
</script>

<section class="chatbot" aria-label="Chatbot">
  <ChatbotRender spec={view} {components} feeds={$chatbotState} label="What the chatbot rendered" />
</section>

<style>
  /* Ben-Day dots on BIG WAVE paper: the chatbot's own ground. Scrolls under the chat box. */
  .chatbot {
    position: absolute;
    inset: 0;
    overflow: auto;
    padding: 1.25rem 1.25rem 4rem;
    background-color: var(--paper);
    background-image: radial-gradient(rgba(0, 85, 255, 0.18) 1.75px, transparent 1.75px);
    background-size: 12px 12px;
  }
</style>
