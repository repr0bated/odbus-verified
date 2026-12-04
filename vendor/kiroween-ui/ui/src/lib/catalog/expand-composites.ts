/**
 * Expand composite (and pending-review) catalog entries into sealed primitives
 * before @json-render/svelte renders. Data only — no scripts.
 */
import type { Spec } from '@json-render/svelte';
import { compositeExpansions, type Expansion } from './generated/composites';

export type PendingComposite = {
  name: string;
  description?: string;
  props_schema?: unknown;
  expansion: Expansion;
  review_flag: 'pending-review';
};

function resolveProp(value: unknown, props: Record<string, unknown>): unknown {
  if (value && typeof value === 'object' && !Array.isArray(value)) {
    const obj = value as Record<string, unknown>;
    if ('$prop' in obj && typeof obj.$prop === 'string') {
      return props[obj.$prop] ?? null;
    }
    if ('$join' in obj && Array.isArray(obj.$join)) {
      return (obj.$join as string[]).map((k) => String(props[k] ?? '')).join(': ');
    }
    if ('$pairsRows' in obj && typeof obj.$pairsRows === 'string') {
      const pairs = (props[obj.$pairsRows] as Array<{ key: string; value: string }>) ?? [];
      return pairs.map((p) => [p.key, p.value]);
    }
    if ('$eventRows' in obj && typeof obj.$eventRows === 'string') {
      const events = (props[obj.$eventRows] as Array<{ time: string; message: string }>) ?? [];
      return events.map((e) => [e.time, e.message]);
    }
    if ('$sourceRows' in obj && typeof obj.$sourceRows === 'string') {
      const sources =
        (props[obj.$sourceRows] as Array<{ title: string; href?: string }>) ?? [];
      return sources.map((s) => [s.title, s.href ?? '']);
    }
    const out: Record<string, unknown> = {};
    for (const [k, v] of Object.entries(obj)) out[k] = resolveProp(v, props);
    return out;
  }
  if (Array.isArray(value)) return value.map((v) => resolveProp(v, props));
  return value;
}

function expandOne(
  type: string,
  props: Record<string, unknown>,
  childIds: string[],
  expansions: Record<string, Expansion>,
  idPrefix: string
): { root: string; elements: Record<string, Spec['elements'][string]> } | null {
  const expansion = expansions[type];
  if (!expansion) return null;
  const elements: Record<string, Spec['elements'][string]> = {};
  for (const [localId, node] of Object.entries(expansion.elements)) {
    const id = `${idPrefix}${localId}`;
    const resolvedProps = resolveProp(node.props, props) as Record<string, unknown>;
    let children: string[] = [];
    if (Array.isArray(node.children)) {
      children = node.children.map((c) => `${idPrefix}${c}`);
    } else if (node.children && typeof node.children === 'object' && '$slot' in node.children) {
      children = childIds;
    }
    elements[id] = {
      type: node.type,
      props: resolvedProps,
      children
    };
  }
  return { root: `${idPrefix}${expansion.root}`, elements };
}

/**
 * Walk a canvas spec and replace composite types with their primitive trees.
 * Pending composites (same-turn) are merged into the expansion map.
 */
export function expandComposites(
  spec: Spec | null | undefined,
  pending: PendingComposite[] = []
): Spec | null {
  if (!spec?.root || !spec.elements) return spec ?? null;
  const expansions: Record<string, Expansion> = { ...compositeExpansions };
  for (const p of pending) {
    if (p.review_flag === 'pending-review' && p.expansion) {
      expansions[p.name] = p.expansion;
    }
  }

  const outElements: Record<string, Spec['elements'][string]> = {};
  const remap = new Map<string, string>();

  for (const [id, el] of Object.entries(spec.elements)) {
    const type = String((el as { type?: string }).type ?? '');
    const props = ((el as { props?: Record<string, unknown> }).props ?? {}) as Record<
      string,
      unknown
    >;
    const children = Array.isArray((el as { children?: string[] }).children)
      ? ((el as { children: string[] }).children as string[])
      : [];
    const expanded = expandOne(type, props, children, expansions, `${id}__`);
    if (!expanded) {
      outElements[id] = el as Spec['elements'][string];
      continue;
    }
    remap.set(id, expanded.root);
    Object.assign(outElements, expanded.elements);
  }

  // Rewrite child references that pointed at expanded composite element IDs.
  for (const el of Object.values(outElements)) {
    const node = el as { children?: string[] };
    if (!Array.isArray(node.children)) continue;
    node.children = node.children.map((c) => remap.get(c) ?? c);
  }

  const root = remap.get(spec.root) ?? spec.root;
  return { root, elements: outElements };
}
