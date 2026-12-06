import { o as ensure_array_like, y as escape_html } from "../../../chunks/server.js";
import { c as defineRegistry, i as Burst, l as Renderer, n as SpeechBalloon, o as BURSTS, r as ReceiptCard, s as catalogFromSealed, t as comicComponents, u as JsonUIProvider } from "../../../chunks/registry.js";
import "../../../chunks/config.js";
// src/lib/web3/hire-card.ts
var opt = (v) => v === void 0 || v.trim() === "" ? void 0 : v.trim();
/** null when the draft is off (no RPC URL). Throws when it is on but set up wrong. */
function readWeb3Config(env) {
	const rpcUrl = opt(env.PUBLIC_WEB3_RPC_URL);
	if (!rpcUrl) return null;
	if (!/^https?:\/\//.test(rpcUrl)) throw new Error("PUBLIC_WEB3_RPC_URL must be an http(s) URL");
	const hire = opt(env.PUBLIC_WEB3_HIRE_ADDRESS);
	if (!hire) throw new Error("PUBLIC_WEB3_HIRE_ADDRESS is required when PUBLIC_WEB3_RPC_URL is set");
	const id = opt(env.PUBLIC_WEB3_HIRE_ID);
	if (id !== void 0 && !/^[1-9][0-9]*$/.test(id)) throw new Error("PUBLIC_WEB3_HIRE_ID must be a positive integer");
	return {
		rpcUrl,
		hire,
		anchor: opt(env.PUBLIC_WEB3_ANCHOR_ADDRESS),
		hireId: id === void 0 ? void 0 : BigInt(id),
		head: opt(env.PUBLIC_WEB3_RECEIPT_HEAD)
	};
}
// src/lib/web3/HireStatusCard.svelte
function HireStatusCard($$renderer, $$props) {
	$$renderer.component(($$renderer) => {
		function configure() {
			try {
				return {
					config: readWeb3Config({
						PUBLIC_WEB3_RPC_URL: void 0,
						PUBLIC_WEB3_HIRE_ADDRESS: void 0,
						PUBLIC_WEB3_ANCHOR_ADDRESS: void 0,
						PUBLIC_WEB3_HIRE_ID: void 0,
						PUBLIC_WEB3_RECEIPT_HEAD: void 0
					}),
					error: null
				};
			} catch (e) {
				return {
					config: null,
					error: e.message
				};
			}
		}
		const { config, error: configError } = configure();
		let error = configError;
		if (config || error) {
			$$renderer.push(`<!--[0--><section class="hire-card svelte-4lc8gl" aria-label="Hire on the public record (draft)"><p class="banner display svelte-4lc8gl">Draft: live chain read</p> `);
			if (error) $$renderer.push(`<!--[0--><p role="alert">Could not read the hire: ${escape_html(error)}</p>`);
			else $$renderer.push(`<!--[1--><p>Reading the public record…</p>`);
			$$renderer.push(`<!--]--></section>`);
		} else $$renderer.push("<!--[-1-->");
		$$renderer.push(`<!--]-->`);
	});
}
// src/routes/preview/+page.svelte
function _page($$renderer, $$props) {
	$$renderer.component(($$renderer) => {
		const catalog = catalogFromSealed(Object.keys(comicComponents).map((name) => ({
			name,
			props_schema: {},
			slots: ["default"]
		})));
		const { registry } = defineRegistry(catalog, { components: comicComponents });
		const spec = {
			root: "page",
			elements: {
				page: {
					type: "Stack",
					props: {
						direction: "vertical",
						gap: "md"
					},
					children: ["title", "card"]
				},
				title: {
					type: "Heading",
					props: {
						text: "Have I got a deal for you!",
						level: "h1"
					},
					children: []
				},
				card: {
					type: "Card",
					props: {
						title: "Compliance review",
						description: "MEANWHILE, ON THE LOT…"
					},
					children: [
						"pitch",
						"badges",
						"table",
						"actions"
					]
				},
				pitch: {
					type: "Text",
					props: {
						text: "I've got everything you need right here, no need to go searching!",
						variant: "lead"
					},
					children: []
				},
				badges: {
					type: "Stack",
					props: {
						direction: "horizontal",
						gap: "sm"
					},
					children: ["b1", "b2"]
				},
				b1: {
					type: "Badge",
					props: {
						text: "Receipted",
						variant: "default"
					},
					children: []
				},
				b2: {
					type: "Badge",
					props: {
						text: "Warranty 7 days",
						variant: "secondary"
					},
					children: []
				},
				table: {
					type: "Table",
					props: {
						caption: "Sample only",
						columns: ["service", "status"],
						rows: [{
							service: "OSCAL review",
							status: "available"
						}, {
							service: "Fleet audit",
							status: "not available to you"
						}]
					},
					children: []
				},
				actions: {
					type: "Stack",
					props: {
						direction: "horizontal",
						gap: "sm"
					},
					children: ["hire", "notrun"]
				},
				hire: {
					type: "Button",
					props: {
						label: "Shake on it",
						variant: "default"
					},
					children: []
				},
				notrun: {
					type: "Button",
					props: {
						label: "Fleet audit",
						variant: "outline",
						disabled: true
					},
					children: []
				}
			}
		};
		const events = Object.keys(BURSTS);
		$$renderer.push(`<main class="preview svelte-td8e3j"><p class="banner display svelte-td8e3j">Preview: sample data, not a real record</p> `);
		SpeechBalloon($$renderer, {
			text: "Step right up, friend! Don't take my word for it, check the receipt!",
			speaker: "The Business"
		});
		$$renderer.push(`<!----> `);
		JsonUIProvider($$renderer, {
			initialState: {},
			children: ($$renderer) => {
				Renderer($$renderer, {
					spec,
					registry
				});
			},
			$$slots: { default: true }
		});
		$$renderer.push(`<!----> <section class="row svelte-td8e3j"><!--[-->`);
		const each_array = ensure_array_like(events);
		for (let $$index = 0, $$length = each_array.length; $$index < $$length; $$index++) {
			let e = each_array[$$index];
			Burst($$renderer, { event: e });
		}
		$$renderer.push(`<!--]--></section> `);
		ReceiptCard($$renderer, {
			receipt: {
				operation_id: "sample-op",
				outcome: "completed",
				event_id: 42,
				required_capability: "never.shown"
			},
			anchored: true
		});
		$$renderer.push(`<!----> `);
		HireStatusCard($$renderer, {});
		$$renderer.push(`<!----></main>`);
	});
}
export { _page as default };

//# sourceMappingURL=_page.svelte.js.map