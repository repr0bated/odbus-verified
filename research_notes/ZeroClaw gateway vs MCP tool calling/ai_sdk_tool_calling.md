# Vercel AI SDK tool calling through a tool-less agent gateway (ZeroClaw /ws/chat) vs MCP

Researcher notes, 2026-12-06. Scope: AI SDK v5–v7 mechanisms only (the ZeroClaw gateway internals are out of scope here).

**Version pin and local evidence.** The brief says `ai 7.0.179`. The checked-out Kiroween UI at `/mnt/@git/odbus-verified-wt/kiroween/vendor/kiroween-ui/ui` (worktree HEAD `66db5f48`) declares `"ai": "^7.0.181"` and `package-lock.json` resolves `ai 7.0.181`. That tree also has `@ai-sdk/svelte 5.0.181`, `@ai-sdk/provider 4.0.39`, `@ai-sdk/provider-utils 5.0.83`, and `@json-render/core` / `@json-render/svelte 0.20.0`. Findings marked "(local source)" come from reading the installed `.d.ts`/`.js` files in that tree's `node_modules`. They are primary evidence for 7.0.181; the 179→181 difference was not checked. `@ai-sdk/mcp` is **not installed** in that tree.

**Version naming across v5–v7.** AI SDK v5 used `LanguageModelV2` (and v6 reportedly V3; not verified here). **ai 7 uses `LanguageModelV4`** with `specificationVersion: 'v4'`. ai 7 still accepts v2/v3 models through an adapter: `asLanguageModelV4()` wraps a `v2` model via `asLanguageModelV3()` and then proxies it to v4, converting the prompt, content and stream (local source: `ai/dist/default-stop-condition-*.js` ~L518–543). In ai 7, `stepCountIs` is an alias of `isStepCount`, `Experimental_Agent` is an alias of `ToolLoopAgent`, and `experimental_repairToolCall` is deprecated in favor of `repairToolCall` (local source: `ai/dist/index.d.ts` export list; `index-CKEJqCzY.d.ts` L4449–4458).

## Custom provider: what doGenerate/doStream must return for tool calls; can a provider wrapping a text-only, stateful gateway support tools?

### Takeaway
A custom `LanguageModelV4` reports a tool call by emitting `tool-call` content or stream parts with `toolCallId`, `toolName` and JSON-string `input`, and `finishReason.unified: 'tool-calls'`. The SDK then runs the client-side loop. Because the tool list arrives in `options.tools` and the gateway has no tools field, the provider itself has to put those tools into the text prompt and parse calls back out of the text. ZeroClaw's own `tool_call`/`tool_result` frames are a separate case: they can be passed through as **provider-executed, dynamic** tool parts, which the SDK displays but never executes or validates against `tools`.

