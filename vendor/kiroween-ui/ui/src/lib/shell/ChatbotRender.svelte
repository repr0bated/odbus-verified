<script lang="ts">
  // What the chatbot renders: sealed + pending-review composites expanded to pop-art primitives,
  // styled by the comic registry. There is no canvas; this is drawn as the chatbot's own background
  // (and, keyed by slot id, in the nav row).
  import { defineRegistry, JsonUIProvider, Renderer, type Spec } from '@json-render/svelte';
  import { catalogFromSealed, type SealedComponent } from '../catalog/sealed-catalog';
  import { withComicComponents } from '../catalog/comic-components';
  import { popartCatalogComponents } from '../catalog/generated/popart-catalog';
  import { expandComposites } from '../catalog/expand-composites';
  import { pendingComposites, pendingAsSealed } from '../catalog/pending-store';
  import { comicComponents } from '../canvas/registry';
  import { handlersFor, type SealedAction } from '../canvas/actions';

  let {
    spec = null,
    components = [],
    actions = [],
    feeds = {},
    label = 'Chatbot view'
  }: {
    spec?: Spec | null;
    components?: SealedComponent[];
    actions?: SealedAction[];
    feeds?: Record<string, unknown>;
    label?: string;
  } = $props();

  const sealed = $derived(components.length ? components : (popartCatalogComponents as SealedComponent[]));
  const all = $derived(
    withComicComponents([...sealed, ...$pendingAsSealed.filter((p) => !sealed.some((s) => s.name === p.name))])
  );
  const renderedSpec = $derived(expandComposites(spec, $pendingComposites));
  const registry = $derived(
    all.length
      ? defineRegistry(catalogFromSealed(all), {
          components: comicComponents as never,
          actions: handlersFor(actions) as never
        }).registry
      : null
  );
</script>

<div class="rendered" role="region" aria-live="polite" aria-label={label}>
  {#if renderedSpec && registry}
    <JsonUIProvider initialState={{ plugins: feeds }}>
      <Renderer spec={renderedSpec} {registry} />
    </JsonUIProvider>
  {/if}
</div>

<style>
  .rendered {
    min-height: 0;
  }
</style>
