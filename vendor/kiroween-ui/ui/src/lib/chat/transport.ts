import { convertToModelMessages, type ChatTransport, type UIMessage, type UIMessageChunk } from 'ai';
import type { Receipt } from '../door/types';
import type { ChatbotStateStream, StateChunk } from './state-stream';

/**
 * AI SDK transport over the mount. A turn is one call of the `ai_sdk` plugin's `generateText`
 * method: the AI SDK's own function, run by the plugin's pinned binary, with the arguments its own
 * types declare. The request is the model string the picker set and the conversation as the SDK's
 * model messages. JEV judges the answer in that same call; the browser receives its `text`.
 */

type Call = (plugin: string, method: string, args?: unknown) => Promise<Receipt>;

export interface TransportOptions {
  call: Call;
  /** The model string the picker set for this chat. */
  model: () => string | undefined;
  /** The chatbot's continuous state turn. While a message turn is open its chunks travel in that
   * turn's stream (transient, so Chat hands them to `onData`); between turns they go to `onState`.
   * Either way the chat is the only way live state reaches what it renders. */
  state?: ChatbotStateStream;
  onState?: (chunk: StateChunk) => void;
}

function resultOf(r: Receipt): Record<string, unknown> {
  const inner = (r.result ?? r) as Record<string, unknown>;
  return (inner && typeof inner === 'object' && 'result' in inner ? (inner.result as Record<string, unknown>) : inner) ?? {};
}

export class ChatDeliveryUnconfirmed extends Error {}

/** One `ai_sdk.generateText` call. A refusal or an unconfirmed outcome is never sent again. */
async function answer(opts: TransportOptions, messages: UIMessage[]): Promise<UIMessageChunk[]> {
  const model = opts.model();
  if (!model) throw new Error('No model is selected for this chat.');
  const args = { model, messages: await convertToModelMessages(messages) };
  let receipt: Receipt;
  try {
    receipt = await opts.call('ai_sdk', 'generateText', args);
  } catch {
    // The door's deadline covers the whole model run, so the call may still complete.
    throw new ChatDeliveryUnconfirmed('The reply could not be confirmed. Check the receipt before sending again.');
  }
  if (receipt.outcome === 'outcome_unknown') {
    throw new ChatDeliveryUnconfirmed('The reply could not be confirmed. Check the receipt before sending again.');
  }
  if (receipt.success !== true) throw new Error('ai_sdk.generateText was refused.');
  const result = resultOf(receipt);
  // JEV judged the answer in the same call and rejected it; the text stays in the bridge.
  if (typeof result.rejected === 'string') throw new Error(`JEV rejected the answer (${result.rejected}).`);
  const text = result.text;
  if (typeof text !== 'string') throw new Error('ai_sdk.generateText returned no text.');
  return [
    { type: 'start' },
    { type: 'text-start', id: 'text' },
    { type: 'text-delta', id: 'text', delta: text },
    { type: 'text-end', id: 'text' },
    { type: 'finish' }
  ];
}

function streamOf(chunks: UIMessageChunk[]): ReadableStream<UIMessageChunk> {
  return new ReadableStream({
    start(controller) {
      for (const c of chunks) controller.enqueue(c);
      controller.close();
    }
  });
}

export function doorChatTransport(opts: TransportOptions): ChatTransport<UIMessage> {
  // One state subscription for the chatbot's whole turn; `sink` is the open message turn, if any.
  let sink: ((c: StateChunk) => void) | null = null;
  opts.state?.subscribe((c) => (sink ?? opts.onState)?.(c));
  return {
    async sendMessages({ messages, abortSignal }) {
      if (!opts.state) {
        const chunks = await answer(opts, messages);
        abortSignal?.throwIfAborted();
        return streamOf(chunks);
      }
      // Live state flows in this turn while the SDK call runs; its answer follows.
      return new ReadableStream<UIMessageChunk>({
        async start(controller) {
          sink = (c) => controller.enqueue(c as UIMessageChunk);
          try {
            const chunks = await answer(opts, messages);
            sink = null;
            for (const c of chunks) controller.enqueue(c);
            controller.close();
          } catch (error) {
            sink = null;
            controller.error(error);
          }
        },
        cancel() {
          sink = null;
        }
      });
    },
    async reconnectToStream() {
      // Nothing to resume: each answer is one completed method receipt.
      return null;
    }
  };
}
