import { describe, expect, it } from 'vitest';
import { FeedReducer, type FeedState, type Frame } from '../state/reducer';
import { chatbotStateStream, feedChunks, foldState, type StateChunk, type StateTree } from './state-stream';
import { doorChatTransport } from './transport';
import type { Receipt } from '../door/types';

const frame = (path: string, value: unknown, g: number, tombstone = false): Frame => ({
  plugin_id: 'net', object_path: path, kind: 'update', value: tombstone ? undefined : value, tombstone, catalog_hash: 'c', state_generation: BigInt(g)
});

function source() {
  const r = new FeedReducer();
  const listeners = new Set<(s: FeedState) => void>();
  return {
    get feeds() { return r.state; },
    onFeeds(fn: (s: FeedState) => void) { listeners.add(fn); return () => listeners.delete(fn); },
    push(f: Frame) { const s = r.apply(f); for (const l of listeners) l(s); }
  };
}

describe('chatbot state turn', () => {
  it('emits changed paths, then removals, as transient data-state chunks', () => {
    const r = new FeedReducer();
    const a = r.apply(frame('/a', 1, 1));
    expect(feedChunks(null, a)).toEqual([{ type: 'data-state', id: 'net:/a', transient: true, data: { plugin: 'net', path: '/a', value: 1, generation: '1', removed: false } }]);
    const b = r.apply(frame('/a', null, 2, true));
    expect(feedChunks(a, b).map((c) => c.data.removed)).toEqual([true]);
  });

  it('folds into the tree a view binds to, replacing and removing', () => {
    let t: StateTree = {};
    const s = source();
    chatbotStateStream(s).subscribe((c) => (t = foldState(t, c)));
    s.push(frame('/a', { up: true }, 1));
    expect(t).toEqual({ net: { '/a': { up: true } } });
    s.push(frame('/a', { up: false }, 2));
    expect(t.net['/a']).toEqual({ up: false });
    s.push(frame('/a', null, 3, true));
    expect(t.net).toEqual({});
  });

  it('carries live state inside an open message turn without storing it in the message', async () => {
    const s = source();
    const between: StateChunk[] = [];
    let release = () => {};
    const call = async (_p: string, m: string): Promise<Receipt> =>
      m === 'submit_turn'
        ? { result: { response_turn_id: 'rt-1' } }
        : { result: { turn: { response_id: 'resp-1', content: { kind: 'user_response', message: 'ok', message_type: 'info' } } } };
    const t = doorChatTransport({
      call, conversationId: () => 'conv-1', state: chatbotStateStream(s), onState: (c) => between.push(c),
      waitForCommit: () => new Promise<void>((r) => (release = r))
    });
    s.push(frame('/before', 1, 1));
    expect(between.map((c) => c.id)).toEqual(['net:/before']);
    const stream = await t.sendMessages({ trigger: 'submit-message', chatId: 'conv-1', messageId: undefined, messages: [{ id: 'u1', role: 'user', parts: [{ type: 'text', text: 'hi' }] }], abortSignal: undefined });
    await Promise.resolve();
    s.push(frame('/during', 2, 2));
    release();
    const { readUIMessageStream } = await import('ai');
    const seen: string[] = [];
    let last: { parts: { type: string }[] } | undefined;
    const [forReader, forLog] = stream.tee();
    const logged = (async () => { const r = forLog.getReader(); for (;;) { const { done, value } = await r.read(); if (done) break; seen.push(value.type); } })();
    for await (const m of readUIMessageStream({ stream: forReader as never, onError: (e) => { throw e; } })) last = m as never;
    await logged;
    expect(seen[0]).toBe('data-state');
    expect(last?.parts.map((p) => p.type)).not.toContain('data-state');
    expect(last?.parts.map((p) => p.type)).toContain('text');
    s.push(frame('/after', 3, 3));
    expect(between.map((c) => c.id)).toEqual(['net:/before', 'net:/after']);
  });
});
