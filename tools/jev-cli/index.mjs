import { readFileSync } from "node:fs";
import SCHEMA from "./schema.json" with { type: "json" };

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
  if (!request.state || typeof request.state !== "object" || Array.isArray(request.state)) {
    fail("state must be an object");
  }
  if (!request.questions || typeof request.questions !== "object" || Array.isArray(request.questions)) {
    fail("questions must be an object");
  }
  if (Object.keys(request.questions).length === 0) fail("questions must not be empty");
  return request;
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

const request = readRequest(process.argv);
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
    body: JSON.stringify({
      model: MODEL,
      state: request.state,
      questions: request.questions,
    }),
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
process.stdout.write(`${JSON.stringify({ model: body.model, answers: body.answers })}\n`);
