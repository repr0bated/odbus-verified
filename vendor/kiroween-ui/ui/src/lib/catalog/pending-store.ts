/**
 * Per-identity PENDING composite layer (browser). Sealed catalog stays sealed;
 * these entries are flagged pending-review and accepted for the same generation.
 */
import { writable, derived, get } from 'svelte/store';
import type { PendingComposite } from './expand-composites';
import type { SealedComponent } from './sealed-catalog';

function load(): PendingComposite[] {
  if (typeof localStorage === 'undefined') return [];
  try {
    const raw = localStorage.getItem('opdbus.pending-composites');
    if (!raw) return [];
    const parsed = JSON.parse(raw) as PendingComposite[];
    return Array.isArray(parsed)
      ? parsed.filter((p) => p?.review_flag === 'pending-review' && p.name && p.expansion)
      : [];
  } catch {
    return [];
  }
}

function save(entries: PendingComposite[]) {
  if (typeof localStorage === 'undefined') return;
  localStorage.setItem('opdbus.pending-composites', JSON.stringify(entries));
}

export const pendingComposites = writable<PendingComposite[]>(load());

pendingComposites.subscribe((entries) => save(entries));

export const pendingAsSealed = derived(pendingComposites, ($p) =>
  $p.map(
    (p): SealedComponent => ({
      name: p.name,
      category: 'pending',
      description: `${p.description ?? p.name} [${p.review_flag}]`,
      slots: [],
      events: [],
      props_schema: p.props_schema ?? { type: 'object', additionalProperties: false }
    })
  )
);

export function registerPending(entry: PendingComposite) {
  const cur = get(pendingComposites);
  if (cur.some((e) => e.name === entry.name)) return;
  pendingComposites.set([...cur, { ...entry, review_flag: 'pending-review' }]);
}

export function clearPending() {
  pendingComposites.set([]);
}
