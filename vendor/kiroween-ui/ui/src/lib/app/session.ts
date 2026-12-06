import { FeedReducer, type FeedState, type Frame } from '../state/reducer';
import type { SealedComponent } from '../catalog/sealed-catalog';
import type { Door, Receipt } from '../door/types';

/**
 * One browser session against the door (design §3, §4, §5). No polling, no timers:
 * - sealed components from `json_render.list_components`, reloaded when a frame reports a new
 *   catalog_hash; schema arrives in the Subscribe stream, so nothing waits for `fuse.get_catalog`;
 * - state from the Subscribe stream into one reducer; data_loss, disconnect or a catalog
 *   change resets it and hydrates again.
 */

export type Subscribe = (pluginIds: string[], signal?: AbortSignal) => AsyncIterable<Frame>;

export type SessionStatus = 'disconnected' | 'connecting' | 'live' | 'stopped' | 'error';

/** One ZeroClaw provider profile: `providers.models.<type>.<alias>`, referenced as `<type>.<alias>`. */
export type ZeroClawProfile = { reference: string; model: string };
/** One subsidiary agent and the profile it is bound to, if any. */
export type ZeroClawAgent = { alias: string; reference?: string };

/**
 * The pinned ZeroClaw CLI through the threetched plugin (zeroclaw v0.8.4, odbus-verified
 * crates/op-grpc-bridge/threetched-manifests/threetched.json). A threetched method is the CLI's
 * own command words joined by dots; flags keep their spelling, positionals travel as `arguments`,
 * and the reply is `{ stdout, stderr, exit }`. Change these together if the pin moves.
 */
export const ZEROCLAW = {
  plugin: 'threetched',
  list: 'config.list',
  set: 'config.set',
  providers: 'providers.models.',
  agents: 'agents.',
  subsidiaryAgent: 'subsidiary_'
} as const;

/** ZeroClaw's `config list` prints one property per line as `name = value (type)`, with an
 * optional marker before the name and after the type. Unset values read as `<unset>`. */
export function zeroclawProps(stdout: string): Array<[string, string]> {
  const props: Array<[string, string]> = [];
  for (const line of stdout.split('\n')) {
    const m = /(?:^|\s)([a-z][\w-]*(?:\.[\w-]+)+)\s+=\s+(\S+)/.exec(line);
    if (m) props.push([m[1], m[2] === '<unset>' ? '' : m[2]]);
  }
  return props;
}

// The mounted door has four bounded execution workers. Keep one free for an
// interactive action while hydration, provider discovery and mode discovery
// share the remaining slots instead of turning excess calls into terminal
// admission refusals.
const MAX_CONCURRENT_DOOR_CALLS = 3;

function inner(r: Receipt): Record<string, unknown> {
  const x = (r.result ?? {}) as Record<string, unknown>;
  return (x.result as Record<string, unknown>) ?? x;
}

/** Terminal feed conditions stop the feed; only these are retried (plugin-feeds.md). */
export function isRetryable(error: unknown): boolean {
  const code = (error as { code?: string })?.code ?? '';
  return code === 'UNAVAILABLE' || code === 'DEADLINE_EXCEEDED' || /expired/i.test((error as Error)?.message ?? '');
}

export class Session {
  /** The catalog hash the current feed was hydrated from, taken from its first frame. */
  catalogHash = '';
  components: SealedComponent[] = [];
  /** The model of this container's ZeroClaw profile, once the picker reads or sets it. */
  model: string | undefined = undefined;
  status: SessionStatus = 'disconnected';
  private reducer = new FeedReducer();
  private listeners = new Set<(s: FeedState) => void>();
  private activeCalls = 0;
  private callWaiters: Array<() => void> = [];

  constructor(
    private door: Door,
    private subscribeFeed: Subscribe
  ) {}

  get feeds(): FeedState {
    return this.reducer.state;
  }

  /** A state frame that arrived on a chat turn's render stream; same reducer, same order rule. */
  applyFrame(f: Frame): void {
    const s = this.reducer.apply(f);
    for (const l of this.listeners) l(s);
  }

  onFeeds(fn: (s: FeedState) => void): () => void {
    this.listeners.add(fn);
    return () => this.listeners.delete(fn);
  }

  private acquireCallSlot(): Promise<void> {
    if (this.activeCalls < MAX_CONCURRENT_DOOR_CALLS) {
      this.activeCalls += 1;
      return Promise.resolve();
    }
    return new Promise((resolve) => this.callWaiters.push(resolve));
  }

  private releaseCallSlot(): void {
    const next = this.callWaiters.shift();
    if (next) next();
    else this.activeCalls -= 1;
  }

  async call(plugin: string, method: string, args: unknown = {}): Promise<Receipt> {
    await this.acquireCallSlot();
    try {
      return await this.door.callMethod(plugin, method, args);
    } finally {
      this.releaseCallSlot();
    }
  }

  async loadComponents(): Promise<void> {
    const listed = inner(await this.call('json_render', 'list_components', {}));
    this.components = Array.isArray(listed.components) ? (listed.components as SealedComponent[]) : [];
  }

