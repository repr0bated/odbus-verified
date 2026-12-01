/** The page skeleton and the surface list, read from chat_router's sealed `ui_surfaces`. The UI only
 * lays out what the surfaces declare and sets the chat mode and model for the backend; it adds no
 * surfaces of its own. The built-in copy below is used only until the sealed list arrives; it
 * matches the sealed "Shell" surface in odbus-verified chat_router.rs. User changes stay in memory.
 *
 * There is no canvas. The chatbot fills the window and what it renders is its own background; the
 * conversation sits over it. */
import type { Spec } from '@json-render/svelte';

export type Slot =
  | { id: string; kind: 'chatbot'; fills: 'window'; surface: string }
  | { id: string; kind: 'drawer'; edge: 'top'; open: boolean; height: number; surface: string }
  | { id: string; kind: 'row'; edge: 'bottom'; render: 'chatbot' };

export interface Skeleton {
  skeleton: 2;
  slots: Slot[];
}

export interface Surface {
  path: string;
  name: string;
  schema: string;
  purpose: string;
}

export const builtInSkeleton: Skeleton = {
  skeleton: 2,
  slots: [
    { id: 'chatbot', kind: 'chatbot', fills: 'window', surface: '/chat' },
    { id: 'picker', kind: 'drawer', edge: 'top', open: false, height: 0.3, surface: '/models' },
    { id: 'nav', kind: 'row', edge: 'bottom', render: 'chatbot' }
  ]
};

/** The surfaces the top bar links to, before the sealed list arrives. */
export const builtInSurfaces: Surface[] = [
  { path: '/chat', name: 'Chat', schema: 'chat_router.chat', purpose: '' },
  { path: '/models', name: 'Models', schema: 'chat_router.providers', purpose: '' },
  { path: '/grpc', name: 'gRPC', schema: 'plugin-service', purpose: '' }
];

function isSurface(s: unknown): s is Surface {
  if (!s || typeof s !== 'object') return false;
  const x = s as Record<string, unknown>;
  return typeof x.path === 'string' && typeof x.name === 'string';
}

/** The sealed surfaces as a list (ListUiSurfaces result), or null if it isn't one. */
export function surfacesFrom(surfaces: unknown): Surface[] | null {
  if (!Array.isArray(surfaces)) return null;
  const list = surfaces.filter(isSurface).map((s) => ({
    path: s.path,
    name: s.name,
    schema: typeof s.schema === 'string' ? s.schema : '',
    purpose: typeof s.purpose === 'string' ? s.purpose : ''
  }));
  return list.length ? list : null;
}

/** True when the surface's purpose says the door serves it as its own app (e.g. /compliance):
 * navigate with a full page load, not the client router. */
export function servedByDoor(s: Surface): boolean {
  if (!s.purpose.startsWith('{')) return false;
  try {
    return (JSON.parse(s.purpose) as { served_by?: unknown }).served_by === 'door';
  } catch {
    return false;
  }
}

/** Surfaces a person navigates to: everything but the Shell skeleton itself. */
export function pageSurfaces(list: Surface[]): Surface[] {
  return list.filter((s) => s.path !== '/' && s.name !== 'Shell');
}

/** The Shell skeleton from the sealed surfaces, or null if it isn't there or isn't version 2. */
export function skeletonFrom(surfaces: unknown): Skeleton | null {
  const list = surfacesFrom(surfaces);
  const shell = list?.find((s) => s.name === 'Shell');
  if (!shell?.purpose) return null;
  try {
    const parsed = JSON.parse(shell.purpose) as Skeleton;
    return parsed?.skeleton === 2 && Array.isArray(parsed.slots) ? parsed : null;
  } catch {
    return null;
  }
}

/** One picker property from the sealed Models surface: `read`/`allowed` are `plugin.method#/pointer`,
 * `set` is `plugin.method`. The backend owns every value; the picker only reads and sets. */
export interface PickerProperty {
  name: string;
  read: string;
  set: string;
  allowed?: string;
}

export interface Picker {
  picker: 1;
  text?: string;
  properties: PickerProperty[];
}

/** The picker declared by the sealed Models surface's purpose, or null if absent or not version 1. */
export function pickerFrom(surfaces: unknown): Picker | null {
  const models = surfacesFrom(surfaces)?.find((s) => s.path === '/models');
  if (!models?.purpose.startsWith('{')) return null;
  try {
    const parsed = JSON.parse(models.purpose) as Picker;
    return parsed?.picker === 1 && Array.isArray(parsed.properties) ? parsed : null;
  } catch {
    return null;
  }
}

/** Split `plugin.method#/pointer` into its call and JSON pointer. */
export function propertyRef(ref: string): { plugin: string; method: string; pointer: string } | null {
  const m = /^([a-z_][a-z0-9_]*)\.([A-Za-z_][A-Za-z0-9_]*)(?:#(\/.*))?$/.exec(ref);
  return m ? { plugin: m[1], method: m[2], pointer: m[3] ?? '' } : null;
}

/** RFC 6901 pointer lookup. */
export function atPointer(value: unknown, pointer: string): unknown {
  if (!pointer) return value;
  return pointer.slice(1).split('/').reduce<unknown>((at, raw) => {
    const key = raw.replace(/~1/g, '/').replace(/~0/g, '~');
    return at && typeof at === 'object' ? (at as Record<string, unknown>)[key] : undefined;
  }, value);
}

type FlatSpec ={ root: string; elements: Record<string, { children?: string[] } & Record<string, unknown>> };

/** Split one chatbot spec: an element keyed by a chatbot-rendered slot id (the nav row) is that
 * slot's view; everything else is the chatbot's own background. */
export function splitSpec(spec: Spec | null, slotIds: string[]): { chatbot: Spec | null; slots: Record<string, Spec> } {
  const flat = spec as unknown as FlatSpec | null;
  if (!flat?.elements || typeof flat.root !== 'string') return { chatbot: spec, slots: {} };
  const taken = slotIds.filter((id) => id in flat.elements && id !== flat.root);
  if (!taken.length) return { chatbot: spec, slots: {} };
  const slots = Object.fromEntries(taken.map((id) => [id, { ...flat, root: id } as unknown as Spec]));
  const elements = Object.fromEntries(
    Object.entries(flat.elements).map(([k, el]) => [
      k,
      Array.isArray(el.children) ? { ...el, children: el.children.filter((c) => !taken.includes(c)) } : el
    ])
  );
  return { chatbot: { ...flat, elements } as unknown as Spec, slots };
}
