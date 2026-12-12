import { describe, expect, it, vi } from 'vitest';
import { Session, ZEROCLAW, isRetryable } from './session';
import type { Door, Receipt } from '../door/types';
import type { Frame } from '../state/reducer';

function fakeDoor() {
  const calls: string[] = [];
  const door: Door = {
    async callMethod(plugin, method): Promise<Receipt> {
      calls.push(`${plugin}.${method}`);
      if (method === 'list_components') return { result: { components: [{ name: 'Text', props_schema: {} }] } };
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
    const { door, calls } = fakeDoor();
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
    const { door, calls } = fakeDoor();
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

  it('retries only transport unavailability or an expired proof', () => {
    expect(isRetryable({ code: 'UNAVAILABLE' })).toBe(true);
    expect(isRetryable({ code: 'PERMISSION_DENIED' })).toBe(false);
    expect(isRetryable(new Error('proof expired'))).toBe(true);
  });

});

describe('picker through the mount', () => {
  // `zeroclaw config list` output, as the pinned CLI prints it.
  const providersOut = [
    'Legend: \u{1f489} env-overridden  \u{1f512} secret',
    '',
    'Providers:',
    '  providers.models.opencode.go_dashboard.model  = glm-5.3-flash        (String)',
    '  providers.models.opencode.go_dashboard.api-key = ****                (String) \u{1f512}',
    '  providers.models.openrouter.default.model     = <unset>              (String)'
  ].join('\n');
  const agentsOut = [
    'Agents:',
    '  agents.dashboard.model_provider               = opencode.go_dashboard (String)',
    '\u{1f489} agents.subsidiary_25b5.model_provider     = <unset>              (String)'
  ].join('\n');
  function mountDoor() {
    const calls: Array<[string, unknown]> = [];
    const door: Door = {
      async callMethod(plugin, method, args): Promise<Receipt> {
        calls.push([`${plugin}.${method}`, args]);
        if (method === 'get_context') return { success: true, result: { mode: 'ui_render', project_id: null, allowed_modes: ['control_plane', 'ui_render'] } };
        if (method === 'config.list') {
          const filter = (args as { '--filter': string[] })['--filter'][0];
          return { success: true, result: { stdout: filter === ZEROCLAW.providers ? providersOut : agentsOut, stderr: '', exit: 0 } };
        }
        if (method === 'config.set') return { success: true, result: { stdout: '', stderr: '', exit: 0 } };
        return { success: true, outcome: 'completed', result: { mode: 'control_plane' } };
      }
    };
    return { door, calls };
  }
  it('reads modes and the current project from the project plugin', async () => {
    const { door, calls } = mountDoor();
    const s = new Session(door, async function* () {});
    expect(await s.readContext()).toEqual({ allowed: ['control_plane', 'ui_render'], mode: 'ui_render', project_id: undefined });
    expect(calls.map(([c]) => c)).toEqual(['project.get_context']);
  });
  it('lists ZeroClaw profiles that name a model and the subsidiary agents', async () => {
    const { door, calls } = mountDoor();
    const s = new Session(door, async function* () {});
    expect(await s.listProfiles()).toEqual([{ reference: 'opencode.go_dashboard', model: 'glm-5.3-flash' }]);
    expect(await s.listAgents()).toEqual([{ alias: 'subsidiary_25b5', reference: undefined }]);
    expect(calls).toEqual([
      ['threetched.config.list', { '--filter': ['providers.models.'] }],
      ['threetched.config.list', { '--filter': ['agents.'] }]
    ]);
  });
  it('binds the agent to a profile with one config set, through the mount and not /exchange/v1', async () => {
    const { door, calls } = mountDoor();
    const fetchSpy = vi.spyOn(globalThis, 'fetch');
    try {
      const s = new Session(door, async function* () {});
      await s.selectContext('accountability');
      await s.bindAgent('subsidiary_25b5', { reference: 'opencode.go_dashboard', model: 'glm-5.3-flash' });
      expect(s.model).toBe('glm-5.3-flash');
      expect(calls).toEqual([
        ['project.select_context', { mode: 'accountability' }],
        ['threetched.config.set', { '--no-interactive': true, arguments: ['agents.subsidiary_25b5.model_provider', 'opencode.go_dashboard'] }]
      ]);
      expect(fetchSpy).not.toHaveBeenCalled();
    } finally {
      fetchSpy.mockRestore();
    }
  });
  it('fails with ZeroClaw\'s own error when a command exits non-zero', async () => {
    const door: Door = { async callMethod() { return { success: true, result: { stdout: '', stderr: 'unknown property', exit: 1 } }; } };
    await expect(new Session(door, async function* () {}).listProfiles()).rejects.toThrow('unknown property');
  });
});