### Cited Findings
- **The V4 model shape** is `specificationVersion: 'v4'`, `provider`, `modelId`, `supportedUrls`, `doGenerate(options): PromiseLike<LanguageModelV4GenerateResult>` and `doStream(options): PromiseLike<LanguageModelV4StreamResult>`. `doStream` returns `{ stream: ReadableStream<LanguageModelV4StreamPart>, request?, response? }` — (local source: `@ai-sdk/provider/dist/index.d.ts` `LanguageModelV4`, `LanguageModelV4StreamResult`); [AI SDK custom providers guide](https://ai-sdk.dev/providers/community-providers/custom-providers)
- **A tool call part** is `{ type: 'tool-call', toolCallId, toolName, input: string /* JSON-encoded, must match the tool's input schema */, providerExecuted?, dynamic?, providerMetadata? }`. If `providerExecuted` is unset or false, "the tool call will be executed by the client" — (local source: `LanguageModelV4ToolCall`, `@ai-sdk/provider/dist/index.d.ts` L563–590)
- **A tool result part** is `{ type: 'tool-result', toolCallId, toolName, result: NonNullable<JSONValue>, isError?, preliminary?, dynamic?, providerMetadata? }`. It is a member of both `LanguageModelV4Content` and `LanguageModelV4StreamPart` — (local source: L604–644)
- **Stream parts for tools** are `tool-input-start {id, toolName, inputEncoding?: 'json'|'text', providerExecuted?, dynamic?, title?}`, `tool-input-delta {id, delta}`, `tool-input-end {id}`, then `tool-call`/`tool-result`. The other parts are `text-start/-delta/-end`, `reasoning-start/-delta/-end`, `stream-start {warnings}`, `response-metadata`, `finish {usage, finishReason}`, `raw`, `error` and `ping` — (local source: `LanguageModelV4StreamPart`, L3534–3610)
- **`finishReason`** is an object `{ unified: 'stop'|'length'|'content-filter'|'tool-calls'|'error'|'interrupted'|'other', raw: string|undefined }`. `interrupted` means "provider stream ended without a completion signal" — (local source: `LanguageModelV4FinishReason`, L654–673)
- **Tools reach the model as data in `options`.** `LanguageModelV4CallOptions` carries `prompt`, `tools?: Array<LanguageModelV4FunctionTool | LanguageModelV4ProviderTool>` and `toolChoice?`. A function tool is `{ type: 'function', name, description?, inputSchema: JSONSchema7, inputExamples? }` — "this is **not** the user-facing tool definition" — (local source: L1074–1100, L1479–1560); [custom providers guide](https://ai-sdk.dev/providers/community-providers/custom-providers)
- **The public guide is out of date for V4.** It still lists older stream part names (`tool-call-delta` with `argsTextDelta`, `reasoning-part-finish`) and does not document `tool-input-*`, `tool-result` or `providerExecuted`. The installed V4 types are the authoritative reference — [custom providers guide](https://ai-sdk.dev/providers/community-providers/custom-providers) compared with the local types above
- **Calls the client does not execute.** The SDK skips execution of provider-executed calls: `clientToolCalls = stepToolCalls.filter((toolCall) => !toolCall.providerExecuted)` — (local source: `ai/dist/index.js` ~L2196). Approvals do not apply to them either: `approvedToolApprovals.filter(... !toolApproval.toolCall.providerExecuted)` — (local source: L1734). The docs agree that "Provider-executed tools run on the provider's side, so `toolApproval` doesn't apply" — [Tools and tool calling](https://ai-sdk.dev/docs/ai-sdk-core/tools-and-tool-calling)
- **Gateway-side tools that are not in `tools`.** `doParseToolCall` throws `NoSuchToolError` for an unknown tool name *unless* `toolCall.providerExecuted && toolCall.dynamic`. In that case it calls `parseProviderExecutedDynamicToolCall` and accepts the call. The same bypass applies when `tools == null` — (local source: `default-stop-condition-*.js` L2688–2695, L2815–2824). A 2025 bug report shows this validation was once a problem: [vercel/ai#10888 "parseToolCall validates provider-executed tools causing invalid tool errors"](https://github.com/vercel/ai/issues/10888). Whether or when it was fixed was not checked, but the 7.0.181 code above contains the bypass.
- **UI stream.** `providerExecuted` is carried into the UI message stream chunks, and `Chat`'s `onToolCall` fires only `if (onToolCall && !chunk.providerExecuted)` — (local source: `ai/dist/index.js` ~L3453–3546)
- **Server state precedent.** The OpenAI provider handles server-side conversation state through `providerOptions.openai.previousResponseId` / `conversation` / `store`. That is how the SDK supports a stateful upstream; it does not change the per-step message model — [OpenAI provider docs](https://ai-sdk.dev/providers/ai-sdk-providers/openai). OpenAI's own docs describe sending only new input when chaining with `previous_response_id` — [OpenAI conversation state](https://developers.openai.com/api/docs/guides/conversation-state.md)

### Inferences
- **Two kinds of tool, two mechanisms.**
  - (a) Tools ZeroClaw already runs (its `tool_call`/`tool_result` frames) map cleanly. Emit `tool-input-start` → `tool-call {providerExecuted: true, dynamic: true}` → `tool-result {dynamic: true}`. The SDK displays them as `dynamic-tool` UI parts and does not execute them, so no loop step is triggered.
  - (b) Tools defined by our own client (the container-side open-ended tools) cannot reach the model through any gateway field. The provider, or a middleware, must render `options.tools` into the text it sends and parse a tool-call syntax back out of the streamed text. That is prompt-based tool calling (next section).
- **A provider *can* support client tools over a text-only gateway, with a cost.**
  - **Upstream history.** Each AI SDK step calls `doStream` with the **full** prompt, including prior tool results. Because ZeroClaw keeps its own history, the provider has to send only the delta since its last call: the new user text, or a formatted tool-result message. Sending more would duplicate turns in ZeroClaw's session.
  - **Model awareness.** ZeroClaw's own agent loop, history compaction or tool policy may not know about these "client tools". A model reply containing a call that ZeroClaw considers plain text will be stored in its history as assistant text.
  - **Mismatches.** These are design risks, not verified behavior of ZeroClaw.
- **Reasoning frames.** The gateway's `thinking` frames map to `reasoning-start/-delta/-end`, and `done` maps to `finish`. If the socket closes without `done`, the stream should end with `finishReason.unified: 'interrupted'`. The SDK's `isToolExecutionAllowedFinishReason` gate then suggests incomplete calls are not executed; the exact allowed set was not verified.

### Gaps
- No official AI SDK guidance was found on wrapping a *stateful* chat API (one that keeps its own history) as a `LanguageModel`. The `previousResponseId` precedent applies to OpenAI only, and the docs page I read does not say whether to send only new messages.
- The full allowed set in `isToolExecutionAllowedFinishReason` was not inspected.
- Tool approval for provider-executed calls (the `tool-approval-request` content part) was not explored.

## Prompt-based tool calling without native tools: middleware, @ai-sdk-tool/parser, repair, reliability

### Takeaway
The AI SDK has no built-in middleware for prompt-based tool calling. Its middleware docs point to the community package `@ai-sdk-tool/parser`, which is active and now built for ai 7 / V4, has XML, YAML-in-XML and Hermes-JSON protocols, and streams `tool-input-*` events. The SDK's `repairToolCall` can retry malformed calls. Public evidence that prompt-mode tool calling is as reliable as native function calling is thin and mixed, and the package's own reliability claims are anecdotal.

### Cited Findings
- **`wrapLanguageModel`** applies middleware in the order given: `firstMiddleware(secondMiddleware(yourModel))`. The hooks are `transformParams`, `wrapGenerate` and `wrapStream`, and "Every `LanguageModelV4Middleware` object must set `specificationVersion: 'v4'`." — [AI SDK middleware docs](https://ai-sdk.dev/docs/ai-sdk-core/middleware); hook signatures confirmed in local source `LanguageModelV4Middleware` (`@ai-sdk/provider/dist/index.d.ts` L3690–3765)
- **Built-in middleware** are `extractReasoningMiddleware` (tags such as `<think>`), `extractJsonMiddleware`, `simulateStreamingMiddleware`, `defaultInstructionsMiddleware`, `defaultSettingsMiddleware` and `addToolInputExamplesMiddleware`. None of them adds tool calling — [middleware docs](https://ai-sdk.dev/docs/ai-sdk-core/middleware); all exported by ai 7.0.181 (local source)
- **The docs on `@ai-sdk-tool/parser`.** They say it "extends tool call capabilities to models that don't natively support the OpenAI-style `tools` parameter". They list `createToolMiddleware`, `hermesToolMiddleware` and `gemmaToolMiddleware`, and warn: "Using this middleware on models that support native function calls may result in unintended performance degradation." — [middleware docs](https://ai-sdk.dev/docs/ai-sdk-core/middleware)
- **The package's current README differs from the docs.**
  - It describes "AI SDK middleware for parsing tool calls from models that do not natively support `tools`".
  - Presets: `morphXmlToolMiddleware` (XML with schema-aware coercion), `yamlXmlToolMiddleware`, `hermesToolMiddleware`, `qwen3CoderToolMiddleware`, `glm5ToolMiddleware` and the K-EXAONE presets. Community presets (UI-TARS, Sijawara) live in `@ai-sdk-tool/parser/community`.
  - Build your own with `createToolMiddleware` plus a protocol and `promptStrategy`. Gemma is not mentioned, so the docs' `gemmaToolMiddleware` may be outdated.
  - Source: [minpeter/ai-sdk-tool-call-middleware README](https://github.com/minpeter/ai-sdk-tool-call-middleware)
- **Versions, per the README.**
  - v5.x is npm `latest`, built for AI SDK v7 (`specificationVersion: "v4"`, needs `ai@^7`, Node ≥ 22).
  - v6.x is `@rc`.
  - v4.x targets AI SDK v6. v1–v3 are legacy and unmaintained.
  - It is ESM-only, and the README advises pinning exact versions.
  - Source: [README](https://github.com/minpeter/ai-sdk-tool-call-middleware)
- **Streaming and error handling, per the README.**
  - Stream parsers emit `tool-input-start/-delta/-end` with IDs that match the final `tool-call`.
  - The `interrupted` finish reason is preserved "so incomplete tool calls aren't executed".
  - `onError` and `emitRawToolCallTextOnError` (default `false`) control whether malformed markup reaches the text.
  - It recovers bare `{"name","arguments"}` and fenced JSON blocks.
  - It flags `providerMetadata.toolCallMiddleware.emptyResponse` when a tool-enabled call yields no usable output.
  - `toolChoice: "required"` depends on the provider supporting schema-bearing JSON response formats.
  - Source: [README](https://github.com/minpeter/ai-sdk-tool-call-middleware)
- **Maturity and reliability claims.** About 94 stars, 7 forks and 384 commits, with a codecov badge. In "live runs" against DeepSeek V4 Flash and Kimi K3, `morph-xml` and `yaml-xml` were "the most reliable (no empty responses)". A GLM-5.2 benchmark directory exists, but no results are shown — [README](https://github.com/minpeter/ai-sdk-tool-call-middleware) (self-reported; not independently verified)
- **The SDK's repair hook.**
  - `repairToolCall` (formerly `experimental_repairToolCall`) has the signature `(options: { instructions, messages, toolCall: LanguageModelV4ToolCall, tools, inputSchema({toolName}), error: NoSuchToolError | InvalidToolInputError, abortSignal }) => Promise<LanguageModelV4ToolCall | null>` — (local source `index-CKEJqCzY.d.ts` L4001–4015).
  - It is invoked only for `NoSuchToolError` or `InvalidToolInputError` — (local source `parseToolCall`, `default-stop-condition-*.js` ~L2706).
  - The documented strategies are structured-output repair (`Output.object({ schema: tool.inputSchema })`) and re-asking the model. Returning `null` skips repair. Errors are `NoSuchToolError`, `InvalidToolInputError`, `ToolCallRepairError` and `ToolChoiceViolationError`. `streamText` sends `error` parts where `generateText` throws — [Tools and tool calling](https://ai-sdk.dev/docs/ai-sdk-core/tools-and-tool-calling)
- **Other ai 7 hooks.** `experimental_refineToolInput` refines parsed input per tool. Invalid *dynamic* tool calls become `tool-error` outputs rather than aborting: `invalidToolCalls ... clientToolOutputs.push({ type: "tool-error", ... })` — (local source `index.d.ts` L4459+; `index.js` ~L2186–2195)
- **Native vs prompt reliability.** The Berkeley Function-Calling Leaderboard defines FC as native support and Prompt as a "walk-around ... using model's normal text generation capability". It notes that format-sensitivity tests apply only to prompt-mode models — [BFCL leaderboard](https://gorilla.cs.berkeley.edu/leaderboard.html)
- **Dated paper snapshots show no consistent winner.**
  - In a Sept-2024 snapshot, a prompt-mode GPT-4 entry ranked top (85.79 overall) — [Hammer paper, arXiv 2410.04587](https://arxiv.org/pdf/2410.04587).
  - For Qwen2.5-3B-Instruct, Prompt beat FC on some sub-categories and lost on others — reported in the same search results; the source table is [arXiv 2410.04587](https://arxiv.org/pdf/2410.04587) (not re-verified line by line).

### Inferences
- **Where the middleware sits.** `@ai-sdk-tool/parser` can sit over the custom ZeroClaw provider: `wrapLanguageModel({ model: zeroclawProvider, middleware: morphXmlToolMiddleware })`. It rewrites `params.tools` into prompt text (via `transformParams`), so the provider must then send that text upstream. With a stateful gateway, the tool catalog would have to be re-sent each turn, or injected once and kept in ZeroClaw's history. The package assumes a stateless prompt, so this needs a design decision and a test.
- **The ZeroClaw model may already have its own convention.** ZeroClaw's model is already prompted by ZeroClaw with its own tool conventions and emits native `tool_call` frames for ZeroClaw tools. A second, text-level tool convention layered on top risks format collisions and confusing the model. This is an inferred risk, with no evidence either way.
- **Reliability.** Expect reliability to depend on the model. Mitigate with `repairToolCall` (re-ask), strict `inputSchema` validation, `isStepCount(n)` caps, and failing closed on `interrupted`. There is no source-backed figure for an error rate.

### Gaps
- No independent, current (2026) benchmark compares prompt-based and native tool calling for the same model.
- The package's reported K-EXAONE comparison and its GLM benchmark results were not retrieved.
- I did not confirm whether the current `@ai-sdk-tool/parser` 5.x still exports `gemmaToolMiddleware`; the AI SDK docs and the README disagree.

## AI SDK MCP client: transports, passing tools to streamText, does it need native tool calling?

### Takeaway
In current versions the MCP client lives in the separate package `@ai-sdk/mcp` (`createMCPClient`); ai 7.0.181's main `ai` export list has no MCP client. Its `client.tools()` returns ordinary AI SDK tools, so MCP changes only where tools come from and where they run. The model still has to emit tool calls, natively or through the prompt-parsing middleware above, so MCP does not get around a gateway that lacks a tools field.

### Cited Findings
- **Package and entry point.** The package is `@ai-sdk/mcp` and the function is `createMCPClient`. The current docs page does not mention `experimental_createMCPClient` — [AI SDK MCP tools docs](https://ai-sdk.dev/docs/ai-sdk-core/mcp-tools). In the installed `ai 7.0.181`, no `createMCPClient` or `experimental_createMCPClient` is exported from `ai` (local source: `ai/dist/index.d.ts` export list grepped for "mcp").
- **Transports.**
  - HTTP (recommended): `{ type: 'http', url, headers?, authProvider?, redirect? }` or MCP's `StreamableHTTPClientTransport`.
  - SSE: `{ type: 'sse', url }`.
  - stdio (local only): `StdioMCPTransport` from `@ai-sdk/mcp/mcp-stdio`, or the MCP SDK's `StdioClientTransport`.
  - Custom: implement the `MCPTransport` interface.
  - Experimental: `Experimental_WebMCPTransport` for browser `document.modelContext`.
  - Source: [MCP tools docs](https://ai-sdk.dev/docs/ai-sdk-core/mcp-tools)
- **Getting tools.** `await mcpClient.tools()` returns AI SDK tools that are passed to `streamText({ tools })`. Two modes:
  - Discovery: all tools load, and inputs are typed from the server schemas.
  - Explicit: `tools({ schemas: { name: { inputSchema: z... } } })` loads only the listed tools.
  - Close with `await mcpClient.close()` in `onEnd` for streaming, or in `finally` for non-streaming.
  - Source: [MCP tools docs](https://ai-sdk.dev/docs/ai-sdk-core/mcp-tools)
- **Protocol and safety notes.**
  - The client supports legacy `initialize` servers and stateless MCP `2026-07-28`.
  - `maxRetries` is off by default ("Don't enable them for non-idempotent tools").
  - Tool annotations are "untrusted, server-provided hints"; enforce `toolApproval` yourself.
  - Pin definitions with `fingerprintTools` / `detectToolDrift`.
  - The client "lacks automatic session persistence, resumable streams, and notification handling."
  - Source: [MCP tools docs](https://ai-sdk.dev/docs/ai-sdk-core/mcp-tools)
- **Runtime-schema tools.** `dynamicTool` creates tools whose schemas are known only at runtime, "such as MCP tools without schemas". Their input is `unknown` and must be validated at runtime — [Tools and tool calling](https://ai-sdk.dev/docs/ai-sdk-core/tools-and-tool-calling). `fingerprintTools` and `detectToolDrift` are exported by ai 7.0.181 (local source).
- **No native-tools requirement is stated.** The MCP docs do not say whether the model must support tool calling — [MCP tools docs](https://ai-sdk.dev/docs/ai-sdk-core/mcp-tools). The MCP tools end up in the same `tools` set that becomes `LanguageModelV4CallOptions.tools` (local source), and only a model that emits `tool-call` parts triggers execution.

### Inferences
- **Two meanings of "MCP" in this decision.**
  - (1) The **AI SDK as MCP client**: the model loop in the container calls MCP servers. This still needs a model that can emit tool calls, so with ZeroClaw's tool-less `/ws/chat` it still needs prompt-based parsing.
  - (2) **ZeroClaw as MCP client**: ZeroClaw is configured with MCP servers, which the brief's `config schema` capture of an "MCP" section hints at. ZeroClaw's native tool loop then calls the tools, and the AI SDK only sees provider-executed `tool_call`/`tool_result` frames. Option (2) keeps native function calling but moves execution and the trust boundary into ZeroClaw.
- **Project conflict.** Repo policy (AGENTS.md, owner correction 2026-10-28) says "There is no MCP interface ... replaced by 3tchedFS". Any MCP-based option conflicts with that policy and would need an explicit owner decision. This is a project constraint, not an SDK limitation.

### Gaps
- `@ai-sdk/mcp` is not installed locally, so its version, exports and `MCPTransport` interface were not inspected in source.
- I did not verify whether `createMCPClient` was ever exported from `ai` itself in v5/v6 (historically `experimental_createMCPClient`); this is from memory and not cited.

## Streaming tool calls and json-render specs to an @ai-sdk/svelte Chat

### Takeaway
UI message streams carry tool lifecycle chunks (`tool-input-start/-delta/-available/-error`, `tool-approval-*`, `tool-output-available/-error/-denied`) plus custom `data-*` parts. json-render 0.20 ships an AI SDK bridge: `pipeJsonRender` / `createJsonRenderTransform` turn JSONL patches in text into `data-spec` parts, and `@json-render/svelte` has `buildSpecFromParts` / `getTextFromParts` to rebuild the spec on the client.

### Cited Findings
- **UI message chunk types.** The chunk schema includes `tool-input-start`, `tool-input-delta`, `tool-input-available`, `tool-input-error`, `tool-approval-request`, `tool-approval-response`, `tool-output-available`, `tool-output-error` and `tool-output-denied`, each with optional `providerExecuted`. It also has text, reasoning, `source-url`/`source-document`, `file`, `custom`, `steering-message` and `error` chunks — (local source: `ai/dist/index.js` ~L2855–2990, `uiMessageChunkSchema`)
- **Helpers.** ai 7.0.181 exports `createUIMessageStream`, `createUIMessageStreamResponse`, `pipeUIMessageStreamToResponse`, `readUIMessageStream`, `isDataUIPart`, `isToolUIPart`, `isDynamicToolUIPart` and `getToolOrDynamicToolName`. It also exports these transports: `DefaultChatTransport`, `DirectChatTransport` (in-process, e.g. `new DirectChatTransport({ agent })`), `WebSocketChatTransport` ("multiplexes correlated UI message streams over one persistent WebSocket connection") and `TextStreamChatTransport` — (local source: `ai/dist/index.d.ts`, `index-CKEJqCzY.d.ts` ~L7388–7590)
- **Client-side tools on the Chat.** `onToolCall` is "Intended for automatic client-side tool execution ... call `addToolOutput` without awaiting it". `sendAutomaticallyWhen` resubmits after tool outputs, with helpers `lastAssistantMessageIsCompleteWithToolCalls` / `...WithApprovalResponses`. `@ai-sdk/svelte` exports `Chat` — (local source: `index-CKEJqCzY.d.ts` ~L7078–7110; `@ai-sdk/svelte/dist/index.d.ts`)
- **json-render data part constants.** `SPEC_DATA_PART = "spec"`. "The AI SDK automatically prefixes this with `"data-"` on the wire", so `SPEC_DATA_PART_TYPE = "data-spec"`. Payload `SpecDataPart` is one of:
  - `{ type: "patch", patch: JsonPatch }` — "A single RFC 6902 JSON Patch operation"
  - `{ type: "flat", spec }`
  - `{ type: "nested", spec }`
  - Source: (local source: `@json-render/core/dist/store-utils-CGwRAVOR.d.ts` L741–775)
- **json-render text classification.** `createJsonRenderTransform(): TransformStream<StreamChunk, StreamChunk>` classifies text two ways:
  - "Fence mode (preferred)": lines between `` ```spec `` and `` ``` `` become patches.
  - "Heuristic mode": lines starting with `{` are tested with `parseSpecStreamLine`.
  - "Non-text chunks (tool events, step markers, etc.) are passed through unchanged."
  - `pipeJsonRender(stream)` is the convenience wrapper, used as `writer.merge(pipeJsonRender(result.toUIMessageStream()))` inside `createUIMessageStream`.
  - Source: (local source: same file L709–795)
- **Rebuilding the spec on the client.** `@json-render/svelte` exports `buildSpecFromParts(parts, snapshot?)` ("Build a `Spec` by replaying all spec data parts from a message's parts array") and `getTextFromParts(parts)` — (local source: `@json-render/svelte/dist/utils.svelte.d.ts`)
- **Official docs.**
  - Server pattern: `streamText` with `catalog.prompt({ mode: "inline" })` → `pipeJsonRender(result.toUIMessageStream())` → `createUIMessageStreamResponse`. Standalone mode returns `toTextStreamResponse()`.
  - Client: "render the merged spec once at the **first** `SPEC_DATA_PART_TYPE` position".
  - The docs do not cover returning specs through tool calls.
  - Source: [json-render AI SDK docs](https://json-render.dev/docs/ai-sdk)
- **Stale docs example.** The page's client example uses React (`useJsonRenderMessage`) and older `useChat` helpers (`input`, `handleSubmit`) — [json-render AI SDK docs](https://json-render.dev/docs/ai-sdk). The Svelte equivalents are the local `buildSpecFromParts` / `getTextFromParts`.

### Inferences
- **Specs need no tool calling.** Specs can stream as `data-spec` parts derived from plain text (fenced JSONL), so the UI-rendering half works through a text-only gateway. Run ZeroClaw's text through `pipeJsonRender` after the custom provider's `toUIMessageStream()`. Gateway-run tools appear as `dynamic-tool` parts with `providerExecuted`, and are not re-executed by the browser `Chat`.
- **Tool results as specs.** A tool's result can itself be shown as a spec. Have its output include a spec and write it as a `data-spec` part with `writer.write(...)` inside `createUIMessageStream`. This is a pattern inferred from the APIs; no json-render doc shows it.

### Gaps
- The exact `data-spec` handling inside `buildSpecFromParts` when patches and flat specs are interleaved across multiple steps was not tested.
- The json-render docs did not show a Svelte `Chat` example; the Svelte usage is inferred from exported types only.

## Handling a stateful upstream (server keeps history) under the AI SDK's per-step message model

### Takeaway
The AI SDK is stateless per call: every step of `streamText` passes the full `prompt` (system, user, assistant, tool messages) to `doStream`, and `Chat` resubmits the whole `messages` array. A wrapper around a history-keeping gateway must therefore diff the prompt against what it has already sent per session and transmit only the new tail. The SDK's precedent for this is provider options such as OpenAI's `previousResponseId`.

### Cited Findings
- **Each call carries a standardized prompt.** `LanguageModelV4CallOptions.prompt` is "a standardized prompt type ... **not** the user-facing prompt"; the SDK maps chat messages into it on every call — (local source: `@ai-sdk/provider/dist/index.d.ts` L1479–1487)
- **Loop steps re-call the model with tool results.** After a tool call, the SDK "starts a new generation with the tool result until no tool calls remain or the condition is met". A step is "one model generation plus the execution of any local tools". `stopWhen` defaults to `isStepCount(1)` and "conditions are only evaluated when the last step contains tool results" — [Tools and tool calling](https://ai-sdk.dev/docs/ai-sdk-core/tools-and-tool-calling)
- **ai 7 per-step hooks.** `prepareStep`, `activeTools`, `toolOrder` and `toolCallConcurrency` exist on `streamText` / `generateText` / `ToolLoopAgent` — (local source: `index-CKEJqCzY.d.ts` L4349, L6276)
- **Server-state precedent.** The OpenAI provider exposes `providerOptions.openai.previousResponseId`, `conversation` ("Cannot be used in conjunction with `previousResponseId`") and `store` (default `true`) — [OpenAI provider docs](https://ai-sdk.dev/providers/ai-sdk-providers/openai). With `previous_response_id`, "you send only the new input and reference the prior response's ID". Some users report chain-not-found errors — [OpenAI conversation state](https://developers.openai.com/api/docs/guides/conversation-state.md); [community thread](https://community.openai.com/t/stateful-responses-api-chain-ids-not-persisting-for-follow-up-requests/1360848)

### Inferences
- **Recommended mapping for a ZeroClaw provider (design inference).**
  - Pass the ZeroClaw session key via `providerOptions.zeroclaw.sessionId`, from `Chat` request body → server route.
  - On each `doStream`, send only the messages after the last one the provider recorded as sent. Typically that is the final user message, or tool-result messages on loop steps, serialized into the text convention the model was told to use.
  - Treat the AI SDK message array as a **display/cache copy** and ZeroClaw's history as authoritative.
  - Regenerate, edit or branch on the client cannot be honored without a ZeroClaw rewind/fork operation. Either disable those UI actions or start a new ZeroClaw session.
  - `pruneMessages` (exported by ai 7) can trim what the client keeps, but it does not affect upstream.
- **Drift risk.** If the socket drops mid-step, the gateway and client views diverge. Prefer ending the stream with `interrupted` and, on the next turn, re-syncing from ZeroClaw's history rather than replaying.
- **Where the SDK runs.**
  - **In the container** (Node `streamText`): tools execute in the container's process, and the browser just renders the UI stream.
  - **Browser-only**: client tools would run in the browser through `onToolCall`/`addToolOutput`, which cannot execute inside the container without another channel. The container-side option fits the requirement that tools "execute inside the user's own container".
  - `DirectChatTransport` / `WebSocketChatTransport` (ai 7) are the transport options if no HTTP route is wanted.

### Gaps
- No AI SDK documentation or issue was found describing a recommended pattern for wrapping a third-party stateful chat socket.
- ZeroClaw's `/ws/chat` semantics were not verified (does a client-sent "tool result" turn get recorded as user text? is there a rewind or fork?). Those determine whether the delta-sending approach is coherent.
