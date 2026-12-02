import { describe, expect, it, vi } from 'vitest';
import { Session, isRetryable } from './session';
import type { Door, Receipt } from '../door/types';
import type { Frame } from '../state/reducer';

function fakeDoor(turnCommittedAfter: number) {
  let reads = 0;
  const calls: string[] = [];
  const door: Door = {
    async callMethod(plugin, method): Promise<Receipt> {
      calls.push(`${plugin}.${method}`);
      if (method === 'list_components') return { result: { components: [{ name: 'Text', props_schema: {} }] } };
      if (method === 'get_turn_response') return { result: { turn: ++reads > turnCommittedAfter ? { content: { kind: 'user_response', message: 'ok' } } : null } };
      return { outcome: 'completed' };
    }
  };
  return { door, calls };
}

const frame = (plugin: string, gen: bigint, catalog = 'c1'): Frame => ({
  plugin_id: plugin, object_path: `/p/${plugin}`, kind: 'update', value: { n: Number(gen) }, catalog_hash: catalog, state_generation: gen
});

describe('session', () => {
  it('loads sealed components without fuse.get_catalog, then applies the feed', async () => {
    const { door, calls } = fakeDoor(0);
    const s = new Session(door, async function* () {
      yield frame('incus', 1n);
      yield frame('incus', 2n);
    });
    const ac = new AbortController();
    const done = s.run(ac.signal);
    await new Promise((r) => setTimeout(r, 10));
    ac.abort();
    await done;
    expect(calls).not.toContain('fuse.get_catalog');
    expect(s.catalogHash).toBe('c1');
    expect(s.components.map((c) => c.name)).toEqual(['Text']);
    expect(s.feeds.plugins.get('incus')?.paths.get('/p/incus')?.generation).toBe(2n);
  });

  it('reloads components and hydrates again when a frame reports a new catalog hash', async () => {
    const { door, calls } = fakeDoor(0);
    let runs = 0;
    const s = new Session(door, async function* () {
      if (++runs > 1) return; // second hydration: the server ends the stream cleanly
      yield frame('incus', 1n, 'c1');
      yield frame('incus', 2n, 'c2');
    });
    await s.run();
    expect(runs).toBe(2);
    expect(calls.filter((c) => c === 'json_render.list_components').length).toBe(2);
    expect(s.status).toBe('stopped');
  });

  it('waits through sealed private reads without a public feed frame', async () => {
    const { door, calls } = fakeDoor(1);
    const s = new Session(door, async function* () {});
    vi.useFakeTimers();
    try {
      const reply = s.waitForCommit('rt-1');
      await vi.advanceTimersByTimeAsync(6_000);
      await reply;
      expect(calls).toEqual(['chat_response.get_turn_response', 'chat_response.get_turn_response']);
    } finally {
      vi.useRealTimers();
    }
  });

  it('retries only transport unavailability or an expired proof', () => {
    expect(isRetryable({ code: 'UNAVAILABLE' })).toBe(true);
    expect(isRetryable({ code: 'PERMISSION_DENIED' })).toBe(false);
    expect(isRetryable(new Error('proof expired'))).toBe(true);
  });

  it('submits only the selected values to the exchange point', async () => {
    const { door, calls } = fakeDoor(0);
    const selections: unknown[] = [];
    const s = new Session(door, async function* () {}, async (selection) => {
      selections.push(selection);
      return { success: true };
    });
    await s.selectContext('accountability');
    await s.setSelection('p', 'm');
    expect(selections).toEqual([{ mode: 'accountability' }, { provider_id: 'p', model_id: 'm' }]);
    expect(calls).toEqual([]);
  });

  it('reads offered modes from the exchange-point schema without probing resolve_context', async () => {
    const { door, calls } = fakeDoor(0);
    const s = new Session(door, async function* () {}, async () => ({ success: true }), async () => ({
      success: true,
      modes: {
        allowed: ['control_plane', 'ui_render'],
        default: 'control_plane',
        current: { mode: 'ui_render' },
        registry: [
          { id: 'control_plane', label: 'Admin', authority_scope: 'container', recording_plugin: 'ctl_plane_chatbot', combines_personal: true },
          { id: 'ui_render', label: 'Render a view', authority_scope: 'identity', recording_plugin: null, combines_personal: false }
        ]
      }
    }));
    const schema = await s.readExchange();
    expect(schema.modes?.allowed).toEqual(['control_plane', 'ui_render']);
    expect(schema.modes?.registry?.[0].label).toBe('Admin');
    expect(calls).toEqual([]);
  });
});

