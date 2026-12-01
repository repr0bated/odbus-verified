import { describe, expect, it } from 'vitest';
import { buildSpecFromParts } from '@json-render/svelte';
import { contentToChunks, doorChatTransport } from './transport';
import type { Receipt } from '../door/types';

describe('contentToChunks', () => {
  it('turns a committed view into a flat data-spec part that json-render rebuilds', () => {
    const view = {
      root: 'r',
      elements: { r: { type: 'Text', props: { text: 'hi', required_capability: 'secret.cap' }, children: [] } }
    };
    const chunks = contentToChunks({ kind: 'user_response', message: 'Here you go', message_type: 'success', canvas: view }, 'm1');
    const types = chunks.map((c) => c.type);
    expect(types[0]).toBe('start');
    expect(types).toContain('data-spec');
    expect(types[types.length - 1]).toBe('finish');
    const dataPart = chunks.find((c) => c.type === 'data-spec') as { type: string; data: unknown };
    const spec = buildSpecFromParts([{ type: 'data-spec', data: dataPart.data } as never], false);
    expect(spec?.root).toBe('r');
    expect(JSON.stringify(spec)).not.toContain('required_capability');
  });

  it('passes the server AI SDK stream through, keeping tool parts and stripping the view', async () => {
    const view = { root: 'r', elements: { r: { type: 'Text', props: { text: 'hi', required_capability: 'x' }, children: [] } } };
    const ui_message_chunks = [
      { type: 'start' },
      { type: 'start-step' },
      { type: 'tool-input-available', toolCallId: 'c1', toolName: 'fuse.get_catalog', input: {}, dynamic: true },
      { type: 'tool-output-available', toolCallId: 'c1', output: { operation_id: 'op' }, dynamic: true },
      { type: 'text-start', id: 't' },
      { type: 'text-delta', id: 't', delta: 'Done' },
      { type: 'text-end', id: 't' },
      { type: 'data-spec', data: { type: 'flat', spec: view } },
      { type: 'finish-step' },
      { type: 'finish', finishReason: 'stop' }
    ];
    const chunks = contentToChunks({ kind: 'user_response', message: 'Done', message_type: 'info', canvas: view, ui_message_chunks }, 'resp-1');
    expect(chunks[0]).toEqual({ type: 'start', messageId: 'resp-1' });
    expect(chunks.filter((c) => c.type === 'start')).toHaveLength(1);
    expect(chunks.map((c) => c.type)).toContain('tool-input-available');
    expect(JSON.stringify(chunks)).not.toContain('required_capability');
    // The real AI SDK client folds them into one assistant message.
    const { readUIMessageStream } = await import('ai');
    const stream = new ReadableStream({ start(c) { for (const x of chunks) c.enqueue(x as never); c.close(); } });
    let last: { id: string; parts: { type: string }[] } | undefined;
    for await (const m of readUIMessageStream({ stream: stream as never })) last = m as never;
    expect(last?.id).toBe('resp-1');
    expect(last?.parts.map((p) => p.type)).toEqual(['step-start', 'dynamic-tool', 'text', 'data-spec']);
  });

  it('shows a refusal as text without naming a capability', () => {
    const chunks = contentToChunks({ kind: 'refusal', reason: 'Not available to you.', category: 'not_allowed' }, 'm2');
    const text = chunks.filter((c) => c.type === 'text-delta').map((c) => (c as { delta: string }).delta).join('');
    expect(text).toBe('Not available to you.');
  });
});

describe('doorChatTransport', () => {
  it('submits one turn, waits for the commit, then reads it back', async () => {
    const calls: [string, string, unknown][] = [];
    const call = async (p: string, m: string, a?: unknown): Promise<Receipt> => {
      calls.push([p, m, a]);
      if (m === 'submit_turn') return { result: { response_turn_id: 'rt-1', turn_id: 't-1' } };
      return { result: { turn: { response_id: 'resp-1', content: { kind: 'user_response', message: 'ok', message_type: 'info' } } } };
    };
    let waited = '';
    const t = doorChatTransport({ call, conversationId: () => 'conv-1', waitForCommit: async (id) => void (waited = id) });
    const stream = await t.sendMessages({
      trigger: 'submit-message',
      chatId: 'conv-1',
      messageId: undefined,
      messages: [{ id: 'u1', role: 'user', parts: [{ type: 'text', text: 'hello' }] }],
      abortSignal: undefined
    });
    const reader = stream.getReader();
    const got: string[] = [];
    for (;;) {
      const { done, value } = await reader.read();
      if (done) break;
      got.push(value.type);
    }
    expect(calls.map((c) => c[1])).toEqual(['submit_turn', 'get_turn_response']);
    expect(calls[0][2]).toEqual({ conversation_id: 'conv-1', message: 'hello', response_mode: 'application' });
    expect(waited).toBe('rt-1');
    expect(got).toContain('text-delta');
  });
});
