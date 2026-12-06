// The chat turn arrives as one ordered UI render stream from this container's door
// (odbus-verified container_ui_door.rs `render_turn`): prose as text parts, canvas patches as
// data-spec parts, committed SHM plugin state as transient data-state frames, the turn's status
// as transient data-turn parts, and, when the receipt differs from what streamed (JEV rejected
// the turn, or a later model step replaced it), one data-replace part with the whole rendered
// turn that stands. What streamed is shown before JEV's verdict; data-replace is the answer.
import { ChangeType } from '../door/gen/operation';
import type { Frame } from '../state/reducer';

export type TurnStatus = 'starting' | 'generating' | 'judging' | 'done' | 'rejected' | 'failed';
export type Replace = { text: string; patches: unknown[] };
type Part = { type: string; text?: string; data?: unknown };

/** The parts to show for one message: the last data-replace when there is one. */
export function shownParts<P extends Part>(parts: readonly P[]): P[] {
  const replace = [...parts].reverse().find((p) => p.type === 'data-replace');
  if (!replace) return parts.filter((p) => p.type !== 'data-replace');
  const data = (replace.data ?? {}) as Partial<Replace>;
  const text = typeof data.text === 'string' ? data.text : '';
  const patches = Array.isArray(data.patches) ? data.patches : [];
  const out: Part[] = [];
  if (text) out.push({ type: 'text', text });
  for (const patch of patches) out.push({ type: 'data-spec', data: { type: 'patch', patch } });
  return out as P[];
}

/** A door data-state chunk as the feed reducer's frame. */
export function stateFrame(data: unknown): Frame | null {
  const d = (data ?? {}) as Record<string, unknown>;
  if (typeof d.plugin_id !== 'string' || typeof d.object_path !== 'string') return null;
  const changeType = typeof d.change_type === 'number' ? d.change_type : 0;
  const schema = changeType === ChangeType.SCHEMA_MIGRATION;
  const value = d.value === null ? undefined : d.value;
  return {
    plugin_id: d.plugin_id,
    object_path: d.object_path,
    kind: 'update',
    schema,
    tombstone: !schema && (changeType === ChangeType.OBJECT_REMOVED || changeType === ChangeType.PROPERTY_DELETE || value === undefined),
    value,
    schema_hash: typeof d.schema_hash === 'string' ? d.schema_hash : '',
    catalog_hash: typeof d.catalog_hash === 'string' ? d.catalog_hash : '',
    state_generation: BigInt(typeof d.state_generation === 'string' && /^\d+$/.test(d.state_generation) ? d.state_generation : '0')
  };
}

export function turnStatus(data: unknown): TurnStatus | null {
  const s = (data as { status?: unknown } | null)?.status;
  return s === 'starting' || s === 'generating' || s === 'judging' || s === 'done' || s === 'rejected' || s === 'failed' ? s : null;
}
