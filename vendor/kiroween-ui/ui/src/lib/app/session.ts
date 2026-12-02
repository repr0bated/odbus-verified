import { FeedReducer, type FeedState, type Frame } from '../state/reducer';
import type { SealedComponent } from '../catalog/sealed-catalog';
import type { Door, Receipt } from '../door/types';
import { atPointer, pickerFrom, propertyRef, type Picker } from '../shell/skeleton';

/**
 * One browser session against the door (design §3, §4, §5). No polling, no timers:
 * - sealed components from `json_render.list_components`, reloaded when a frame reports a new
 *   catalog_hash; schema arrives in the Subscribe stream, so nothing waits for `fuse.get_catalog`;
 * - state from the Subscribe stream into one reducer; data_loss, disconnect or a catalog
 *   change resets it and hydrates again;
 * - private chat replies use the backend's bounded FUSE commit wait.
 */

export type Subscribe = (pluginIds: string[], signal?: AbortSignal) => AsyncIterable<Frame>;

export type SessionStatus = 'disconnected' | 'connecting' | 'live' | 'stopped' | 'error';

type Selection =
  | { mode: string; project_id?: string }
  | { provider_id: string; model_id: string };

export type ExchangeMode = {
  id: string;
  label: string;
  authority_scope?: string;
  recording_plugin?: string | null;
  combines_personal?: boolean;
};

export type ExchangeSchema = {
  success?: boolean;
  error?: string;
  modes?: {
    allowed?: string[];
    default?: string;
    current?: { mode?: string; project_id?: string; authority_scope?: string; recording_plugin?: string };
    registry?: ExchangeMode[];
  };
  selection?: {
    provider?: string;
    model?: string;
  };
};

