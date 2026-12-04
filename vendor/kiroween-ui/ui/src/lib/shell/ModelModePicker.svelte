<script lang="ts">
  import { modeLabel, modesFor, type ChatMode } from './modes';
  import type { ExchangeMode, Session } from '../app/session';
  import type { Receipt } from '../door/types';
  // The registry supplies credential classes and exact selectable runtime profiles.
  // A pick is one call to the setter the sealed Models surface declares; it returns its receipt.
  // Nothing is retried: a failed pick shows its outcome and the user picks again.
  let { session = null, subsidiary = true }: { session?: Session | null; subsidiary?: boolean } = $props();
  type Provider = {
    provider_id: string;
    native_provider_id?: string | null;
    name?: string | null;
    credential?: string;
    configured: boolean;
    enabled: boolean;
    available_models?: number;
    error?: string | null;
  };
  type NativeProfile = { reference: string; model: string; oauth: boolean; selectable: boolean };
  type ModelItem = { model_id: string; name?: string | null; available?: boolean };
  type Choice = { id: string; name: string; nativeProviderId?: string | null; profile?: NativeProfile; unavailable?: string };
  type Project = { project_id: string; title: string; status: string };
  const fallbackModes = $derived(modesFor(subsidiary));
  let allowedModes = $state<ChatMode[]>([]);
  let registry = $state<ExchangeMode[]>([]);
  let projects = $state<Project[]>([]);
  let projectId = $state('');
  let current = $state('');
  let choices = $state<Choice[]>([]);
  let provider = $state('');
  let model = $state('');
  let models = $state<ModelItem[]>([]);
  let modelsLoading = $state(false);
  let selectedProviderFromState = $state('');
  let selectedModelFromState = $state('');
  let selectionRead = $state(false);
  let note = $state('');
  let modeNote = $state('');
  let modesLoading = $state(false);
  const choice = $derived(choices.find((entry) => entry.id === provider));
  function unwrap(r: Receipt): Record<string, unknown> {
    const x = (r.result ?? {}) as Record<string, unknown>;
    return (x.result as Record<string, unknown>) ?? x;
  }
  function failed(r: Receipt): string {
    if (r.success !== false) return '';
    const error = unwrap(r).error;
    return typeof error === 'string' && error ? error : (r.outcome ?? 'refused');
  }
  $effect(() => {
    const s = session;
    if (!s) return;
    void load(s);
    void loadModes(s);
  });
  async function loadProviderModels(s: Session, entry: Choice, preferredModel?: string) {
    modelsLoading = true;
    models = [];
    note = '';
    try {
      const raw = (await s.listAllowedModels(entry.id)) as ModelItem[];
      if (session !== s || provider !== entry.id) return;
      const seen = new Set<string>();
      const list: ModelItem[] = [];
      for (const item of raw) {
        if (!item?.model_id || item.available === false || seen.has(item.model_id)) continue;
        seen.add(item.model_id);
        list.push(item);
      }
      if (entry.profile?.model && entry.profile.model !== '<unset>' && !seen.has(entry.profile.model)) {
        list.unshift({ model_id: entry.profile.model, name: entry.profile.model, available: true });
      }
      models = list;
      if (preferredModel && list.some((m) => m.model_id === preferredModel)) {
        model = preferredModel;
      } else if (entry.profile?.model && list.some((m) => m.model_id === entry.profile!.model)) {
        model = entry.profile.model;
      } else {
        model = list[0]?.model_id ?? '';
      }
    } catch (e) {
      if (session === s && provider === entry.id) {
        // Say so: offering only the profile's default without a note looks like a one-model provider.
        note = `Could not load this provider's models: ${(e as Error).message}`;
        if (entry.profile?.model && entry.profile.model !== '<unset>') {
          models = [{ model_id: entry.profile.model, name: entry.profile.model, available: true }];
          model = entry.profile.model;
        }
      }
    } finally {
      if (session === s && provider === entry.id) modelsLoading = false;
    }
  }
  // GetState names the provider family ("opencode") and the model; a profile reference is
  // "<family>.<alias>". Wait for both the choices and the selection before picking one.
  const family = (reference?: string | null) => reference?.split('.')[0] ?? '';
  function syncInitialProvider(s: Session) {
    if (provider || choices.length === 0 || !selectionRead) return;
    const wanted = selectedProviderFromState;
    const wantedModel = selectedModelFromState;
    const match =
      choices.find((c) => wantedModel && c.profile?.model === wantedModel && family(c.nativeProviderId) === wanted) ??
      choices.find((c) => wanted && (c.id === wanted || c.nativeProviderId === wanted)) ??
      choices.find((c) => wantedModel && c.profile?.model === wantedModel) ??
      choices.find((c) => Boolean(c.profile));
    if (!match) return;
    provider = match.id;
    void loadProviderModels(s, match, selectedModelFromState || match.profile?.model);
  }
  async function load(s: Session) {
    try {
      const [providersRaw, inventory] = await Promise.all([
        s.listAllowedProviders(), s.listNativeProfiles()
      ]);
      if (session !== s) return;
      const read = (receipt: Receipt) => {
        const error = failed(receipt);
        if (error) throw new Error(error);
        return unwrap(receipt);
      };
      const providers = providersRaw as Provider[];
      const profiles = (read(inventory).providers as NativeProfile[] | undefined) ?? [];
      choices = providers.flatMap((entry) => {
        if (!entry.configured || !entry.enabled || entry.credential === 'off') return [];
        const profile = profiles.find((item) =>
          item.reference === entry.native_provider_id && item.selectable &&
          item.oauth === (entry.credential === 'oauth')
        );
        const catalogSize = entry.available_models ?? 0;
        const providerHttpError = entry.error?.match(/^HTTP (\d{3})$/)?.[1];
        if (!profile && !catalogSize && !providerHttpError && entry.credential !== 'oauth') return [];
        const unavailable = profile ? undefined
          : entry.credential === 'oauth' ? 'No selectable OAuth profile.'
          : providerHttpError ? `The provider returned HTTP ${providerHttpError} during model discovery.`
          : `${catalogSize} catalogued models. No selectable threetched profile.`;
        return [{ id: entry.provider_id, name: entry.name ?? entry.provider_id, nativeProviderId: entry.native_provider_id, profile, unavailable }];
      });
      if (choices.length === 0) note = 'No provider has a selectable model configured.';
      else syncInitialProvider(s);
    } catch (e) {
      note = `Could not read the options: ${(e as Error).message}`;
    }
  }
  function isMode(value: string): value is ChatMode {
    return (fallbackModes as string[]).includes(value) || ['personal', 'project', 'control_plane', 'accountability', 'notebook_lm', 'ui_render'].includes(value);
  }
  function labelFor(mode: ChatMode): string {
    return registry.find((entry) => entry.id === mode)?.label ?? modeLabel(mode, subsidiary);
  }
  async function loadModes(s: Session) {
    modesLoading = true;
    modeNote = '';
    allowedModes = [];
    registry = [];
    try {
      const schema = await s.readExchange();
      if (session !== s) return;
      const listed = (schema.modes?.allowed ?? []).filter((mode): mode is ChatMode => isMode(mode));
      // The exchange-point schema is the source of truth. Do not invent host
      // modes or probe resolve_context before the user picks.
      allowedModes = listed;
      registry = schema.modes?.registry ?? [];
      const selected = schema.modes?.current ?? {};
      current = String(selected.mode ?? '');
      projectId = String(selected.project_id ?? '');
      selectedProviderFromState = String(schema.selection?.provider ?? '');
      selectedModelFromState = String(schema.selection?.model ?? '');
      selectionRead = true;
      syncInitialProvider(s);
      if (allowedModes.includes('project')) {
        const receipt = await s.listProjects();
        if (session === s && !failed(receipt)) {
          projects = ((unwrap(receipt).projects as Project[] | undefined) ?? []).filter((project) => project.status === 'ready');
        }
      }
      if (allowedModes.length === 0) modeNote = 'No chat modes are available.';
    } catch (e) {
      if (session === s) {
        modeNote = `Could not read the current chat mode: ${(e as Error).message}`;
        selectionRead = true;
        syncInitialProvider(s);
      }
    } finally {
      if (session === s) modesLoading = false;
    }
  }

  async function pickMode(m: ChatMode) {
    if (!session || !allowedModes.includes(m) || (m === 'project' && !projectId)) return;
    try {
      // Resolution happens here, at selection, not before and not later.
      const r = await session.selectContext(m, m === 'project' ? projectId : undefined);
      const bad = failed(r);
      modeNote = bad ? `Mode not changed: ${bad}` : '';
      if (!bad) {
        const selected = (r as Receipt & { modes?: { current?: { mode?: string } } }).modes?.current
          ?? unwrap(r);
        current = String(selected.mode ?? m);
      }
    } catch (e) {
      modeNote = `Mode not changed: ${(e as Error).message}`;
    }
  }
  function onProviderChange() {
    model = '';
    const entry = choices.find((c) => c.id === provider);
    if (session && entry) void loadProviderModels(session, entry);
  }
  async function pickModel() {
    if (!session || !choice?.profile || !model) return;
    try {
      const r = await session.setSelection(choice.profile.reference, model);
      const bad = failed(r);
      note = bad ? `Model not changed: ${bad}` : `Model set to ${model}.`;
    } catch (e) {
      note = `Model not changed: ${(e as Error).message}`;
    }
  }
