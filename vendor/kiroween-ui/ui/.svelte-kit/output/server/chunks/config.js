import { defineEnvVars } from "@sveltejs/kit/env";
import { handle_issues } from "@sveltejs/kit/internal/env";
// src/env.ts
var optional = (description) => ({
	public: true,
	static: true,
	description,
	schema: (v) => v
});
var variables = defineEnvVars({
	PUBLIC_WEB3_RPC_URL: optional("Draft hire card: JSON-RPC URL for read-only eth_call (unset = card off)"),
	PUBLIC_WEB3_HIRE_ADDRESS: optional("Draft hire card: HireContract address (required when the RPC URL is set)"),
	PUBLIC_WEB3_ANCHOR_ADDRESS: optional("Draft hire card: EtchedAnchor address (read from HireContract.anchor() when unset)"),
	PUBLIC_WEB3_HIRE_ID: optional("Draft hire card: hire id to show (latest hire when unset)"),
	PUBLIC_WEB3_RECEIPT_HEAD: optional("Draft hire card: receipt head to check (the hire's work head when unset)")
});
// .svelte-kit/generated/build/env/config.js
var issues = {};
var dynamic_private_env = {};
var explicit_public_env = {};
var rendered_env = {};
explicit_public_env.PUBLIC_WEB3_RPC_URL = void 0;
explicit_public_env.PUBLIC_WEB3_HIRE_ADDRESS = void 0;
explicit_public_env.PUBLIC_WEB3_ANCHOR_ADDRESS = void 0;
explicit_public_env.PUBLIC_WEB3_HIRE_ID = void 0;
explicit_public_env.PUBLIC_WEB3_RECEIPT_HEAD = void 0;
handle_issues(issues);
function set_env(env) {
	handle_issues({});
}
export { variables as a, set_env as i, explicit_public_env as n, rendered_env as r, dynamic_private_env as t };

//# sourceMappingURL=config.js.map