import { createOpenAICompatible } from "@ai-sdk/openai-compatible";
import { createMemoryState } from "@chat-adapter/state-memory";
import { createWebAdapter } from "@chat-adapter/web";
import { streamText } from "ai";
import { Chat } from "chat";
import { readFileSync } from "node:fs";

const GATEWAY_BASE = "http://127.0.0.1:844/v1";

const chunkItem = {
  type: "object",
  required: ["type"],
  properties: { type: { type: "string" } },
  additionalProperties: true,
};

const SCHEMA = {
  methods: {
    chat: {
      input: {
        type: "object",
        additionalProperties: false,
        required: ["messages", "model", "provider"],
        properties: {
          messages: { type: "array", items: chunkItem },
          model: { type: "string", minLength: 1 },
          provider: { type: "string", minLength: 1 },
        },
      },
      output: {
        type: "object",
        additionalProperties: false,
        required: ["chunks"],
        properties: {
          chunks: { type: "array", items: chunkItem },
        },
      },
    },
  },
};

function fail(message) {
  process.stderr.write(`${message}\n`);
  process.exit(1);
}

function stdinText() {
  if (process.stdin.isTTY) return "";
  try {
    return readFileSync(0, "utf8");
  } catch {
    return "";
  }
}

function readRequest(argv) {
  const arg = argv[2];
  if (arg === "--schema") {
    process.stdout.write(`${JSON.stringify(SCHEMA)}\n`);
    process.exit(0);
  }
  const piped = stdinText().trim();
  const fromArg = arg ? arg : "";
  if (piped && fromArg) fail("request was present on both stdin and argv");
  const raw = piped || fromArg;
  if (!raw) fail("missing request JSON");
  let request;
  try {
    request = JSON.parse(raw);
  } catch {
    fail("request is not JSON");
  }
  if (!request || typeof request !== "object" || Array.isArray(request)) {
    fail("request must be an object");
  }
  if (!Array.isArray(request.messages)) fail("messages must be an array");
  if (typeof request.model !== "string" || request.model.length === 0) {
    fail("model must be a non-empty string");
  }
  if (typeof request.provider !== "string" || request.provider.length === 0) {
    fail("provider must be a non-empty string");
  }
  return request;
}

function textFromMessages(messages) {
  let text = "";
  for (const message of messages) {
    if (!message || typeof message !== "object") continue;
    if (
      typeof message.delta === "string" &&
      (message.type === "text-delta" || message.type === "reasoning-delta")
    ) {
      text += message.delta;
    } else if (message.type === "text" && typeof message.text === "string") {
      text += message.text;
    } else if (typeof message.content === "string") {
      text += message.content;
    }
  }
  return text;
}

function chunksFromSse(body) {
  const chunks = [];
  for (const line of body.split("\n")) {
    if (!line.startsWith("data: ")) continue;
    const payload = line.slice(6).trim();
    if (!payload || payload === "[DONE]") continue;
    chunks.push(JSON.parse(payload));
  }
  return chunks;
}

const request = readRequest(process.argv);
if (request.messages.length === 0) {
  process.stdout.write("[]\n");
  process.exit(0);
}

const gateway = createOpenAICompatible({
  name: "threetched-gateway",
  baseURL: GATEWAY_BASE,
});
const model = gateway.chatModel(request.model);
const prompt = textFromMessages(request.messages) || " ";

const bot = new Chat({
  userName: "sdk",
  logger: "error",
  adapters: {
    web: createWebAdapter({
      userName: "sdk",
      getUser: () => ({ id: "local" }),
    }),
  },
  state: createMemoryState(),
});

bot.onDirectMessage(async (thread, message) => {
  const result = streamText({
    model,
    prompt: message.text || prompt,
  });
  await thread.post(result.textStream);
});

try {
  const response = await bot.webhooks.web(
    new Request("http://127.0.0.1/chat", {
      method: "POST",
      headers: { "content-type": "application/json" },
      body: JSON.stringify({
        id: "cli",
        messages: [
          {
            id: "user-1",
            role: "user",
            parts: [{ type: "text", text: prompt }],
          },
        ],
      }),
    }),
  );
  const body = await response.text();
  if (!response.ok) fail(body.trim() || `chat webhook status ${response.status}`);
  process.stdout.write(`${JSON.stringify(chunksFromSse(body))}\n`);
} catch (error) {
  const message = error instanceof Error ? error.message : "gateway call failed";
  fail(message);
}
