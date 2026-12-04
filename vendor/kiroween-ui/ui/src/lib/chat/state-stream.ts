import type { UIMessageChunk } from 'ai';
import type { FeedState } from '../state/reducer';

/**
 * The chatbot is one continuous turn; each chat message is a turn inside it. Live state travels in
 * that turn as transient AI SDK `data-state` chunks: one per object path that changed, keyed
 * `<plugin_id>:<object_path>` so a newer chunk replaces an older one. Transient chunks reach
 * `Chat.onData` and are never stored with a message, so committed replies stay exactly what the
 * backend committed. The values are whatever the feed holds: what the mount discloses to this
 * identity, nothing filtered or added here.
 */
export interface StateData {
  plugin: string;
  path: string;
  /** Absent when the path was removed. */
  value?: unknown;
  /** state_generation, as a decimal string (JSON has no bigint). */
  generation: string;
  removed: boolean;
}
export type StateChunk = { type: 'data-state'; id: string; data: StateData; transient: true };

const chunk = (data: StateData): StateChunk => ({ type: 'data-state', id: `${data.plugin}:${data.path}`, data, transient: true });

/** The chunks that turn feed state `prev` into `next`: changed or new paths, then removed ones. */
export function feedChunks(prev: FeedState | null, next: FeedState): StateChunk[] {
  const out: StateChunk[] = [];
  for (const [plugin, feed] of next.plugins) {
    const before = prev?.plugins.get(plugin)?.paths;
    for (const [path, pv] of feed.paths) {
      const old = before?.get(path);
      if (!old || old.generation !== pv.generation || old.value !== pv.value) {
        out.push(chunk({ plugin, path, value: pv.value, generation: pv.generation.toString(), removed: false }));
      }
    }
  }
  if (prev) {
    for (const [plugin, feed] of prev.plugins) {
      const now = next.plugins.get(plugin)?.paths;
      for (const [path, pv] of feed.paths) {
        if (!now?.has(path)) out.push(chunk({ plugin, path, generation: pv.generation.toString(), removed: true }));
      }
    }
  }
  return out;
}

interface FeedSource {
  feeds: FeedState;
  onFeeds(fn: (s: FeedState) => void): () => void;
}

/** The chatbot's state turn over a session's feeds. Each listener first gets the whole current
 * state, then every change. */
export function chatbotStateStream(source: FeedSource) {
  return {
    subscribe(fn: (c: StateChunk) => void): () => void {
      let last: FeedState | null = null;
      const emit = (s: FeedState) => {
        for (const c of feedChunks(last, s)) fn(c);
        last = s;
      };
      emit(source.feeds);
      return source.onFeeds(emit);
    }
  };
}
export type ChatbotStateStream = ReturnType<typeof chatbotStateStream>;

/** The json-render state tree a view binds to: `/plugins/<plugin_id>/<object_path>` (the shape
 * of `toStateTree`). */
export type StateTree = Record<string, Record<string, unknown>>;

/** Fold one `data-state` chunk into the tree. Returns a new tree; the input is not changed. */
export function foldState(tree: StateTree, c: { data: StateData }): StateTree {
  const { plugin, path, value, removed } = c.data;
  const values = { ...(tree[plugin] ?? {}) };
  if (removed) delete values[path];
  else values[path] = value;
  return { ...tree, [plugin]: values };
}

export const isStateChunk = (c: unknown): c is StateChunk =>
  !!c && typeof c === 'object' && (c as { type?: unknown }).type === 'data-state';

export type { UIMessageChunk };
