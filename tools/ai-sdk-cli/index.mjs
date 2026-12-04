import { createOpenAICompatible } from "@ai-sdk/openai-compatible";
import * as sdk from "ai";
import { runSurface } from "../sdk-surface/run.mjs";
import SURFACE from "./surface.json" with { type: "json" };

// The ai_sdk plugin's methods are this surface's commands, generated from the
// AI SDK's own declarations. A model given as a string, the one the UI set,
// resolves through the threetched gateway.
globalThis.AI_SDK_DEFAULT_PROVIDER = createOpenAICompatible({
  name: "threetched-gateway",
  baseURL: "http://127.0.0.1:844/v1",
});

await runSurface(sdk, SURFACE);
