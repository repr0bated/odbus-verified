<script lang="ts">
  // Local stub: generator-mode canvas without a live door/responder.
  import { onMount } from 'svelte';
  import Canvas from '../../lib/canvas/Canvas.svelte';
  import {
    seedStubPending,
    stubGeneratedSpec,
    stubPendingComposite,
    stubSealedComponents
  } from '../../lib/demo/stub-canvas';

  const components = stubSealedComponents();
  const spec = stubGeneratedSpec;
  const pending = [stubPendingComposite];

  onMount(() => {
    seedStubPending();
  });
</script>

<main class="demo">
  <p class="banner display">Stub ui_render turn — pop-art generator view</p>
  <p class="lede">
    response_mode=application · unified catalog · pending-review composite
    <code>metricStrip</code>
  </p>
  <Canvas {spec} {components} {pending} label="Generated view" />
  <p class="nav"><a href="/gallery">Pending catalog gallery →</a></p>
</main>

<style>
  .demo {
    min-height: 100vh;
    padding: 1.5rem;
    max-width: 64rem;
    margin: 0 auto;
    background:
      radial-gradient(circle at 20% 20%, color-mix(in srgb, var(--ink, #111) 8%, transparent) 0 2px, transparent 3px)
        0 0 / 12px 12px,
      linear-gradient(160deg, #fff8e7, #e8f1ff 55%, #ffe4f1);
  }
  .banner {
    background: var(--ink, #111);
    color: var(--paper, #fff8e7);
    padding: 0.35rem 0.7rem;
    display: inline-block;
    font-family: Bangers, Impact, sans-serif;
    letter-spacing: 0.04em;
    font-size: 1.4rem;
  }
  .lede {
    margin: 0.75rem 0 1.25rem;
    max-width: 40rem;
  }
  .nav {
    margin-top: 2rem;
  }
  .nav a {
    color: #0055ff;
    font-weight: 700;
  }
</style>