// The mounted door has four bounded execution workers. Keep one free for an
// interactive action while hydration, provider discovery and mode discovery
// share the remaining slots instead of turning excess calls into terminal
// admission refusals.
const MAX_CONCURRENT_DOOR_CALLS = 3;
// list_models pages hold 100 models by default; 50 pages is 5,000 models for one provider.
const MAX_MODEL_PAGES = 50;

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
  status: SessionStatus = 'disconnected';
  private reducer = new FeedReducer();
  private listeners = new Set<(s: FeedState) => void>();
  private activeCalls = 0;
  private callWaiters: Array<() => void> = [];

  constructor(
    private door: Door,
    private subscribeFeed: Subscribe,
    // Test hooks only. By default the picker reads and sets the properties the sealed Models
    // surface declares, through the mount like every other call.
    private exchange?: (selection: Selection) => Promise<Receipt>,
    private readSchema?: () => Promise<ExchangeSchema>
  ) {}

  get feeds(): FeedState {
    return this.reducer.state;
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

  /** Wait on private response commits through the mounted backend. */
  waitForCommit = async (responseTurnId: string, signal?: AbortSignal): Promise<void> => {
    const deadline = Date.now() + 180_000;
    do {
      signal?.throwIfAborted();
      const receipt = await this.call('chat_response', 'get_turn_response', { turn_id: responseTurnId });
      signal?.throwIfAborted();
      if (receipt.success === false) throw new Error('Could not confirm the committed reply');
      const turn = inner(receipt).turn as { content?: unknown } | null | undefined;
      if (turn?.content) return;
      const remaining = deadline - Date.now();
      if (remaining <= 0) break;
      await new Promise<void>((resolve) => setTimeout(resolve, Math.min(6_000, remaining)));
    } while (Date.now() < deadline);
    signal?.throwIfAborted();
    throw new Error('No reply was committed before the wait ended');
  };

  // ---- conversation ----
  private conversationId: Promise<string> | null = null;
  /** This container's conversation: the most recent one it already has, else a new one the bridge
   * mints. Asked for on the first message, so opening the page creates nothing. */
  conversation(): Promise<string> {
    this.conversationId ??= (async () => {
      const listed = inner(await this.call('chat_response', 'list_conversations', {}));
      const latest = (listed.conversations as { conversation_id?: string }[] | undefined)?.[0]?.conversation_id;
      if (latest) return latest;
      const started = inner(await this.call('chat_response', 'start_conversation', {}));
      const id = String(started.conversation_id ?? '');
      if (!id) throw new Error('start_conversation returned no conversation_id');
      return id;
    })();
    this.conversationId.catch(() => (this.conversationId = null));
    return this.conversationId;
  }
  /** The sealed ui_surfaces; the Shell entry's purpose is the page skeleton. */
  async listUiSurfaces(): Promise<unknown> {
    return inner(await this.call('chat_router', 'ListUiSurfaces', {})).ui_surfaces;
  }
  // ---- model and mode (requirement 4) ----
  private cachedPicker: Promise<Picker> | null = null;
  private picker(): Promise<Picker> {
    this.cachedPicker ??= (async () => {
      const picker = pickerFrom(await this.listUiSurfaces());
      if (!picker) throw new Error('the sealed Models surface declares no picker');
      return picker;
    })();
    this.cachedPicker.catch(() => (this.cachedPicker = null));
    return this.cachedPicker;
  }
  private async callAllowedPage(
    name: string,
    args: Record<string, unknown>,
    fallback?: [string, string, string]
  ): Promise<{ value: unknown; body: Record<string, unknown> }> {
    const ref = (await this.picker()).properties.find((p) => p.name === name)?.allowed;
    const at = ref ? propertyRef(ref) : fallback ? { plugin: fallback[0], method: fallback[1], pointer: fallback[2] } : null;
    if (!at) throw new Error(`the sealed Models surface declares no allowed source for ${name}`);
    const receipt = await this.call(at.plugin, at.method, args);
    const body = inner(receipt);
    if (receipt.success === false) {
      throw new Error(typeof body.error === 'string' && body.error ? body.error : (receipt.outcome ?? 'refused'));
    }
    return { value: atPointer(body, at.pointer), body };
  }
  private async callAllowed(name: string, args: Record<string, unknown> = {}, fallback?: [string, string, string]): Promise<unknown> {
    return (await this.callAllowedPage(name, args, fallback)).value;
  }
  listProviders() {
    return this.call('model_registry', 'list_providers', {});
  }
  listNativeProfiles() {
    return this.call('model_registry', 'native_list_providers', {});
  }
  async listAllowedProviders(): Promise<unknown[]> {
    const list = await this.callAllowed('provider', {}, ['model_registry', 'list_providers', '/providers']);
    return Array.isArray(list) ? list : [];
  }
  /** Every model of one provider. No `limit` is sent: arguments travel as protobuf Values, whose
   * numbers are doubles (500 arrives as 500.0), and list_models takes an integer page size. So it
   * takes the backend's default page and follows the `after` cursor while `more` is true. */
  async listAllowedModels(providerId: string): Promise<unknown[]> {
    const all: unknown[] = [];
    let after: { provider_id: string; model_id: string } | undefined;
    for (let page = 0; page < MAX_MODEL_PAGES; page += 1) {
      const { value, body } = await this.callAllowedPage(
        'model',
        after ? { provider_id: providerId, after } : { provider_id: providerId },
        ['model_registry', 'list_models', '/models']
      );
      const items = Array.isArray(value) ? value : [];
      all.push(...items);
      const last = items[items.length - 1] as { model_id?: unknown } | undefined;
      if (body.more !== true || typeof last?.model_id !== 'string' || last.model_id === after?.model_id) break;
      after = { provider_id: providerId, model_id: last.model_id };
    }
    return all;
  }
  setSelection(provider_id: string, model_id: string) {
    return this.exchange ? this.exchange({ provider_id, model_id }) : this.setProperty('provider', { provider_id, model_id });
  }
  getContext() {
    return this.call('project', 'get_context', {});
  }
  /** Modes and current model selection offered for this session: the sealed Models surface's
   * picker properties, each read through the mount from the method it names. */
  readExchange(): Promise<ExchangeSchema> {
    return this.readSchema ? this.readSchema() : this.readPicker();
  }
  private async readPicker(): Promise<ExchangeSchema> {
    const picker = await this.picker();
    const results = new Map<string, Promise<Record<string, unknown>>>();
    const read = async (ref?: string): Promise<unknown> => {
      if (!ref) return undefined;
      const at = propertyRef(ref);
      if (!at) throw new Error(`bad picker property reference: ${ref}`);
      const key = `${at.plugin}.${at.method}`;
      if (!results.has(key)) {
        results.set(key, this.call(at.plugin, at.method, {}).then((receipt) => {
          const body = inner(receipt);
          if (receipt.success === false) {
            throw new Error(typeof body.error === 'string' && body.error ? body.error : (receipt.outcome ?? 'refused'));
          }
          return body;
        }));
      }
      return atPointer(await results.get(key)!, at.pointer);
    };
    const property = (name: string) => picker.properties.find((p) => p.name === name);
    const text = (v: unknown) => (typeof v === 'string' ? v : undefined);
    const [allowed, mode, project, selectedProvider, selectedModel] = await Promise.all([
      read(property('mode')?.allowed),
      read(property('mode')?.read),
      read(property('project')?.read),
      read(property('provider')?.read).catch(() => undefined),
      read(property('model')?.read).catch(() => undefined)
    ]);
    return {
      success: true,
      modes: {
        allowed: Array.isArray(allowed) ? allowed.filter((m): m is string => typeof m === 'string') : [],
        current: { mode: text(mode), project_id: text(project) }
      },
      selection: {
        provider: text(selectedProvider),
        model: text(selectedModel)
      }
    };
  }
  private async setProperty(name: string, input: Record<string, unknown>): Promise<Receipt> {
    const setter = (await this.picker()).properties.find((p) => p.name === name)?.set;
    const at = setter ? propertyRef(setter) : null;
    if (!at) throw new Error(`the sealed Models surface declares no setter for ${name}`);
    return this.call(at.plugin, at.method, input);
  }
  resolveContext(mode: string) {
    return this.call('project', 'resolve_context', { mode });
  }
  listProjects() {
    return this.call('project', 'list', {});
  }
  selectContext(mode: string, project_id?: string) {
    const selection = project_id ? { mode, project_id } : { mode };
    return this.exchange ? this.exchange(selection) : this.setProperty('mode', selection);
  }
}