describe('picker through the mount', () => {
  const purpose = JSON.stringify({
    picker: 1,
    properties: [
      { name: 'mode', read: 'project.get_context#/mode', allowed: 'project.get_context#/allowed_modes', set: 'project.select_context' },
      { name: 'project', read: 'project.get_context#/project_id', set: 'project.select_context' },
      { name: 'provider', read: 'chat_router.GetState#/state/selected_provider', set: 'chat_router.SetSelection' },
      { name: 'model', read: 'chat_router.GetState#/state/selected_model', set: 'chat_router.SetSelection' }
    ]
  });
  function mountDoor() {
    const calls: Array<[string, unknown]> = [];
    const door: Door = {
      async callMethod(plugin, method, args): Promise<Receipt> {
        calls.push([`${plugin}.${method}`, args]);
        if (method === 'ListUiSurfaces') return { success: true, result: { ui_surfaces: [{ path: '/models', name: 'Models', schema: 'chat_router.providers', purpose }] } };
        if (method === 'get_context') return { success: true, result: { mode: 'ui_render', project_id: null, allowed_modes: ['control_plane', 'ui_render'] } };
        if (method === 'GetState') return { success: true, result: { state: { selected_provider: 'opencode', selected_model: 'big-pickle' } } };
        return { success: true, outcome: 'completed', result: { mode: 'control_plane' } };
      }
    };
    return { door, calls };
  }
  it('reads modes and the current selection from the sealed Models properties, one call per method', async () => {
    const { door, calls } = mountDoor();
    const s = new Session(door, async function* () {});
    const schema = await s.readExchange();
    expect(schema.modes?.allowed).toEqual(['control_plane', 'ui_render']);
    expect(schema.modes?.current).toEqual({ mode: 'ui_render', project_id: undefined });
    expect(schema.selection).toEqual({ provider: 'opencode', model: 'big-pickle' });
    expect(calls.map(([c]) => c)).toEqual(['chat_router.ListUiSurfaces', 'project.get_context', 'chat_router.GetState']);
  });
  it('sets mode and model with the declared setters', async () => {
    const { door, calls } = mountDoor();
    const s = new Session(door, async function* () {});
    await s.selectContext('project', 'p1');
    await s.setSelection('prov', 'mod');
    expect(calls.filter(([c]) => c !== 'chat_router.ListUiSurfaces')).toEqual([
      ['project.select_context', { mode: 'project', project_id: 'p1' }],
      ['chat_router.SetSelection', { provider_id: 'prov', model_id: 'mod' }]
    ]);
  });
  it('lists every model of a provider by following the after cursor, sending no float limit', async () => {
    const calls: Array<[string, unknown]> = [];
    const page1 = [{ model_id: 'a' }, { model_id: 'b' }];
    const page2 = [{ model_id: 'c' }];
    const purposeWithModels = JSON.stringify({
      picker: 1,
      properties: [{ name: 'model', read: 'chat_router.GetState#/state/selected_model', allowed: 'model_registry.list_models#/models', set: 'chat_router.SetSelection' }]
    });
    const door: Door = {
      async callMethod(plugin, method, args): Promise<Receipt> {
        calls.push([`${plugin}.${method}`, args]);
        if (method === 'ListUiSurfaces') return { success: true, result: { ui_surfaces: [{ path: '/models', name: 'Models', schema: 'chat_router.providers', purpose: purposeWithModels }] } };
        const after = (args as { after?: { model_id: string } }).after;
        return { success: true, result: after ? { models: page2, more: false } : { models: page1, more: true } };
      }
    };
    const s = new Session(door, async function* () {});
    expect(await s.listAllowedModels('openrouter')).toEqual([...page1, ...page2]);
    expect(calls.filter(([c]) => c === 'model_registry.list_models').map(([, a]) => a)).toEqual([
      { provider_id: 'openrouter' },
      { provider_id: 'openrouter', after: { provider_id: 'openrouter', model_id: 'b' } }
    ]);
  });
  it('fails plainly when the Models surface declares no picker', async () => {
    const door: Door = { async callMethod() { return { success: true, result: { ui_surfaces: [] } }; } };
    await expect(new Session(door, async function* () {}).readExchange()).rejects.toThrow('declares no picker');
  });
});
