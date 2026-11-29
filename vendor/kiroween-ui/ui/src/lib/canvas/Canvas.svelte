<script lang="ts">
  // The chatbot renders views here: sealed + pending-review composites expanded
  // to pop-art primitives, styled by the comic registry.
  import { defineRegistry, JsonUIProvider, Renderer, type Spec } from '@json-render/svelte';
  import { catalogFromSealed, type SealedComponent } from '../catalog/sealed-catalog';
  import { withComicComponents } from '../catalog/comic-components';
  import { popartCatalogComponents } from '../catalog/generated/popart-catalog';
  import { expandComposites, type PendingComposite } from '../catalog/expand-composites';
  import { pendingComposites, pendingAsSealed } from '../catalog/pending-store';
  import { comicComponents } from './registry';
  import { handlersFor, type SealedAction } from './actions';

  let {
    spec = null,
    components = [],
    actions = [],
    feeds = {},
    label = 'Canvas',
    compact = false,
    pending = [] as PendingComposite[]
  }: {
    spec?: Spec | null;
    components?: SealedComponent[];
    actions?: SealedAction[];
    feeds?: Record<string, unknown>;
    label?: string;
    compact?: boolean;
    pending?: PendingComposite[];
  } = $props();

  const allPending = $derived([...(pending ?? []), ...$pendingComposites]);
  const sealedFallback = $derived(
    components.length ? components : (popartCatalogComponents as SealedComponent[])
  );
  const all = $derived(
    withComicComponents([
      ...sealedFallback,
      ...$pendingAsSealed.filter((p) => !sealedFallback.some((s) => s.name === p.name))
    ])
  );
  const renderedSpec = $derived(expandComposites(spec, allPending));
  const sealedNames = $derived(new Set(all.map((c) => c.name)));
  // Primitives from the registry; composites expand away before render.
  const implemented = $derived(
    Object.fromEntries(Object.entries(comicComponents).filter(([n]) => sealedNames.has(n) || true))
  );
  const registry = $derived(
    all.length
      ? defineRegistry(catalogFromSealed(all), {
          components: implemented as never,
          actions: handlersFor(actions) as never
        }).registry
      : null
  );
</script>

<div class="canvas-area" class:compact role="region" aria-live="polite" aria-label={label}>
  {#if renderedSpec && registry}
    <JsonUIProvider initialState={{ plugins: feeds }}>
      <Renderer spec={renderedSpec} {registry} />
    </JsonUIProvider>
  {/if}
</div>

<style>
  .canvas-area {
    min-height: 60vh;
    padding: 1rem;
  }
  .compact {
    min-height: 0;
    padding: 0;
  }
</style>
