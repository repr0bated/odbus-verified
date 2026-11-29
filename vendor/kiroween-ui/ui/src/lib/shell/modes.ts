/** Chat modes the backend defines (ChatMode in op-plugins project.rs / schemars). Offered modes come from the exchange-point schema at pick time; this list is the full-system vocabulary and labels. A subsidiary exposes Administrative (container-scoped control_plane, combined with personal) and UI rendering. */
export const ALL_MODES = ['personal', 'project', 'control_plane', 'accountability', 'notebook_lm', 'ui_render'] as const;
export type ChatMode = (typeof ALL_MODES)[number];

export function modesFor(subsidiary: boolean): ChatMode[] {
  return subsidiary ? ['control_plane', 'ui_render'] : [...ALL_MODES];
}

const LABELS: Record<ChatMode, string> = {
  personal: 'Personal',
  project: 'Project',
  control_plane: 'Control plane',
  accountability: 'Accountability',
  notebook_lm: 'Notebook',
  ui_render: 'Render a view'
};
/** In a subsidiary, control_plane administers this container, not the host, so it reads as Administrative. */
export const modeLabel = (m: ChatMode, subsidiary = false) =>
  subsidiary && m === 'control_plane' ? 'Administrative' : LABELS[m];
