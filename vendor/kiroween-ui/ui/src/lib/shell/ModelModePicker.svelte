<script lang="ts">
  import { modeLabel, modesFor, type ChatMode } from './modes';
  import type { Session } from '../app/session';
  import type { Receipt } from '../door/types';
  // The registry supplies credential classes and exact selectable runtime profiles.
  // The exchange point takes one selection and returns its committed receipt.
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
  type Choice = { id: string; name: string; profile?: NativeProfile; unavailable?: string };
  type Project = { project_id: string; title: string; status: string };
  const modes = $derived(modesFor(subsidiary));
  let allowedModes = $state<ChatMode[]>([]);
  let projects = $state<Project[]>([]);
  let projectId = $state('');
  let current = $state('');
  let choices = $state<Choice[]>([]);
  let provider = $state('');
  let model = $state('');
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
    void loadModes(s, modes);
  });
  async function load(s: Session) {
    try {
      const [definitions, inventory] = await Promise.all([
        s.listProviders(), s.listNativeProfiles()
      ]);
      if (session !== s) return;
      const read = (receipt: Receipt) => {
        const error = failed(receipt);
        if (error) throw new Error(error);
        return unwrap(receipt);
      };
      const providers = (read(definitions).providers as Provider[] | undefined) ?? [];
      const profiles = (read(inventory).providers as NativeProfile[] | undefined) ?? [];
      choices = providers.flatMap((entry) => {
        if (!entry.configured || !entry.enabled || entry.credential === 'off') return [];
        const profile = profiles.find((item) =>
          item.reference === entry.native_provider_id && item.selectable &&
          item.oauth === (entry.credential === 'oauth') && item.model && item.model !== '<unset>'
        );
        const catalogSize = entry.available_models ?? 0;
        const providerHttpError = entry.error?.match(/^HTTP (\d{3})$/)?.[1];
        if (!profile && !catalogSize && !providerHttpError && entry.credential !== 'oauth') return [];
        const unavailable = profile ? undefined
          : entry.credential === 'oauth' ? 'No selectable OAuth profile.'
          : providerHttpError ? `The provider returned HTTP ${providerHttpError} during model discovery.`
          : `${catalogSize} catalogued models. No selectable threetched profile.`;
        return [{ id: entry.provider_id, name: entry.name ?? entry.provider_id, profile, unavailable }];
      });
      if (choices.length === 0) note = 'No provider has a selectable model configured.';
    } catch (e) {
      note = `Could not read the options: ${(e as Error).message}`;
    }
  }
  async function loadModes(s: Session, candidates: ChatMode[]) {
    modesLoading = true;
    modeNote = '';
    allowedModes = [];
    const offer = (mode: ChatMode) => {
      if (session === s && candidates.includes(mode) && !allowedModes.includes(mode)) {
        allowedModes = candidates.filter((candidate) => candidate === mode || allowedModes.includes(candidate));
      }
    };

    const currentMode = s.getContext().then((receipt) => {
      if (session !== s) return;
      if (failed(receipt)) throw new Error('context unavailable');
      const selected = unwrap(receipt);
      current = String(selected.mode ?? '');
      projectId = String(selected.project_id ?? '');
      offer(current as ChatMode);
    }).catch(() => {
      if (session === s) modeNote = 'Could not read the current chat mode.';
    });
    const projectOptions = s.listProjects().then((receipt) => {
      if (session !== s || failed(receipt)) return;
      projects = ((unwrap(receipt).projects as Project[] | undefined) ?? []).filter((project) => project.status === 'ready');
      if (projects.length) offer('project');
    });
    const modeOptions = candidates.filter((mode) => mode !== 'project').map(async (mode) => {
      const receipt = await s.resolveContext(mode);
      if (!failed(receipt) && unwrap(receipt).mode === mode) offer(mode);
    });
    await Promise.allSettled([currentMode, projectOptions, ...modeOptions]);
    if (session === s) {
      modesLoading = false;
      if (allowedModes.length === 0 && !modeNote) modeNote = 'No chat modes are available.';
    }
  }

  async function pickMode(m: ChatMode) {
    if (!session || !allowedModes.includes(m) || (m === 'project' && !projectId)) return;
    try {
      const r = await session.selectContext(m, m === 'project' ? projectId : undefined);
      const bad = failed(r);
      modeNote = bad ? `Mode not changed: ${bad}` : '';
      if (!bad) current = String(unwrap(r).mode ?? current);
    } catch (e) {
      modeNote = `Mode not changed: ${(e as Error).message}`;
    }
  }
  async function pickModel() {
    if (!session || !choice?.profile || model !== choice.profile.model) return;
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
        {modeLabel(m, subsidiary)}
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
      <select bind:value={provider} disabled={!session || choices.length === 0} onchange={() => (model = '')}>
        <option value="" disabled>Choose a provider</option>
        {#each choices as entry (entry.id)}<option value={entry.id}>{entry.name}</option>{/each}
      </select>
    </label>
    <label>Model
      <select bind:value={model} disabled={!choice?.profile}>
        <option value="" disabled>Choose a model</option>
        {#if choice?.profile}<option value={choice.profile.model}>{choice.profile.model}</option>{/if}
      </select>
    </label>
    {#if choice?.unavailable}
      <p class="note" role="status">{choice.unavailable}</p>
    {/if}
    <button type="button" class="set display" disabled={!session || !provider || !model} onclick={pickModel}>Set model</button>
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
