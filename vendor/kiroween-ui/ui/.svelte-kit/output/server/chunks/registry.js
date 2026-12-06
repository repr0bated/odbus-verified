import { a as element, d as hasContext, f as setContext, h as attr, i as derived, n as attr_style, o as ensure_array_like, t as attr_class, u as getContext, v as run, y as escape_html } from "./server.js";
import { t as onDestroy } from "./index-server.js";
import { createDirectiveRegistry, createStateStore, defineCatalog, defineSchema, evaluateVisibility, executeAction, getByPath, isDevtoolsActive, nextActionDispatchId, notifyActionDispatch, notifyActionSettle, resolveAction, resolveActionParam, resolveBindings, resolveElementProps, resolveRepeatItemStatePath, resolveRepeatStatePath, runValidation, subscribeDevtoolsActive } from "@json-render/core";
import { flattenToPointers } from "@json-render/core/store-utils";
import { z } from "zod";
// node_modules/@json-render/svelte/dist/contexts/StateProvider.svelte
var STATE_KEY = Symbol.for("json-render-state");
function getStateContext() {
	const ctx = getContext(STATE_KEY);
	if (!ctx) throw new Error("getStateContext must be called within a StateProvider");
	return ctx;
}
/**
* Two-way helper for `$bindState` / `$bindItem` bindings.
* Mirrors `useBoundProp` from React packages.
*/
function getBoundProp(propValue, bindingPath) {
	const context = getStateContext();
	return {
		get current() {
			return propValue();
		},
		set current(value) {
			const path = bindingPath();
			if (path) context.set(path, value);
		}
	};
}
function StateProvider($$renderer, $$props) {
	$$renderer.component(($$renderer) => {
		let { store, initialState = {}, onStateChange, children } = $$props;
		const internalStore = createStateStore(initialState);
		function activeStore() {
			return store ?? internalStore;
		}
		let model = activeStore().getSnapshot();
		initialState && Object.keys(initialState).length > 0 && flattenToPointers(initialState);
		setContext(STATE_KEY, {
			get state() {
				return model;
			},
			get: (path) => activeStore().get(path),
			getSnapshot: () => activeStore().getSnapshot(),
			set: (path, value) => {
				const currentStore = activeStore();
				const prev = currentStore.getSnapshot();
				currentStore.set(path, value);
				const next = currentStore.getSnapshot();
				model = next;
				if (!store && next !== prev) onStateChange?.([{
					path,
					value
				}]);
			},
			update: (updates) => {
				const currentStore = activeStore();
				const prev = currentStore.getSnapshot();
				currentStore.update(updates);
				const next = currentStore.getSnapshot();
				model = next;
				if (!store && next !== prev) {
					const changes = [];
					for (const [path, value] of Object.entries(updates)) if (getByPath(prev, path) !== value) changes.push({
						path,
						value
					});
					if (changes.length > 0) onStateChange?.(changes);
				}
			}
		});
		children?.($$renderer);
		$$renderer.push(`<!---->`);
	});
}
// node_modules/@json-render/svelte/dist/contexts/VisibilityProvider.svelte
var VISIBILITY_KEY = Symbol.for("json-render-visibility");
function VisibilityProvider($$renderer, $$props) {
	$$renderer.component(($$renderer) => {
		let { children } = $$props;
		const stateCtx = getStateContext();
		setContext(VISIBILITY_KEY, {
			get ctx() {
				return { stateModel: stateCtx.state };
			},
			isVisible: (condition) => {
				return evaluateVisibility(condition, { stateModel: stateCtx.state });
			}
		});
		children?.($$renderer);
		$$renderer.push(`<!---->`);
	});
}
// node_modules/@json-render/svelte/dist/contexts/ValidationProvider.svelte
var VALIDATION_KEY = Symbol.for("json-render-validation");
/**
* Get validation context if present.
*/
function getOptionalValidationContext() {
	return hasContext(VALIDATION_KEY) ? getContext(VALIDATION_KEY) : null;
}
function ValidationProvider($$renderer, $$props) {
	$$renderer.component(($$renderer) => {
		let { customFunctions = {}, children } = $$props;
		const stateCtx = getStateContext();
		let fieldStates = {};
		let fieldConfigs = {};
		const validate = (path, config) => {
			const segments = path.split("/").filter(Boolean);
			let value = stateCtx.state;
			for (const seg of segments) if (value != null && typeof value === "object") value = value[seg];
			else {
				value = void 0;
				break;
			}
			const result = runValidation(config, {
				value,
				stateModel: stateCtx.state,
				customFunctions
			});
			fieldStates = {
				...fieldStates,
				[path]: {
					touched: fieldStates[path]?.touched ?? true,
					validated: true,
					result
				}
			};
			return result;
		};
		const touch = (path) => {
			fieldStates = {
				...fieldStates,
				[path]: {
					...fieldStates[path],
					touched: true,
					validated: fieldStates[path]?.validated ?? false,
					result: fieldStates[path]?.result ?? null
				}
			};
		};
		const clear = (path) => {
			const { [path]: _, ...rest } = fieldStates;
			fieldStates = rest;
		};
		const validateAll = () => {
			let allValid = true;
			for (const [path, config] of Object.entries(fieldConfigs)) if (!validate(path, config).valid) allValid = false;
			return allValid;
		};
		const registerField = (path, config) => {
			fieldConfigs = {
				...fieldConfigs,
				[path]: config
			};
		};
		setContext(VALIDATION_KEY, {
			get customFunctions() {
				return customFunctions;
			},
			get fieldStates() {
				return fieldStates;
			},
			validate,
			touch,
			clear,
			validateAll,
			registerField
		});
		children?.($$renderer);
		$$renderer.push(`<!---->`);
	});
}
globalThis.Date;
var SvelteSet = globalThis.Set;
globalThis.Map;
globalThis.URL;
globalThis.URLSearchParams;
// node_modules/@json-render/svelte/dist/contexts/ActionProvider.svelte
var ACTION_KEY = Symbol.for("json-render-actions");
function getActionContext() {
	const ctx = getContext(ACTION_KEY);
	if (!ctx) throw new Error("getActionContext must be called within an ActionProvider");
	return ctx;
}
/**
* Props for ConfirmDialog component
*/
/** The confirmation config */
/** Called when confirmed */
/** Called when cancelled */
/**
* Generate a unique ID for use with the "$id" token.
*/
var idCounter = 0;
function generateUniqueId() {
	idCounter += 1;
	return `${Date.now()}-${idCounter}`;
}
/**
* Deep-resolve dynamic value references within an object.
*/
function deepResolveValue(value, get) {
	if (value === null || value === void 0) return value;
	if (value === "$id") return generateUniqueId();
	if (typeof value === "object" && !Array.isArray(value)) {
		const obj = value;
		const keys = Object.keys(obj);
		if (keys.length === 1 && typeof obj.$state === "string") return get(obj.$state);
		if (keys.length === 1 && "$id" in obj) return generateUniqueId();
	}
	if (Array.isArray(value)) return value.map((item) => deepResolveValue(item, get));
	if (typeof value === "object") {
		const resolved = {};
		for (const [key, val] of Object.entries(value)) resolved[key] = deepResolveValue(val, get);
		return resolved;
	}
	return value;
}
function ActionProvider($$renderer, $$props) {
	$$renderer.component(($$renderer) => {
		let { handlers = {}, navigate, children } = $$props;
		const stateCtx = getStateContext();
		const validation = getOptionalValidationContext();
		let registeredHandlers = {};
		let loadingActions = new SvelteSet();
		let pendingConfirmation = null;
		const execute = async (binding) => {
			const resolved = resolveAction(binding, stateCtx.getSnapshot());
			const dispatchId = nextActionDispatchId();
			const dispatchedAt = Date.now();
			notifyActionDispatch({
				id: dispatchId,
				name: resolved.action,
				params: resolved.params,
				at: dispatchedAt
			});
			let __ok = true;
			let __error = void 0;
			try {
				if (resolved.action === "setState" && resolved.params) {
					const statePath = resolved.params.statePath;
					const value = resolved.params.value;
					if (statePath) stateCtx.set(statePath, value);
					return;
				}
				if (resolved.action === "pushState" && resolved.params) {
					const statePath = resolved.params.statePath;
					const rawValue = resolved.params.value;
					if (statePath) {
						const resolvedValue = deepResolveValue(rawValue, stateCtx.get);
						const arr = stateCtx.get(statePath) ?? [];
						stateCtx.set(statePath, [...arr, resolvedValue]);
						const clearStatePath = resolved.params.clearStatePath;
						if (clearStatePath) stateCtx.set(clearStatePath, "");
					}
					return;
				}
				if (resolved.action === "removeState" && resolved.params) {
					const statePath = resolved.params.statePath;
					const index = resolved.params.index;
					if (statePath !== void 0 && index !== void 0) {
						const arr = stateCtx.get(statePath) ?? [];
						stateCtx.set(statePath, arr.filter((_, i) => i !== index));
					}
					return;
				}
				if (resolved.action === "validateForm") {
					if (!validation?.validateAll) {
						console.warn("validateForm action was dispatched but no ValidationProvider is connected. Ensure ValidationProvider is rendered inside the provider tree.");
						return;
					}
					const valid = validation.validateAll();
					const errors = {};
					for (const [path, fieldState] of Object.entries(validation.fieldStates)) if (fieldState.result && !fieldState.result.valid) errors[path] = fieldState.result.errors;
					const statePath = resolved.params?.statePath || "/formValidation";
					stateCtx.set(statePath, {
						valid,
						errors
					});
					return;
				}
				if (resolved.action === "push" && resolved.params) {
					const screen = resolved.params.screen;
					if (screen) {
						const currentScreen = stateCtx.get("/currentScreen");
						const navStack = stateCtx.get("/navStack") ?? [];
						if (currentScreen) stateCtx.set("/navStack", [...navStack, currentScreen]);
						else stateCtx.set("/navStack", [...navStack, ""]);
						stateCtx.set("/currentScreen", screen);
					}
					return;
				}
				if (resolved.action === "pop") {
					const navStack = stateCtx.get("/navStack") ?? [];
					if (navStack.length > 0) {
						const previousScreen = navStack[navStack.length - 1];
						stateCtx.set("/navStack", navStack.slice(0, -1));
						if (previousScreen) stateCtx.set("/currentScreen", previousScreen);
						else stateCtx.set("/currentScreen", void 0);
					}
					return;
				}
				const handler = registeredHandlers[resolved.action] ?? handlers[resolved.action];
				if (!handler) {
					console.warn(`No handler registered for action: ${resolved.action}`);
					return;
				}
				if (resolved.confirm) return new Promise((resolve, reject) => {
					pendingConfirmation = {
						action: resolved,
						handler,
						resolve: () => {
							pendingConfirmation = null;
							resolve();
						},
						reject: () => {
							pendingConfirmation = null;
							reject(/* @__PURE__ */ new Error("Action cancelled"));
						}
					};
				}).then(async () => {
					loadingActions.add(resolved.action);
					try {
						await executeAction({
							action: resolved,
							handler,
							setState: stateCtx.set,
							navigate,
							executeAction: async (binding) => {
								await execute(binding);
							}
						});
					} finally {
						loadingActions.delete(resolved.action);
					}
				});
				loadingActions.add(resolved.action);
				try {
					await executeAction({
						action: resolved,
						handler,
						setState: stateCtx.set,
						navigate,
						executeAction: async (binding) => {
							await execute(binding);
						}
					});
				} finally {
					loadingActions.delete(resolved.action);
				}
			} catch (err) {
				__ok = false;
				__error = err;
				throw err;
			} finally {
				const now = Date.now();
				notifyActionSettle({
					id: dispatchId,
					name: resolved.action,
					ok: __ok,
					at: now,
					durationMs: now - dispatchedAt,
					error: __error
				});
			}
		};
		setContext(ACTION_KEY, {
			get handlers() {
				return {
					...handlers,
					...registeredHandlers
				};
			},
			get loadingActions() {
				return loadingActions;
			},
			get pendingConfirmation() {
				return pendingConfirmation;
			},
			execute,
			confirm: () => {
				pendingConfirmation?.resolve();
			},
			cancel: () => {
				pendingConfirmation?.reject();
			},
			registerHandler: (name, handler) => {
				registeredHandlers = {
					...registeredHandlers,
					[name]: handler
				};
			}
		});
		children?.($$renderer);
		$$renderer.push(`<!---->`);
	});
}
// node_modules/@json-render/svelte/dist/contexts/RepeatScopeProvider.svelte
var REPEAT_SCOPE_KEY = Symbol("json-render-repeat-scope");
function getRepeatScope() {
	return getContext(REPEAT_SCOPE_KEY) ?? null;
}
function RepeatScopeProvider($$renderer, $$props) {
	$$renderer.component(($$renderer) => {
		let { item, index, basePath, children } = $$props;
		setContext(REPEAT_SCOPE_KEY, {
			get item() {
				return item;
			},
			get index() {
				return index;
			},
			get basePath() {
				return basePath;
			}
		});
		children($$renderer);
		$$renderer.push(`<!---->`);
	});
}
// node_modules/@json-render/svelte/dist/contexts/FunctionsContextProvider.svelte
var FUNCTIONS_KEY = Symbol.for("json-render-functions");
var EMPTY_FUNCTIONS = {};
function getFunctions() {
	return getContext(FUNCTIONS_KEY)?.functions ?? EMPTY_FUNCTIONS;
}
function FunctionsContextProvider($$renderer, $$props) {
	$$renderer.component(($$renderer) => {
		let { functions, children } = $$props;
		setContext(FUNCTIONS_KEY, { get functions() {
			return functions ?? EMPTY_FUNCTIONS;
		} });
		children?.($$renderer);
		$$renderer.push(`<!---->`);
	});
}
// node_modules/@json-render/svelte/dist/contexts/DirectivesContextProvider.svelte
var DIRECTIVES_KEY = Symbol.for("json-render-directives");
function getDirectives() {
	return getContext(DIRECTIVES_KEY)?.registry;
}
function DirectivesContextProvider($$renderer, $$props) {
	$$renderer.component(($$renderer) => {
		let { directives, children } = $$props;
		let registry = derived(() => directives ? createDirectiveRegistry(directives) : void 0);
		setContext(DIRECTIVES_KEY, { get registry() {
			return registry();
		} });
		children?.($$renderer);
		$$renderer.push(`<!---->`);
	});
}
// node_modules/@json-render/svelte/dist/schema.js
/**
* The schema for @json-render/svelte
*
* Defines:
* - Spec: A flat tree of elements with keys, types, props, and children references
* - Catalog: Components with props schemas, and optional actions
*/
var schema = defineSchema((s) => ({
	spec: s.object({
		/** Root element key */
		root: s.string(),
		/** Flat map of elements by key */
		elements: s.record(s.object({
			/** Component type from catalog */
			type: s.ref("catalog.components"),
			/** Component props */
			props: s.propsOf("catalog.components"),
			/** Child element keys (flat reference) */
			children: s.array(s.string()),
			/** Visibility condition */
			visible: {
				...s.any(),
				...s.optional()
			},
			/** Repeat children from a state array */
			repeat: {
				...s.any(),
				...s.optional()
			}
		}))
	}),
	catalog: s.object({
		/** Component definitions */
		components: s.map({
			/** Zod schema for component props */
			props: s.zod(),
			/** Slots for this component. Use ['default'] for children, or named slots like ['header', 'footer'] */
			slots: s.array(s.string()),
			/** Description for AI generation hints */
			description: s.string(),
			/** Example prop values used in prompt examples (auto-generated from Zod schema if omitted) */
			example: s.any()
		}),
		/** Action definitions (optional) */
		actions: s.map({
			/** Zod schema for action params */
			params: s.zod(),
			/** Description for AI generation hints */
			description: s.string()
		})
	})
}), {
	builtInActions: [
		{
			name: "setState",
			description: "Update a value in the state model at the given statePath. Params: { statePath: string, value: any }"
		},
		{
			name: "pushState",
			description: "Append an item to an array in state. Params: { statePath: string, value: any, clearStatePath?: string }. Value can contain {\"$state\":\"/path\"} refs and \"$id\" for auto IDs."
		},
		{
			name: "removeState",
			description: "Remove an item from an array in state by index. Params: { statePath: string, index: number }"
		},
		{
			name: "validateForm",
			description: "Validate all registered form fields and write the result to state. Params: { statePath?: string }. Defaults to /formValidation. Result: { valid: boolean, errors: Record<string, string[]> }."
		}
	],
	defaultRules: [
		"CRITICAL INTEGRITY CHECK: Before outputting ANY element that references children, you MUST have already output (or will output) each child as its own element. If an element has children: ['a', 'b'], then elements 'a' and 'b' MUST exist. A missing child element causes that entire branch of the UI to be invisible.",
		"SELF-CHECK: After generating all elements, mentally walk the tree from root. Every key in every children array must resolve to a defined element. If you find a gap, output the missing element immediately.",
		"REQUIRED FIELDS: Every element MUST include a \"children\" array. Leaf elements (text, badges, inputs, images) use an empty array: \"children\": []. Omitting \"children\" fails validation.",
		"CRITICAL: The \"visible\" field goes on the ELEMENT object, NOT inside \"props\". Correct: {\"type\":\"<ComponentName>\",\"props\":{},\"visible\":{\"$state\":\"/tab\",\"eq\":\"home\"},\"children\":[...]}.",
		"CRITICAL: The \"on\" field goes on the ELEMENT object, NOT inside \"props\". Use on.press, on.change, on.submit etc. NEVER put action/actionParams inside props.",
		"When the user asks for a UI that displays data (e.g. blog posts, products, users), ALWAYS include a state field with realistic sample data. The state field is a top-level field on the spec (sibling of root/elements).",
		"When building repeating content backed by a state array (e.g. posts, products, items), use the \"repeat\" field on a container element. Example: { \"type\": \"<ContainerComponent>\", \"props\": {}, \"repeat\": { \"statePath\": \"/posts\", \"key\": \"id\" }, \"children\": [\"post-card\"] }. For a nested list stored on the enclosing item, use \"repeat\": { \"statePath\": { \"$item\": \"comments\" }, \"key\": \"id\" }. The $item statePath form is valid only inside another repeat. Replace <ContainerComponent> with an appropriate component from the AVAILABLE COMPONENTS list. Inside repeated children, use { \"$item\": \"field\" } to read a field from the current item, and { \"$index\": true } for the current array index. For two-way binding to an item field use { \"$bindItem\": \"completed\" }. Do NOT hardcode individual elements for each array item.",
		"Design with visual hierarchy: use container components to group content, heading components for section titles, proper spacing, and status indicators. ONLY use components from the AVAILABLE COMPONENTS list.",
		"For data-rich UIs, use multi-column layout components if available. For forms and single-column content, use vertical layout components. ONLY use components from the AVAILABLE COMPONENTS list.",
		"Always include realistic, professional-looking sample data. For blogs include 3-4 posts with varied titles, authors, dates, categories. For products include names, prices, images. Never leave data empty."
	]
});
// node_modules/@json-render/svelte/dist/utils.svelte.js
/**
* Extract and join all text content from a message's parts array.
*/
function getTextFromParts(parts) {
	return parts.filter((p) => p.type === "text" && typeof p.text === "string").map((p) => p.text.trim()).filter(Boolean).join("\n\n");
}
// node_modules/@json-render/svelte/dist/ConfirmDialog.svelte
function ConfirmDialog($$renderer, $$props) {
	$$renderer.component(($$renderer) => {
		let { confirm, onConfirm, onCancel } = $$props;
		let isDanger = derived(() => confirm.variant === "danger");
		$$renderer.push(`<div class="overlay svelte-mma5e"><div class="dialog svelte-mma5e"><h3 class="title svelte-mma5e">${escape_html(confirm.title)}</h3> <p class="message svelte-mma5e">${escape_html(confirm.message)}</p> <div class="buttons svelte-mma5e"><button class="cancel-btn svelte-mma5e">${escape_html(confirm.cancelLabel ?? "Cancel")}</button> <button${attr_class("confirm-btn svelte-mma5e", void 0, { "danger": isDanger() })}>${escape_html(confirm.confirmLabel ?? "Confirm")}</button></div></div></div>`);
	});
}
// node_modules/@json-render/svelte/dist/ConfirmDialogManager.svelte
function ConfirmDialogManager($$renderer, $$props) {
	$$renderer.component(($$renderer) => {
		const actionCtx = getActionContext();
		let pendingConfirmation = derived(() => actionCtx.pendingConfirmation);
		if (pendingConfirmation()?.action.confirm) {
			$$renderer.push("<!--[0-->");
			ConfirmDialog($$renderer, {
				confirm: pendingConfirmation().action.confirm,
				onConfirm: actionCtx.confirm,
				onCancel: actionCtx.cancel
			});
		} else $$renderer.push("<!--[-1-->");
		$$renderer.push(`<!--]-->`);
	});
}
// node_modules/@json-render/svelte/dist/JsonUIProvider.svelte
function JsonUIProvider($$renderer, $$props) {
	let { store, initialState = {}, handlers = {}, navigate, validationFunctions = {}, functions, directives, onStateChange, children } = $$props;
	StateProvider($$renderer, {
		store,
		initialState,
		onStateChange,
		children: ($$renderer) => {
			VisibilityProvider($$renderer, {
				children: ($$renderer) => {
					ValidationProvider($$renderer, {
						customFunctions: validationFunctions,
						children: ($$renderer) => {
							ActionProvider($$renderer, {
								handlers,
								navigate,
								children: ($$renderer) => {
									FunctionsContextProvider($$renderer, {
										functions,
										children: ($$renderer) => {
											DirectivesContextProvider($$renderer, {
												directives,
												children: ($$renderer) => {
													children($$renderer);
													$$renderer.push(`<!----> `);
													ConfirmDialogManager($$renderer, {});
													$$renderer.push(`<!---->`);
												},
												$$slots: { default: true }
											});
										},
										$$slots: { default: true }
									});
								},
								$$slots: { default: true }
							});
						},
						$$slots: { default: true }
					});
				},
				$$slots: { default: true }
			});
		},
		$$slots: { default: true }
	});
}
// node_modules/@json-render/svelte/dist/RepeatChildren.svelte
function RepeatChildren($$renderer, $$props) {
	$$renderer.component(($$renderer) => {
		let { element, spec, registry, loading = false, fallback } = $$props;
		const stateCtx = getStateContext();
		const parentScope = getRepeatScope();
		let statePath = derived(() => {
			const resolved = resolveRepeatStatePath(element.repeat.statePath, parentScope?.basePath);
			if (resolved === void 0) console.warn("[json-render/svelte] $item in repeat.statePath used outside of a repeat scope");
			return resolved;
		});
		let items = derived(() => statePath() === void 0 ? [] : getByPath(stateCtx.state, statePath()) ?? []);
		$$renderer.push(`<!--[-->`);
		const each_array = ensure_array_like(items());
		for (let index = 0, $$length = each_array.length; index < $$length; index++) {
			let itemValue = each_array[index];
			const basePath = resolveRepeatItemStatePath(statePath(), index);
			if (element.children) {
				$$renderer.push("<!--[0-->");
				RepeatScopeProvider($$renderer, {
					item: itemValue,
					index,
					basePath,
					children: ($$renderer) => {
						$$renderer.push(`<!--[-->`);
						const each_array_1 = ensure_array_like(element.children);
						for (let $$index = 0, $$length = each_array_1.length; $$index < $$length; $$index++) {
							let childKey = each_array_1[$$index];
							if (spec.elements[childKey]) {
								$$renderer.push("<!--[0-->");
								ElementRenderer($$renderer, {
									element: spec.elements[childKey],
									elementKey: childKey,
									spec,
									registry,
									loading,
									fallback
								});
							} else if (!loading) $$renderer.push(`<!--[1-->${escape_html(console.warn(`[json-render] Missing element "${childKey}" referenced as child of "${element.type}". This element will not render.`))}`);
							else $$renderer.push("<!--[-1-->");
							$$renderer.push(`<!--]-->`);
						}
						$$renderer.push(`<!--]-->`);
					},
					$$slots: { default: true }
				});
			} else $$renderer.push("<!--[-1-->");
			$$renderer.push(`<!--]-->`);
		}
		$$renderer.push(`<!--]-->`);
	});
}
// node_modules/@json-render/svelte/dist/ElementRenderer.svelte
function ElementRenderer($$renderer, $$props) {
	$$renderer.component(($$renderer) => {
		/** Spec key for this element. Used by the devtools picker. */
		let { element, elementKey, spec, registry, loading = false, fallback } = $$props;
		let devtoolsActive = isDevtoolsActive();
		const unsubDevtools = subscribeDevtoolsActive(() => {
			devtoolsActive = isDevtoolsActive();
		});
		onDestroy(unsubDevtools);
		const stateCtx = getStateContext();
		const actionCtx = getActionContext();
		const repeatScope = getRepeatScope();
		const functions = getFunctions();
		const directives = getDirectives();
		let fullCtx = derived(() => repeatScope ? {
			stateModel: stateCtx.state,
			repeatItem: repeatScope.item,
			repeatIndex: repeatScope.index,
			repeatBasePath: repeatScope.basePath,
			functions,
			directives
		} : {
			stateModel: stateCtx.state,
			functions,
			directives
		});
		let isVisible = derived(() => element.visible === void 0 ? true : evaluateVisibility(element.visible, fullCtx()));
		let rawProps = derived(() => element.props);
		let resolvedProps = derived(() => resolveElementProps(rawProps(), fullCtx()));
		let elementBindings = derived(() => resolveBindings(rawProps(), fullCtx()));
		let resolvedElement = derived(() => resolvedProps() !== element.props ? {
			...element,
			props: resolvedProps()
		} : element);
		let Component = derived(() => registry[resolvedElement().type] ?? fallback);
		function emit(eventName) {
			const binding = element.on?.[eventName];
			if (!binding) return;
			const actionBindings = Array.isArray(binding) ? binding : [binding];
			for (const b of actionBindings) {
				if (!b.params) {
					actionCtx.execute(b);
					continue;
				}
				const resolved = {};
				for (const [key, val] of Object.entries(b.params)) resolved[key] = resolveActionParam(val, fullCtx());
				actionCtx.execute({
					...b,
					params: resolved
				});
			}
		}
		function on(eventName) {
			const binding = element.on?.[eventName];
			if (!binding) return {
				emit: () => {},
				shouldPreventDefault: false,
				bound: false
			};
			return {
				emit: () => emit(eventName),
				shouldPreventDefault: (Array.isArray(binding) ? binding : [binding]).some((b) => b.preventDefault),
				bound: true
			};
		}
		if (isVisible() && Component()) {
			$$renderer.push("<!--[0-->");
			{
				function failed($$renderer) {}
				$$renderer.boundary({ failed }, ($$renderer) => {
					$$renderer.push(`<!--[-->`);
					if (devtoolsActive && elementKey) {
						$$renderer.push(`<!--[0--><span${attr("data-jr-key", elementKey)} style="display:contents">`);
						if (Component()) {
							$$renderer.push("<!--[-->");
							Component()($$renderer, {
								element: resolvedElement(),
								bindings: elementBindings(),
								loading,
								on,
								emit,
								children: ($$renderer) => {
									if (resolvedElement().repeat) {
										$$renderer.push("<!--[0-->");
										RepeatChildren($$renderer, {
											element: resolvedElement(),
											spec,
											registry,
											loading,
											fallback
										});
									} else if (resolvedElement().children) {
										$$renderer.push(`<!--[1--><!--[-->`);
										const each_array = ensure_array_like(resolvedElement().children);
										for (let $$index = 0, $$length = each_array.length; $$index < $$length; $$index++) {
											let childKey = each_array[$$index];
											if (spec.elements[childKey]) {
												$$renderer.push("<!--[0-->");
												ElementRenderer($$renderer, {
													element: spec.elements[childKey],
													elementKey: childKey,
													spec,
													registry,
													loading,
													fallback
												});
											} else if (!loading) $$renderer.push(`<!--[1-->${escape_html(console.warn(`[json-render] Missing element "${childKey}" referenced as child of "${resolvedElement().type}". This element will not render.`))}`);
											else $$renderer.push("<!--[-1-->");
											$$renderer.push(`<!--]-->`);
										}
										$$renderer.push(`<!--]-->`);
									} else $$renderer.push("<!--[-1-->");
									$$renderer.push(`<!--]-->`);
								},
								$$slots: { default: true }
							});
							$$renderer.push("<!--]-->");
						} else {
							$$renderer.push("<!--[!-->");
							$$renderer.push("<!--]-->");
						}
						$$renderer.push(`</span>`);
					} else {
						$$renderer.push("<!--[-1-->");
						if (Component()) {
							$$renderer.push("<!--[-->");
							Component()($$renderer, {
								element: resolvedElement(),
								bindings: elementBindings(),
								loading,
								on,
								emit,
								children: ($$renderer) => {
									if (resolvedElement().repeat) {
										$$renderer.push("<!--[0-->");
										RepeatChildren($$renderer, {
											element: resolvedElement(),
											spec,
											registry,
											loading,
											fallback
										});
									} else if (resolvedElement().children) {
										$$renderer.push(`<!--[1--><!--[-->`);
										const each_array_1 = ensure_array_like(resolvedElement().children);
										for (let $$index_1 = 0, $$length = each_array_1.length; $$index_1 < $$length; $$index_1++) {
											let childKey = each_array_1[$$index_1];
											if (spec.elements[childKey]) {
												$$renderer.push("<!--[0-->");
												ElementRenderer($$renderer, {
													element: spec.elements[childKey],
													elementKey: childKey,
													spec,
													registry,
													loading,
													fallback
												});
											} else if (!loading) $$renderer.push(`<!--[1-->${escape_html(console.warn(`[json-render] Missing element "${childKey}" referenced as child of "${resolvedElement().type}". This element will not render.`))}`);
											else $$renderer.push("<!--[-1-->");
											$$renderer.push(`<!--]-->`);
										}
										$$renderer.push(`<!--]-->`);
									} else $$renderer.push("<!--[-1-->");
									$$renderer.push(`<!--]-->`);
								},
								$$slots: { default: true }
							});
							$$renderer.push("<!--]-->");
						} else {
							$$renderer.push("<!--[!-->");
							$$renderer.push("<!--]-->");
						}
					}
					$$renderer.push(`<!--]-->`);
					$$renderer.push(`<!--]-->`);
				});
			}
		} else $$renderer.push("<!--[-1-->");
		$$renderer.push(`<!--]-->`);
	});
}
// node_modules/@json-render/svelte/dist/Renderer.svelte
function Renderer($$renderer, $$props) {
	$$renderer.component(($$renderer) => {
		let { spec, registry, loading = false, fallback } = $$props;
		let rootElement = derived(() => spec?.root ? spec.elements[spec.root] : void 0);
		if (spec && rootElement()) {
			$$renderer.push("<!--[0-->");
			ElementRenderer($$renderer, {
				element: rootElement(),
				elementKey: spec.root,
				spec,
				registry,
				loading,
				fallback
			});
		} else $$renderer.push("<!--[-1-->");
		$$renderer.push(`<!--]-->`);
	});
}
// node_modules/@json-render/svelte/dist/renderer.js
/**
* Create a registry from a catalog with Svelte components and/or actions.
*
* Components must accept `BaseComponentProps` as their props interface.
*
* @example
* ```ts
* import { defineRegistry } from "@json-render/svelte";
* import Card from "./components/Card.svelte";
* import Button from "./components/Button.svelte";
* import { myCatalog } from "./catalog";
*
* const { registry, handlers } = defineRegistry(myCatalog, {
*   components: {
*     Card,
*     Button,
*   },
*   actions: {
*     submit: async (params, setState) => {
*       // handle action
*     },
*   },
* });
* ```
*/
function defineRegistry(_catalog, options) {
	const registry = {};
	if (options.components) for (const [name, componentFn] of Object.entries(options.components)) registry[name] = (_, props) => componentFn(_, {
		get props() {
			return props.element.props;
		},
		get children() {
			return props.children;
		},
		get emit() {
			return props.emit;
		},
		get on() {
			return props.on;
		},
		get bindings() {
			return props.bindings;
		},
		get loading() {
			return props.loading;
		}
	});
	const actionMap = options.actions ? Object.entries(options.actions) : [];
	const handlers = (getSetState, getState) => {
		const result = {};
		for (const [name, actionFn] of actionMap) result[name] = async (params) => {
			const setState = getSetState();
			const state = getState();
			if (setState) await actionFn(params, setState, state);
		};
		return result;
	};
	const executeAction = async (actionName, params, setState, state = {}) => {
		const entry = actionMap.find(([name]) => name === actionName);
		if (entry) await entry[1](params, setState, state);
		else console.warn(`Unknown action: ${actionName}`);
	};
	return {
		registry,
		handlers,
		executeAction
	};
}
// src/lib/catalog/sealed-catalog.ts
function catalogFromSealed(components) {
	const entries = {};
	for (const c of components) {
		if (!c?.name || typeof c.name !== "string") continue;
		entries[c.name] = {
			props: z.fromJSONSchema(c.props_schema),
			slots: Array.isArray(c.slots) ? c.slots : [],
			description: typeof c.description === "string" ? c.description : ""
		};
	}
	return defineCatalog(schema, { components: entries });
}
// src/lib/comic/bursts.ts
var BURSTS = {
	call_written: {
		word: "ZAP!",
		label: "Call sent",
		color: "blue"
	},
	receipt_returned: {
		word: "KA-CHUNK!",
		label: "Receipt returned",
		color: "yellow"
	},
	contract_accepted: {
		word: "CHING!",
		label: "Contract accepted",
		color: "yellow"
	},
	head_anchored: {
		word: "POW!",
		label: "Anchored on the public record",
		color: "red"
	},
	receipt_verified: {
		word: "BAM!",
		label: "Receipt verified against the public record",
		color: "red"
	},
	candidate_registered: {
		word: "ZING!",
		label: "New component registered for review",
		color: "blue"
	},
	host_refused: {
		word: "BONK!",
		label: "The host refused the call",
		color: "red"
	}
};
function burstFor(event) {
	return BURSTS[event];
}
// src/lib/canvas/registry/Accordion.svelte
function Accordion($$renderer, $$props) {
	$$renderer.component(($$renderer) => {
		let { props } = $$props;
		$$renderer.push(`<div class="acc"><!--[-->`);
		const each_array = ensure_array_like(props.items ?? []);
		for (let i = 0, $$length = each_array.length; i < $$length; i++) {
			let it = each_array[i];
			$$renderer.push(`<details class="panel item svelte-1jm2o6y"${attr("name", props.type === "single" ? "acc" : void 0)}><summary class="display svelte-1jm2o6y">${escape_html(it.title ?? "")}</summary><p>${escape_html(it.content ?? "")}</p></details>`);
		}
		$$renderer.push(`<!--]--></div>`);
	});
}
// src/lib/canvas/registry/Alert.svelte
function Alert($$renderer, $$props) {
	$$renderer.component(($$renderer) => {
		let { props } = $$props;
		$$renderer.push(`<div${attr_class("panel alert ben-day svelte-15rhilq", void 0, {
			"blue": props.type === "info",
			"yellow": props.type === "warning"
		})}${attr("role", props.type === "error" ? "alert" : "status")}>`);
		if (props.title) $$renderer.push(`<!--[0--><strong class="display">${escape_html(props.title)}</strong>`);
		else $$renderer.push("<!--[-1-->");
		$$renderer.push(`<!--]--> <p class="bubble svelte-15rhilq">${escape_html(props.message)}</p></div>`);
	});
}
// src/lib/canvas/registry/Avatar.svelte
function Avatar($$renderer, $$props) {
	$$renderer.component(($$renderer) => {
		let { props } = $$props;
		const initials = derived(() => (props.name ?? "?").split(/\s+/).map((w) => w[0] ?? "").join("").slice(0, 2).toUpperCase());
		$$renderer.push(`<span class="avatar display svelte-13st131"${attr("data-size", props.size ?? "md")}${attr("title", props.name)}>`);
		if (props.src) $$renderer.push(`<!--[0--><img${attr("src", props.src)}${attr("alt", props.name)} class="svelte-13st131"/>`);
		else $$renderer.push(`<!--[-1-->${escape_html(initials())}`);
		$$renderer.push(`<!--]--></span>`);
	});
}
// src/lib/canvas/registry/Badge.svelte
function Badge($$renderer, $$props) {
	$$renderer.component(($$renderer) => {
		let { props } = $$props;
		$$renderer.push(`<span class="badge display svelte-9b8q2x"${attr("data-variant", props.variant ?? "default")}>${escape_html(props.text)}</span>`);
	});
}
// src/lib/canvas/registry/feed-path.ts
/** True for the read-only feed branch of the state store. */
function isFeedPath(p) {
	return !!p && (p === "/plugins" || p.startsWith("/plugins/"));
}
// src/lib/canvas/registry/bind.ts
/**
* Two-way binding for inputs, limited to local view state. Feed data under /plugins is
* read-only (requirement 6b.5): a binding into it reads but never writes.
*/
function localBind(value, path) {
	const bound = getBoundProp(value, path);
	return {
		get current() {
			return bound.current;
		},
		set current(v) {
			if (isFeedPath(path())) return;
			bound.current = v;
		}
	};
}
// src/lib/canvas/registry/ButtonGroup.svelte
function ButtonGroup($$renderer, $$props) {
	$$renderer.component(($$renderer) => {
		let { props, bindings, emit } = $$props;
		const v = localBind(() => props.selected ?? "", () => bindings?.selected);
		$$renderer.push(`<div class="grp svelte-e6yfx5" role="group"><!--[-->`);
		const each_array = ensure_array_like(props.buttons ?? []);
		for (let $$index = 0, $$length = each_array.length; $$index < $$length; $$index++) {
			let b = each_array[$$index];
			$$renderer.push(`<button type="button" class="display svelte-e6yfx5"${attr("aria-pressed", v.current === b.value)}>${escape_html(b.label ?? b.value)}</button>`);
		}
		$$renderer.push(`<!--]--></div>`);
	});
}
// src/lib/comic/Burst.svelte
function Burst($$renderer, $$props) {
	$$renderer.component(($$renderer) => {
		let { event } = $$props;
		const b = derived(() => burstFor(event));
		$$renderer.push(`<div class="burst display svelte-k6umpz"${attr("data-color", b().color)}${attr("data-long", b().word.length > 6)} role="status"${attr("aria-label", b().label)}><span class="word svelte-k6umpz" aria-hidden="true">${escape_html(b().word)}</span></div>`);
	});
}
// src/lib/canvas/registry/Burst.svelte
function Burst_1($$renderer, $$props) {
	$$renderer.component(($$renderer) => {
		let { props } = $$props;
		Burst($$renderer, { event: props.event });
	});
}
// src/lib/catalog/runnable.ts
/** Keys that carry capability or grant information. Never rendered. */
var CAPABILITY_KEY = /^(required_capability|capability|capabilities|capability_id|held_capabilities|grants?|grant_id|currently_granted)$/i;
/**
* Remove every capability or grant field, at any depth, from a value before it is rendered.
* Arrays and objects are copied; the input is not changed.
*/
function stripCapabilities(value) {
	if (Array.isArray(value)) return value.map((v) => stripCapabilities(v));
	if (value && typeof value === "object") {
		const out = {};
		for (const [k, v] of Object.entries(value)) {
			if (CAPABILITY_KEY.test(k)) continue;
			out[k] = stripCapabilities(v);
		}
		return out;
	}
	return value;
}
// src/lib/comic/ReceiptCard.svelte
function ReceiptCard($$renderer, $$props) {
	$$renderer.component(($$renderer) => {
		let { receipt, anchored = false } = $$props;
		const r = derived(() => stripCapabilities(receipt));
		$$renderer.push(`<article class="panel receipt svelte-158jlbf"><header class="display svelte-158jlbf">Receipt</header> <dl class="svelte-158jlbf"><dt class="svelte-158jlbf">Operation</dt><dd class="svelte-158jlbf">${escape_html(r().operation_id ?? "—")}</dd> <dt class="svelte-158jlbf">Outcome</dt><dd class="svelte-158jlbf">${escape_html(r().outcome === "outcome_unknown" ? "Unknown, not retried" : r().outcome ?? "—")}</dd> <dt class="svelte-158jlbf">Event</dt><dd class="svelte-158jlbf">${escape_html(r().event_id ?? "—")}</dd></dl> `);
		if (anchored) $$renderer.push(`<!--[0--><div class="stamp display svelte-158jlbf" aria-label="On the public record">On the record</div>`);
		else $$renderer.push("<!--[-1-->");
		$$renderer.push(`<!--]--></article>`);
	});
}
// src/lib/canvas/registry/ReceiptCard.svelte
function ReceiptCard_1($$renderer, $$props) {
	$$renderer.component(($$renderer) => {
		let { props } = $$props;
		ReceiptCard($$renderer, {
			receipt: props.receipt,
			anchored: props.anchored ?? false
		});
	});
}
// src/lib/comic/SpeechBalloon.svelte
function SpeechBalloon($$renderer, $$props) {
	let { text, speaker = "" } = $$props;
	$$renderer.push(`<figure class="balloon svelte-pshh8q"><blockquote class="svelte-pshh8q">${escape_html(text)}</blockquote> `);
	if (speaker) $$renderer.push(`<!--[0--><figcaption class="display svelte-pshh8q">${escape_html(speaker)}</figcaption>`);
	else $$renderer.push("<!--[-1-->");
	$$renderer.push(`<!--]--></figure>`);
}
// src/lib/canvas/registry/SpeechBalloon.svelte
function SpeechBalloon_1($$renderer, $$props) {
	$$renderer.component(($$renderer) => {
		let { props } = $$props;
		SpeechBalloon($$renderer, {
			text: props.text,
			speaker: props.speaker ?? ""
		});
	});
}
// src/lib/canvas/registry/Button.svelte
function Button($$renderer, $$props) {
	$$renderer.component(($$renderer) => {
		let { props, emit } = $$props;
		$$renderer.push(`<button type="button" class="btn display svelte-q46cx0"${attr("data-variant", props.variant ?? "default")}${attr("disabled", props.disabled ?? false, true)}>${escape_html(props.label)}</button>`);
	});
}
// src/lib/canvas/registry/Card.svelte
function Card($$renderer, $$props) {
	$$renderer.component(($$renderer) => {
		let { props, children } = $$props;
		$$renderer.push(`<section${attr_class("panel card svelte-u46jsi", void 0, { "centered": props.centered })}${attr("data-width", props.maxWidth ?? "full")}>`);
		if (props.title) $$renderer.push(`<!--[0--><h3 class="display svelte-u46jsi">${escape_html(props.title)}</h3>`);
		else $$renderer.push("<!--[-1-->");
		$$renderer.push(`<!--]--> `);
		if (props.description) $$renderer.push(`<!--[0--><p class="narration svelte-u46jsi">${escape_html(props.description)}</p>`);
		else $$renderer.push("<!--[-1-->");
		$$renderer.push(`<!--]--> `);
		children?.($$renderer);
		$$renderer.push(`<!----></section>`);
	});
}
// src/lib/canvas/registry/Carousel.svelte
function Carousel($$renderer, $$props) {
	$$renderer.component(($$renderer) => {
		let { props } = $$props;
		let i = 0;
		const items = derived(() => props.items ?? []);
		if (items().length) $$renderer.push(`<!--[0--><div class="panel car"><div class="slide"><strong class="display">${escape_html(items()[i]?.title ?? "")}</strong><p>${escape_html(items()[i]?.description ?? "")}</p></div><div class="nav svelte-uc9yiu"><button type="button" aria-label="Previous" class="svelte-uc9yiu">◀</button><span>${escape_html(1)} / ${escape_html(items().length)}</span><button type="button" aria-label="Next" class="svelte-uc9yiu">▶</button></div></div>`);
		else $$renderer.push("<!--[-1-->");
		$$renderer.push(`<!--]-->`);
	});
}
// src/lib/canvas/registry/Checkbox.svelte
function Checkbox($$renderer, $$props) {
	$$renderer.component(($$renderer) => {
		let { props, bindings } = $$props;
		const v = localBind(() => props.checked ?? false, () => bindings?.checked);
		$$renderer.push(`<label class="row svelte-qk90gd"><input type="checkbox"${attr("name", props.name)}${attr("checked", v.current ?? false, true)} class="svelte-qk90gd"/> <span class="label svelte-qk90gd">${escape_html(props.label ?? props.name)}</span></label>`);
	});
}
// src/lib/canvas/registry/Collapsible.svelte
function Collapsible($$renderer, $$props) {
	$$renderer.component(($$renderer) => {
		let { props, children } = $$props;
		let open = run(() => props.defaultOpen ?? false);
		$$renderer.push(`<details class="panel col svelte-1wu0oas"${attr("open", open, true)}><summary class="display svelte-1wu0oas">${escape_html(props.title)}</summary>`);
		children?.($$renderer);
		$$renderer.push(`<!----></details>`);
	});
}
// src/lib/canvas/registry/Dialog.svelte
function Dialog($$renderer, $$props) {
	$$renderer.component(($$renderer) => {
		let { props, children } = $$props;
		const state = getStateContext();
		if (derived(() => Boolean(props.openPath && state.get(props.openPath)))()) {
			$$renderer.push(`<!--[0--><div class="scrim svelte-zzmsng" role="presentation"><div class="panel dlg svelte-zzmsng" role="dialog" aria-modal="true"${attr("aria-label", props.title)}><h3 class="display">${escape_html(props.title)}</h3>`);
			if (props.description) $$renderer.push(`<!--[0--><p>${escape_html(props.description)}</p>`);
			else $$renderer.push("<!--[-1-->");
			$$renderer.push(`<!--]-->`);
			children?.($$renderer);
			$$renderer.push(`<!----></div></div>`);
		} else $$renderer.push("<!--[-1-->");
		$$renderer.push(`<!--]-->`);
	});
}
// src/lib/canvas/registry/Drawer.svelte
function Drawer($$renderer, $$props) {
	$$renderer.component(($$renderer) => {
		let { props, children } = $$props;
		const state = getStateContext();
		if (derived(() => Boolean(props.openPath && state.get(props.openPath)))()) {
			$$renderer.push(`<!--[0--><div class="scrim svelte-fgx15x" role="presentation"><div class="panel dlg drawer svelte-fgx15x" role="dialog" aria-modal="true"${attr("aria-label", props.title)}><h3 class="display">${escape_html(props.title)}</h3>`);
			if (props.description) $$renderer.push(`<!--[0--><p>${escape_html(props.description)}</p>`);
			else $$renderer.push("<!--[-1-->");
			$$renderer.push(`<!--]-->`);
			children?.($$renderer);
			$$renderer.push(`<!----></div></div>`);
		} else $$renderer.push("<!--[-1-->");
		$$renderer.push(`<!--]-->`);
	});
}
// src/lib/canvas/registry/DropdownMenu.svelte
function DropdownMenu($$renderer, $$props) {
	$$renderer.component(($$renderer) => {
		let { props, bindings, emit } = $$props;
		localBind(() => props.value ?? "", () => bindings?.value);
		$$renderer.push(`<div class="dd svelte-3xw43i"><button type="button" class="display svelte-3xw43i"${attr("aria-expanded", false)}>${escape_html(props.label)} ▾</button>`);
		$$renderer.push("<!--[-1-->");
		$$renderer.push(`<!--]--></div>`);
	});
}
// src/lib/canvas/registry/Grid.svelte
function Grid($$renderer, $$props) {
	$$renderer.component(($$renderer) => {
		let { props, children } = $$props;
		$$renderer.push(`<div class="grid svelte-1e41md8"${attr_style("", { "grid-template-columns": `repeat(${Math.max(1, Math.min(6, props.columns ?? 2))}, minmax(0, 1fr))` })}>`);
		children?.($$renderer);
		$$renderer.push(`<!----></div>`);
	});
}
// src/lib/canvas/registry/Heading.svelte
function Heading($$renderer, $$props) {
	$$renderer.component(($$renderer) => {
		let { props } = $$props;
		const level = derived(() => [
			"h1",
			"h2",
			"h3",
			"h4"
		].includes(props.level ?? "") ? props.level : "h2");
		element($$renderer, level(), () => {
			$$renderer.push(` class="display heading svelte-c7xuti"`);
		}, () => {
			$$renderer.push(`${escape_html(props.text)}`);
		});
	});
}
// src/lib/canvas/registry/Image.svelte
function Image($$renderer, $$props) {
	$$renderer.component(($$renderer) => {
		let { props } = $$props;
		$$renderer.push(`<img class="panel img svelte-mvhowf"${attr("src", props.src)}${attr("alt", props.alt ?? "")}${attr("width", props.width ?? void 0)}${attr("height", props.height ?? void 0)}/>`);
	});
}
// src/lib/canvas/registry/Input.svelte
function Input($$renderer, $$props) {
	$$renderer.component(($$renderer) => {
		let { props, bindings } = $$props;
		const v = localBind(() => props.value ?? "", () => bindings?.value);
		$$renderer.push(`<label class="field svelte-l1j7vw"><span class="label svelte-l1j7vw">${escape_html(props.label ?? props.name)}</span><input${attr("name", props.name)}${attr("type", props.type ?? "text")}${attr("placeholder", props.placeholder ?? "")}${attr("value", v.current ?? "")} class="svelte-l1j7vw"/></label>`);
	});
}
// src/lib/canvas/registry/Link.svelte
function Link($$renderer, $$props) {
	$$renderer.component(($$renderer) => {
		let { props } = $$props;
		const safe = derived(() => typeof props.href === "string" && (props.href.startsWith("/") || props.href.startsWith("#")) ? props.href : void 0);
		if (safe()) $$renderer.push(`<!--[0--><a class="link svelte-e9fqhg"${attr("href", safe())}>${escape_html(props.label)}</a>`);
		else $$renderer.push(`<!--[-1--><span class="link off svelte-e9fqhg">${escape_html(props.label)}</span>`);
		$$renderer.push(`<!--]-->`);
	});
}
// src/lib/canvas/registry/Pagination.svelte
function Pagination($$renderer, $$props) {
	$$renderer.component(($$renderer) => {
		let { props, bindings, emit } = $$props;
		const p = localBind(() => props.page ?? 1, () => bindings?.page);
		$$renderer.push(`<nav class="pg svelte-1kwkaqk" aria-label="Pages"><button type="button"${attr("disabled", (p.current ?? 1) <= 1, true)} class="svelte-1kwkaqk">◀</button><span class="display">${escape_html(p.current)} / ${escape_html(props.totalPages)}</span><button type="button"${attr("disabled", (p.current ?? 1) >= (props.totalPages ?? 1), true)} class="svelte-1kwkaqk">▶</button></nav>`);
	});
}
// src/lib/canvas/registry/Popover.svelte
function Popover($$renderer, $$props) {
	$$renderer.component(($$renderer) => {
		let { props } = $$props;
		$$renderer.push(`<span class="pop svelte-951g8f"><button type="button" class="display svelte-951g8f"${attr("aria-expanded", false)}>${escape_html(props.trigger)}</button>`);
		$$renderer.push("<!--[-1-->");
		$$renderer.push(`<!--]--></span>`);
	});
}
// src/lib/canvas/registry/Progress.svelte
function Progress($$renderer, $$props) {
	$$renderer.component(($$renderer) => {
		let { props } = $$props;
		const pct = derived(() => Math.max(0, Math.min(100, (props.value ?? 0) / (props.max || 100) * 100)));
		$$renderer.push(`<div class="progress svelte-n2bsf" role="progressbar"${attr("aria-valuenow", props.value)}${attr("aria-valuemax", props.max ?? 100)}${attr("aria-label", props.label ?? "Progress")}><div class="fill ben-day svelte-n2bsf"${attr_style("", { width: `${pct()}%` })}></div></div>`);
	});
}
// src/lib/canvas/registry/Radio.svelte
function Radio($$renderer, $$props) {
	$$renderer.component(($$renderer) => {
		let { props, bindings } = $$props;
		const v = localBind(() => props.value ?? "", () => bindings?.value);
		const opts = derived(() => (props.options ?? []).map((o) => typeof o === "string" ? {
			label: o,
			value: o
		} : {
			label: o.label ?? o.value,
			value: o.value
		}));
		$$renderer.push(`<fieldset class="field svelte-7q9ajp"><legend class="label svelte-7q9ajp">${escape_html(props.label ?? props.name)}</legend><!--[-->`);
		const each_array = ensure_array_like(opts());
		for (let $$index = 0, $$length = each_array.length; $$index < $$length; $$index++) {
			let o = each_array[$$index];
			$$renderer.push(`<label><input type="radio"${attr("name", props.name)}${attr("value", o.value)}${attr("checked", v.current === o.value, true)} class="svelte-7q9ajp"/> ${escape_html(o.label)}</label>`);
		}
		$$renderer.push(`<!--]--></fieldset>`);
	});
}
// src/lib/canvas/registry/Select.svelte
function Select($$renderer, $$props) {
	$$renderer.component(($$renderer) => {
		let { props, bindings } = $$props;
		const v = localBind(() => props.value ?? "", () => bindings?.value);
		const opts = derived(() => (props.options ?? []).map((o) => typeof o === "string" ? {
			label: o,
			value: o
		} : {
			label: o.label ?? o.value,
			value: o.value
		}));
		$$renderer.push(`<label class="field svelte-18utfo4"><span class="label svelte-18utfo4">${escape_html(props.label ?? props.name)}</span>`);
		$$renderer.select({
			name: props.name,
			value: v.current ?? "",
			onchange: (e) => v.current = e.currentTarget.value,
			class: ""
		}, ($$renderer) => {
			if (props.placeholder) {
				$$renderer.push("<!--[0-->");
				$$renderer.option({
					value: "",
					disabled: true
				}, ($$renderer) => {
					$$renderer.push(`${escape_html(props.placeholder)}`);
				});
			} else $$renderer.push("<!--[-1-->");
			$$renderer.push(`<!--]--><!--[-->`);
			const each_array = ensure_array_like(opts());
			for (let $$index = 0, $$length = each_array.length; $$index < $$length; $$index++) {
				let o = each_array[$$index];
				$$renderer.option({ value: o.value }, ($$renderer) => {
					$$renderer.push(`${escape_html(o.label)}`);
				});
			}
			$$renderer.push(`<!--]-->`);
		}, "svelte-18utfo4");
		$$renderer.push(`</label>`);
	});
}
// src/lib/canvas/registry/Separator.svelte
function Separator($$renderer, $$props) {
	$$renderer.component(($$renderer) => {
		let { props } = $$props;
		$$renderer.push(`<hr${attr_class("sep svelte-16f99qt", void 0, { "vertical": props.orientation === "vertical" })}/>`);
	});
}
// src/lib/canvas/registry/Skeleton.svelte
function Skeleton($$renderer, $$props) {
	$$renderer.component(($$renderer) => {
		let { props } = $$props;
		$$renderer.push(`<div${attr_class("skel ben-day yellow svelte-4v7dzb", void 0, { "rounded": props.rounded })} aria-hidden="true"${attr_style("", {
			width: props.width ?? "100%",
			height: props.height ?? "1.2rem"
		})}></div>`);
	});
}
// src/lib/canvas/registry/Slider.svelte
function Slider($$renderer, $$props) {
	$$renderer.component(($$renderer) => {
		let { props, bindings } = $$props;
		const v = localBind(() => props.value ?? props.min ?? 0, () => bindings?.value);
		$$renderer.push(`<label class="field svelte-1lvth91"><span class="label svelte-1lvth91">${escape_html(props.label ?? "")} ${escape_html(v.current)}</span><input type="range"${attr("min", props.min ?? 0)}${attr("max", props.max ?? 100)}${attr("step", props.step ?? 1)}${attr("value", v.current ?? 0)} class="svelte-1lvth91"/></label>`);
	});
}
// src/lib/canvas/registry/Spinner.svelte
function Spinner($$renderer, $$props) {
	$$renderer.component(($$renderer) => {
		let { props } = $$props;
		$$renderer.push(`<span class="display spinner svelte-1a6kxnv" role="status">${escape_html(props.label ?? "On it!")}</span>`);
	});
}
// src/lib/canvas/registry/Stack.svelte
function Stack($$renderer, $$props) {
	$$renderer.component(($$renderer) => {
		let { props, children } = $$props;
		$$renderer.push(`<div class="stack svelte-1n3zhbs"${attr_style("", {
			"flex-direction": props.direction === "horizontal" ? "row" : "column",
			"align-items": props.align ?? "stretch",
			"justify-content": props.justify ?? "flex-start",
			gap: props.gap === "lg" ? "1.5rem" : props.gap === "sm" ? "0.5rem" : "1rem"
		})}>`);
		children?.($$renderer);
		$$renderer.push(`<!----></div>`);
	});
}
// src/lib/canvas/registry/Switch.svelte
function Switch($$renderer, $$props) {
	$$renderer.component(($$renderer) => {
		let { props, bindings } = $$props;
		const v = localBind(() => props.checked ?? false, () => bindings?.checked);
		$$renderer.push(`<label class="row svelte-d8gk30"><input type="checkbox" role="switch"${attr("name", props.name)}${attr("checked", v.current ?? false, true)} class="svelte-d8gk30"/> <span class="label svelte-d8gk30">${escape_html(props.label ?? props.name)}</span></label>`);
	});
}
// src/lib/canvas/registry/Table.svelte
function Table($$renderer, $$props) {
	$$renderer.component(($$renderer) => {
		let { props } = $$props;
		const cols = derived(() => (props.columns ?? []).map((c) => typeof c === "string" ? {
			key: c,
			label: c
		} : {
			key: c.key ?? "",
			label: c.label ?? c.header ?? c.key ?? ""
		}));
		const rows = derived(() => stripCapabilities(props.rows ?? []));
		const cell = (r, i, key) => String((Array.isArray(r) ? r[i] : r[key]) ?? "");
		$$renderer.push(`<table class="panel tbl svelte-12998qc">`);
		if (props.caption) $$renderer.push(`<!--[0--><caption class="display">${escape_html(props.caption)}</caption>`);
		else $$renderer.push("<!--[-1-->");
		$$renderer.push(`<!--]--><thead><tr><!--[-->`);
		const each_array = ensure_array_like(cols());
		for (let $$index = 0, $$length = each_array.length; $$index < $$length; $$index++) {
			let c = each_array[$$index];
			$$renderer.push(`<th class="display svelte-12998qc">${escape_html(c.label)}</th>`);
		}
		$$renderer.push(`<!--]--></tr></thead><tbody><!--[-->`);
		const each_array_1 = ensure_array_like(rows());
		for (let ri = 0, $$length = each_array_1.length; ri < $$length; ri++) {
			let r = each_array_1[ri];
			$$renderer.push(`<tr><!--[-->`);
			const each_array_2 = ensure_array_like(cols());
			for (let ci = 0, $$length = each_array_2.length; ci < $$length; ci++) {
				let c = each_array_2[ci];
				$$renderer.push(`<td class="svelte-12998qc">${escape_html(cell(r, ci, c.key))}</td>`);
			}
			$$renderer.push(`<!--]--></tr>`);
		}
		$$renderer.push(`<!--]--></tbody></table>`);
	});
}
// src/lib/canvas/registry/Tabs.svelte
function Tabs($$renderer, $$props) {
	$$renderer.component(($$renderer) => {
		let { props, children } = $$props;
		let current = run(() => props.value ?? props.defaultValue ?? props.tabs?.[0]?.value ?? "");
		$$renderer.push(`<div class="tabs"><div role="tablist" class="list svelte-1608pr4"><!--[-->`);
		const each_array = ensure_array_like(props.tabs ?? []);
		for (let $$index = 0, $$length = each_array.length; $$index < $$length; $$index++) {
			let t = each_array[$$index];
			$$renderer.push(`<button type="button" role="tab" class="display svelte-1608pr4"${attr("aria-selected", t.value === current)}>${escape_html(t.label ?? t.value)}</button>`);
		}
		$$renderer.push(`<!--]--></div> <div role="tabpanel" class="panel">`);
		children?.($$renderer);
		$$renderer.push(`<!----></div></div>`);
	});
}
// src/lib/canvas/registry/Textarea.svelte
function Textarea($$renderer, $$props) {
	$$renderer.component(($$renderer) => {
		let { props, bindings } = $$props;
		const v = localBind(() => props.value ?? "", () => bindings?.value);
		$$renderer.push(`<label class="field svelte-1sjhyly"><span class="label svelte-1sjhyly">${escape_html(props.label ?? props.name)}</span><textarea${attr("name", props.name)}${attr("rows", props.rows ?? 4)}${attr("placeholder", props.placeholder ?? "")} class="svelte-1sjhyly">`);
		const $$body = escape_html(v.current ?? "");
		if ($$body) $$renderer.push(`${$$body}`);
		$$renderer.push(`</textarea></label>`);
	});
}
// src/lib/canvas/registry/Text.svelte
function Text($$renderer, $$props) {
	$$renderer.component(($$renderer) => {
		let { props } = $$props;
		$$renderer.push(`<p${attr_class("text svelte-1h79w8f", void 0, {
			"muted": props.variant === "muted",
			"lead": props.variant === "lead"
		})}>${escape_html(props.text)}</p>`);
	});
}
// src/lib/canvas/registry/ToggleGroup.svelte
function ToggleGroup($$renderer, $$props) {
	$$renderer.component(($$renderer) => {
		let { props, bindings, emit } = $$props;
		const v = localBind(() => props.value ?? "", () => bindings?.value);
		$$renderer.push(`<div class="grp svelte-s5ey3h" role="group"><!--[-->`);
		const each_array = ensure_array_like(props.items ?? []);
		for (let $$index = 0, $$length = each_array.length; $$index < $$length; $$index++) {
			let it = each_array[$$index];
			$$renderer.push(`<button type="button" class="display svelte-s5ey3h"${attr("aria-pressed", v.current === it.value)}>${escape_html(it.label ?? it.value)}</button>`);
		}
		$$renderer.push(`<!--]--></div>`);
	});
}
// src/lib/canvas/registry/Toggle.svelte
function Toggle($$renderer, $$props) {
	$$renderer.component(($$renderer) => {
		let { props, bindings, emit } = $$props;
		const v = localBind(() => props.pressed ?? false, () => bindings?.pressed);
		$$renderer.push(`<button type="button" class="tg display svelte-xssffo"${attr("aria-pressed", v.current ?? false)}>${escape_html(props.label)}</button>`);
	});
}
// src/lib/canvas/registry/Tooltip.svelte
function Tooltip($$renderer, $$props) {
	$$renderer.component(($$renderer) => {
		let { props } = $$props;
		$$renderer.push(`<button type="button" class="tip svelte-154thht">${escape_html(props.text)}<span class="bubble svelte-154thht" role="tooltip">${escape_html(props.content)}</span></button>`);
	});
}
// src/lib/canvas/registry/index.ts
/** Pop-art implementations of every sealed json_render catalog component, by sealed name. */
var comicComponents = {
	Burst: Burst_1,
	ReceiptCard: ReceiptCard_1,
	SpeechBalloon: SpeechBalloon_1,
	Accordion,
	Alert,
	Avatar,
	Badge,
	ButtonGroup,
	Button,
	Card,
	Carousel,
	Checkbox,
	Collapsible,
	Dialog,
	Drawer,
	DropdownMenu,
	Grid,
	Heading,
	Image,
	Input,
	Link,
	Pagination,
	Popover,
	Progress,
	Radio,
	Select,
	Separator,
	Skeleton,
	Slider,
	Spinner,
	Stack,
	Switch,
	Table,
	Tabs,
	Textarea,
	Text,
	ToggleGroup,
	Toggle,
	Tooltip
};
export { isFeedPath as a, defineRegistry as c, getTextFromParts as d, Burst as i, Renderer as l, SpeechBalloon as n, BURSTS as o, ReceiptCard as r, catalogFromSealed as s, comicComponents as t, JsonUIProvider as u };

//# sourceMappingURL=registry.js.map