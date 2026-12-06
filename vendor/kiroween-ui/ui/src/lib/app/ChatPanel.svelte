<script lang="ts">
  // The chat, as the AI SDK Chat class over this container's door: POST /api/chat answers with one
  // ordered UI render stream (SSE) from the container's own 127.0.0.1 door, one sealed
  // ai_sdk.generateText call through its mount, read while it runs. Prose shows in speech
  // balloons as it streams; canvas patches (data-spec) go to the canvas as they land; committed
  // SHM plugin state (data-state) feeds the canvas's /plugins tree; JEV's verdict closes the turn,
  // and a data-replace stands for the whole rendered turn (see render-stream.ts).
  import { Chat } from '@ai-sdk/svelte';
  import { DefaultChatTransport, convertToModelMessages } from 'ai';
  import { buildSpecFromParts, getTextFromParts, type Spec } from '@json-render/svelte';
  import type { Session } from './session';
  import { shownParts, stateFrame, turnStatus, type TurnStatus } from './render-stream';

  let { session, onview, incoming = null }: { session: Session; onview: (spec: Spec | null) => void; incoming?: { id: number; text: string } | null } = $props();
  let status = $state<TurnStatus | null>(null);
  let lastIncoming = 0;
  /** The model string sent before the picker has read this container's ZeroClaw binding. */
  const AGENT_ROUTE = 'zeroclaw-agent';

  // svelte-ignore state_referenced_locally
  const chat = new Chat({
    transport: new DefaultChatTransport({
      api: '/api/chat',
      credentials: 'omit',
      // The door forwards the body as generateText's own arguments: a model string and the
      // conversation as the SDK's model messages. The bridge answers every model request on this
      // container's own ZeroClaw agent, so the string only names the model; the picker's binding
      // decides it. Until the picker has read one, the string says that.
      prepareSendMessagesRequest: async ({ messages }) => ({
        body: { model: session.model ?? AGENT_ROUTE, messages: await convertToModelMessages(messages) }
      })
    }),
    onData: (part) => {
      if (part.type === 'data-state') {
        const frame = stateFrame(part.data);
        if (frame) session.applyFrame(frame);
      } else if (part.type === 'data-turn') {
        status = turnStatus(part.data) ?? status;
      }
    },
    // The receipt stands: keep only the rendered turn that stands in the history the next
    // turn sends back to the model.
    onFinish: ({ message }) => {
      if (!message.parts.some((p) => p.type === 'data-replace')) return;
      chat.messages = chat.messages.map((m) => (m.id === message.id ? { ...m, parts: shownParts(m.parts) } : m));
    }
  });
  let text = $state('');

  $effect(() => {
    const last = chat.messages.at(-1);
    if (last?.role === 'assistant') {
      const parts = shownParts(last.parts);
      const spec = buildSpecFromParts(parts as never);
      // A replaced turn with no canvas clears what streamed onto it.
      if (spec) onview(spec);
      else if (parts !== last.parts && last.parts.some((p) => p.type === 'data-replace')) onview(null);
    }
  });

  $effect(() => {
    if (incoming && incoming.id !== lastIncoming) {
      lastIncoming = incoming.id;
      void chat.sendMessage({ text: incoming.text });
    }
  });

  function send() {
    const t = text.trim();
    if (!t) return;
    text = '';
    void chat.sendMessage({ text: t });
  }
</script>

<div class="chat">
  <ol class="msgs" role="log" aria-live="polite" aria-label="Conversation">
    {#each chat.messages as m (m.id)}
      <li class={m.role}>
        <p class="bubble">{getTextFromParts(shownParts(m.parts) as never)}</p>
      </li>
    {/each}
  </ol>
  {#if chat.status === 'submitted' || chat.status === 'streaming'}<p class="display busy" role="status">{status === 'judging' ? 'Checking it…' : 'On it!'}</p>{/if}
  {#if chat.error}
    <p class="err" role="alert">{chat.error.message || 'The chat request failed.'}</p>
  {/if}
  <form onsubmit={(e) => { e.preventDefault(); send(); }}>
    <textarea bind:value={text} rows="1" aria-label="Message" placeholder="Type your question…"
      onkeydown={(e) => { if (e.key === 'Enter' && !e.shiftKey) { e.preventDefault(); send(); } }}></textarea>
    <button type="submit" class="display" aria-label="Send">Pow!</button>
  </form>
</div>
<style>
  .chat { display: grid; grid-template-rows: 1fr auto auto auto; height: 100%; min-height: 0; }
  .msgs { list-style: none; margin: 0; padding: 0.75rem; overflow: auto; display: flex; flex-direction: column; gap: 0.65rem; min-height: 0; }
  .msgs li { display: flex; }
  .msgs li.user { justify-content: flex-end; }
  .bubble { margin: 0; max-width: min(85%, 68ch); padding: 0.6rem 0.75rem; border: 3px solid var(--ink); font-weight: 700; line-height: 1.35; white-space: pre-wrap; overflow-wrap: anywhere; }
  .assistant .bubble { background: var(--paper); border-radius: 14px 14px 14px 2px; box-shadow: 3px 3px 0 var(--ink); }
  .user .bubble { background: var(--pop-yellow); border-radius: 14px 14px 2px 14px; box-shadow: -3px 3px 0 var(--ink); }
  .busy { margin: 0 0.75rem 0.4rem; }
  .err { margin: 0 0.75rem 0.4rem; color: var(--pop-red); font-weight: 700; }
  form { display: flex; gap: 0.4rem; padding: 0.5rem; background: var(--pop-yellow); border-top: 3px solid var(--ink); }
  textarea { flex: 1; border: 3px solid var(--ink); font: inherit; font-weight: 700; padding: 0.4rem 0.6rem; resize: none; }
  button { border: 3px solid var(--ink); background: var(--pop-red); color: var(--paper); padding: 0 0.9rem; font-size: 1.1rem; box-shadow: 3px 3px 0 var(--ink); cursor: pointer; }
  button:active { transform: translate(3px, 3px); box-shadow: 1px 1px 0 var(--ink); }
</style>
