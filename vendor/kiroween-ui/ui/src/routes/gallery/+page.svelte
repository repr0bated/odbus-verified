<script lang="ts">
  // Gallery of per-identity pending-review composites (sealed catalog unchanged).
  import { onMount } from 'svelte';
  import { pendingComposites } from '../../lib/catalog/pending-store';
  import { seedStubPending, stubPendingComposite } from '../../lib/demo/stub-canvas';
  import { compositeExpansions } from '../../lib/catalog/generated/composites';
  import Canvas from '../../lib/canvas/Canvas.svelte';
  import type { Spec } from '@json-render/svelte';
  import { stubSealedComponents } from '../../lib/demo/stub-canvas';

  onMount(() => {
    seedStubPending();
  });

  const sealedComposites = Object.keys(compositeExpansions).sort();
  const components = stubSealedComponents();

  function previewFor(name: string): Spec {
    return {
      root: 'root',
      elements: {
        root: {
          type: name,
          props:
            name === 'metricStrip'
              ? { a: 'A', b: 'B', c: 'C' }
              : name === 'dashboardPanel'
                ? { title: name, subtitle: 'pending catalog', tone: 'neutral' }
                : name === 'dashboardMetric'
                  ? { label: name, value: '1', detail: 'preview', tone: 'info' }
                  : name === 'stat'
                    ? { label: name, value: '1' }
                    : name === 'heading' || name === 'pageHeader' || name === 'notebookHeader'
                      ? { title: name, text: name, subtitle: 'preview', level: 'h2' }
                      : name === 'text' || name === 'badge'
                        ? { text: name, variant: 'body' }
                        : name === 'dashboardTable'
                          ? { columns: ['k'], rows: [['v']], caption: name }
                          : name === 'dashboardStatus'
                            ? { label: name, status: 'ok', tone: 'info' }
                            : name === 'dashboardProgress'
                              ? { label: name, value: 40, max: 100 }
                              : name === 'container' || name === 'row'
                                ? { className: null }
                                : { title: name },
          children: []
        }
      }
    };
  }
</script>

<main class="gallery">
  <p class="banner display">Pending catalog gallery</p>
  <p class="lede">
    Per-identity entries flagged <strong>pending-review</strong>. Sealed catalog stays sealed; the
    browser expands composites to pop-art primitives.
  </p>

  <section aria-label="Pending review">
    <h2 class="display">Pending-review</h2>
    {#each $pendingComposites as entry (entry.name)}
      <article class="card">
        <header>
          <h3>{entry.name}</h3>
          <span class="flag">{entry.review_flag}</span>
        </header>
        <p>{entry.description}</p>
        <Canvas
          spec={previewFor(entry.name)}
          {components}
          pending={[entry]}
          label={entry.name}
          compact
        />
      </article>
    {:else}
      <p>No pending entries yet. Stub seeds <code>{stubPendingComposite.name}</code>.</p>
    {/each}
  </section>

  <section aria-label="Sealed composites">
    <h2 class="display">Sealed composite library</h2>
    <ul class="names">
      {#each sealedComposites as name (name)}
        <li><code>{name}</code></li>
      {/each}
    </ul>
  </section>

  <p class="nav"><a href="/demo">← Generated view demo</a></p>
</main>

<style>
  .gallery {
    min-height: 100vh;
    padding: 1.5rem;
    max-width: 64rem;
    margin: 0 auto;
    background: linear-gradient(165deg, #fff8e7, #dff5ff 50%, #ffe9f2);
  }
  .banner {
    background: #0055ff;
    color: #fff8e7;
    padding: 0.35rem 0.7rem;
    display: inline-block;
    font-family: Bangers, Impact, sans-serif;
    font-size: 1.4rem;
  }
  .lede {
    margin: 0.75rem 0 1.5rem;
    max-width: 42rem;
  }
  .card {
    border: 3px solid #111;
    padding: 1rem;
    margin: 1rem 0;
    background: #fff;
    box-shadow: 6px 6px 0 #111;
  }
  .card header {
    display: flex;
    gap: 0.75rem;
    align-items: baseline;
  }
  .flag {
    background: #ffcc00;
    color: #111;
    font-weight: 800;
    padding: 0.1rem 0.45rem;
    border: 2px solid #111;
    text-transform: uppercase;
    font-size: 0.75rem;
  }
  .names {
    columns: 2;
    gap: 1.5rem;
  }
  .nav a {
    color: #0055ff;
    font-weight: 700;
  }
  h2.display {
    font-family: Bangers, Impact, sans-serif;
    letter-spacing: 0.03em;
  }
</style>
