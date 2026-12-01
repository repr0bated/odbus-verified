import type { ChatTransport, UIMessage, UIMessageChunk } from 'ai';
import { stripCapabilities } from '../catalog/runnable';
import type { Receipt } from '../door/types';
import type { ChatbotStateStream, StateChunk } from './state-stream';

/**
 * AI SDK transport over the door (design §5). A turn is one `chat_response.submit_turn` call as
 * the human; the answer is the committed turn read back with `get_turn_response`. Waiting for the
 * commit is injected (`waitForCommit`) and handled by the private FUSE reply reader.
 */

type Call = (plugin: string, method: string, args?: unknown) => Promise<Receipt>;

/** The committed answer's content, as `chat_response` defines it (ResponseContent). */
export type ResponseContent =
  // The stored field is `canvas` (sealed chat_response schema); it carries the chatbot's view.
  | { kind: 'user_response'; message: string; message_type: string; canvas?: unknown; related_actions?: unknown[]; ui_message_chunks?: unknown[] }
  | { kind: 'clarification'; question: string; options?: unknown[]; context?: string | null; required_fields?: unknown[] }
  | { kind: 'refusal'; reason: string; category: string; alternatives?: unknown[] }
  | { kind: 'human_message'; message: string };

export interface TransportOptions {
  call: Call;
  /** The backend-minted conversation id (never minted here). */
  conversationId: () => string | Promise<string>;
  /** Resolves when the response turn is committed; rejects on abort. */
  waitForCommit: (responseTurnId: string, signal?: AbortSignal) => Promise<void>;
  responseMode?: 'text' | 'application';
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

function textOf(m: UIMessage): string {
  return m.parts
    .filter((p): p is { type: 'text'; text: string } => p.type === 'text')
    .map((p) => p.text)
    .join('\n')
    .trim();
}

/** The server's own AI SDK stream (chat-route writes it in Rust with the `ai-sdk` crate; the
 * backend checks it says exactly what the committed answer says). Only the committed response id
 * is added, and the chatbot's view loses its capabilities as it always does here. */
function serverChunks(raw: unknown[], messageId: string): UIMessageChunk[] {
  const chunks: UIMessageChunk[] = [{ type: 'start', messageId }];
  for (const c of raw) {
    if (!c || typeof c !== 'object') continue;
    const chunk = c as { type?: unknown; data?: { type?: unknown; spec?: unknown } };
    if (chunk.type === 'start') continue;
    if (chunk.type === 'data-spec' && chunk.data && typeof chunk.data.spec === 'object' && chunk.data.spec) {
      chunks.push({ ...chunk, data: { ...chunk.data, spec: stripCapabilities(chunk.data.spec as never) } } as UIMessageChunk);
    } else {
      chunks.push(chunk as UIMessageChunk);
    }
  }
  return chunks;
}

/** Turn committed content into UI message chunks: the server's AI SDK stream when it sent one,
 * otherwise built here. The chatbot's view is a `flat` `data-spec` part. */
export function contentToChunks(content: ResponseContent, messageId: string): UIMessageChunk[] {
  if (content.kind === 'user_response' && Array.isArray(content.ui_message_chunks) && content.ui_message_chunks.length) {
    return serverChunks(content.ui_message_chunks, messageId);
  }
  const chunks: UIMessageChunk[] = [{ type: 'start', messageId }];
  const text = (t: string, id = 'text-0') => {
    chunks.push({ type: 'text-start', id }, { type: 'text-delta', id, delta: t }, { type: 'text-end', id });
  };
  switch (content.kind) {
    case 'user_response':
      text(content.message);
      if (content.canvas && typeof content.canvas === 'object') {
        chunks.push({ type: 'data-spec', data: { type: 'flat', spec: stripCapabilities(content.canvas) } } as UIMessageChunk);
      }
      break;
    case 'clarification':
      text(content.question);
      break;
    case 'refusal':
      // Shown as refused; no capability is ever named (requirement 2.4, 5.5).
      text(content.reason);
      break;
    case 'human_message':
      break;
  }
  chunks.push({ type: 'finish' });
  return chunks;
}

function streamOf(chunks: UIMessageChunk[]): ReadableStream<UIMessageChunk> {
  return new ReadableStream({
    start(controller) {
      for (const c of chunks) controller.enqueue(c);
      controller.close();
    }
  });
}

export class ChatDeliveryUnconfirmed extends Error {}

export function doorChatTransport(opts: TransportOptions): ChatTransport<UIMessage> {
  // One state subscription for the chatbot's whole turn; `sink` is the open message turn, if any.
  let sink: ((c: StateChunk) => void) | null = null;
  opts.state?.subscribe((c) => (sink ?? opts.onState)?.(c));
  async function commitWait(responseTurnId: string, abortSignal?: AbortSignal) {
    try {
      await opts.waitForCommit(responseTurnId, abortSignal);
    } catch (error) {
      if (abortSignal?.aborted) throw error;
      throw new ChatDeliveryUnconfirmed('Your message was saved. No reply was confirmed before the wait ended.');
    }
  }
  async function committed(responseTurnId: string): Promise<UIMessageChunk[]> {
    const read = resultOf(await opts.call('chat_response', 'get_turn_response', { turn_id: responseTurnId }));
    const turn = read.turn as { content?: ResponseContent; response_id?: string } | null | undefined;
    if (!turn?.content) throw new Error('response turn not committed');
    return contentToChunks(turn.content, String(turn.response_id ?? responseTurnId));
  }
  return {
    async sendMessages({ messages, abortSignal }) {
      const last = messages[messages.length - 1];
      const receipt = await opts.call('chat_response', 'submit_turn', {
        conversation_id: await opts.conversationId(),
        message: last ? textOf(last) : '',
        response_mode: opts.responseMode ?? 'application'
      });
      const submitted = resultOf(receipt);
      if (receipt.success === false &&
          (receipt.outcome === 'outcome_unknown' || submitted.stage === 'outcome_unknown')) {
        throw new ChatDeliveryUnconfirmed('The message may already be saved. Reply delivery could not be confirmed.');
      }
      const responseTurnId = String(submitted.response_turn_id ?? '');
      if (!responseTurnId) throw new Error('submit_turn returned no response_turn_id');
      if (!opts.state) {
        await commitWait(responseTurnId, abortSignal);
        return streamOf(await committed(responseTurnId));
      }
      // Live state flows in this turn while it waits for the commit; the committed chunks follow.
      return new ReadableStream<UIMessageChunk>({
        async start(controller) {
          sink = (c) => controller.enqueue(c as UIMessageChunk);
          try {
            await commitWait(responseTurnId, abortSignal);
            const chunks = await committed(responseTurnId);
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
      // Nothing to resume: answers are committed turns, read again from the conversation.
      return null;
    }
  };
}
