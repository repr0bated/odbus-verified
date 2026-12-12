#!/usr/bin/env bash
# Seal/activate-time embedding of the generator reference corpus into Qdrant.
# NEVER run this as a hot-path on a live request — offline/build only.
#
# Requires: Voyage credentials via embedding_model / env, Qdrant gRPC,
# and a host helper that can upsert (op-cognitive tooling). When Voyage or
# Qdrant is absent, generator mode falls back to the static corpus in
# crates/op-cognitive/src/generator_retrieval.rs — do not fail the release.
set -eu
root="$(cd "$(dirname "$0")/.." && pwd)"
manifest="$root/schemas/json-render/generator-reference-corpus.manifest.json"
collection="generator_reference_voyage_4_lite"
model="voyage-4-lite"
dims=1024

mkdir -p "$(dirname "$manifest")"
# Manifest is the seal input; vectors are produced by the host embedding step.
node -e '
const fs = require("fs");
const path = require("path");
const root = process.argv[1];
const chunks = [
  { id: "authoring-skill", source_path: "deploy/config/threetched-skills/default/ui-authoring/SKILL.md", kind: "authoring" },
  { id: "generation-prompt", source_path: "crates/op-plugins/src/state_plugins/json_render_generation.rs", kind: "prompt" },
  { id: "catalog", source_path: "schemas/json-render/popart-generator-catalog.v1.json", kind: "catalog" },
  { id: "upstream-svelte", source_path: "references/upstream/svelte", kind: "reference" },
  { id: "upstream-kit", source_path: "references/upstream/kit", kind: "reference" },
  { id: "upstream-ai", source_path: "references/upstream/ai", kind: "reference" },
  { id: "upstream-chat", source_path: "references/upstream/chat", kind: "reference" },
];
const out = {
  collection: "generator_reference_voyage_4_lite",
  model: "voyage-4-lite",
  dims: 1024,
  ingest_at: "seal_or_activate",
  runtime_ingest: false,
  chunks,
};
fs.writeFileSync(path.join(root, "schemas/json-render/generator-reference-corpus.manifest.json"), JSON.stringify(out, null, 2) + "\n");
console.log("wrote generator-reference-corpus.manifest.json");
' "$root"

if [ "${SKIP_GENERATOR_EMBED:-}" = "1" ]; then
  echo "SKIP_GENERATOR_EMBED=1: manifest only (offline fallback remains available)"
  exit 0
fi

if [ -z "${VOYAGE_API_KEY:-}${COGNITIVE_VOYAGE_API_KEY:-}" ]; then
  echo "no Voyage key: leaving manifest only; generator mode will use static fallback" >&2
  exit 0
fi

echo "Host must embed $manifest into Qdrant collection $collection ($model, ${dims}d) before activate."
echo "This script does not call Voyage/Qdrant from the agent VM (no runtime ingest)."
exit 0