  /** Subscribe and apply frames. Re-hydrates only on a catalog change, DATA_LOSS or a retryable
   * transport error; a stream the server ends cleanly, or any terminal error, stops the feed. */
  async run(signal?: AbortSignal): Promise<void> {
    this.status = 'connecting';
    for (;;) {
      this.reducer.reset();
      let again = false;
      try {
        await this.loadComponents();
        this.catalogHash = '';
        for await (const f of this.subscribeFeed([], signal)) {
          if (signal?.aborted) break;
          this.status = 'live';
          const s = this.reducer.apply(f);
          for (const l of this.listeners) l(s);
          if (f.catalog_hash && !this.catalogHash) this.catalogHash = f.catalog_hash;
          else if (f.catalog_hash && f.catalog_hash !== this.catalogHash) {
            again = true; // catalog changed: reload and hydrate again
            break;
          }
        }
      } catch (e) {
        if (!signal?.aborted) {
          const code = (e as { code?: string })?.code;
          again = code === 'DATA_LOSS' || isRetryable(e);
          if (!again) this.status = 'error';
        }
      }
      if (!again || signal?.aborted) break;
    }
    if (this.status !== 'error') this.status = 'stopped';
  }

  /** The sealed ui_surfaces; the Shell entry's purpose is the page skeleton. */
  async listUiSurfaces(): Promise<unknown> {
    return inner(await this.call('chat_router', 'ListUiSurfaces', {})).ui_surfaces;
  }
  // ---- model and mode (requirement 4) ----
  // The model is native ZeroClaw: the bridge answers every model request of this container's
  // ai_sdk command on the container's own ZeroClaw agent (`agents.<alias>.model_provider`,
  // odbus-verified runtime_chat.rs sdk_model_reply). The picker reads ZeroClaw's provider
  // profiles and that binding, and sets the binding, through the threetched plugin. Mode and
  // project stay with the project plugin.

  /** One ZeroClaw command through the mount: its stdout, or the command's own error. */
  private async zeroclaw(method: string, args: Record<string, unknown>): Promise<string> {
    const receipt = await this.call(ZEROCLAW.plugin, method, args);
    const body = inner(receipt);
    if (receipt.success === false) {
      throw new Error(typeof body.error === 'string' && body.error ? body.error : (receipt.outcome ?? 'refused'));
    }
    if (body.exit !== 0) {
      const stderr = typeof body.stderr === 'string' ? body.stderr.trim() : '';
      throw new Error(stderr || `zeroclaw ${method} exited ${String(body.exit)}`);
    }
    return typeof body.stdout === 'string' ? body.stdout : '';
  }
  private async zeroclawList(prefix: string): Promise<Array<[string, string]>> {
    return zeroclawProps(await this.zeroclaw(ZEROCLAW.list, { '--filter': [prefix] }));
  }
  /** ZeroClaw's provider profiles (`providers.models.<type>.<alias>`) that name a model. */
  async listProfiles(): Promise<ZeroClawProfile[]> {
    const profiles: ZeroClawProfile[] = [];
    for (const [name, value] of await this.zeroclawList(ZEROCLAW.providers)) {
      const m = /^providers\.models\.([^.]+)\.([^.]+)\.model$/.exec(name);
      if (m && value) profiles.push({ reference: `${m[1]}.${m[2]}`, model: value });
    }
    return profiles;
  }
  /** Subsidiary agents and the profile each is bound to (`agents.<alias>.model_provider`). */
  async listAgents(): Promise<ZeroClawAgent[]> {
    const agents: ZeroClawAgent[] = [];
    for (const [name, value] of await this.zeroclawList(ZEROCLAW.agents)) {
      const m = /^agents\.([^.]+)\.model_provider$/.exec(name);
      if (m && m[1].startsWith(ZEROCLAW.subsidiaryAgent)) agents.push({ alias: m[1], reference: value || undefined });
    }
    return agents;
  }
  /** Bind an agent to a profile. The chat then answers on that profile's model. */
  async bindAgent(alias: string, profile: ZeroClawProfile): Promise<void> {
    await this.zeroclaw(ZEROCLAW.set, {
      '--no-interactive': true,
      arguments: [`agents.${alias}.model_provider`, profile.reference]
    });
    this.model = profile.model;
  }
  /** Offered modes and the current mode and project, from the project plugin. */
  async readContext(): Promise<{ allowed: string[]; mode?: string; project_id?: string }> {
    const receipt = await this.call('project', 'get_context', {});
    const body = inner(receipt);
    if (receipt.success === false) {
      throw new Error(typeof body.error === 'string' && body.error ? body.error : (receipt.outcome ?? 'refused'));
    }
    const text = (v: unknown) => (typeof v === 'string' ? v : undefined);
    return {
      allowed: Array.isArray(body.allowed_modes) ? body.allowed_modes.filter((m): m is string => typeof m === 'string') : [],
      mode: text(body.mode),
      project_id: text(body.project_id)
    };
  }
  listProjects() {
    return this.call('project', 'list', {});
  }
  selectContext(mode: string, project_id?: string) {
    return this.call('project', 'select_context', project_id ? { mode, project_id } : { mode });
  }
}
