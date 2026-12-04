import { describe, expect, it, vi } from 'vitest';
import { readUIMessageStream, type UIMessage } from 'ai';
import { ChatDeliveryUnconfirmed, doorChatTransport } from './transport';

const messages: UIMessage[] = [
  { id: 'a', role: 'assistant', parts: [{ type: 'text', text: 'First answer' }] },
  { id: 'u', role: 'user', parts: [{ type: 'text', text: 'Show me' }] }
];
const turn = { trigger: 'submit-message' as const, chatId: 'local-chat', messageId: undefined, messages, abortSignal: undefined };

describe('chat through ai_sdk.generateText', () => {
  it('sends the picked model and the conversation, and shows the judged answer', async () => {
    const call = vi.fn(async () => ({ success: true, result: { text: 'Here', finishReason: 'stop' } }));
    const transport = doorChatTransport({ call, model: () => 'glm-5.3-flash' });
    let answer: UIMessage | undefined;
    for await (const message of readUIMessageStream({ stream: await transport.sendMessages(turn) })) answer = message;
    expect(call).toHaveBeenCalledTimes(1);
    const [plugin, method, args] = call.mock.calls[0] as unknown as [string, string, { model: string; messages: unknown[] }];
    expect([plugin, method, args.model]).toEqual(['ai_sdk', 'generateText', 'glm-5.3-flash']);
    expect(args.messages).toMatchObject([
      { role: 'assistant', content: [{ type: 'text', text: 'First answer' }] },
      { role: 'user', content: [{ type: 'text', text: 'Show me' }] }
    ]);
    expect(answer?.role).toBe('assistant');
    expect(answer?.parts).toMatchObject([{ type: 'text', text: 'Here' }]);
  });

  it('sends nothing until the picker has set a model', async () => {
    const call = vi.fn();
    await expect(doorChatTransport({ call, model: () => undefined }).sendMessages(turn)).rejects.toThrow();
    expect(call).not.toHaveBeenCalled();
  });

  it('shows a refusal, such as a JEV rejection, and never sends the turn again', async () => {
    const call = vi.fn(async () => ({ success: false, outcome: 'refused', result: { text: 'unjudged' } }));
    await expect(doorChatTransport({ call, model: () => 'm' }).sendMessages(turn)).rejects.toThrow();
    expect(call).toHaveBeenCalledTimes(1);
  });

  it('reports an unconfirmed reply when the door stops waiting for the call', async () => {
    const call = vi.fn().mockRejectedValueOnce(new Error('deadline exceeded'));
    await expect(doorChatTransport({ call, model: () => 'm' }).sendMessages(turn)).rejects.toBeInstanceOf(ChatDeliveryUnconfirmed);
  });
});
