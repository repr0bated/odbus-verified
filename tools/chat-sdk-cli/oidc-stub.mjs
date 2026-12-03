// The AI SDK barrel imports @ai-sdk/gateway, which imports @vercel/oidc.
// That package dynamically requires Node built-ins, which an ESM esbuild
// bundle cannot emit. This CLI never calls the Vercel gateway, so the
// token helper is a stub and the openai-compatible provider stays real.
export function getContext() {
  return { headers: {} };
}

export async function getVercelOidcToken() {
  return undefined;
}
