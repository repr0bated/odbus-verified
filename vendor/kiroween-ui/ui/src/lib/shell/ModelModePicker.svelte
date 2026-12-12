<script lang="ts">
  import { modeLabel, modesFor, type ChatMode } from './modes';
  import type { Session, ZeroClawAgent, ZeroClawProfile } from '../app/session';
  import type { Receipt } from '../door/types';
  // The model is native ZeroClaw: this container's chat answers on its own ZeroClaw agent, and the
  // agent answers on the provider profile it is bound to. The picker lists ZeroClaw's profiles and
  // binds the agent to one; mode and project come from the project plugin. A pick is one call and
  // shows its outcome; nothing is retried.
  let { session = null, subsidiary = true }: { session?: Session | null; subsidiary?: boolean } = $props();
  type Project = { project_id: string; title: string; status: string };
  const fallbackModes = $derived(modesFor(subsidiary));
  let allowedModes = $state<ChatMode[]>([]);
  let projects = $state<Project[]>([]);
  let projectId = $state('');
  let current = $state('');
  let profiles = $state<ZeroClawProfile[]>([]);
  let agents = $state<ZeroClawAgent[]>([]);
  let agent = $state('');
  let reference = $state('');
  let loading = $state(false);
  let note = $state('');
  let modeNote = $state('');
  let modesLoading = $state(false);
  const profile = $derived(profiles.find((entry) => entry.reference === reference));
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
  function selectAgent(s: Session, alias: string) {
    agent = alias;
    const bound = agents.find((entry) => entry.alias === alias)?.reference ?? '';
    const match = profiles.find((entry) => entry.reference === bound);
    reference = match?.reference ?? '';
    if (match) s.model = match.model;
    note = bound && !match ? `This agent is bound to ${bound}, which names no model.` : '';
  }
  async function load(s: Session) {
    loading = true;
    note = '';
    try {
      const [listed, bound] = await Promise.all([s.listProfiles(), s.listAgents()]);
      if (session !== s) return;
      profiles = listed;
      agents = bound;
      if (profiles.length === 0) note = 'ZeroClaw has no provider profile with a model.';
      else if (agents.length === 1) selectAgent(s, agents[0].alias);
      else if (agents.length === 0) note = 'ZeroClaw has no subsidiary agent to bind.';
    } catch (e) {
      if (session === s) note = `Could not read ZeroClaw: ${(e as Error).message}`;
    } finally {
      if (session === s) loading = false;
    }
  }
  function isMode(value: string): value is ChatMode {
    return (fallbackModes as string[]).includes(value) || ['personal', 'project', 'control_plane', 'accountability', 'notebook_lm', 'ui_render'].includes(value);
  }
  function labelFor(mode: ChatMode): string {
    return modeLabel(mode, subsidiary);
  }
  async function loadModes(s: Session) {
    modesLoading = true;
    modeNote = '';
    allowedModes = [];
    try {
      const context = await s.readContext();
      if (session !== s) return;
      // The backend's allowed modes are the source of truth. Do not invent host
      // modes or probe resolve_context before the user picks.
      allowedModes = context.allowed.filter((mode): mode is ChatMode => isMode(mode));
      current = context.mode ?? '';
      projectId = context.project_id ?? '';
      if (allowedModes.includes('project')) {
        const receipt = await s.listProjects();
        if (session === s && !failed(receipt)) {
          projects = ((unwrap(receipt).projects as Project[] | undefined) ?? []).filter((project) => project.status === 'ready');
        }
      }
      if (allowedModes.length === 0) modeNote = 'No chat modes are available.';
    } catch (e) {
      if (session === s) modeNote = `Could not read the current chat mode: ${(e as Error).message}`;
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
        current = String(unwrap(r).mode ?? m);
      }
    } catch (e) {
      modeNote = `Mode not changed: ${(e as Error).message}`;
    }
  }
  async function pickModel() {
    if (!session || !agent || !profile) return;
    try {
      await session.bindAgent(agent, profile);
      agents = agents.map((entry) => (entry.alias === agent ? { ...entry, reference: profile.reference } : entry));
      note = `Model set to ${profile.model}.`;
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
    {#if agents.length > 1}
      <label>Agent
        <select value={agent} disabled={!session} onchange={(event) => session && selectAgent(session, event.currentTarget.value)}>
          <option value="" disabled>Choose an agent</option>
          {#each agents as entry (entry.alias)}<option value={entry.alias}>{entry.alias}</option>{/each}
        </select>
      </label>
    {/if}
    <label>Model
      <select bind:value={reference} disabled={!session || !agent || loading || profiles.length === 0}>
        <option value="" disabled>{loading ? 'Loading models…' : 'Choose a model'}</option>
        {#each profiles as entry (entry.reference)}
          <option value={entry.reference}>{entry.model} ({entry.reference})</option>
        {/each}
      </select>
    </label>
    <button type="button" class="set display" disabled={!session || !agent || !profile} onclick={pickModel}>Set model</button>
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
