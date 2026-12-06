import { variables } from "../../../../src/env.ts";
import { validate, handle_issues } from '@sveltejs/kit/internal/env';

const issues = {};

export { variables }

export const dynamic_private_env = {};

export const explicit_public_env = {};

export const rendered_env = {};

explicit_public_env.PUBLIC_WEB3_RPC_URL = void 0;

explicit_public_env.PUBLIC_WEB3_HIRE_ADDRESS = void 0;

explicit_public_env.PUBLIC_WEB3_ANCHOR_ADDRESS = void 0;

explicit_public_env.PUBLIC_WEB3_HIRE_ID = void 0;

explicit_public_env.PUBLIC_WEB3_RECEIPT_HEAD = void 0;

handle_issues(issues);

export function set_env(env) {
	const issues = {};
	
	handle_issues(issues);
}

set_env({});