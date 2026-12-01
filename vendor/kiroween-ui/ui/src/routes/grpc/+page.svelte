<script lang="ts">
  // The sealed /grpc surface ("gRPC Diagnostics", schema plugin-service): read-only. Lists the
  // plugins and methods this identity's catalog view exposes (`fuse.get_catalog`) and whether each
  // is currently granted. Nothing here calls a listed method.
  import { connect } from '../../lib/app/connect';
  import type { CatalogOperation, Receipt } from '../../lib/door/types';
  import type { Session } from '../../lib/app/session';
  import { onMount } from 'svelte';

  type Plugin = { plugin_id: string; schema_hash?: string; state?: string; operations: CatalogOperation[] };
  type View = { view_id: string; source_catalog_hash?: string; plugins: Plugin[] };

  let views = $state<View[]>([]);
  let error = $state('');
  let loading = $state(true);
  let filter = $state('');

  function unwrap(r: Receipt): Record<string, unknown> {
    const x = (r.result ?? {}) as Record<string, unknown>;
    return (x.result as Record<string, unknown>) ?? x;
  }

  onMount(() => {
    void connect().then(
      async (s: Session) => {
        try {
          const r = await s.call('fuse', 'get_catalog', {});
          if (r.success === false) throw new Error(String(unwrap(r).error ?? r.outcome ?? 'refused'));
          const out = unwrap(r);
          views = Array.isArray(out.views) ? (out.views as View[]) : [];
        } catch (e) {
          error = e instanceof Error ? e.message : String(e);
        } finally {
          loading = false;
        }
      },
      () => {
        loading = false;
        error = 'Not connected.';
      }
    );
  });

  const shown = $derived(
    views.map((v) => ({
      ...v,
      plugins: v.plugins.filter(
        (p) => !filter || p.plugin_id.includes(filter) || p.operations.some((o) => o.method.includes(filter))
      )
    }))
  );
</script>

<div class="page">
    <header>
      <h2 class="display">gRPC Diagnostics</h2>
      <input type="search" bind:value={filter} placeholder="Filter plugins or methods" aria-label="Filter" />
    </header>
    {#if loading}
      <p class="display">Loading the catalog…</p>
    {:else if error}
      <p class="err" role="alert">{error}</p>
    {:else}
      {#each shown as v (v.view_id)}
        <section>
          <h3>View {v.view_id} <small>{v.plugins.length} plugins</small></h3>
          {#each v.plugins as p (p.plugin_id)}
            <details>
              <summary><strong>{p.plugin_id}</strong> <small>{p.operations.length} methods{p.state ? ` · ${p.state}` : ''}</small></summary>
              <ul>
                {#each p.operations as o (o.method)}
                  <li class:granted={o.currently_granted}>
                    <code>{o.method}</code>
                    <span>{o.currently_granted ? 'granted' : 'not granted'}</span>
                  </li>
                {/each}
              </ul>
            </details>
          {/each}
        </section>
      {/each}
    {/if}
</div>

<style>
  .page { height: 100%; overflow: auto; padding: 1rem 1.25rem 2rem; }
  header { display: flex; gap: 1rem; align-items: center; flex-wrap: wrap; }
  h2 { margin: 0; }
  input { border: 3px solid var(--ink); font: inherit; padding: 0.3rem 0.6rem; min-width: 16rem; }
  section { margin-top: 1rem; }
  details { border: 3px solid var(--ink); background: var(--paper); margin: 0.4rem 0; box-shadow: 3px 3px 0 var(--ink); }
  summary { cursor: pointer; padding: 0.4rem 0.6rem; }
  ul { list-style: none; margin: 0; padding: 0 0.6rem 0.5rem; }
  li { display: flex; justify-content: space-between; gap: 1rem; padding: 0.15rem 0; border-top: 1px dashed var(--ink); }
  li span { font-weight: 700; color: var(--pop-red); }
  li.granted span { color: var(--ink); }
  .err { color: var(--pop-red); font-weight: 700; }
</style>
