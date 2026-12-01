/** Chat modes the backend defines (ChatMode in op-plugins project.rs). Offered modes come from the exchange-point schema at pick time; this list is the vocabulary and labels. Project is offered to no one until projects are implemented (owner, 2026-12-01). A subsidiary exposes Admin (guest root: container-scoped control_plane combined with its personal memory), Accountability, Notebook and UI rendering; Personal and the host control plane are left out. */
export const ALL_MODES = ['personal', 'project', 'control_plane', 'accountability', 'notebook_lm', 'ui_render'] as const;
export type ChatMode = (typeof ALL_MODES)[number];

export function modesFor(subsidiary: boolean): ChatMode[] {
  return subsidiary
    ? ['control_plane', 'accountability', 'notebook_lm', 'ui_render']
    : ['personal', 'control_plane', 'accountability', 'notebook_lm', 'ui_render'];
}

const LABELS: Record<ChatMode, string> = {
  personal: 'Personal',
  project: 'Project',
  control_plane: 'Control plane',
  accountability: 'Accountability',
  notebook_lm: 'Notebook',
  ui_render: 'Render a view'
};
/** In a subsidiary, control_plane is guest root for this container, not the host, so it reads as Admin. */
export const modeLabel = (m: ChatMode, subsidiary = false) =>
  subsidiary && m === 'control_plane' ? 'Admin' : LABELS[m];