</script>
<div class="picker">
  <fieldset class="group">
    <legend class="display">Chat mode</legend>
    {#if modesLoading && allowedModes.length === 0}<p class="note" role="status">Loading chat modes…</p>{/if}
    {#each allowedModes as m (m)}
      <label class="mode" class:on={m === current}>
        <input type="radio" name="mode" value={m} checked={m === current} disabled={!session || (m === 'project' && !projectId)} onclick={(event) => { event.preventDefault(); void pickMode(m); }} />
        {labelFor(m)}
      </label>
    {/each}
    {#if projects.length}
      <label>Project
        <select bind:value={projectId}>
          <option value="" disabled>Choose a project</option>
          {#each projects as project (project.project_id)}
            <option value={project.project_id}>{project.title}</option>
          {/each}
        </select>
      </label>
    {/if}
    {#if modeNote}<p class="note" role="status">{modeNote}</p>{/if}
  </fieldset>
  <fieldset class="group">
    <legend class="display">Ordinary chat model</legend>
    <label>Provider
      <select bind:value={provider} disabled={!session || choices.length === 0} onchange={onProviderChange}>
        <option value="" disabled>Choose a provider</option>
        {#each choices as entry (entry.id)}<option value={entry.id}>{entry.name}</option>{/each}
      </select>
    </label>
    <label>Model
      <select bind:value={model} disabled={!choice || modelsLoading || models.length === 0}>
        <option value="" disabled>{modelsLoading ? 'Loading models…' : 'Choose a model'}</option>
        {#each models as item (item.model_id)}
          <option value={item.model_id}>{item.name && item.name !== item.model_id ? `${item.name} (${item.model_id})` : item.model_id}</option>
        {/each}
      </select>
    </label>
    {#if choice?.unavailable}
      <p class="note" role="status">{choice.unavailable}</p>
    {/if}
    <button type="button" class="set display" disabled={!session || !choice?.profile || !model} onclick={pickModel}>Set model</button>
  </fieldset>
  {#if !session}<p class="note">Not connected yet.</p>{:else if note}<p class="note" role="status">{note}</p>{/if}
</div>
<style>
  .picker { display: flex; flex-wrap: wrap; gap: 0.6rem; margin: 0.6rem; }
  .group { border: var(--outline); margin: 0; padding: 0.5rem 0.7rem; display: flex; flex-wrap: wrap; align-items: center; gap: 0.3rem 0.8rem; background: var(--paper); }
  legend { padding: 0 0.3rem; background: var(--pop-yellow); border: 3px solid var(--ink); }
  .mode { display: inline-flex; gap: 0.3rem; align-items: center; }
  .on { font-weight: 700; }
  select { margin-left: 0.3rem; max-width: 16rem; }
  .set { border: 3px solid var(--ink); background: var(--pop-yellow); padding: 0.2rem 0.7rem; cursor: pointer; }
  .set:disabled { opacity: 0.5; cursor: not-allowed; }
  .note { flex-basis: 100%; margin: 0; font-weight: 700; }
</style>
