import { readFileSync } from "node:fs";

// The jev plugin's sealed methods are this script's commands. `judge` asks
// TypeSafe System One every question about one state in a single call.
const KEY_FILE = "/etc/op-dbus/secrets/typesafe-api-key";
const ENDPOINT = "https://api.typesafe.ai/v1/systemone";
const MODEL = "jev-latest";
// Same bound as `zcall ask`'s TypeSafe client.
const REQUEST_TIMEOUT_MS = 120_000;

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

// `node index.mjs <command> [request-json]`. Dispatch passes the request as
// argv because its stdin is closed; a smoke test may pipe it on stdin instead.
function readCall(commands, argv) {
  const [command, arg] = argv.slice(2);
  if (!command || !Object.hasOwn(commands, command)) fail(`unknown command: ${command ?? "(none)"}`);
  const piped = stdinText().trim();
  if (piped && arg) fail("request was present on both stdin and argv");
  const raw = piped || arg || "";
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
  return { command, request };
}

function apiKey() {
  let text;
  try {
    text = readFileSync(KEY_FILE, "utf8");
  } catch {
    fail("typesafe key file is absent");
  }
  const key = text.trim();
  if (!key || key.includes("\n") || key.includes("\r")) fail("typesafe key file is empty");
  return key;
}

const COMMANDS = {
  async judge(request) {
    if (!request.state || typeof request.state !== "object" || Array.isArray(request.state)) {
      fail("state must be an object");
    }
    if (!request.questions || typeof request.questions !== "object" || Array.isArray(request.questions)) {
      fail("questions must be an object");
    }
    if (Object.keys(request.questions).length === 0) fail("questions must not be empty");
    const key = apiKey();
    let response;
    try {
      response = await fetch(ENDPOINT, {
        method: "POST",
        headers: {
          authorization: `Bearer ${key}`,
          "content-type": "application/json",
          accept: "application/json",
        },
        body: JSON.stringify({ model: MODEL, state: request.state, questions: request.questions }),
        signal: AbortSignal.timeout(REQUEST_TIMEOUT_MS),
      });
    } catch (error) {
      fail(error && error.name === "TimeoutError" ? "typesafe timed out" : "typesafe request failed");
    }
    if (!response.ok) fail(`typesafe HTTP ${response.status}`);
    let body;
    try {
      body = await response.json();
    } catch {
      fail("typesafe response is not JSON");
    }
    if (!body || typeof body.model !== "string" || !body.model || !body.answers || typeof body.answers !== "object") {
      fail("typesafe response is missing model or answers");
    }
    return { model: body.model, answers: body.answers };
  },
};

const { command, request } = readCall(COMMANDS, process.argv);
try {
  process.stdout.write(`${JSON.stringify(await COMMANDS[command](request))}\n`);
} catch (error) {
  fail(error instanceof Error ? error.message : `jev-cli ${command} failed`);
}
