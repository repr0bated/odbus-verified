import { g as clsx, h as attr, i as derived, l as stringify, m as snapshot, n as attr_style, o as ensure_array_like, r as bind_props, s as props_id, t as attr_class, y as escape_html } from "../../chunks/server.js";
import "../../chunks/index-server.js";
import { a as isFeedPath, c as defineRegistry, d as getTextFromParts, l as Renderer, o as BURSTS, s as catalogFromSealed, t as comicComponents, u as JsonUIProvider } from "../../chunks/registry.js";
import { AbstractChat, DefaultChatTransport, convertToModelMessages } from "ai";
import { MessageType, PbLong, UnknownFieldHandler, WireType, isJsonObject, reflectionMergePartial, typeofJsonValue } from "@protobuf-ts/runtime";
import { ServiceType } from "@protobuf-ts/runtime-rpc";
import "@protobuf-ts/grpcweb-transport";
// src/lib/catalog/comic-components.ts
/**
* Components that belong to this UI's catalog directly (no registration step). They are added to
* the sealed list at render time, so a sealed component of the same name always wins.
*/
var comicCatalogComponents = [
	{
		name: "Burst",
		category: "feedback",
		description: "A comic burst for one real backend event. Never shown without the event.",
		slots: [],
		props_schema: {
			type: "object",
			properties: { event: {
				type: "string",
				enum: Object.keys(BURSTS)
			} },
			required: ["event"]
		}
	},
	{
		name: "SpeechBalloon",
		category: "content",
		description: "The identity's own voice in a speech balloon.",
		slots: [],
		props_schema: {
			type: "object",
			properties: {
				text: { type: "string" },
				speaker: { type: ["string", "null"] }
			},
			required: ["text"]
		}
	},
	{
		name: "ReceiptCard",
		category: "content",
		description: "A stamped receipt. Capability fields are stripped before rendering.",
		slots: [],
		props_schema: {
			type: "object",
			properties: {
				receipt: {
					type: "object",
					additionalProperties: true
				},
				anchored: { type: ["boolean", "null"] }
			},
			required: ["receipt"]
		}
	}
];
function withComicComponents(sealed) {
	const have = new Set(sealed.map((c) => c.name));
	return [...sealed, ...comicCatalogComponents.filter((c) => !have.has(c.name))];
}
// src/lib/canvas/actions.ts
function pathOf(params) {
	const p = params.statePath;
	if (typeof p !== "string" || !p.startsWith("/")) throw new Error("statePath must be a JSON Pointer");
	if (isFeedPath(p)) throw new Error("feed data under /plugins is read-only");
	return p;
}
function setAt(obj, pointer, fn) {
	const keys = pointer.split("/").slice(1).map((k) => k.replace(/~1/g, "/").replace(/~0/g, "~"));
	const root = { ...obj };
	let cur = root;
	keys.forEach((k, i) => {
		if (i === keys.length - 1) cur[k] = fn(cur[k]);
		else {
			const next = cur[k] && typeof cur[k] === "object" ? { ...cur[k] } : {};
			cur[k] = next;
			cur = next;
		}
	});
	return root;
}
var BUILTIN = {
	setState: (p, set) => {
		const path = pathOf(p);
		set((s) => setAt(s, path, () => p.value));
	},
	pushState: (p, set) => {
		const path = pathOf(p);
		set((s) => {
			let next = setAt(s, path, (prev) => [...Array.isArray(prev) ? prev : [], p.value]);
			if (typeof p.clearStatePath === "string" && p.clearStatePath.startsWith("/") && !isFeedPath(p.clearStatePath)) next = setAt(next, p.clearStatePath, () => "");
			return next;
		});
	},
	removeState: (p, set) => {
		const path = pathOf(p);
		const i = Number(p.index);
		set((s) => setAt(s, path, (prev) => Array.isArray(prev) ? prev.filter((_, j) => j !== i) : prev));
	},
	validateForm: (p) => {
		pathOf(p);
	}
};
/** Handlers for exactly the sealed actions that have a known implementation. */
function handlersFor(sealed) {
	const out = {};
	for (const a of sealed) if (a?.name && BUILTIN[a.name]) out[a.name] = BUILTIN[a.name];
	return out;
}
// src/lib/canvas/Canvas.svelte
function Canvas($$renderer, $$props) {
	$$renderer.component(($$renderer) => {
		let { spec = null, components = [], actions = [], feeds = {}, label = "Canvas", compact = false } = $$props;
		const all = derived(() => components.length ? withComicComponents(components) : []);
		const sealedNames = derived(() => new Set(all().map((c) => c.name)));
		const implemented = derived(() => Object.fromEntries(Object.entries(comicComponents).filter(([n]) => sealedNames().has(n))));
		const registry = derived(() => all().length ? defineRegistry(catalogFromSealed(all()), {
			components: implemented(),
			actions: handlersFor(actions)
		}).registry : null);
		$$renderer.push(`<div${attr_class("canvas-area svelte-134i1w", void 0, { "compact": compact })} role="region" aria-live="polite"${attr("aria-label", label)}>`);
		if (spec && registry()) {
			$$renderer.push("<!--[0-->");
			JsonUIProvider($$renderer, {
				initialState: { plugins: feeds },
				children: ($$renderer) => {
					Renderer($$renderer, {
						spec,
						registry: registry()
					});
				},
				$$slots: { default: true }
			});
		} else $$renderer.push("<!--[-1-->");
		$$renderer.push(`<!--]--></div>`);
	});
}
// node_modules/@ai-sdk/svelte/dist/chat.svelte.js
var Chat = class extends AbstractChat {
	constructor(init) {
		super({
			...init,
			state: new SvelteChatState(init.messages)
		});
	}
};
var SvelteChatState = class {
	messages;
	status = "ready";
	error = void 0;
	experimental_queuedMessages = [];
	constructor(messages = []) {
		this.messages = messages;
	}
	setMessages = (messages) => {
		this.messages = messages;
	};
	pushMessage = (message) => {
		this.messages.push(message);
	};
	popMessage = () => {
		this.messages.pop();
	};
	replaceMessage = (index, message) => {
		this.messages[index] = message;
	};
	snapshot = (thing) => snapshot(thing);
};
// src/lib/door/gen/google/protobuf/empty.ts
var Empty$Type = class extends MessageType {
	constructor() {
		super("google.protobuf.Empty", []);
	}
	create(value) {
		const message = globalThis.Object.create(this.messagePrototype);
		if (value !== void 0) reflectionMergePartial(this, message, value);
		return message;
	}
	internalBinaryRead(reader, length, options, target) {
		let message = target ?? this.create(), end = reader.pos + length;
		while (reader.pos < end) {
			let [fieldNo, wireType] = reader.tag();
			switch (fieldNo) {
				default:
					let u = options.readUnknownField;
					if (u === "throw") throw new globalThis.Error(`Unknown field ${fieldNo} (wire type ${wireType}) for ${this.typeName}`);
					let d = reader.skip(wireType);
					if (u !== false) (u === true ? UnknownFieldHandler.onRead : u)(this.typeName, message, fieldNo, wireType, d);
			}
		}
		return message;
	}
	internalBinaryWrite(message, writer, options) {
		let u = options.writeUnknownFields;
		if (u !== false) (u == true ? UnknownFieldHandler.onWrite : u)(this.typeName, message, writer);
		return writer;
	}
};
/**
* @generated MessageType for protobuf message google.protobuf.Empty
*/
var Empty = new Empty$Type();
// src/lib/door/gen/google/protobuf/struct.ts
/**
* `NullValue` is a singleton enumeration to represent the null value for the
* `Value` type union.
*
*  The JSON representation for `NullValue` is JSON `null`.
*
* @generated from protobuf enum google.protobuf.NullValue
*/
var NullValue = /* @__PURE__ */ function(NullValue) {
	/**
	* Null value.
	*
	* @generated from protobuf enum value: NULL_VALUE = 0;
	*/
	NullValue[NullValue["NULL_VALUE"] = 0] = "NULL_VALUE";
	return NullValue;
}({});
var Struct$Type = class extends MessageType {
	constructor() {
		super("google.protobuf.Struct", [{
			no: 1,
			name: "fields",
			kind: "map",
			K: 9,
			V: {
				kind: "message",
				T: () => Value
			}
		}]);
	}
	/**
	* Encode `Struct` to JSON object.
	*/
	internalJsonWrite(message, options) {
		let json = {};
		for (let [k, v] of Object.entries(message.fields)) json[k] = Value.toJson(v);
		return json;
	}
	/**
	* Decode `Struct` from JSON object.
	*/
	internalJsonRead(json, options, target) {
		if (!isJsonObject(json)) throw new globalThis.Error("Unable to parse message " + this.typeName + " from JSON " + typeofJsonValue(json) + ".");
		if (!target) target = this.create();
		for (let [k, v] of globalThis.Object.entries(json)) target.fields[k] = Value.fromJson(v);
		return target;
	}
	create(value) {
		const message = globalThis.Object.create(this.messagePrototype);
		message.fields = {};
		if (value !== void 0) reflectionMergePartial(this, message, value);
		return message;
	}
	internalBinaryRead(reader, length, options, target) {
		let message = target ?? this.create(), end = reader.pos + length;
		while (reader.pos < end) {
			let [fieldNo, wireType] = reader.tag();
			switch (fieldNo) {
				case 1:
					this.binaryReadMap1(message.fields, reader, options);
					break;
				default:
					let u = options.readUnknownField;
					if (u === "throw") throw new globalThis.Error(`Unknown field ${fieldNo} (wire type ${wireType}) for ${this.typeName}`);
					let d = reader.skip(wireType);
					if (u !== false) (u === true ? UnknownFieldHandler.onRead : u)(this.typeName, message, fieldNo, wireType, d);
			}
		}
		return message;
	}
	binaryReadMap1(map, reader, options) {
		let len = reader.uint32(), end = reader.pos + len, key, val;
		while (reader.pos < end) {
			let [fieldNo, wireType] = reader.tag();
			switch (fieldNo) {
				case 1:
					key = reader.string();
					break;
				case 2:
					val = Value.internalBinaryRead(reader, reader.uint32(), options);
					break;
				default: throw new globalThis.Error("unknown map entry field for google.protobuf.Struct.fields");
			}
		}
		map[key ?? ""] = val ?? Value.create();
	}
	internalBinaryWrite(message, writer, options) {
		for (let k of globalThis.Object.keys(message.fields)) {
			writer.tag(1, WireType.LengthDelimited).fork().tag(1, WireType.LengthDelimited).string(k);
			writer.tag(2, WireType.LengthDelimited).fork();
			Value.internalBinaryWrite(message.fields[k], writer, options);
			writer.join().join();
		}
		let u = options.writeUnknownFields;
		if (u !== false) (u == true ? UnknownFieldHandler.onWrite : u)(this.typeName, message, writer);
		return writer;
	}
};
/**
* @generated MessageType for protobuf message google.protobuf.Struct
*/
var Struct = new Struct$Type();
var Value$Type = class extends MessageType {
	constructor() {
		super("google.protobuf.Value", [
			{
				no: 1,
				name: "null_value",
				kind: "enum",
				oneof: "kind",
				T: () => ["google.protobuf.NullValue", NullValue]
			},
			{
				no: 2,
				name: "number_value",
				kind: "scalar",
				oneof: "kind",
				T: 1
			},
			{
				no: 3,
				name: "string_value",
				kind: "scalar",
				oneof: "kind",
				T: 9
			},
			{
				no: 4,
				name: "bool_value",
				kind: "scalar",
				oneof: "kind",
				T: 8
			},
			{
				no: 5,
				name: "struct_value",
				kind: "message",
				oneof: "kind",
				T: () => Struct
			},
			{
				no: 6,
				name: "list_value",
				kind: "message",
				oneof: "kind",
				T: () => ListValue
			}
		]);
	}
	/**
	* Encode `Value` to JSON value.
	*/
	internalJsonWrite(message, options) {
		if (message.kind.oneofKind === void 0) throw new globalThis.Error();
		switch (message.kind.oneofKind) {
			case void 0: throw new globalThis.Error();
			case "boolValue": return message.kind.boolValue;
			case "nullValue": return null;
			case "numberValue":
				let numberValue = message.kind.numberValue;
				if (typeof numberValue == "number" && !Number.isFinite(numberValue)) throw new globalThis.Error();
				return numberValue;
			case "stringValue": return message.kind.stringValue;
			case "listValue":
				let listValueField = this.fields.find((f) => f.no === 6);
				if (listValueField?.kind !== "message") throw new globalThis.Error();
				return listValueField.T().toJson(message.kind.listValue);
			case "structValue":
				let structValueField = this.fields.find((f) => f.no === 5);
				if (structValueField?.kind !== "message") throw new globalThis.Error();
				return structValueField.T().toJson(message.kind.structValue);
		}
	}
	/**
	* Decode `Value` from JSON value.
	*/
	internalJsonRead(json, options, target) {
		if (!target) target = this.create();
		switch (typeof json) {
			case "number":
				target.kind = {
					oneofKind: "numberValue",
					numberValue: json
				};
				break;
			case "string":
				target.kind = {
					oneofKind: "stringValue",
					stringValue: json
				};
				break;
			case "boolean":
				target.kind = {
					oneofKind: "boolValue",
					boolValue: json
				};
				break;
			case "object":
				if (json === null) target.kind = {
					oneofKind: "nullValue",
					nullValue: 0
				};
				else if (globalThis.Array.isArray(json)) target.kind = {
					oneofKind: "listValue",
					listValue: ListValue.fromJson(json)
				};
				else target.kind = {
					oneofKind: "structValue",
					structValue: Struct.fromJson(json)
				};
				break;
			default: throw new globalThis.Error("Unable to parse " + this.typeName + " from JSON " + typeofJsonValue(json));
		}
		return target;
	}
	create(value) {
		const message = globalThis.Object.create(this.messagePrototype);
		message.kind = { oneofKind: void 0 };
		if (value !== void 0) reflectionMergePartial(this, message, value);
		return message;
	}
	internalBinaryRead(reader, length, options, target) {
		let message = target ?? this.create(), end = reader.pos + length;
		while (reader.pos < end) {
			let [fieldNo, wireType] = reader.tag();
			switch (fieldNo) {
				case 1:
					message.kind = {
						oneofKind: "nullValue",
						nullValue: reader.int32()
					};
					break;
				case 2:
					message.kind = {
						oneofKind: "numberValue",
						numberValue: reader.double()
					};
					break;
				case 3:
					message.kind = {
						oneofKind: "stringValue",
						stringValue: reader.string()
					};
					break;
				case 4:
					message.kind = {
						oneofKind: "boolValue",
						boolValue: reader.bool()
					};
					break;
				case 5:
					message.kind = {
						oneofKind: "structValue",
						structValue: Struct.internalBinaryRead(reader, reader.uint32(), options, message.kind.structValue)
					};
					break;
				case 6:
					message.kind = {
						oneofKind: "listValue",
						listValue: ListValue.internalBinaryRead(reader, reader.uint32(), options, message.kind.listValue)
					};
					break;
				default:
					let u = options.readUnknownField;
					if (u === "throw") throw new globalThis.Error(`Unknown field ${fieldNo} (wire type ${wireType}) for ${this.typeName}`);
					let d = reader.skip(wireType);
					if (u !== false) (u === true ? UnknownFieldHandler.onRead : u)(this.typeName, message, fieldNo, wireType, d);
			}
		}
		return message;
	}
	internalBinaryWrite(message, writer, options) {
		if (message.kind.oneofKind === "nullValue") writer.tag(1, WireType.Varint).int32(message.kind.nullValue);
		if (message.kind.oneofKind === "numberValue") writer.tag(2, WireType.Bit64).double(message.kind.numberValue);
		if (message.kind.oneofKind === "stringValue") writer.tag(3, WireType.LengthDelimited).string(message.kind.stringValue);
		if (message.kind.oneofKind === "boolValue") writer.tag(4, WireType.Varint).bool(message.kind.boolValue);
		if (message.kind.oneofKind === "structValue") Struct.internalBinaryWrite(message.kind.structValue, writer.tag(5, WireType.LengthDelimited).fork(), options).join();
		if (message.kind.oneofKind === "listValue") ListValue.internalBinaryWrite(message.kind.listValue, writer.tag(6, WireType.LengthDelimited).fork(), options).join();
		let u = options.writeUnknownFields;
		if (u !== false) (u == true ? UnknownFieldHandler.onWrite : u)(this.typeName, message, writer);
		return writer;
	}
};
/**
* @generated MessageType for protobuf message google.protobuf.Value
*/
var Value = new Value$Type();
var ListValue$Type = class extends MessageType {
	constructor() {
		super("google.protobuf.ListValue", [{
			no: 1,
			name: "values",
			kind: "message",
			repeat: 2,
			T: () => Value
		}]);
	}
	/**
	* Encode `ListValue` to JSON array.
	*/
	internalJsonWrite(message, options) {
		return message.values.map((v) => Value.toJson(v));
	}
	/**
	* Decode `ListValue` from JSON array.
	*/
	internalJsonRead(json, options, target) {
		if (!globalThis.Array.isArray(json)) throw new globalThis.Error("Unable to parse " + this.typeName + " from JSON " + typeofJsonValue(json));
		if (!target) target = this.create();
		let values = json.map((v) => Value.fromJson(v));
		target.values.push(...values);
		return target;
	}
	create(value) {
		const message = globalThis.Object.create(this.messagePrototype);
		message.values = [];
		if (value !== void 0) reflectionMergePartial(this, message, value);
		return message;
	}
	internalBinaryRead(reader, length, options, target) {
		let message = target ?? this.create(), end = reader.pos + length;
		while (reader.pos < end) {
			let [fieldNo, wireType] = reader.tag();
			switch (fieldNo) {
				case 1:
					message.values.push(Value.internalBinaryRead(reader, reader.uint32(), options));
					break;
				default:
					let u = options.readUnknownField;
					if (u === "throw") throw new globalThis.Error(`Unknown field ${fieldNo} (wire type ${wireType}) for ${this.typeName}`);
					let d = reader.skip(wireType);
					if (u !== false) (u === true ? UnknownFieldHandler.onRead : u)(this.typeName, message, fieldNo, wireType, d);
			}
		}
		return message;
	}
	internalBinaryWrite(message, writer, options) {
		for (let i = 0; i < message.values.length; i++) Value.internalBinaryWrite(message.values[i], writer.tag(1, WireType.LengthDelimited).fork(), options).join();
		let u = options.writeUnknownFields;
		if (u !== false) (u == true ? UnknownFieldHandler.onWrite : u)(this.typeName, message, writer);
		return writer;
	}
};
/**
* @generated MessageType for protobuf message google.protobuf.ListValue
*/
var ListValue = new ListValue$Type();
// src/lib/door/gen/google/protobuf/timestamp.ts
var Timestamp$Type = class extends MessageType {
	constructor() {
		super("google.protobuf.Timestamp", [{
			no: 1,
			name: "seconds",
			kind: "scalar",
			T: 3
		}, {
			no: 2,
			name: "nanos",
			kind: "scalar",
			T: 5
		}]);
	}
	/**
	* Creates a new `Timestamp` for the current time.
	*/
	now() {
		const msg = this.create();
		const ms = Date.now();
		msg.seconds = PbLong.from(Math.floor(ms / 1e3)).toString();
		msg.nanos = ms % 1e3 * 1e6;
		return msg;
	}
	/**
	* Converts a `Timestamp` to a JavaScript Date.
	*/
	toDate(message) {
		return new Date(PbLong.from(message.seconds).toNumber() * 1e3 + Math.ceil(message.nanos / 1e6));
	}
	/**
	* Converts a JavaScript Date to a `Timestamp`.
	*/
	fromDate(date) {
		const msg = this.create();
		const ms = date.getTime();
		msg.seconds = PbLong.from(Math.floor(ms / 1e3)).toString();
		msg.nanos = (ms % 1e3 + (ms < 0 && ms % 1e3 !== 0 ? 1e3 : 0)) * 1e6;
		return msg;
	}
	/**
	* In JSON format, the `Timestamp` type is encoded as a string
	* in the RFC 3339 format.
	*/
	internalJsonWrite(message, options) {
		let ms = PbLong.from(message.seconds).toNumber() * 1e3;
		if (ms < Date.parse("0001-01-01T00:00:00Z") || ms > Date.parse("9999-12-31T23:59:59Z")) throw new Error("Unable to encode Timestamp to JSON. Must be from 0001-01-01T00:00:00Z to 9999-12-31T23:59:59Z inclusive.");
		if (message.nanos < 0) throw new Error("Unable to encode invalid Timestamp to JSON. Nanos must not be negative.");
		let z = "Z";
		if (message.nanos > 0) {
			let nanosStr = (message.nanos + 1e9).toString().substring(1);
			if (nanosStr.substring(3) === "000000") z = "." + nanosStr.substring(0, 3) + "Z";
			else if (nanosStr.substring(6) === "000") z = "." + nanosStr.substring(0, 6) + "Z";
			else z = "." + nanosStr + "Z";
		}
		return new Date(ms).toISOString().replace(".000Z", z);
	}
	/**
	* In JSON format, the `Timestamp` type is encoded as a string
	* in the RFC 3339 format.
	*/
	internalJsonRead(json, options, target) {
		if (typeof json !== "string") throw new Error("Unable to parse Timestamp from JSON " + typeofJsonValue(json) + ".");
		let matches = json.match(/^([0-9]{4})-([0-9]{2})-([0-9]{2})T([0-9]{2}):([0-9]{2}):([0-9]{2})(?:Z|\.([0-9]{3,9})Z|([+-][0-9][0-9]:[0-9][0-9]))$/);
		if (!matches) throw new Error("Unable to parse Timestamp from JSON. Invalid format.");
		let ms = Date.parse(matches[1] + "-" + matches[2] + "-" + matches[3] + "T" + matches[4] + ":" + matches[5] + ":" + matches[6] + (matches[8] ? matches[8] : "Z"));
		if (Number.isNaN(ms)) throw new Error("Unable to parse Timestamp from JSON. Invalid value.");
		if (ms < Date.parse("0001-01-01T00:00:00Z") || ms > Date.parse("9999-12-31T23:59:59Z")) throw new globalThis.Error("Unable to parse Timestamp from JSON. Must be from 0001-01-01T00:00:00Z to 9999-12-31T23:59:59Z inclusive.");
		if (!target) target = this.create();
		target.seconds = PbLong.from(ms / 1e3).toString();
		target.nanos = 0;
		if (matches[7]) target.nanos = parseInt("1" + matches[7] + "0".repeat(9 - matches[7].length)) - 1e9;
		return target;
	}
	create(value) {
		const message = globalThis.Object.create(this.messagePrototype);
		message.seconds = "0";
		message.nanos = 0;
		if (value !== void 0) reflectionMergePartial(this, message, value);
		return message;
	}
	internalBinaryRead(reader, length, options, target) {
		let message = target ?? this.create(), end = reader.pos + length;
		while (reader.pos < end) {
			let [fieldNo, wireType] = reader.tag();
			switch (fieldNo) {
				case 1:
					message.seconds = reader.int64().toString();
					break;
				case 2:
					message.nanos = reader.int32();
					break;
				default:
					let u = options.readUnknownField;
					if (u === "throw") throw new globalThis.Error(`Unknown field ${fieldNo} (wire type ${wireType}) for ${this.typeName}`);
					let d = reader.skip(wireType);
					if (u !== false) (u === true ? UnknownFieldHandler.onRead : u)(this.typeName, message, fieldNo, wireType, d);
			}
		}
		return message;
	}
	internalBinaryWrite(message, writer, options) {
		if (message.seconds !== "0") writer.tag(1, WireType.Varint).int64(message.seconds);
		if (message.nanos !== 0) writer.tag(2, WireType.Varint).int32(message.nanos);
		let u = options.writeUnknownFields;
		if (u !== false) (u == true ? UnknownFieldHandler.onWrite : u)(this.typeName, message, writer);
		return writer;
	}
};
/**
* @generated MessageType for protobuf message google.protobuf.Timestamp
*/
var Timestamp = new Timestamp$Type();
// src/lib/door/gen/operation.ts
/**
* @generated from protobuf enum operation.v1.StateFrameKind
*/
var StateFrameKind = /* @__PURE__ */ function(StateFrameKind) {
	/**
	* @generated from protobuf enum value: STATE_FRAME_KIND_UNSPECIFIED = 0;
	*/
	StateFrameKind[StateFrameKind["UNSPECIFIED"] = 0] = "UNSPECIFIED";
	/**
	* @generated from protobuf enum value: STATE_FRAME_KIND_INITIAL_STATE = 1;
	*/
	StateFrameKind[StateFrameKind["INITIAL_STATE"] = 1] = "INITIAL_STATE";
	/**
	* @generated from protobuf enum value: STATE_FRAME_KIND_UPDATE = 2;
	*/
	StateFrameKind[StateFrameKind["UPDATE"] = 2] = "UPDATE";
	/**
	* @generated from protobuf enum value: STATE_FRAME_KIND_HEARTBEAT = 3;
	*/
	StateFrameKind[StateFrameKind["HEARTBEAT"] = 3] = "HEARTBEAT";
	return StateFrameKind;
}({});
/**
* @generated from protobuf enum operation.v1.ChangeType
*/
var ChangeType = /* @__PURE__ */ function(ChangeType) {
	/**
	* @generated from protobuf enum value: CHANGE_TYPE_UNSPECIFIED = 0;
	*/
	ChangeType[ChangeType["UNSPECIFIED"] = 0] = "UNSPECIFIED";
	/**
	* @generated from protobuf enum value: CHANGE_TYPE_PROPERTY_SET = 1;
	*/
	ChangeType[ChangeType["PROPERTY_SET"] = 1] = "PROPERTY_SET";
	/**
	* @generated from protobuf enum value: CHANGE_TYPE_PROPERTY_DELETE = 2;
	*/
	ChangeType[ChangeType["PROPERTY_DELETE"] = 2] = "PROPERTY_DELETE";
	/**
	* @generated from protobuf enum value: CHANGE_TYPE_METHOD_CALL = 3;
	*/
	ChangeType[ChangeType["METHOD_CALL"] = 3] = "METHOD_CALL";
	/**
	* @generated from protobuf enum value: CHANGE_TYPE_SIGNAL = 4;
	*/
	ChangeType[ChangeType["SIGNAL"] = 4] = "SIGNAL";
	/**
	* @generated from protobuf enum value: CHANGE_TYPE_OBJECT_ADDED = 5;
	*/
	ChangeType[ChangeType["OBJECT_ADDED"] = 5] = "OBJECT_ADDED";
	/**
	* @generated from protobuf enum value: CHANGE_TYPE_OBJECT_REMOVED = 6;
	*/
	ChangeType[ChangeType["OBJECT_REMOVED"] = 6] = "OBJECT_REMOVED";
	/**
	* @generated from protobuf enum value: CHANGE_TYPE_SCHEMA_MIGRATION = 7;
	*/
	ChangeType[ChangeType["SCHEMA_MIGRATION"] = 7] = "SCHEMA_MIGRATION";
	return ChangeType;
}({});
/**
* @generated from protobuf enum operation.v1.OperationType
*/
var OperationType = /* @__PURE__ */ function(OperationType) {
	/**
	* @generated from protobuf enum value: OPERATION_TYPE_UNSPECIFIED = 0;
	*/
	OperationType[OperationType["UNSPECIFIED"] = 0] = "UNSPECIFIED";
	/**
	* @generated from protobuf enum value: OPERATION_TYPE_SET_PROPERTY = 1;
	*/
	OperationType[OperationType["SET_PROPERTY"] = 1] = "SET_PROPERTY";
	/**
	* @generated from protobuf enum value: OPERATION_TYPE_CALL_METHOD = 2;
	*/
	OperationType[OperationType["CALL_METHOD"] = 2] = "CALL_METHOD";
	/**
	* @generated from protobuf enum value: OPERATION_TYPE_APPLY_PATCH = 3;
	*/
	OperationType[OperationType["APPLY_PATCH"] = 3] = "APPLY_PATCH";
	return OperationType;
}({});
/**
* @generated from protobuf enum operation.v1.ErrorCode
*/
var ErrorCode = /* @__PURE__ */ function(ErrorCode) {
	/**
	* @generated from protobuf enum value: ERROR_CODE_UNSPECIFIED = 0;
	*/
	ErrorCode[ErrorCode["UNSPECIFIED"] = 0] = "UNSPECIFIED";
	/**
	* @generated from protobuf enum value: ERROR_CODE_NOT_FOUND = 1;
	*/
	ErrorCode[ErrorCode["NOT_FOUND"] = 1] = "NOT_FOUND";
	/**
	* @generated from protobuf enum value: ERROR_CODE_PERMISSION_DENIED = 2;
	*/
	ErrorCode[ErrorCode["PERMISSION_DENIED"] = 2] = "PERMISSION_DENIED";
	/**
	* @generated from protobuf enum value: ERROR_CODE_VALIDATION_FAILED = 3;
	*/
	ErrorCode[ErrorCode["VALIDATION_FAILED"] = 3] = "VALIDATION_FAILED";
	/**
	* @generated from protobuf enum value: ERROR_CODE_READ_ONLY = 4;
	*/
	ErrorCode[ErrorCode["READ_ONLY"] = 4] = "READ_ONLY";
	/**
	* @generated from protobuf enum value: ERROR_CODE_TAG_LOCKED = 5;
	*/
	ErrorCode[ErrorCode["TAG_LOCKED"] = 5] = "TAG_LOCKED";
	/**
	* @generated from protobuf enum value: ERROR_CODE_INTERNAL = 6;
	*/
	ErrorCode[ErrorCode["INTERNAL"] = 6] = "INTERNAL";
	return ErrorCode;
}({});
/**
* @generated from protobuf enum operation.v1.Decision
*/
var Decision = /* @__PURE__ */ function(Decision) {
	/**
	* @generated from protobuf enum value: DECISION_UNSPECIFIED = 0;
	*/
	Decision[Decision["UNSPECIFIED"] = 0] = "UNSPECIFIED";
	/**
	* @generated from protobuf enum value: DECISION_ALLOW = 1;
	*/
	Decision[Decision["ALLOW"] = 1] = "ALLOW";
	/**
	* @generated from protobuf enum value: DECISION_DENY = 2;
	*/
	Decision[Decision["DENY"] = 2] = "DENY";
	return Decision;
}({});
var ChatLinkRequest$Type = class extends MessageType {
	constructor() {
		super("operation.v1.ChatLinkRequest", [{
			no: 1,
			name: "json",
			kind: "scalar",
			T: 12
		}]);
	}
	create(value) {
		const message = globalThis.Object.create(this.messagePrototype);
		message.json = /* @__PURE__ */ new Uint8Array(0);
		if (value !== void 0) reflectionMergePartial(this, message, value);
		return message;
	}
	internalBinaryRead(reader, length, options, target) {
		let message = target ?? this.create(), end = reader.pos + length;
		while (reader.pos < end) {
			let [fieldNo, wireType] = reader.tag();
			switch (fieldNo) {
				case 1:
					message.json = reader.bytes();
					break;
				default:
					let u = options.readUnknownField;
					if (u === "throw") throw new globalThis.Error(`Unknown field ${fieldNo} (wire type ${wireType}) for ${this.typeName}`);
					let d = reader.skip(wireType);
					if (u !== false) (u === true ? UnknownFieldHandler.onRead : u)(this.typeName, message, fieldNo, wireType, d);
			}
		}
		return message;
	}
	internalBinaryWrite(message, writer, options) {
		if (message.json.length) writer.tag(1, WireType.LengthDelimited).bytes(message.json);
		let u = options.writeUnknownFields;
		if (u !== false) (u == true ? UnknownFieldHandler.onWrite : u)(this.typeName, message, writer);
		return writer;
	}
};
/**
* @generated MessageType for protobuf message operation.v1.ChatLinkRequest
*/
var ChatLinkRequest = new ChatLinkRequest$Type();
var ChatLinkChunk$Type = class extends MessageType {
	constructor() {
		super("operation.v1.ChatLinkChunk", [{
			no: 1,
			name: "json",
			kind: "scalar",
			T: 12
		}]);
	}
	create(value) {
		const message = globalThis.Object.create(this.messagePrototype);
		message.json = /* @__PURE__ */ new Uint8Array(0);
		if (value !== void 0) reflectionMergePartial(this, message, value);
		return message;
	}
	internalBinaryRead(reader, length, options, target) {
		let message = target ?? this.create(), end = reader.pos + length;
		while (reader.pos < end) {
			let [fieldNo, wireType] = reader.tag();
			switch (fieldNo) {
				case 1:
					message.json = reader.bytes();
					break;
				default:
					let u = options.readUnknownField;
					if (u === "throw") throw new globalThis.Error(`Unknown field ${fieldNo} (wire type ${wireType}) for ${this.typeName}`);
					let d = reader.skip(wireType);
					if (u !== false) (u === true ? UnknownFieldHandler.onRead : u)(this.typeName, message, fieldNo, wireType, d);
			}
		}
		return message;
	}
	internalBinaryWrite(message, writer, options) {
		if (message.json.length) writer.tag(1, WireType.LengthDelimited).bytes(message.json);
		let u = options.writeUnknownFields;
		if (u !== false) (u == true ? UnknownFieldHandler.onWrite : u)(this.typeName, message, writer);
		return writer;
	}
};
/**
* @generated MessageType for protobuf message operation.v1.ChatLinkChunk
*/
var ChatLinkChunk = new ChatLinkChunk$Type();
var SubscribeRequest$Type = class extends MessageType {
	constructor() {
		super("operation.v1.SubscribeRequest", [
			{
				no: 1,
				name: "plugin_ids",
				kind: "scalar",
				repeat: 2,
				T: 9
			},
			{
				no: 2,
				name: "path_patterns",
				kind: "scalar",
				repeat: 2,
				T: 9
			},
			{
				no: 3,
				name: "tags",
				kind: "scalar",
				repeat: 2,
				T: 9
			},
			{
				no: 4,
				name: "include_initial_state",
				kind: "scalar",
				T: 8
			},
			{
				no: 5,
				name: "include_schema",
				kind: "scalar",
				T: 8
			}
		]);
	}
	create(value) {
		const message = globalThis.Object.create(this.messagePrototype);
		message.pluginIds = [];
		message.pathPatterns = [];
		message.tags = [];
		message.includeInitialState = false;
		message.includeSchema = false;
		if (value !== void 0) reflectionMergePartial(this, message, value);
		return message;
	}
	internalBinaryRead(reader, length, options, target) {
		let message = target ?? this.create(), end = reader.pos + length;
		while (reader.pos < end) {
			let [fieldNo, wireType] = reader.tag();
			switch (fieldNo) {
				case 1:
					message.pluginIds.push(reader.string());
					break;
				case 2:
					message.pathPatterns.push(reader.string());
					break;
				case 3:
					message.tags.push(reader.string());
					break;
				case 4:
					message.includeInitialState = reader.bool();
					break;
				case 5:
					message.includeSchema = reader.bool();
					break;
				default:
					let u = options.readUnknownField;
					if (u === "throw") throw new globalThis.Error(`Unknown field ${fieldNo} (wire type ${wireType}) for ${this.typeName}`);
					let d = reader.skip(wireType);
					if (u !== false) (u === true ? UnknownFieldHandler.onRead : u)(this.typeName, message, fieldNo, wireType, d);
			}
		}
		return message;
	}
	internalBinaryWrite(message, writer, options) {
		for (let i = 0; i < message.pluginIds.length; i++) writer.tag(1, WireType.LengthDelimited).string(message.pluginIds[i]);
		for (let i = 0; i < message.pathPatterns.length; i++) writer.tag(2, WireType.LengthDelimited).string(message.pathPatterns[i]);
		for (let i = 0; i < message.tags.length; i++) writer.tag(3, WireType.LengthDelimited).string(message.tags[i]);
		if (message.includeInitialState !== false) writer.tag(4, WireType.Varint).bool(message.includeInitialState);
		if (message.includeSchema !== false) writer.tag(5, WireType.Varint).bool(message.includeSchema);
		let u = options.writeUnknownFields;
		if (u !== false) (u == true ? UnknownFieldHandler.onWrite : u)(this.typeName, message, writer);
		return writer;
	}
};
/**
* @generated MessageType for protobuf message operation.v1.SubscribeRequest
*/
var SubscribeRequest = new SubscribeRequest$Type();
var StateChange$Type = class extends MessageType {
	constructor() {
		super("operation.v1.StateChange", [
			{
				no: 1,
				name: "change_id",
				kind: "scalar",
				T: 9
			},
			{
				no: 2,
				name: "event_id",
				kind: "scalar",
				T: 4
			},
			{
				no: 3,
				name: "plugin_id",
				kind: "scalar",
				T: 9
			},
			{
				no: 4,
				name: "object_path",
				kind: "scalar",
				T: 9
			},
			{
				no: 5,
				name: "change_type",
				kind: "enum",
				T: () => [
					"operation.v1.ChangeType",
					ChangeType,
					"CHANGE_TYPE_"
				]
			},
			{
				no: 6,
				name: "member_name",
				kind: "scalar",
				T: 9
			},
			{
				no: 7,
				name: "old_value",
				kind: "message",
				T: () => Value
			},
			{
				no: 8,
				name: "new_value",
				kind: "message",
				T: () => Value
			},
			{
				no: 9,
				name: "tags_touched",
				kind: "scalar",
				repeat: 2,
				T: 9
			},
			{
				no: 10,
				name: "event_hash",
				kind: "scalar",
				T: 9
			},
			{
				no: 11,
				name: "timestamp",
				kind: "message",
				T: () => Timestamp
			},
			{
				no: 12,
				name: "actor_id",
				kind: "scalar",
				T: 9
			},
			{
				no: 13,
				name: "frame_kind",
				kind: "enum",
				T: () => [
					"operation.v1.StateFrameKind",
					StateFrameKind,
					"STATE_FRAME_KIND_"
				]
			},
			{
				no: 14,
				name: "schema_hash",
				kind: "scalar",
				T: 9
			},
			{
				no: 15,
				name: "catalog_hash",
				kind: "scalar",
				T: 9
			},
			{
				no: 16,
				name: "state_generation",
				kind: "scalar",
				T: 4
			}
		]);
	}
	create(value) {
		const message = globalThis.Object.create(this.messagePrototype);
		message.changeId = "";
		message.eventId = "0";
		message.pluginId = "";
		message.objectPath = "";
		message.changeType = 0;
		message.memberName = "";
		message.tagsTouched = [];
		message.eventHash = "";
		message.actorId = "";
		message.frameKind = 0;
		message.schemaHash = "";
		message.catalogHash = "";
		message.stateGeneration = "0";
		if (value !== void 0) reflectionMergePartial(this, message, value);
		return message;
	}
	internalBinaryRead(reader, length, options, target) {
		let message = target ?? this.create(), end = reader.pos + length;
		while (reader.pos < end) {
			let [fieldNo, wireType] = reader.tag();
			switch (fieldNo) {
				case 1:
					message.changeId = reader.string();
					break;
				case 2:
					message.eventId = reader.uint64().toString();
					break;
				case 3:
					message.pluginId = reader.string();
					break;
				case 4:
					message.objectPath = reader.string();
					break;
				case 5:
					message.changeType = reader.int32();
					break;
				case 6:
					message.memberName = reader.string();
					break;
				case 7:
					message.oldValue = Value.internalBinaryRead(reader, reader.uint32(), options, message.oldValue);
					break;
				case 8:
					message.newValue = Value.internalBinaryRead(reader, reader.uint32(), options, message.newValue);
					break;
				case 9:
					message.tagsTouched.push(reader.string());
					break;
				case 10:
					message.eventHash = reader.string();
					break;
				case 11:
					message.timestamp = Timestamp.internalBinaryRead(reader, reader.uint32(), options, message.timestamp);
					break;
				case 12:
					message.actorId = reader.string();
					break;
				case 13:
					message.frameKind = reader.int32();
					break;
				case 14:
					message.schemaHash = reader.string();
					break;
				case 15:
					message.catalogHash = reader.string();
					break;
				case 16:
					message.stateGeneration = reader.uint64().toString();
					break;
				default:
					let u = options.readUnknownField;
					if (u === "throw") throw new globalThis.Error(`Unknown field ${fieldNo} (wire type ${wireType}) for ${this.typeName}`);
					let d = reader.skip(wireType);
					if (u !== false) (u === true ? UnknownFieldHandler.onRead : u)(this.typeName, message, fieldNo, wireType, d);
			}
		}
		return message;
	}
	internalBinaryWrite(message, writer, options) {
		if (message.changeId !== "") writer.tag(1, WireType.LengthDelimited).string(message.changeId);
		if (message.eventId !== "0") writer.tag(2, WireType.Varint).uint64(message.eventId);
		if (message.pluginId !== "") writer.tag(3, WireType.LengthDelimited).string(message.pluginId);
		if (message.objectPath !== "") writer.tag(4, WireType.LengthDelimited).string(message.objectPath);
		if (message.changeType !== 0) writer.tag(5, WireType.Varint).int32(message.changeType);
		if (message.memberName !== "") writer.tag(6, WireType.LengthDelimited).string(message.memberName);
		if (message.oldValue) Value.internalBinaryWrite(message.oldValue, writer.tag(7, WireType.LengthDelimited).fork(), options).join();
		if (message.newValue) Value.internalBinaryWrite(message.newValue, writer.tag(8, WireType.LengthDelimited).fork(), options).join();
		for (let i = 0; i < message.tagsTouched.length; i++) writer.tag(9, WireType.LengthDelimited).string(message.tagsTouched[i]);
		if (message.eventHash !== "") writer.tag(10, WireType.LengthDelimited).string(message.eventHash);
		if (message.timestamp) Timestamp.internalBinaryWrite(message.timestamp, writer.tag(11, WireType.LengthDelimited).fork(), options).join();
		if (message.actorId !== "") writer.tag(12, WireType.LengthDelimited).string(message.actorId);
		if (message.frameKind !== 0) writer.tag(13, WireType.Varint).int32(message.frameKind);
		if (message.schemaHash !== "") writer.tag(14, WireType.LengthDelimited).string(message.schemaHash);
		if (message.catalogHash !== "") writer.tag(15, WireType.LengthDelimited).string(message.catalogHash);
		if (message.stateGeneration !== "0") writer.tag(16, WireType.Varint).uint64(message.stateGeneration);
		let u = options.writeUnknownFields;
		if (u !== false) (u == true ? UnknownFieldHandler.onWrite : u)(this.typeName, message, writer);
		return writer;
	}
};
/**
* @generated MessageType for protobuf message operation.v1.StateChange
*/
var StateChange = new StateChange$Type();
var MutateRequest$Type = class extends MessageType {
	constructor() {
		super("operation.v1.MutateRequest", [
			{
				no: 1,
				name: "plugin_id",
				kind: "scalar",
				T: 9
			},
			{
				no: 2,
				name: "object_path",
				kind: "scalar",
				T: 9
			},
			{
				no: 3,
				name: "operation",
				kind: "enum",
				T: () => [
					"operation.v1.OperationType",
					OperationType,
					"OPERATION_TYPE_"
				]
			},
			{
				no: 4,
				name: "member_name",
				kind: "scalar",
				T: 9
			},
			{
				no: 5,
				name: "value",
				kind: "message",
				T: () => Value
			},
			{
				no: 6,
				name: "actor_id",
				kind: "scalar",
				T: 9
			},
			{
				no: 7,
				name: "capability_id",
				kind: "scalar",
				T: 9
			},
			{
				no: 8,
				name: "idempotency_key",
				kind: "scalar",
				T: 9
			}
		]);
	}
	create(value) {
		const message = globalThis.Object.create(this.messagePrototype);
		message.pluginId = "";
		message.objectPath = "";
		message.operation = 0;
		message.memberName = "";
		message.actorId = "";
		message.capabilityId = "";
		message.idempotencyKey = "";
		if (value !== void 0) reflectionMergePartial(this, message, value);
		return message;
	}
	internalBinaryRead(reader, length, options, target) {
		let message = target ?? this.create(), end = reader.pos + length;
		while (reader.pos < end) {
			let [fieldNo, wireType] = reader.tag();
			switch (fieldNo) {
				case 1:
					message.pluginId = reader.string();
					break;
				case 2:
					message.objectPath = reader.string();
					break;
				case 3:
					message.operation = reader.int32();
					break;
				case 4:
					message.memberName = reader.string();
					break;
				case 5:
					message.value = Value.internalBinaryRead(reader, reader.uint32(), options, message.value);
					break;
				case 6:
					message.actorId = reader.string();
					break;
				case 7:
					message.capabilityId = reader.string();
					break;
				case 8:
					message.idempotencyKey = reader.string();
					break;
				default:
					let u = options.readUnknownField;
					if (u === "throw") throw new globalThis.Error(`Unknown field ${fieldNo} (wire type ${wireType}) for ${this.typeName}`);
					let d = reader.skip(wireType);
					if (u !== false) (u === true ? UnknownFieldHandler.onRead : u)(this.typeName, message, fieldNo, wireType, d);
			}
		}
		return message;
	}
	internalBinaryWrite(message, writer, options) {
		if (message.pluginId !== "") writer.tag(1, WireType.LengthDelimited).string(message.pluginId);
		if (message.objectPath !== "") writer.tag(2, WireType.LengthDelimited).string(message.objectPath);
		if (message.operation !== 0) writer.tag(3, WireType.Varint).int32(message.operation);
		if (message.memberName !== "") writer.tag(4, WireType.LengthDelimited).string(message.memberName);
		if (message.value) Value.internalBinaryWrite(message.value, writer.tag(5, WireType.LengthDelimited).fork(), options).join();
		if (message.actorId !== "") writer.tag(6, WireType.LengthDelimited).string(message.actorId);
		if (message.capabilityId !== "") writer.tag(7, WireType.LengthDelimited).string(message.capabilityId);
		if (message.idempotencyKey !== "") writer.tag(8, WireType.LengthDelimited).string(message.idempotencyKey);
		let u = options.writeUnknownFields;
		if (u !== false) (u == true ? UnknownFieldHandler.onWrite : u)(this.typeName, message, writer);
		return writer;
	}
};
/**
* @generated MessageType for protobuf message operation.v1.MutateRequest
*/
var MutateRequest = new MutateRequest$Type();
var MutateResponse$Type = class extends MessageType {
	constructor() {
		super("operation.v1.MutateResponse", [
			{
				no: 1,
				name: "success",
				kind: "scalar",
				T: 8
			},
			{
				no: 2,
				name: "event_id",
				kind: "scalar",
				T: 4
			},
			{
				no: 3,
				name: "event_hash",
				kind: "scalar",
				T: 9
			},
			{
				no: 4,
				name: "result",
				kind: "message",
				T: () => Value
			},
			{
				no: 5,
				name: "error",
				kind: "message",
				T: () => MutationError
			},
			{
				no: 6,
				name: "effective_hash",
				kind: "scalar",
				T: 9
			}
		]);
	}
	create(value) {
		const message = globalThis.Object.create(this.messagePrototype);
		message.success = false;
		message.eventId = "0";
		message.eventHash = "";
		message.effectiveHash = "";
		if (value !== void 0) reflectionMergePartial(this, message, value);
		return message;
	}
	internalBinaryRead(reader, length, options, target) {
		let message = target ?? this.create(), end = reader.pos + length;
		while (reader.pos < end) {
			let [fieldNo, wireType] = reader.tag();
			switch (fieldNo) {
				case 1:
					message.success = reader.bool();
					break;
				case 2:
					message.eventId = reader.uint64().toString();
					break;
				case 3:
					message.eventHash = reader.string();
					break;
				case 4:
					message.result = Value.internalBinaryRead(reader, reader.uint32(), options, message.result);
					break;
				case 5:
					message.error = MutationError.internalBinaryRead(reader, reader.uint32(), options, message.error);
					break;
				case 6:
					message.effectiveHash = reader.string();
					break;
				default:
					let u = options.readUnknownField;
					if (u === "throw") throw new globalThis.Error(`Unknown field ${fieldNo} (wire type ${wireType}) for ${this.typeName}`);
					let d = reader.skip(wireType);
					if (u !== false) (u === true ? UnknownFieldHandler.onRead : u)(this.typeName, message, fieldNo, wireType, d);
			}
		}
		return message;
	}
	internalBinaryWrite(message, writer, options) {
		if (message.success !== false) writer.tag(1, WireType.Varint).bool(message.success);
		if (message.eventId !== "0") writer.tag(2, WireType.Varint).uint64(message.eventId);
		if (message.eventHash !== "") writer.tag(3, WireType.LengthDelimited).string(message.eventHash);
		if (message.result) Value.internalBinaryWrite(message.result, writer.tag(4, WireType.LengthDelimited).fork(), options).join();
		if (message.error) MutationError.internalBinaryWrite(message.error, writer.tag(5, WireType.LengthDelimited).fork(), options).join();
		if (message.effectiveHash !== "") writer.tag(6, WireType.LengthDelimited).string(message.effectiveHash);
		let u = options.writeUnknownFields;
		if (u !== false) (u == true ? UnknownFieldHandler.onWrite : u)(this.typeName, message, writer);
		return writer;
	}
};
/**
* @generated MessageType for protobuf message operation.v1.MutateResponse
*/
var MutateResponse = new MutateResponse$Type();
var MutationError$Type = class extends MessageType {
	constructor() {
		super("operation.v1.MutationError", [
			{
				no: 1,
				name: "code",
				kind: "enum",
				T: () => [
					"operation.v1.ErrorCode",
					ErrorCode,
					"ERROR_CODE_"
				]
			},
			{
				no: 2,
				name: "message",
				kind: "scalar",
				T: 9
			},
			{
				no: 3,
				name: "deny_reason",
				kind: "message",
				T: () => DenyReason
			}
		]);
	}
	create(value) {
		const message = globalThis.Object.create(this.messagePrototype);
		message.code = 0;
		message.message = "";
		if (value !== void 0) reflectionMergePartial(this, message, value);
		return message;
	}
	internalBinaryRead(reader, length, options, target) {
		let message = target ?? this.create(), end = reader.pos + length;
		while (reader.pos < end) {
			let [fieldNo, wireType] = reader.tag();
			switch (fieldNo) {
				case 1:
					message.code = reader.int32();
					break;
				case 2:
					message.message = reader.string();
					break;
				case 3:
					message.denyReason = DenyReason.internalBinaryRead(reader, reader.uint32(), options, message.denyReason);
					break;
				default:
					let u = options.readUnknownField;
					if (u === "throw") throw new globalThis.Error(`Unknown field ${fieldNo} (wire type ${wireType}) for ${this.typeName}`);
					let d = reader.skip(wireType);
					if (u !== false) (u === true ? UnknownFieldHandler.onRead : u)(this.typeName, message, fieldNo, wireType, d);
			}
		}
		return message;
	}
	internalBinaryWrite(message, writer, options) {
		if (message.code !== 0) writer.tag(1, WireType.Varint).int32(message.code);
		if (message.message !== "") writer.tag(2, WireType.LengthDelimited).string(message.message);
		if (message.denyReason) DenyReason.internalBinaryWrite(message.denyReason, writer.tag(3, WireType.LengthDelimited).fork(), options).join();
		let u = options.writeUnknownFields;
		if (u !== false) (u == true ? UnknownFieldHandler.onWrite : u)(this.typeName, message, writer);
		return writer;
	}
};
/**
* @generated MessageType for protobuf message operation.v1.MutationError
*/
var MutationError = new MutationError$Type();
var DenyReason$Type = class extends MessageType {
	constructor() {
		super("operation.v1.DenyReason", [
			{
				no: 1,
				name: "tag_lock",
				kind: "message",
				oneof: "reason",
				T: () => TagLock
			},
			{
				no: 2,
				name: "constraint_fail",
				kind: "message",
				oneof: "reason",
				T: () => ConstraintFail
			},
			{
				no: 3,
				name: "capability_missing",
				kind: "message",
				oneof: "reason",
				T: () => CapabilityMissing
			},
			{
				no: 4,
				name: "read_only_violation",
				kind: "message",
				oneof: "reason",
				T: () => ReadOnlyViolation
			}
		]);
	}
	create(value) {
		const message = globalThis.Object.create(this.messagePrototype);
		message.reason = { oneofKind: void 0 };
		if (value !== void 0) reflectionMergePartial(this, message, value);
		return message;
	}
	internalBinaryRead(reader, length, options, target) {
		let message = target ?? this.create(), end = reader.pos + length;
		while (reader.pos < end) {
			let [fieldNo, wireType] = reader.tag();
			switch (fieldNo) {
				case 1:
					message.reason = {
						oneofKind: "tagLock",
						tagLock: TagLock.internalBinaryRead(reader, reader.uint32(), options, message.reason.tagLock)
					};
					break;
				case 2:
					message.reason = {
						oneofKind: "constraintFail",
						constraintFail: ConstraintFail.internalBinaryRead(reader, reader.uint32(), options, message.reason.constraintFail)
					};
					break;
				case 3:
					message.reason = {
						oneofKind: "capabilityMissing",
						capabilityMissing: CapabilityMissing.internalBinaryRead(reader, reader.uint32(), options, message.reason.capabilityMissing)
					};
					break;
				case 4:
					message.reason = {
						oneofKind: "readOnlyViolation",
						readOnlyViolation: ReadOnlyViolation.internalBinaryRead(reader, reader.uint32(), options, message.reason.readOnlyViolation)
					};
					break;
				default:
					let u = options.readUnknownField;
					if (u === "throw") throw new globalThis.Error(`Unknown field ${fieldNo} (wire type ${wireType}) for ${this.typeName}`);
					let d = reader.skip(wireType);
					if (u !== false) (u === true ? UnknownFieldHandler.onRead : u)(this.typeName, message, fieldNo, wireType, d);
			}
		}
		return message;
	}
	internalBinaryWrite(message, writer, options) {
		if (message.reason.oneofKind === "tagLock") TagLock.internalBinaryWrite(message.reason.tagLock, writer.tag(1, WireType.LengthDelimited).fork(), options).join();
		if (message.reason.oneofKind === "constraintFail") ConstraintFail.internalBinaryWrite(message.reason.constraintFail, writer.tag(2, WireType.LengthDelimited).fork(), options).join();
		if (message.reason.oneofKind === "capabilityMissing") CapabilityMissing.internalBinaryWrite(message.reason.capabilityMissing, writer.tag(3, WireType.LengthDelimited).fork(), options).join();
		if (message.reason.oneofKind === "readOnlyViolation") ReadOnlyViolation.internalBinaryWrite(message.reason.readOnlyViolation, writer.tag(4, WireType.LengthDelimited).fork(), options).join();
		let u = options.writeUnknownFields;
		if (u !== false) (u == true ? UnknownFieldHandler.onWrite : u)(this.typeName, message, writer);
		return writer;
	}
};
/**
* @generated MessageType for protobuf message operation.v1.DenyReason
*/
var DenyReason = new DenyReason$Type();
var TagLock$Type = class extends MessageType {
	constructor() {
		super("operation.v1.TagLock", [{
			no: 1,
			name: "tag",
			kind: "scalar",
			T: 9
		}, {
			no: 2,
			name: "wrapper_id",
			kind: "scalar",
			T: 9
		}]);
	}
	create(value) {
		const message = globalThis.Object.create(this.messagePrototype);
		message.tag = "";
		message.wrapperId = "";
		if (value !== void 0) reflectionMergePartial(this, message, value);
		return message;
	}
	internalBinaryRead(reader, length, options, target) {
		let message = target ?? this.create(), end = reader.pos + length;
		while (reader.pos < end) {
			let [fieldNo, wireType] = reader.tag();
			switch (fieldNo) {
				case 1:
					message.tag = reader.string();
					break;
				case 2:
					message.wrapperId = reader.string();
					break;
				default:
					let u = options.readUnknownField;
					if (u === "throw") throw new globalThis.Error(`Unknown field ${fieldNo} (wire type ${wireType}) for ${this.typeName}`);
					let d = reader.skip(wireType);
					if (u !== false) (u === true ? UnknownFieldHandler.onRead : u)(this.typeName, message, fieldNo, wireType, d);
			}
		}
		return message;
	}
	internalBinaryWrite(message, writer, options) {
		if (message.tag !== "") writer.tag(1, WireType.LengthDelimited).string(message.tag);
		if (message.wrapperId !== "") writer.tag(2, WireType.LengthDelimited).string(message.wrapperId);
		let u = options.writeUnknownFields;
		if (u !== false) (u == true ? UnknownFieldHandler.onWrite : u)(this.typeName, message, writer);
		return writer;
	}
};
/**
* @generated MessageType for protobuf message operation.v1.TagLock
*/
var TagLock = new TagLock$Type();
var ConstraintFail$Type = class extends MessageType {
	constructor() {
		super("operation.v1.ConstraintFail", [{
			no: 1,
			name: "constraint",
			kind: "scalar",
			T: 9
		}, {
			no: 2,
			name: "message",
			kind: "scalar",
			T: 9
		}]);
	}
	create(value) {
		const message = globalThis.Object.create(this.messagePrototype);
		message.constraint = "";
		message.message = "";
		if (value !== void 0) reflectionMergePartial(this, message, value);
		return message;
	}
	internalBinaryRead(reader, length, options, target) {
		let message = target ?? this.create(), end = reader.pos + length;
		while (reader.pos < end) {
			let [fieldNo, wireType] = reader.tag();
			switch (fieldNo) {
				case 1:
					message.constraint = reader.string();
					break;
				case 2:
					message.message = reader.string();
					break;
				default:
					let u = options.readUnknownField;
					if (u === "throw") throw new globalThis.Error(`Unknown field ${fieldNo} (wire type ${wireType}) for ${this.typeName}`);
					let d = reader.skip(wireType);
					if (u !== false) (u === true ? UnknownFieldHandler.onRead : u)(this.typeName, message, fieldNo, wireType, d);
			}
		}
		return message;
	}
	internalBinaryWrite(message, writer, options) {
		if (message.constraint !== "") writer.tag(1, WireType.LengthDelimited).string(message.constraint);
		if (message.message !== "") writer.tag(2, WireType.LengthDelimited).string(message.message);
		let u = options.writeUnknownFields;
		if (u !== false) (u == true ? UnknownFieldHandler.onWrite : u)(this.typeName, message, writer);
		return writer;
	}
};
/**
* @generated MessageType for protobuf message operation.v1.ConstraintFail
*/
var ConstraintFail = new ConstraintFail$Type();
var CapabilityMissing$Type = class extends MessageType {
	constructor() {
		super("operation.v1.CapabilityMissing", [{
			no: 1,
			name: "capability",
			kind: "scalar",
			T: 9
		}]);
	}
	create(value) {
		const message = globalThis.Object.create(this.messagePrototype);
		message.capability = "";
		if (value !== void 0) reflectionMergePartial(this, message, value);
		return message;
	}
	internalBinaryRead(reader, length, options, target) {
		let message = target ?? this.create(), end = reader.pos + length;
		while (reader.pos < end) {
			let [fieldNo, wireType] = reader.tag();
			switch (fieldNo) {
				case 1:
					message.capability = reader.string();
					break;
				default:
					let u = options.readUnknownField;
					if (u === "throw") throw new globalThis.Error(`Unknown field ${fieldNo} (wire type ${wireType}) for ${this.typeName}`);
					let d = reader.skip(wireType);
					if (u !== false) (u === true ? UnknownFieldHandler.onRead : u)(this.typeName, message, fieldNo, wireType, d);
			}
		}
		return message;
	}
	internalBinaryWrite(message, writer, options) {
		if (message.capability !== "") writer.tag(1, WireType.LengthDelimited).string(message.capability);
		let u = options.writeUnknownFields;
		if (u !== false) (u == true ? UnknownFieldHandler.onWrite : u)(this.typeName, message, writer);
		return writer;
	}
};
/**
* @generated MessageType for protobuf message operation.v1.CapabilityMissing
*/
var CapabilityMissing = new CapabilityMissing$Type();
var ReadOnlyViolation$Type = class extends MessageType {
	constructor() {
		super("operation.v1.ReadOnlyViolation", [{
			no: 1,
			name: "field",
			kind: "scalar",
			T: 9
		}]);
	}
	create(value) {
		const message = globalThis.Object.create(this.messagePrototype);
		message.field = "";
		if (value !== void 0) reflectionMergePartial(this, message, value);
		return message;
	}
	internalBinaryRead(reader, length, options, target) {
		let message = target ?? this.create(), end = reader.pos + length;
		while (reader.pos < end) {
			let [fieldNo, wireType] = reader.tag();
			switch (fieldNo) {
				case 1:
					message.field = reader.string();
					break;
				default:
					let u = options.readUnknownField;
					if (u === "throw") throw new globalThis.Error(`Unknown field ${fieldNo} (wire type ${wireType}) for ${this.typeName}`);
					let d = reader.skip(wireType);
					if (u !== false) (u === true ? UnknownFieldHandler.onRead : u)(this.typeName, message, fieldNo, wireType, d);
			}
		}
		return message;
	}
	internalBinaryWrite(message, writer, options) {
		if (message.field !== "") writer.tag(1, WireType.LengthDelimited).string(message.field);
		let u = options.writeUnknownFields;
		if (u !== false) (u == true ? UnknownFieldHandler.onWrite : u)(this.typeName, message, writer);
		return writer;
	}
};
/**
* @generated MessageType for protobuf message operation.v1.ReadOnlyViolation
*/
var ReadOnlyViolation = new ReadOnlyViolation$Type();
var GetStateRequest$Type = class extends MessageType {
	constructor() {
		super("operation.v1.GetStateRequest", [{
			no: 1,
			name: "plugin_id",
			kind: "scalar",
			T: 9
		}, {
			no: 2,
			name: "object_path",
			kind: "scalar",
			T: 9
		}]);
	}
	create(value) {
		const message = globalThis.Object.create(this.messagePrototype);
		message.pluginId = "";
		message.objectPath = "";
		if (value !== void 0) reflectionMergePartial(this, message, value);
		return message;
	}
	internalBinaryRead(reader, length, options, target) {
		let message = target ?? this.create(), end = reader.pos + length;
		while (reader.pos < end) {
			let [fieldNo, wireType] = reader.tag();
			switch (fieldNo) {
				case 1:
					message.pluginId = reader.string();
					break;
				case 2:
					message.objectPath = reader.string();
					break;
				default:
					let u = options.readUnknownField;
					if (u === "throw") throw new globalThis.Error(`Unknown field ${fieldNo} (wire type ${wireType}) for ${this.typeName}`);
					let d = reader.skip(wireType);
					if (u !== false) (u === true ? UnknownFieldHandler.onRead : u)(this.typeName, message, fieldNo, wireType, d);
			}
		}
		return message;
	}
	internalBinaryWrite(message, writer, options) {
		if (message.pluginId !== "") writer.tag(1, WireType.LengthDelimited).string(message.pluginId);
		if (message.objectPath !== "") writer.tag(2, WireType.LengthDelimited).string(message.objectPath);
		let u = options.writeUnknownFields;
		if (u !== false) (u == true ? UnknownFieldHandler.onWrite : u)(this.typeName, message, writer);
		return writer;
	}
};
/**
* @generated MessageType for protobuf message operation.v1.GetStateRequest
*/
var GetStateRequest = new GetStateRequest$Type();
var GetStateResponse$Type = class extends MessageType {
	constructor() {
		super("operation.v1.GetStateResponse", [
			{
				no: 1,
				name: "state",
				kind: "message",
				T: () => Struct
			},
			{
				no: 2,
				name: "effective_hash",
				kind: "scalar",
				T: 9
			},
			{
				no: 3,
				name: "at_event_id",
				kind: "scalar",
				T: 4
			},
			{
				no: 4,
				name: "value",
				kind: "message",
				T: () => Value
			}
		]);
	}
	create(value) {
		const message = globalThis.Object.create(this.messagePrototype);
		message.effectiveHash = "";
		message.atEventId = "0";
		if (value !== void 0) reflectionMergePartial(this, message, value);
		return message;
	}
	internalBinaryRead(reader, length, options, target) {
		let message = target ?? this.create(), end = reader.pos + length;
		while (reader.pos < end) {
			let [fieldNo, wireType] = reader.tag();
			switch (fieldNo) {
				case 1:
					message.state = Struct.internalBinaryRead(reader, reader.uint32(), options, message.state);
					break;
				case 2:
					message.effectiveHash = reader.string();
					break;
				case 3:
					message.atEventId = reader.uint64().toString();
					break;
				case 4:
					message.value = Value.internalBinaryRead(reader, reader.uint32(), options, message.value);
					break;
				default:
					let u = options.readUnknownField;
					if (u === "throw") throw new globalThis.Error(`Unknown field ${fieldNo} (wire type ${wireType}) for ${this.typeName}`);
					let d = reader.skip(wireType);
					if (u !== false) (u === true ? UnknownFieldHandler.onRead : u)(this.typeName, message, fieldNo, wireType, d);
			}
		}
		return message;
	}
	internalBinaryWrite(message, writer, options) {
		if (message.state) Struct.internalBinaryWrite(message.state, writer.tag(1, WireType.LengthDelimited).fork(), options).join();
		if (message.effectiveHash !== "") writer.tag(2, WireType.LengthDelimited).string(message.effectiveHash);
		if (message.atEventId !== "0") writer.tag(3, WireType.Varint).uint64(message.atEventId);
		if (message.value) Value.internalBinaryWrite(message.value, writer.tag(4, WireType.LengthDelimited).fork(), options).join();
		let u = options.writeUnknownFields;
		if (u !== false) (u == true ? UnknownFieldHandler.onWrite : u)(this.typeName, message, writer);
		return writer;
	}
};
/**
* @generated MessageType for protobuf message operation.v1.GetStateResponse
*/
var GetStateResponse = new GetStateResponse$Type();
var BatchMutateRequest$Type = class extends MessageType {
	constructor() {
		super("operation.v1.BatchMutateRequest", [
			{
				no: 1,
				name: "mutations",
				kind: "message",
				repeat: 2,
				T: () => MutateRequest
			},
			{
				no: 2,
				name: "atomic",
				kind: "scalar",
				T: 8
			},
			{
				no: 3,
				name: "actor_id",
				kind: "scalar",
				T: 9
			}
		]);
	}
	create(value) {
		const message = globalThis.Object.create(this.messagePrototype);
		message.mutations = [];
		message.atomic = false;
		message.actorId = "";
		if (value !== void 0) reflectionMergePartial(this, message, value);
		return message;
	}
	internalBinaryRead(reader, length, options, target) {
		let message = target ?? this.create(), end = reader.pos + length;
		while (reader.pos < end) {
			let [fieldNo, wireType] = reader.tag();
			switch (fieldNo) {
				case 1:
					message.mutations.push(MutateRequest.internalBinaryRead(reader, reader.uint32(), options));
					break;
				case 2:
					message.atomic = reader.bool();
					break;
				case 3:
					message.actorId = reader.string();
					break;
				default:
					let u = options.readUnknownField;
					if (u === "throw") throw new globalThis.Error(`Unknown field ${fieldNo} (wire type ${wireType}) for ${this.typeName}`);
					let d = reader.skip(wireType);
					if (u !== false) (u === true ? UnknownFieldHandler.onRead : u)(this.typeName, message, fieldNo, wireType, d);
			}
		}
		return message;
	}
	internalBinaryWrite(message, writer, options) {
		for (let i = 0; i < message.mutations.length; i++) MutateRequest.internalBinaryWrite(message.mutations[i], writer.tag(1, WireType.LengthDelimited).fork(), options).join();
		if (message.atomic !== false) writer.tag(2, WireType.Varint).bool(message.atomic);
		if (message.actorId !== "") writer.tag(3, WireType.LengthDelimited).string(message.actorId);
		let u = options.writeUnknownFields;
		if (u !== false) (u == true ? UnknownFieldHandler.onWrite : u)(this.typeName, message, writer);
		return writer;
	}
};
/**
* @generated MessageType for protobuf message operation.v1.BatchMutateRequest
*/
var BatchMutateRequest = new BatchMutateRequest$Type();
var BatchMutateResponse$Type = class extends MessageType {
	constructor() {
		super("operation.v1.BatchMutateResponse", [
			{
				no: 1,
				name: "success",
				kind: "scalar",
				T: 8
			},
			{
				no: 2,
				name: "results",
				kind: "message",
				repeat: 2,
				T: () => MutateResponse
			},
			{
				no: 3,
				name: "failed_index",
				kind: "scalar",
				T: 5
			}
		]);
	}
	create(value) {
		const message = globalThis.Object.create(this.messagePrototype);
		message.success = false;
		message.results = [];
		message.failedIndex = 0;
		if (value !== void 0) reflectionMergePartial(this, message, value);
		return message;
	}
	internalBinaryRead(reader, length, options, target) {
		let message = target ?? this.create(), end = reader.pos + length;
		while (reader.pos < end) {
			let [fieldNo, wireType] = reader.tag();
			switch (fieldNo) {
				case 1:
					message.success = reader.bool();
					break;
				case 2:
					message.results.push(MutateResponse.internalBinaryRead(reader, reader.uint32(), options));
					break;
				case 3:
					message.failedIndex = reader.int32();
					break;
				default:
					let u = options.readUnknownField;
					if (u === "throw") throw new globalThis.Error(`Unknown field ${fieldNo} (wire type ${wireType}) for ${this.typeName}`);
					let d = reader.skip(wireType);
					if (u !== false) (u === true ? UnknownFieldHandler.onRead : u)(this.typeName, message, fieldNo, wireType, d);
			}
		}
		return message;
	}
	internalBinaryWrite(message, writer, options) {
		if (message.success !== false) writer.tag(1, WireType.Varint).bool(message.success);
		for (let i = 0; i < message.results.length; i++) MutateResponse.internalBinaryWrite(message.results[i], writer.tag(2, WireType.LengthDelimited).fork(), options).join();
		if (message.failedIndex !== 0) writer.tag(3, WireType.Varint).int32(message.failedIndex);
		let u = options.writeUnknownFields;
		if (u !== false) (u == true ? UnknownFieldHandler.onWrite : u)(this.typeName, message, writer);
		return writer;
	}
};
/**
* @generated MessageType for protobuf message operation.v1.BatchMutateResponse
*/
var BatchMutateResponse = new BatchMutateResponse$Type();
var ListPluginsResponse$Type = class extends MessageType {
	constructor() {
		super("operation.v1.ListPluginsResponse", [{
			no: 1,
			name: "plugins",
			kind: "message",
			repeat: 2,
			T: () => PluginInfo
		}]);
	}
	create(value) {
		const message = globalThis.Object.create(this.messagePrototype);
		message.plugins = [];
		if (value !== void 0) reflectionMergePartial(this, message, value);
		return message;
	}
	internalBinaryRead(reader, length, options, target) {
		let message = target ?? this.create(), end = reader.pos + length;
		while (reader.pos < end) {
			let [fieldNo, wireType] = reader.tag();
			switch (fieldNo) {
				case 1:
					message.plugins.push(PluginInfo.internalBinaryRead(reader, reader.uint32(), options));
					break;
				default:
					let u = options.readUnknownField;
					if (u === "throw") throw new globalThis.Error(`Unknown field ${fieldNo} (wire type ${wireType}) for ${this.typeName}`);
					let d = reader.skip(wireType);
					if (u !== false) (u === true ? UnknownFieldHandler.onRead : u)(this.typeName, message, fieldNo, wireType, d);
			}
		}
		return message;
	}
	internalBinaryWrite(message, writer, options) {
		for (let i = 0; i < message.plugins.length; i++) PluginInfo.internalBinaryWrite(message.plugins[i], writer.tag(1, WireType.LengthDelimited).fork(), options).join();
		let u = options.writeUnknownFields;
		if (u !== false) (u == true ? UnknownFieldHandler.onWrite : u)(this.typeName, message, writer);
		return writer;
	}
};
/**
* @generated MessageType for protobuf message operation.v1.ListPluginsResponse
*/
var ListPluginsResponse = new ListPluginsResponse$Type();
var PluginInfo$Type = class extends MessageType {
	constructor() {
		super("operation.v1.PluginInfo", [
			{
				no: 1,
				name: "id",
				kind: "scalar",
				T: 9
			},
			{
				no: 2,
				name: "name",
				kind: "scalar",
				T: 9
			},
			{
				no: 3,
				name: "version",
				kind: "scalar",
				T: 9
			},
			{
				no: 4,
				name: "description",
				kind: "scalar",
				T: 9
			},
			{
				no: 5,
				name: "dbus_path",
				kind: "scalar",
				T: 9
			},
			{
				no: 6,
				name: "interfaces",
				kind: "scalar",
				repeat: 2,
				T: 9
			},
			{
				no: 7,
				name: "tags",
				kind: "scalar",
				repeat: 2,
				T: 9
			}
		]);
	}
	create(value) {
		const message = globalThis.Object.create(this.messagePrototype);
		message.id = "";
		message.name = "";
		message.version = "";
		message.description = "";
		message.dbusPath = "";
		message.interfaces = [];
		message.tags = [];
		if (value !== void 0) reflectionMergePartial(this, message, value);
		return message;
	}
	internalBinaryRead(reader, length, options, target) {
		let message = target ?? this.create(), end = reader.pos + length;
		while (reader.pos < end) {
			let [fieldNo, wireType] = reader.tag();
			switch (fieldNo) {
				case 1:
					message.id = reader.string();
					break;
				case 2:
					message.name = reader.string();
					break;
				case 3:
					message.version = reader.string();
					break;
				case 4:
					message.description = reader.string();
					break;
				case 5:
					message.dbusPath = reader.string();
					break;
				case 6:
					message.interfaces.push(reader.string());
					break;
				case 7:
					message.tags.push(reader.string());
					break;
				default:
					let u = options.readUnknownField;
					if (u === "throw") throw new globalThis.Error(`Unknown field ${fieldNo} (wire type ${wireType}) for ${this.typeName}`);
					let d = reader.skip(wireType);
					if (u !== false) (u === true ? UnknownFieldHandler.onRead : u)(this.typeName, message, fieldNo, wireType, d);
			}
		}
		return message;
	}
	internalBinaryWrite(message, writer, options) {
		if (message.id !== "") writer.tag(1, WireType.LengthDelimited).string(message.id);
		if (message.name !== "") writer.tag(2, WireType.LengthDelimited).string(message.name);
		if (message.version !== "") writer.tag(3, WireType.LengthDelimited).string(message.version);
		if (message.description !== "") writer.tag(4, WireType.LengthDelimited).string(message.description);
		if (message.dbusPath !== "") writer.tag(5, WireType.LengthDelimited).string(message.dbusPath);
		for (let i = 0; i < message.interfaces.length; i++) writer.tag(6, WireType.LengthDelimited).string(message.interfaces[i]);
		for (let i = 0; i < message.tags.length; i++) writer.tag(7, WireType.LengthDelimited).string(message.tags[i]);
		let u = options.writeUnknownFields;
		if (u !== false) (u == true ? UnknownFieldHandler.onWrite : u)(this.typeName, message, writer);
		return writer;
	}
};
/**
* @generated MessageType for protobuf message operation.v1.PluginInfo
*/
var PluginInfo = new PluginInfo$Type();
var GetSchemaRequest$Type = class extends MessageType {
	constructor() {
		super("operation.v1.GetSchemaRequest", [{
			no: 1,
			name: "plugin_id",
			kind: "scalar",
			T: 9
		}, {
			no: 2,
			name: "format",
			kind: "scalar",
			T: 9
		}]);
	}
	create(value) {
		const message = globalThis.Object.create(this.messagePrototype);
		message.pluginId = "";
		message.format = "";
		if (value !== void 0) reflectionMergePartial(this, message, value);
		return message;
	}
	internalBinaryRead(reader, length, options, target) {
		let message = target ?? this.create(), end = reader.pos + length;
		while (reader.pos < end) {
			let [fieldNo, wireType] = reader.tag();
			switch (fieldNo) {
				case 1:
					message.pluginId = reader.string();
					break;
				case 2:
					message.format = reader.string();
					break;
				default:
					let u = options.readUnknownField;
					if (u === "throw") throw new globalThis.Error(`Unknown field ${fieldNo} (wire type ${wireType}) for ${this.typeName}`);
					let d = reader.skip(wireType);
					if (u !== false) (u === true ? UnknownFieldHandler.onRead : u)(this.typeName, message, fieldNo, wireType, d);
			}
		}
		return message;
	}
	internalBinaryWrite(message, writer, options) {
		if (message.pluginId !== "") writer.tag(1, WireType.LengthDelimited).string(message.pluginId);
		if (message.format !== "") writer.tag(2, WireType.LengthDelimited).string(message.format);
		let u = options.writeUnknownFields;
		if (u !== false) (u == true ? UnknownFieldHandler.onWrite : u)(this.typeName, message, writer);
		return writer;
	}
};
/**
* @generated MessageType for protobuf message operation.v1.GetSchemaRequest
*/
var GetSchemaRequest = new GetSchemaRequest$Type();
var GetSchemaResponse$Type = class extends MessageType {
	constructor() {
		super("operation.v1.GetSchemaResponse", [
			{
				no: 1,
				name: "schema_json",
				kind: "scalar",
				T: 9
			},
			{
				no: 2,
				name: "dialect",
				kind: "scalar",
				T: 9
			},
			{
				no: 3,
				name: "version",
				kind: "scalar",
				T: 9
			}
		]);
	}
	create(value) {
		const message = globalThis.Object.create(this.messagePrototype);
		message.schemaJson = "";
		message.dialect = "";
		message.version = "";
		if (value !== void 0) reflectionMergePartial(this, message, value);
		return message;
	}
	internalBinaryRead(reader, length, options, target) {
		let message = target ?? this.create(), end = reader.pos + length;
		while (reader.pos < end) {
			let [fieldNo, wireType] = reader.tag();
			switch (fieldNo) {
				case 1:
					message.schemaJson = reader.string();
					break;
				case 2:
					message.dialect = reader.string();
					break;
				case 3:
					message.version = reader.string();
					break;
				default:
					let u = options.readUnknownField;
					if (u === "throw") throw new globalThis.Error(`Unknown field ${fieldNo} (wire type ${wireType}) for ${this.typeName}`);
					let d = reader.skip(wireType);
					if (u !== false) (u === true ? UnknownFieldHandler.onRead : u)(this.typeName, message, fieldNo, wireType, d);
			}
		}
		return message;
	}
	internalBinaryWrite(message, writer, options) {
		if (message.schemaJson !== "") writer.tag(1, WireType.LengthDelimited).string(message.schemaJson);
		if (message.dialect !== "") writer.tag(2, WireType.LengthDelimited).string(message.dialect);
		if (message.version !== "") writer.tag(3, WireType.LengthDelimited).string(message.version);
		let u = options.writeUnknownFields;
		if (u !== false) (u == true ? UnknownFieldHandler.onWrite : u)(this.typeName, message, writer);
		return writer;
	}
};
/**
* @generated MessageType for protobuf message operation.v1.GetSchemaResponse
*/
var GetSchemaResponse = new GetSchemaResponse$Type();
var CallMethodRequest$Type = class extends MessageType {
	constructor() {
		super("operation.v1.CallMethodRequest", [
			{
				no: 1,
				name: "plugin_id",
				kind: "scalar",
				T: 9
			},
			{
				no: 2,
				name: "object_path",
				kind: "scalar",
				T: 9
			},
			{
				no: 3,
				name: "interface_name",
				kind: "scalar",
				T: 9
			},
			{
				no: 4,
				name: "method_name",
				kind: "scalar",
				T: 9
			},
			{
				no: 5,
				name: "arguments",
				kind: "message",
				repeat: 2,
				T: () => Value
			},
			{
				no: 6,
				name: "actor_id",
				kind: "scalar",
				T: 9
			},
			{
				no: 7,
				name: "capability_id",
				kind: "scalar",
				T: 9
			}
		]);
	}
	create(value) {
		const message = globalThis.Object.create(this.messagePrototype);
		message.pluginId = "";
		message.objectPath = "";
		message.interfaceName = "";
		message.methodName = "";
		message.arguments = [];
		message.actorId = "";
		message.capabilityId = "";
		if (value !== void 0) reflectionMergePartial(this, message, value);
		return message;
	}
	internalBinaryRead(reader, length, options, target) {
		let message = target ?? this.create(), end = reader.pos + length;
		while (reader.pos < end) {
			let [fieldNo, wireType] = reader.tag();
			switch (fieldNo) {
				case 1:
					message.pluginId = reader.string();
					break;
				case 2:
					message.objectPath = reader.string();
					break;
				case 3:
					message.interfaceName = reader.string();
					break;
				case 4:
					message.methodName = reader.string();
					break;
				case 5:
					message.arguments.push(Value.internalBinaryRead(reader, reader.uint32(), options));
					break;
				case 6:
					message.actorId = reader.string();
					break;
				case 7:
					message.capabilityId = reader.string();
					break;
				default:
					let u = options.readUnknownField;
					if (u === "throw") throw new globalThis.Error(`Unknown field ${fieldNo} (wire type ${wireType}) for ${this.typeName}`);
					let d = reader.skip(wireType);
					if (u !== false) (u === true ? UnknownFieldHandler.onRead : u)(this.typeName, message, fieldNo, wireType, d);
			}
		}
		return message;
	}
	internalBinaryWrite(message, writer, options) {
		if (message.pluginId !== "") writer.tag(1, WireType.LengthDelimited).string(message.pluginId);
		if (message.objectPath !== "") writer.tag(2, WireType.LengthDelimited).string(message.objectPath);
		if (message.interfaceName !== "") writer.tag(3, WireType.LengthDelimited).string(message.interfaceName);
		if (message.methodName !== "") writer.tag(4, WireType.LengthDelimited).string(message.methodName);
		for (let i = 0; i < message.arguments.length; i++) Value.internalBinaryWrite(message.arguments[i], writer.tag(5, WireType.LengthDelimited).fork(), options).join();
		if (message.actorId !== "") writer.tag(6, WireType.LengthDelimited).string(message.actorId);
		if (message.capabilityId !== "") writer.tag(7, WireType.LengthDelimited).string(message.capabilityId);
		let u = options.writeUnknownFields;
		if (u !== false) (u == true ? UnknownFieldHandler.onWrite : u)(this.typeName, message, writer);
		return writer;
	}
};
/**
* @generated MessageType for protobuf message operation.v1.CallMethodRequest
*/
var CallMethodRequest = new CallMethodRequest$Type();
var CallMethodResponse$Type = class extends MessageType {
	constructor() {
		super("operation.v1.CallMethodResponse", [
			{
				no: 1,
				name: "success",
				kind: "scalar",
				T: 8
			},
			{
				no: 2,
				name: "result",
				kind: "message",
				T: () => Value
			},
			{
				no: 3,
				name: "event_id",
				kind: "scalar",
				T: 4
			},
			{
				no: 4,
				name: "event_hash",
				kind: "scalar",
				T: 9
			},
			{
				no: 5,
				name: "error",
				kind: "message",
				T: () => MutationError
			}
		]);
	}
	create(value) {
		const message = globalThis.Object.create(this.messagePrototype);
		message.success = false;
		message.eventId = "0";
		message.eventHash = "";
		if (value !== void 0) reflectionMergePartial(this, message, value);
		return message;
	}
	internalBinaryRead(reader, length, options, target) {
		let message = target ?? this.create(), end = reader.pos + length;
		while (reader.pos < end) {
			let [fieldNo, wireType] = reader.tag();
			switch (fieldNo) {
				case 1:
					message.success = reader.bool();
					break;
				case 2:
					message.result = Value.internalBinaryRead(reader, reader.uint32(), options, message.result);
					break;
				case 3:
					message.eventId = reader.uint64().toString();
					break;
				case 4:
					message.eventHash = reader.string();
					break;
				case 5:
					message.error = MutationError.internalBinaryRead(reader, reader.uint32(), options, message.error);
					break;
				default:
					let u = options.readUnknownField;
					if (u === "throw") throw new globalThis.Error(`Unknown field ${fieldNo} (wire type ${wireType}) for ${this.typeName}`);
					let d = reader.skip(wireType);
					if (u !== false) (u === true ? UnknownFieldHandler.onRead : u)(this.typeName, message, fieldNo, wireType, d);
			}
		}
		return message;
	}
	internalBinaryWrite(message, writer, options) {
		if (message.success !== false) writer.tag(1, WireType.Varint).bool(message.success);
		if (message.result) Value.internalBinaryWrite(message.result, writer.tag(2, WireType.LengthDelimited).fork(), options).join();
		if (message.eventId !== "0") writer.tag(3, WireType.Varint).uint64(message.eventId);
		if (message.eventHash !== "") writer.tag(4, WireType.LengthDelimited).string(message.eventHash);
		if (message.error) MutationError.internalBinaryWrite(message.error, writer.tag(5, WireType.LengthDelimited).fork(), options).join();
		let u = options.writeUnknownFields;
		if (u !== false) (u == true ? UnknownFieldHandler.onWrite : u)(this.typeName, message, writer);
		return writer;
	}
};
/**
* @generated MessageType for protobuf message operation.v1.CallMethodResponse
*/
var CallMethodResponse = new CallMethodResponse$Type();
var GetPropertyRequest$Type = class extends MessageType {
	constructor() {
		super("operation.v1.GetPropertyRequest", [
			{
				no: 1,
				name: "plugin_id",
				kind: "scalar",
				T: 9
			},
			{
				no: 2,
				name: "object_path",
				kind: "scalar",
				T: 9
			},
			{
				no: 3,
				name: "interface_name",
				kind: "scalar",
				T: 9
			},
			{
				no: 4,
				name: "property_name",
				kind: "scalar",
				T: 9
			}
		]);
	}
	create(value) {
		const message = globalThis.Object.create(this.messagePrototype);
		message.pluginId = "";
		message.objectPath = "";
		message.interfaceName = "";
		message.propertyName = "";
		if (value !== void 0) reflectionMergePartial(this, message, value);
		return message;
	}
	internalBinaryRead(reader, length, options, target) {
		let message = target ?? this.create(), end = reader.pos + length;
		while (reader.pos < end) {
			let [fieldNo, wireType] = reader.tag();
			switch (fieldNo) {
				case 1:
					message.pluginId = reader.string();
					break;
				case 2:
					message.objectPath = reader.string();
					break;
				case 3:
					message.interfaceName = reader.string();
					break;
				case 4:
					message.propertyName = reader.string();
					break;
				default:
					let u = options.readUnknownField;
					if (u === "throw") throw new globalThis.Error(`Unknown field ${fieldNo} (wire type ${wireType}) for ${this.typeName}`);
					let d = reader.skip(wireType);
					if (u !== false) (u === true ? UnknownFieldHandler.onRead : u)(this.typeName, message, fieldNo, wireType, d);
			}
		}
		return message;
	}
	internalBinaryWrite(message, writer, options) {
		if (message.pluginId !== "") writer.tag(1, WireType.LengthDelimited).string(message.pluginId);
		if (message.objectPath !== "") writer.tag(2, WireType.LengthDelimited).string(message.objectPath);
		if (message.interfaceName !== "") writer.tag(3, WireType.LengthDelimited).string(message.interfaceName);
		if (message.propertyName !== "") writer.tag(4, WireType.LengthDelimited).string(message.propertyName);
		let u = options.writeUnknownFields;
		if (u !== false) (u == true ? UnknownFieldHandler.onWrite : u)(this.typeName, message, writer);
		return writer;
	}
};
/**
* @generated MessageType for protobuf message operation.v1.GetPropertyRequest
*/
var GetPropertyRequest = new GetPropertyRequest$Type();
var GetPropertyResponse$Type = class extends MessageType {
	constructor() {
		super("operation.v1.GetPropertyResponse", [{
			no: 1,
			name: "value",
			kind: "message",
			T: () => Value
		}, {
			no: 2,
			name: "read_only",
			kind: "scalar",
			T: 8
		}]);
	}
	create(value) {
		const message = globalThis.Object.create(this.messagePrototype);
		message.readOnly = false;
		if (value !== void 0) reflectionMergePartial(this, message, value);
		return message;
	}
	internalBinaryRead(reader, length, options, target) {
		let message = target ?? this.create(), end = reader.pos + length;
		while (reader.pos < end) {
			let [fieldNo, wireType] = reader.tag();
			switch (fieldNo) {
				case 1:
					message.value = Value.internalBinaryRead(reader, reader.uint32(), options, message.value);
					break;
				case 2:
					message.readOnly = reader.bool();
					break;
				default:
					let u = options.readUnknownField;
					if (u === "throw") throw new globalThis.Error(`Unknown field ${fieldNo} (wire type ${wireType}) for ${this.typeName}`);
					let d = reader.skip(wireType);
					if (u !== false) (u === true ? UnknownFieldHandler.onRead : u)(this.typeName, message, fieldNo, wireType, d);
			}
		}
		return message;
	}
	internalBinaryWrite(message, writer, options) {
		if (message.value) Value.internalBinaryWrite(message.value, writer.tag(1, WireType.LengthDelimited).fork(), options).join();
		if (message.readOnly !== false) writer.tag(2, WireType.Varint).bool(message.readOnly);
		let u = options.writeUnknownFields;
		if (u !== false) (u == true ? UnknownFieldHandler.onWrite : u)(this.typeName, message, writer);
		return writer;
	}
};
/**
* @generated MessageType for protobuf message operation.v1.GetPropertyResponse
*/
var GetPropertyResponse = new GetPropertyResponse$Type();
var SetPropertyRequest$Type = class extends MessageType {
	constructor() {
		super("operation.v1.SetPropertyRequest", [
			{
				no: 1,
				name: "plugin_id",
				kind: "scalar",
				T: 9
			},
			{
				no: 2,
				name: "object_path",
				kind: "scalar",
				T: 9
			},
			{
				no: 3,
				name: "interface_name",
				kind: "scalar",
				T: 9
			},
			{
				no: 4,
				name: "property_name",
				kind: "scalar",
				T: 9
			},
			{
				no: 5,
				name: "value",
				kind: "message",
				T: () => Value
			},
			{
				no: 6,
				name: "actor_id",
				kind: "scalar",
				T: 9
			},
			{
				no: 7,
				name: "capability_id",
				kind: "scalar",
				T: 9
			}
		]);
	}
	create(value) {
		const message = globalThis.Object.create(this.messagePrototype);
		message.pluginId = "";
		message.objectPath = "";
		message.interfaceName = "";
		message.propertyName = "";
		message.actorId = "";
		message.capabilityId = "";
		if (value !== void 0) reflectionMergePartial(this, message, value);
		return message;
	}
	internalBinaryRead(reader, length, options, target) {
		let message = target ?? this.create(), end = reader.pos + length;
		while (reader.pos < end) {
			let [fieldNo, wireType] = reader.tag();
			switch (fieldNo) {
				case 1:
					message.pluginId = reader.string();
					break;
				case 2:
					message.objectPath = reader.string();
					break;
				case 3:
					message.interfaceName = reader.string();
					break;
				case 4:
					message.propertyName = reader.string();
					break;
				case 5:
					message.value = Value.internalBinaryRead(reader, reader.uint32(), options, message.value);
					break;
				case 6:
					message.actorId = reader.string();
					break;
				case 7:
					message.capabilityId = reader.string();
					break;
				default:
					let u = options.readUnknownField;
					if (u === "throw") throw new globalThis.Error(`Unknown field ${fieldNo} (wire type ${wireType}) for ${this.typeName}`);
					let d = reader.skip(wireType);
					if (u !== false) (u === true ? UnknownFieldHandler.onRead : u)(this.typeName, message, fieldNo, wireType, d);
			}
		}
		return message;
	}
	internalBinaryWrite(message, writer, options) {
		if (message.pluginId !== "") writer.tag(1, WireType.LengthDelimited).string(message.pluginId);
		if (message.objectPath !== "") writer.tag(2, WireType.LengthDelimited).string(message.objectPath);
		if (message.interfaceName !== "") writer.tag(3, WireType.LengthDelimited).string(message.interfaceName);
		if (message.propertyName !== "") writer.tag(4, WireType.LengthDelimited).string(message.propertyName);
		if (message.value) Value.internalBinaryWrite(message.value, writer.tag(5, WireType.LengthDelimited).fork(), options).join();
		if (message.actorId !== "") writer.tag(6, WireType.LengthDelimited).string(message.actorId);
		if (message.capabilityId !== "") writer.tag(7, WireType.LengthDelimited).string(message.capabilityId);
		let u = options.writeUnknownFields;
		if (u !== false) (u == true ? UnknownFieldHandler.onWrite : u)(this.typeName, message, writer);
		return writer;
	}
};
/**
* @generated MessageType for protobuf message operation.v1.SetPropertyRequest
*/
var SetPropertyRequest = new SetPropertyRequest$Type();
var SetPropertyResponse$Type = class extends MessageType {
	constructor() {
		super("operation.v1.SetPropertyResponse", [
			{
				no: 1,
				name: "success",
				kind: "scalar",
				T: 8
			},
			{
				no: 2,
				name: "event_id",
				kind: "scalar",
				T: 4
			},
			{
				no: 3,
				name: "event_hash",
				kind: "scalar",
				T: 9
			},
			{
				no: 4,
				name: "error",
				kind: "message",
				T: () => MutationError
			}
		]);
	}
	create(value) {
		const message = globalThis.Object.create(this.messagePrototype);
		message.success = false;
		message.eventId = "0";
		message.eventHash = "";
		if (value !== void 0) reflectionMergePartial(this, message, value);
		return message;
	}
	internalBinaryRead(reader, length, options, target) {
		let message = target ?? this.create(), end = reader.pos + length;
		while (reader.pos < end) {
			let [fieldNo, wireType] = reader.tag();
			switch (fieldNo) {
				case 1:
					message.success = reader.bool();
					break;
				case 2:
					message.eventId = reader.uint64().toString();
					break;
				case 3:
					message.eventHash = reader.string();
					break;
				case 4:
					message.error = MutationError.internalBinaryRead(reader, reader.uint32(), options, message.error);
					break;
				default:
					let u = options.readUnknownField;
					if (u === "throw") throw new globalThis.Error(`Unknown field ${fieldNo} (wire type ${wireType}) for ${this.typeName}`);
					let d = reader.skip(wireType);
					if (u !== false) (u === true ? UnknownFieldHandler.onRead : u)(this.typeName, message, fieldNo, wireType, d);
			}
		}
		return message;
	}
	internalBinaryWrite(message, writer, options) {
		if (message.success !== false) writer.tag(1, WireType.Varint).bool(message.success);
		if (message.eventId !== "0") writer.tag(2, WireType.Varint).uint64(message.eventId);
		if (message.eventHash !== "") writer.tag(3, WireType.LengthDelimited).string(message.eventHash);
		if (message.error) MutationError.internalBinaryWrite(message.error, writer.tag(4, WireType.LengthDelimited).fork(), options).join();
		let u = options.writeUnknownFields;
		if (u !== false) (u == true ? UnknownFieldHandler.onWrite : u)(this.typeName, message, writer);
		return writer;
	}
};
/**
* @generated MessageType for protobuf message operation.v1.SetPropertyResponse
*/
var SetPropertyResponse = new SetPropertyResponse$Type();
var SubscribeSignalsRequest$Type = class extends MessageType {
	constructor() {
		super("operation.v1.SubscribeSignalsRequest", [
			{
				no: 1,
				name: "plugin_id",
				kind: "scalar",
				T: 9
			},
			{
				no: 2,
				name: "signal_names",
				kind: "scalar",
				repeat: 2,
				T: 9
			},
			{
				no: 3,
				name: "object_path",
				kind: "scalar",
				T: 9
			}
		]);
	}
	create(value) {
		const message = globalThis.Object.create(this.messagePrototype);
		message.pluginId = "";
		message.signalNames = [];
		message.objectPath = "";
		if (value !== void 0) reflectionMergePartial(this, message, value);
		return message;
	}
	internalBinaryRead(reader, length, options, target) {
		let message = target ?? this.create(), end = reader.pos + length;
		while (reader.pos < end) {
			let [fieldNo, wireType] = reader.tag();
			switch (fieldNo) {
				case 1:
					message.pluginId = reader.string();
					break;
				case 2:
					message.signalNames.push(reader.string());
					break;
				case 3:
					message.objectPath = reader.string();
					break;
				default:
					let u = options.readUnknownField;
					if (u === "throw") throw new globalThis.Error(`Unknown field ${fieldNo} (wire type ${wireType}) for ${this.typeName}`);
					let d = reader.skip(wireType);
					if (u !== false) (u === true ? UnknownFieldHandler.onRead : u)(this.typeName, message, fieldNo, wireType, d);
			}
		}
		return message;
	}
	internalBinaryWrite(message, writer, options) {
		if (message.pluginId !== "") writer.tag(1, WireType.LengthDelimited).string(message.pluginId);
		for (let i = 0; i < message.signalNames.length; i++) writer.tag(2, WireType.LengthDelimited).string(message.signalNames[i]);
		if (message.objectPath !== "") writer.tag(3, WireType.LengthDelimited).string(message.objectPath);
		let u = options.writeUnknownFields;
		if (u !== false) (u == true ? UnknownFieldHandler.onWrite : u)(this.typeName, message, writer);
		return writer;
	}
};
/**
* @generated MessageType for protobuf message operation.v1.SubscribeSignalsRequest
*/
var SubscribeSignalsRequest = new SubscribeSignalsRequest$Type();
var Signal$Type = class extends MessageType {
	constructor() {
		super("operation.v1.Signal", [
			{
				no: 1,
				name: "plugin_id",
				kind: "scalar",
				T: 9
			},
			{
				no: 2,
				name: "object_path",
				kind: "scalar",
				T: 9
			},
			{
				no: 3,
				name: "interface_name",
				kind: "scalar",
				T: 9
			},
			{
				no: 4,
				name: "signal_name",
				kind: "scalar",
				T: 9
			},
			{
				no: 5,
				name: "arguments",
				kind: "message",
				repeat: 2,
				T: () => Value
			},
			{
				no: 6,
				name: "timestamp",
				kind: "message",
				T: () => Timestamp
			}
		]);
	}
	create(value) {
		const message = globalThis.Object.create(this.messagePrototype);
		message.pluginId = "";
		message.objectPath = "";
		message.interfaceName = "";
		message.signalName = "";
		message.arguments = [];
		if (value !== void 0) reflectionMergePartial(this, message, value);
		return message;
	}
	internalBinaryRead(reader, length, options, target) {
		let message = target ?? this.create(), end = reader.pos + length;
		while (reader.pos < end) {
			let [fieldNo, wireType] = reader.tag();
			switch (fieldNo) {
				case 1:
					message.pluginId = reader.string();
					break;
				case 2:
					message.objectPath = reader.string();
					break;
				case 3:
					message.interfaceName = reader.string();
					break;
				case 4:
					message.signalName = reader.string();
					break;
				case 5:
					message.arguments.push(Value.internalBinaryRead(reader, reader.uint32(), options));
					break;
				case 6:
					message.timestamp = Timestamp.internalBinaryRead(reader, reader.uint32(), options, message.timestamp);
					break;
				default:
					let u = options.readUnknownField;
					if (u === "throw") throw new globalThis.Error(`Unknown field ${fieldNo} (wire type ${wireType}) for ${this.typeName}`);
					let d = reader.skip(wireType);
					if (u !== false) (u === true ? UnknownFieldHandler.onRead : u)(this.typeName, message, fieldNo, wireType, d);
			}
		}
		return message;
	}
	internalBinaryWrite(message, writer, options) {
		if (message.pluginId !== "") writer.tag(1, WireType.LengthDelimited).string(message.pluginId);
		if (message.objectPath !== "") writer.tag(2, WireType.LengthDelimited).string(message.objectPath);
		if (message.interfaceName !== "") writer.tag(3, WireType.LengthDelimited).string(message.interfaceName);
		if (message.signalName !== "") writer.tag(4, WireType.LengthDelimited).string(message.signalName);
		for (let i = 0; i < message.arguments.length; i++) Value.internalBinaryWrite(message.arguments[i], writer.tag(5, WireType.LengthDelimited).fork(), options).join();
		if (message.timestamp) Timestamp.internalBinaryWrite(message.timestamp, writer.tag(6, WireType.LengthDelimited).fork(), options).join();
		let u = options.writeUnknownFields;
		if (u !== false) (u == true ? UnknownFieldHandler.onWrite : u)(this.typeName, message, writer);
		return writer;
	}
};
/**
* @generated MessageType for protobuf message operation.v1.Signal
*/
var Signal = new Signal$Type();
var GetEventsRequest$Type = class extends MessageType {
	constructor() {
		super("operation.v1.GetEventsRequest", [
			{
				no: 1,
				name: "from_event_id",
				kind: "scalar",
				T: 4
			},
			{
				no: 2,
				name: "to_event_id",
				kind: "scalar",
				T: 4
			},
			{
				no: 3,
				name: "limit",
				kind: "scalar",
				T: 13
			},
			{
				no: 4,
				name: "plugin_id",
				kind: "scalar",
				T: 9
			},
			{
				no: 5,
				name: "tags",
				kind: "scalar",
				repeat: 2,
				T: 9
			},
			{
				no: 6,
				name: "decision_filter",
				kind: "enum",
				T: () => [
					"operation.v1.Decision",
					Decision,
					"DECISION_"
				]
			}
		]);
	}
	create(value) {
		const message = globalThis.Object.create(this.messagePrototype);
		message.fromEventId = "0";
		message.toEventId = "0";
		message.limit = 0;
		message.pluginId = "";
		message.tags = [];
		message.decisionFilter = 0;
		if (value !== void 0) reflectionMergePartial(this, message, value);
		return message;
	}
	internalBinaryRead(reader, length, options, target) {
		let message = target ?? this.create(), end = reader.pos + length;
		while (reader.pos < end) {
			let [fieldNo, wireType] = reader.tag();
			switch (fieldNo) {
				case 1:
					message.fromEventId = reader.uint64().toString();
					break;
				case 2:
					message.toEventId = reader.uint64().toString();
					break;
				case 3:
					message.limit = reader.uint32();
					break;
				case 4:
					message.pluginId = reader.string();
					break;
				case 5:
					message.tags.push(reader.string());
					break;
				case 6:
					message.decisionFilter = reader.int32();
					break;
				default:
					let u = options.readUnknownField;
					if (u === "throw") throw new globalThis.Error(`Unknown field ${fieldNo} (wire type ${wireType}) for ${this.typeName}`);
					let d = reader.skip(wireType);
					if (u !== false) (u === true ? UnknownFieldHandler.onRead : u)(this.typeName, message, fieldNo, wireType, d);
			}
		}
		return message;
	}
	internalBinaryWrite(message, writer, options) {
		if (message.fromEventId !== "0") writer.tag(1, WireType.Varint).uint64(message.fromEventId);
		if (message.toEventId !== "0") writer.tag(2, WireType.Varint).uint64(message.toEventId);
		if (message.limit !== 0) writer.tag(3, WireType.Varint).uint32(message.limit);
		if (message.pluginId !== "") writer.tag(4, WireType.LengthDelimited).string(message.pluginId);
		for (let i = 0; i < message.tags.length; i++) writer.tag(5, WireType.LengthDelimited).string(message.tags[i]);
		if (message.decisionFilter !== 0) writer.tag(6, WireType.Varint).int32(message.decisionFilter);
		let u = options.writeUnknownFields;
		if (u !== false) (u == true ? UnknownFieldHandler.onWrite : u)(this.typeName, message, writer);
		return writer;
	}
};
/**
* @generated MessageType for protobuf message operation.v1.GetEventsRequest
*/
var GetEventsRequest = new GetEventsRequest$Type();
var GetEventsResponse$Type = class extends MessageType {
	constructor() {
		super("operation.v1.GetEventsResponse", [{
			no: 1,
			name: "events",
			kind: "message",
			repeat: 2,
			T: () => ChainEvent
		}, {
			no: 2,
			name: "has_more",
			kind: "scalar",
			T: 8
		}]);
	}
	create(value) {
		const message = globalThis.Object.create(this.messagePrototype);
		message.events = [];
		message.hasMore = false;
		if (value !== void 0) reflectionMergePartial(this, message, value);
		return message;
	}
	internalBinaryRead(reader, length, options, target) {
		let message = target ?? this.create(), end = reader.pos + length;
		while (reader.pos < end) {
			let [fieldNo, wireType] = reader.tag();
			switch (fieldNo) {
				case 1:
					message.events.push(ChainEvent.internalBinaryRead(reader, reader.uint32(), options));
					break;
				case 2:
					message.hasMore = reader.bool();
					break;
				default:
					let u = options.readUnknownField;
					if (u === "throw") throw new globalThis.Error(`Unknown field ${fieldNo} (wire type ${wireType}) for ${this.typeName}`);
					let d = reader.skip(wireType);
					if (u !== false) (u === true ? UnknownFieldHandler.onRead : u)(this.typeName, message, fieldNo, wireType, d);
			}
		}
		return message;
	}
	internalBinaryWrite(message, writer, options) {
		for (let i = 0; i < message.events.length; i++) ChainEvent.internalBinaryWrite(message.events[i], writer.tag(1, WireType.LengthDelimited).fork(), options).join();
		if (message.hasMore !== false) writer.tag(2, WireType.Varint).bool(message.hasMore);
		let u = options.writeUnknownFields;
		if (u !== false) (u == true ? UnknownFieldHandler.onWrite : u)(this.typeName, message, writer);
		return writer;
	}
};
/**
* @generated MessageType for protobuf message operation.v1.GetEventsResponse
*/
var GetEventsResponse = new GetEventsResponse$Type();
var ChainEvent$Type = class extends MessageType {
	constructor() {
		super("operation.v1.ChainEvent", [
			{
				no: 1,
				name: "event_id",
				kind: "scalar",
				T: 4
			},
			{
				no: 2,
				name: "prev_hash",
				kind: "scalar",
				T: 9
			},
			{
				no: 3,
				name: "event_hash",
				kind: "scalar",
				T: 9
			},
			{
				no: 4,
				name: "timestamp",
				kind: "message",
				T: () => Timestamp
			},
			{
				no: 5,
				name: "actor_id",
				kind: "scalar",
				T: 9
			},
			{
				no: 6,
				name: "capability_id",
				kind: "scalar",
				T: 9
			},
			{
				no: 7,
				name: "plugin_id",
				kind: "scalar",
				T: 9
			},
			{
				no: 8,
				name: "schema_version",
				kind: "scalar",
				T: 9
			},
			{
				no: 9,
				name: "operation_type",
				kind: "scalar",
				T: 9
			},
			{
				no: 10,
				name: "target",
				kind: "scalar",
				T: 9
			},
			{
				no: 11,
				name: "tags_touched",
				kind: "scalar",
				repeat: 2,
				T: 9
			},
			{
				no: 12,
				name: "decision",
				kind: "enum",
				T: () => [
					"operation.v1.Decision",
					Decision,
					"DECISION_"
				]
			},
			{
				no: 13,
				name: "deny_reason",
				kind: "message",
				T: () => DenyReason
			},
			{
				no: 14,
				name: "input_patch_hash",
				kind: "scalar",
				T: 9
			},
			{
				no: 15,
				name: "result_effective_hash",
				kind: "scalar",
				T: 9
			}
		]);
	}
	create(value) {
		const message = globalThis.Object.create(this.messagePrototype);
		message.eventId = "0";
		message.prevHash = "";
		message.eventHash = "";
		message.actorId = "";
		message.capabilityId = "";
		message.pluginId = "";
		message.schemaVersion = "";
		message.operationType = "";
		message.target = "";
		message.tagsTouched = [];
		message.decision = 0;
		message.inputPatchHash = "";
		message.resultEffectiveHash = "";
		if (value !== void 0) reflectionMergePartial(this, message, value);
		return message;
	}
	internalBinaryRead(reader, length, options, target) {
		let message = target ?? this.create(), end = reader.pos + length;
		while (reader.pos < end) {
			let [fieldNo, wireType] = reader.tag();
			switch (fieldNo) {
				case 1:
					message.eventId = reader.uint64().toString();
					break;
				case 2:
					message.prevHash = reader.string();
					break;
				case 3:
					message.eventHash = reader.string();
					break;
				case 4:
					message.timestamp = Timestamp.internalBinaryRead(reader, reader.uint32(), options, message.timestamp);
					break;
				case 5:
					message.actorId = reader.string();
					break;
				case 6:
					message.capabilityId = reader.string();
					break;
				case 7:
					message.pluginId = reader.string();
					break;
				case 8:
					message.schemaVersion = reader.string();
					break;
				case 9:
					message.operationType = reader.string();
					break;
				case 10:
					message.target = reader.string();
					break;
				case 11:
					message.tagsTouched.push(reader.string());
					break;
				case 12:
					message.decision = reader.int32();
					break;
				case 13:
					message.denyReason = DenyReason.internalBinaryRead(reader, reader.uint32(), options, message.denyReason);
					break;
				case 14:
					message.inputPatchHash = reader.string();
					break;
				case 15:
					message.resultEffectiveHash = reader.string();
					break;
				default:
					let u = options.readUnknownField;
					if (u === "throw") throw new globalThis.Error(`Unknown field ${fieldNo} (wire type ${wireType}) for ${this.typeName}`);
					let d = reader.skip(wireType);
					if (u !== false) (u === true ? UnknownFieldHandler.onRead : u)(this.typeName, message, fieldNo, wireType, d);
			}
		}
		return message;
	}
	internalBinaryWrite(message, writer, options) {
		if (message.eventId !== "0") writer.tag(1, WireType.Varint).uint64(message.eventId);
		if (message.prevHash !== "") writer.tag(2, WireType.LengthDelimited).string(message.prevHash);
		if (message.eventHash !== "") writer.tag(3, WireType.LengthDelimited).string(message.eventHash);
		if (message.timestamp) Timestamp.internalBinaryWrite(message.timestamp, writer.tag(4, WireType.LengthDelimited).fork(), options).join();
		if (message.actorId !== "") writer.tag(5, WireType.LengthDelimited).string(message.actorId);
		if (message.capabilityId !== "") writer.tag(6, WireType.LengthDelimited).string(message.capabilityId);
		if (message.pluginId !== "") writer.tag(7, WireType.LengthDelimited).string(message.pluginId);
		if (message.schemaVersion !== "") writer.tag(8, WireType.LengthDelimited).string(message.schemaVersion);
		if (message.operationType !== "") writer.tag(9, WireType.LengthDelimited).string(message.operationType);
		if (message.target !== "") writer.tag(10, WireType.LengthDelimited).string(message.target);
		for (let i = 0; i < message.tagsTouched.length; i++) writer.tag(11, WireType.LengthDelimited).string(message.tagsTouched[i]);
		if (message.decision !== 0) writer.tag(12, WireType.Varint).int32(message.decision);
		if (message.denyReason) DenyReason.internalBinaryWrite(message.denyReason, writer.tag(13, WireType.LengthDelimited).fork(), options).join();
		if (message.inputPatchHash !== "") writer.tag(14, WireType.LengthDelimited).string(message.inputPatchHash);
		if (message.resultEffectiveHash !== "") writer.tag(15, WireType.LengthDelimited).string(message.resultEffectiveHash);
		let u = options.writeUnknownFields;
		if (u !== false) (u == true ? UnknownFieldHandler.onWrite : u)(this.typeName, message, writer);
		return writer;
	}
};
/**
* @generated MessageType for protobuf message operation.v1.ChainEvent
*/
var ChainEvent = new ChainEvent$Type();
var SubscribeEventsRequest$Type = class extends MessageType {
	constructor() {
		super("operation.v1.SubscribeEventsRequest", [
			{
				no: 1,
				name: "from_event_id",
				kind: "scalar",
				T: 4
			},
			{
				no: 2,
				name: "plugin_id",
				kind: "scalar",
				T: 9
			},
			{
				no: 3,
				name: "tags",
				kind: "scalar",
				repeat: 2,
				T: 9
			}
		]);
	}
	create(value) {
		const message = globalThis.Object.create(this.messagePrototype);
		message.fromEventId = "0";
		message.pluginId = "";
		message.tags = [];
		if (value !== void 0) reflectionMergePartial(this, message, value);
		return message;
	}
	internalBinaryRead(reader, length, options, target) {
		let message = target ?? this.create(), end = reader.pos + length;
		while (reader.pos < end) {
			let [fieldNo, wireType] = reader.tag();
			switch (fieldNo) {
				case 1:
					message.fromEventId = reader.uint64().toString();
					break;
				case 2:
					message.pluginId = reader.string();
					break;
				case 3:
					message.tags.push(reader.string());
					break;
				default:
					let u = options.readUnknownField;
					if (u === "throw") throw new globalThis.Error(`Unknown field ${fieldNo} (wire type ${wireType}) for ${this.typeName}`);
					let d = reader.skip(wireType);
					if (u !== false) (u === true ? UnknownFieldHandler.onRead : u)(this.typeName, message, fieldNo, wireType, d);
			}
		}
		return message;
	}
	internalBinaryWrite(message, writer, options) {
		if (message.fromEventId !== "0") writer.tag(1, WireType.Varint).uint64(message.fromEventId);
		if (message.pluginId !== "") writer.tag(2, WireType.LengthDelimited).string(message.pluginId);
		for (let i = 0; i < message.tags.length; i++) writer.tag(3, WireType.LengthDelimited).string(message.tags[i]);
		let u = options.writeUnknownFields;
		if (u !== false) (u == true ? UnknownFieldHandler.onWrite : u)(this.typeName, message, writer);
		return writer;
	}
};
/**
* @generated MessageType for protobuf message operation.v1.SubscribeEventsRequest
*/
var SubscribeEventsRequest = new SubscribeEventsRequest$Type();
var VerifyChainRequest$Type = class extends MessageType {
	constructor() {
		super("operation.v1.VerifyChainRequest", [{
			no: 1,
			name: "from_event_id",
			kind: "scalar",
			T: 4
		}, {
			no: 2,
			name: "to_event_id",
			kind: "scalar",
			T: 4
		}]);
	}
	create(value) {
		const message = globalThis.Object.create(this.messagePrototype);
		message.fromEventId = "0";
		message.toEventId = "0";
		if (value !== void 0) reflectionMergePartial(this, message, value);
		return message;
	}
	internalBinaryRead(reader, length, options, target) {
		let message = target ?? this.create(), end = reader.pos + length;
		while (reader.pos < end) {
			let [fieldNo, wireType] = reader.tag();
			switch (fieldNo) {
				case 1:
					message.fromEventId = reader.uint64().toString();
					break;
				case 2:
					message.toEventId = reader.uint64().toString();
					break;
				default:
					let u = options.readUnknownField;
					if (u === "throw") throw new globalThis.Error(`Unknown field ${fieldNo} (wire type ${wireType}) for ${this.typeName}`);
					let d = reader.skip(wireType);
					if (u !== false) (u === true ? UnknownFieldHandler.onRead : u)(this.typeName, message, fieldNo, wireType, d);
			}
		}
		return message;
	}
	internalBinaryWrite(message, writer, options) {
		if (message.fromEventId !== "0") writer.tag(1, WireType.Varint).uint64(message.fromEventId);
		if (message.toEventId !== "0") writer.tag(2, WireType.Varint).uint64(message.toEventId);
		let u = options.writeUnknownFields;
		if (u !== false) (u == true ? UnknownFieldHandler.onWrite : u)(this.typeName, message, writer);
		return writer;
	}
};
/**
* @generated MessageType for protobuf message operation.v1.VerifyChainRequest
*/
var VerifyChainRequest = new VerifyChainRequest$Type();
var VerifyChainResponse$Type = class extends MessageType {
	constructor() {
		super("operation.v1.VerifyChainResponse", [
			{
				no: 1,
				name: "valid",
				kind: "scalar",
				T: 8
			},
			{
				no: 2,
				name: "events_verified",
				kind: "scalar",
				T: 4
			},
			{
				no: 3,
				name: "batches_verified",
				kind: "scalar",
				T: 4
			},
			{
				no: 4,
				name: "errors",
				kind: "scalar",
				repeat: 2,
				T: 9
			}
		]);
	}
	create(value) {
		const message = globalThis.Object.create(this.messagePrototype);
		message.valid = false;
		message.eventsVerified = "0";
		message.batchesVerified = "0";
		message.errors = [];
		if (value !== void 0) reflectionMergePartial(this, message, value);
		return message;
	}
	internalBinaryRead(reader, length, options, target) {
		let message = target ?? this.create(), end = reader.pos + length;
		while (reader.pos < end) {
			let [fieldNo, wireType] = reader.tag();
			switch (fieldNo) {
				case 1:
					message.valid = reader.bool();
					break;
				case 2:
					message.eventsVerified = reader.uint64().toString();
					break;
				case 3:
					message.batchesVerified = reader.uint64().toString();
					break;
				case 4:
					message.errors.push(reader.string());
					break;
				default:
					let u = options.readUnknownField;
					if (u === "throw") throw new globalThis.Error(`Unknown field ${fieldNo} (wire type ${wireType}) for ${this.typeName}`);
					let d = reader.skip(wireType);
					if (u !== false) (u === true ? UnknownFieldHandler.onRead : u)(this.typeName, message, fieldNo, wireType, d);
			}
		}
		return message;
	}
	internalBinaryWrite(message, writer, options) {
		if (message.valid !== false) writer.tag(1, WireType.Varint).bool(message.valid);
		if (message.eventsVerified !== "0") writer.tag(2, WireType.Varint).uint64(message.eventsVerified);
		if (message.batchesVerified !== "0") writer.tag(3, WireType.Varint).uint64(message.batchesVerified);
		for (let i = 0; i < message.errors.length; i++) writer.tag(4, WireType.LengthDelimited).string(message.errors[i]);
		let u = options.writeUnknownFields;
		if (u !== false) (u == true ? UnknownFieldHandler.onWrite : u)(this.typeName, message, writer);
		return writer;
	}
};
/**
* @generated MessageType for protobuf message operation.v1.VerifyChainResponse
*/
var VerifyChainResponse = new VerifyChainResponse$Type();
var GetProofRequest$Type = class extends MessageType {
	constructor() {
		super("operation.v1.GetProofRequest", [{
			no: 1,
			name: "event_id",
			kind: "scalar",
			T: 4
		}]);
	}
	create(value) {
		const message = globalThis.Object.create(this.messagePrototype);
		message.eventId = "0";
		if (value !== void 0) reflectionMergePartial(this, message, value);
		return message;
	}
	internalBinaryRead(reader, length, options, target) {
		let message = target ?? this.create(), end = reader.pos + length;
		while (reader.pos < end) {
			let [fieldNo, wireType] = reader.tag();
			switch (fieldNo) {
				case 1:
					message.eventId = reader.uint64().toString();
					break;
				default:
					let u = options.readUnknownField;
					if (u === "throw") throw new globalThis.Error(`Unknown field ${fieldNo} (wire type ${wireType}) for ${this.typeName}`);
					let d = reader.skip(wireType);
					if (u !== false) (u === true ? UnknownFieldHandler.onRead : u)(this.typeName, message, fieldNo, wireType, d);
			}
		}
		return message;
	}
	internalBinaryWrite(message, writer, options) {
		if (message.eventId !== "0") writer.tag(1, WireType.Varint).uint64(message.eventId);
		let u = options.writeUnknownFields;
		if (u !== false) (u == true ? UnknownFieldHandler.onWrite : u)(this.typeName, message, writer);
		return writer;
	}
};
/**
* @generated MessageType for protobuf message operation.v1.GetProofRequest
*/
var GetProofRequest = new GetProofRequest$Type();
var GetProofResponse$Type = class extends MessageType {
	constructor() {
		super("operation.v1.GetProofResponse", [
			{
				no: 1,
				name: "event_hash",
				kind: "scalar",
				T: 9
			},
			{
				no: 2,
				name: "siblings",
				kind: "message",
				repeat: 2,
				T: () => MerkleProofSibling
			},
			{
				no: 3,
				name: "root",
				kind: "scalar",
				T: 9
			},
			{
				no: 4,
				name: "batch_first_event_id",
				kind: "scalar",
				T: 4
			},
			{
				no: 5,
				name: "batch_last_event_id",
				kind: "scalar",
				T: 4
			}
		]);
	}
	create(value) {
		const message = globalThis.Object.create(this.messagePrototype);
		message.eventHash = "";
		message.siblings = [];
		message.root = "";
		message.batchFirstEventId = "0";
		message.batchLastEventId = "0";
		if (value !== void 0) reflectionMergePartial(this, message, value);
		return message;
	}
	internalBinaryRead(reader, length, options, target) {
		let message = target ?? this.create(), end = reader.pos + length;
		while (reader.pos < end) {
			let [fieldNo, wireType] = reader.tag();
			switch (fieldNo) {
				case 1:
					message.eventHash = reader.string();
					break;
				case 2:
					message.siblings.push(MerkleProofSibling.internalBinaryRead(reader, reader.uint32(), options));
					break;
				case 3:
					message.root = reader.string();
					break;
				case 4:
					message.batchFirstEventId = reader.uint64().toString();
					break;
				case 5:
					message.batchLastEventId = reader.uint64().toString();
					break;
				default:
					let u = options.readUnknownField;
					if (u === "throw") throw new globalThis.Error(`Unknown field ${fieldNo} (wire type ${wireType}) for ${this.typeName}`);
					let d = reader.skip(wireType);
					if (u !== false) (u === true ? UnknownFieldHandler.onRead : u)(this.typeName, message, fieldNo, wireType, d);
			}
		}
		return message;
	}
	internalBinaryWrite(message, writer, options) {
		if (message.eventHash !== "") writer.tag(1, WireType.LengthDelimited).string(message.eventHash);
		for (let i = 0; i < message.siblings.length; i++) MerkleProofSibling.internalBinaryWrite(message.siblings[i], writer.tag(2, WireType.LengthDelimited).fork(), options).join();
		if (message.root !== "") writer.tag(3, WireType.LengthDelimited).string(message.root);
		if (message.batchFirstEventId !== "0") writer.tag(4, WireType.Varint).uint64(message.batchFirstEventId);
		if (message.batchLastEventId !== "0") writer.tag(5, WireType.Varint).uint64(message.batchLastEventId);
		let u = options.writeUnknownFields;
		if (u !== false) (u == true ? UnknownFieldHandler.onWrite : u)(this.typeName, message, writer);
		return writer;
	}
};
/**
* @generated MessageType for protobuf message operation.v1.GetProofResponse
*/
var GetProofResponse = new GetProofResponse$Type();
var MerkleProofSibling$Type = class extends MessageType {
	constructor() {
		super("operation.v1.MerkleProofSibling", [{
			no: 1,
			name: "hash",
			kind: "scalar",
			T: 9
		}, {
			no: 2,
			name: "is_right",
			kind: "scalar",
			T: 8
		}]);
	}
	create(value) {
		const message = globalThis.Object.create(this.messagePrototype);
		message.hash = "";
		message.isRight = false;
		if (value !== void 0) reflectionMergePartial(this, message, value);
		return message;
	}
	internalBinaryRead(reader, length, options, target) {
		let message = target ?? this.create(), end = reader.pos + length;
		while (reader.pos < end) {
			let [fieldNo, wireType] = reader.tag();
			switch (fieldNo) {
				case 1:
					message.hash = reader.string();
					break;
				case 2:
					message.isRight = reader.bool();
					break;
				default:
					let u = options.readUnknownField;
					if (u === "throw") throw new globalThis.Error(`Unknown field ${fieldNo} (wire type ${wireType}) for ${this.typeName}`);
					let d = reader.skip(wireType);
					if (u !== false) (u === true ? UnknownFieldHandler.onRead : u)(this.typeName, message, fieldNo, wireType, d);
			}
		}
		return message;
	}
	internalBinaryWrite(message, writer, options) {
		if (message.hash !== "") writer.tag(1, WireType.LengthDelimited).string(message.hash);
		if (message.isRight !== false) writer.tag(2, WireType.Varint).bool(message.isRight);
		let u = options.writeUnknownFields;
		if (u !== false) (u == true ? UnknownFieldHandler.onWrite : u)(this.typeName, message, writer);
		return writer;
	}
};
/**
* @generated MessageType for protobuf message operation.v1.MerkleProofSibling
*/
var MerkleProofSibling = new MerkleProofSibling$Type();
var ProveTagImmutabilityRequest$Type = class extends MessageType {
	constructor() {
		super("operation.v1.ProveTagImmutabilityRequest", [{
			no: 1,
			name: "tag",
			kind: "scalar",
			T: 9
		}, {
			no: 2,
			name: "plugin_id",
			kind: "scalar",
			T: 9
		}]);
	}
	create(value) {
		const message = globalThis.Object.create(this.messagePrototype);
		message.tag = "";
		message.pluginId = "";
		if (value !== void 0) reflectionMergePartial(this, message, value);
		return message;
	}
	internalBinaryRead(reader, length, options, target) {
		let message = target ?? this.create(), end = reader.pos + length;
		while (reader.pos < end) {
			let [fieldNo, wireType] = reader.tag();
			switch (fieldNo) {
				case 1:
					message.tag = reader.string();
					break;
				case 2:
					message.pluginId = reader.string();
					break;
				default:
					let u = options.readUnknownField;
					if (u === "throw") throw new globalThis.Error(`Unknown field ${fieldNo} (wire type ${wireType}) for ${this.typeName}`);
					let d = reader.skip(wireType);
					if (u !== false) (u === true ? UnknownFieldHandler.onRead : u)(this.typeName, message, fieldNo, wireType, d);
			}
		}
		return message;
	}
	internalBinaryWrite(message, writer, options) {
		if (message.tag !== "") writer.tag(1, WireType.LengthDelimited).string(message.tag);
		if (message.pluginId !== "") writer.tag(2, WireType.LengthDelimited).string(message.pluginId);
		let u = options.writeUnknownFields;
		if (u !== false) (u == true ? UnknownFieldHandler.onWrite : u)(this.typeName, message, writer);
		return writer;
	}
};
/**
* @generated MessageType for protobuf message operation.v1.ProveTagImmutabilityRequest
*/
var ProveTagImmutabilityRequest = new ProveTagImmutabilityRequest$Type();
var ProveTagImmutabilityResponse$Type = class extends MessageType {
	constructor() {
		super("operation.v1.ProveTagImmutabilityResponse", [
			{
				no: 1,
				name: "tag",
				kind: "scalar",
				T: 9
			},
			{
				no: 2,
				name: "is_immutable",
				kind: "scalar",
				T: 8
			},
			{
				no: 3,
				name: "violation_event_ids",
				kind: "scalar",
				repeat: 1,
				T: 4
			},
			{
				no: 4,
				name: "total_events_checked",
				kind: "scalar",
				T: 4
			}
		]);
	}
	create(value) {
		const message = globalThis.Object.create(this.messagePrototype);
		message.tag = "";
		message.isImmutable = false;
		message.violationEventIds = [];
		message.totalEventsChecked = "0";
		if (value !== void 0) reflectionMergePartial(this, message, value);
		return message;
	}
	internalBinaryRead(reader, length, options, target) {
		let message = target ?? this.create(), end = reader.pos + length;
		while (reader.pos < end) {
			let [fieldNo, wireType] = reader.tag();
			switch (fieldNo) {
				case 1:
					message.tag = reader.string();
					break;
				case 2:
					message.isImmutable = reader.bool();
					break;
				case 3:
					if (wireType === WireType.LengthDelimited) for (let e = reader.int32() + reader.pos; reader.pos < e;) message.violationEventIds.push(reader.uint64().toString());
					else message.violationEventIds.push(reader.uint64().toString());
					break;
				case 4:
					message.totalEventsChecked = reader.uint64().toString();
					break;
				default:
					let u = options.readUnknownField;
					if (u === "throw") throw new globalThis.Error(`Unknown field ${fieldNo} (wire type ${wireType}) for ${this.typeName}`);
					let d = reader.skip(wireType);
					if (u !== false) (u === true ? UnknownFieldHandler.onRead : u)(this.typeName, message, fieldNo, wireType, d);
			}
		}
		return message;
	}
	internalBinaryWrite(message, writer, options) {
		if (message.tag !== "") writer.tag(1, WireType.LengthDelimited).string(message.tag);
		if (message.isImmutable !== false) writer.tag(2, WireType.Varint).bool(message.isImmutable);
		if (message.violationEventIds.length) {
			writer.tag(3, WireType.LengthDelimited).fork();
			for (let i = 0; i < message.violationEventIds.length; i++) writer.uint64(message.violationEventIds[i]);
			writer.join();
		}
		if (message.totalEventsChecked !== "0") writer.tag(4, WireType.Varint).uint64(message.totalEventsChecked);
		let u = options.writeUnknownFields;
		if (u !== false) (u == true ? UnknownFieldHandler.onWrite : u)(this.typeName, message, writer);
		return writer;
	}
};
/**
* @generated MessageType for protobuf message operation.v1.ProveTagImmutabilityResponse
*/
var ProveTagImmutabilityResponse = new ProveTagImmutabilityResponse$Type();
var GetSnapshotRequest$Type = class extends MessageType {
	constructor() {
		super("operation.v1.GetSnapshotRequest", [{
			no: 1,
			name: "snapshot_id",
			kind: "scalar",
			T: 9
		}]);
	}
	create(value) {
		const message = globalThis.Object.create(this.messagePrototype);
		message.snapshotId = "";
		if (value !== void 0) reflectionMergePartial(this, message, value);
		return message;
	}
	internalBinaryRead(reader, length, options, target) {
		let message = target ?? this.create(), end = reader.pos + length;
		while (reader.pos < end) {
			let [fieldNo, wireType] = reader.tag();
			switch (fieldNo) {
				case 1:
					message.snapshotId = reader.string();
					break;
				default:
					let u = options.readUnknownField;
					if (u === "throw") throw new globalThis.Error(`Unknown field ${fieldNo} (wire type ${wireType}) for ${this.typeName}`);
					let d = reader.skip(wireType);
					if (u !== false) (u === true ? UnknownFieldHandler.onRead : u)(this.typeName, message, fieldNo, wireType, d);
			}
		}
		return message;
	}
	internalBinaryWrite(message, writer, options) {
		if (message.snapshotId !== "") writer.tag(1, WireType.LengthDelimited).string(message.snapshotId);
		let u = options.writeUnknownFields;
		if (u !== false) (u == true ? UnknownFieldHandler.onWrite : u)(this.typeName, message, writer);
		return writer;
	}
};
/**
* @generated MessageType for protobuf message operation.v1.GetSnapshotRequest
*/
var GetSnapshotRequest = new GetSnapshotRequest$Type();
var GetSnapshotResponse$Type = class extends MessageType {
	constructor() {
		super("operation.v1.GetSnapshotResponse", [{
			no: 1,
			name: "snapshot",
			kind: "message",
			T: () => Snapshot
		}]);
	}
	create(value) {
		const message = globalThis.Object.create(this.messagePrototype);
		if (value !== void 0) reflectionMergePartial(this, message, value);
		return message;
	}
	internalBinaryRead(reader, length, options, target) {
		let message = target ?? this.create(), end = reader.pos + length;
		while (reader.pos < end) {
			let [fieldNo, wireType] = reader.tag();
			switch (fieldNo) {
				case 1:
					message.snapshot = Snapshot.internalBinaryRead(reader, reader.uint32(), options, message.snapshot);
					break;
				default:
					let u = options.readUnknownField;
					if (u === "throw") throw new globalThis.Error(`Unknown field ${fieldNo} (wire type ${wireType}) for ${this.typeName}`);
					let d = reader.skip(wireType);
					if (u !== false) (u === true ? UnknownFieldHandler.onRead : u)(this.typeName, message, fieldNo, wireType, d);
			}
		}
		return message;
	}
	internalBinaryWrite(message, writer, options) {
		if (message.snapshot) Snapshot.internalBinaryWrite(message.snapshot, writer.tag(1, WireType.LengthDelimited).fork(), options).join();
		let u = options.writeUnknownFields;
		if (u !== false) (u == true ? UnknownFieldHandler.onWrite : u)(this.typeName, message, writer);
		return writer;
	}
};
/**
* @generated MessageType for protobuf message operation.v1.GetSnapshotResponse
*/
var GetSnapshotResponse = new GetSnapshotResponse$Type();
var CreateSnapshotRequest$Type = class extends MessageType {
	constructor() {
		super("operation.v1.CreateSnapshotRequest", [{
			no: 1,
			name: "plugin_id",
			kind: "scalar",
			T: 9
		}]);
	}
	create(value) {
		const message = globalThis.Object.create(this.messagePrototype);
		message.pluginId = "";
		if (value !== void 0) reflectionMergePartial(this, message, value);
		return message;
	}
	internalBinaryRead(reader, length, options, target) {
		let message = target ?? this.create(), end = reader.pos + length;
		while (reader.pos < end) {
			let [fieldNo, wireType] = reader.tag();
			switch (fieldNo) {
				case 1:
					message.pluginId = reader.string();
					break;
				default:
					let u = options.readUnknownField;
					if (u === "throw") throw new globalThis.Error(`Unknown field ${fieldNo} (wire type ${wireType}) for ${this.typeName}`);
					let d = reader.skip(wireType);
					if (u !== false) (u === true ? UnknownFieldHandler.onRead : u)(this.typeName, message, fieldNo, wireType, d);
			}
		}
		return message;
	}
	internalBinaryWrite(message, writer, options) {
		if (message.pluginId !== "") writer.tag(1, WireType.LengthDelimited).string(message.pluginId);
		let u = options.writeUnknownFields;
		if (u !== false) (u == true ? UnknownFieldHandler.onWrite : u)(this.typeName, message, writer);
		return writer;
	}
};
/**
* @generated MessageType for protobuf message operation.v1.CreateSnapshotRequest
*/
var CreateSnapshotRequest = new CreateSnapshotRequest$Type();
var CreateSnapshotResponse$Type = class extends MessageType {
	constructor() {
		super("operation.v1.CreateSnapshotResponse", [{
			no: 1,
			name: "snapshot",
			kind: "message",
			T: () => Snapshot
		}]);
	}
	create(value) {
		const message = globalThis.Object.create(this.messagePrototype);
		if (value !== void 0) reflectionMergePartial(this, message, value);
		return message;
	}
	internalBinaryRead(reader, length, options, target) {
		let message = target ?? this.create(), end = reader.pos + length;
		while (reader.pos < end) {
			let [fieldNo, wireType] = reader.tag();
			switch (fieldNo) {
				case 1:
					message.snapshot = Snapshot.internalBinaryRead(reader, reader.uint32(), options, message.snapshot);
					break;
				default:
					let u = options.readUnknownField;
					if (u === "throw") throw new globalThis.Error(`Unknown field ${fieldNo} (wire type ${wireType}) for ${this.typeName}`);
					let d = reader.skip(wireType);
					if (u !== false) (u === true ? UnknownFieldHandler.onRead : u)(this.typeName, message, fieldNo, wireType, d);
			}
		}
		return message;
	}
	internalBinaryWrite(message, writer, options) {
		if (message.snapshot) Snapshot.internalBinaryWrite(message.snapshot, writer.tag(1, WireType.LengthDelimited).fork(), options).join();
		let u = options.writeUnknownFields;
		if (u !== false) (u == true ? UnknownFieldHandler.onWrite : u)(this.typeName, message, writer);
		return writer;
	}
};
/**
* @generated MessageType for protobuf message operation.v1.CreateSnapshotResponse
*/
var CreateSnapshotResponse = new CreateSnapshotResponse$Type();
var Snapshot$Type = class extends MessageType {
	constructor() {
		super("operation.v1.Snapshot", [
			{
				no: 1,
				name: "snapshot_id",
				kind: "scalar",
				T: 9
			},
			{
				no: 2,
				name: "at_event_id",
				kind: "scalar",
				T: 4
			},
			{
				no: 3,
				name: "plugin_id",
				kind: "scalar",
				T: 9
			},
			{
				no: 4,
				name: "schema_version",
				kind: "scalar",
				T: 9
			},
			{
				no: 5,
				name: "stub_hash",
				kind: "scalar",
				T: 9
			},
			{
				no: 6,
				name: "immutable_wrappers_hash",
				kind: "scalar",
				T: 9
			},
			{
				no: 7,
				name: "tunable_patch_hash",
				kind: "scalar",
				T: 9
			},
			{
				no: 8,
				name: "effective_hash",
				kind: "scalar",
				T: 9
			},
			{
				no: 9,
				name: "timestamp",
				kind: "message",
				T: () => Timestamp
			},
			{
				no: 10,
				name: "state",
				kind: "message",
				T: () => Struct
			}
		]);
	}
	create(value) {
		const message = globalThis.Object.create(this.messagePrototype);
		message.snapshotId = "";
		message.atEventId = "0";
		message.pluginId = "";
		message.schemaVersion = "";
		message.stubHash = "";
		message.immutableWrappersHash = "";
		message.tunablePatchHash = "";
		message.effectiveHash = "";
		if (value !== void 0) reflectionMergePartial(this, message, value);
		return message;
	}
	internalBinaryRead(reader, length, options, target) {
		let message = target ?? this.create(), end = reader.pos + length;
		while (reader.pos < end) {
			let [fieldNo, wireType] = reader.tag();
			switch (fieldNo) {
				case 1:
					message.snapshotId = reader.string();
					break;
				case 2:
					message.atEventId = reader.uint64().toString();
					break;
				case 3:
					message.pluginId = reader.string();
					break;
				case 4:
					message.schemaVersion = reader.string();
					break;
				case 5:
					message.stubHash = reader.string();
					break;
				case 6:
					message.immutableWrappersHash = reader.string();
					break;
				case 7:
					message.tunablePatchHash = reader.string();
					break;
				case 8:
					message.effectiveHash = reader.string();
					break;
				case 9:
					message.timestamp = Timestamp.internalBinaryRead(reader, reader.uint32(), options, message.timestamp);
					break;
				case 10:
					message.state = Struct.internalBinaryRead(reader, reader.uint32(), options, message.state);
					break;
				default:
					let u = options.readUnknownField;
					if (u === "throw") throw new globalThis.Error(`Unknown field ${fieldNo} (wire type ${wireType}) for ${this.typeName}`);
					let d = reader.skip(wireType);
					if (u !== false) (u === true ? UnknownFieldHandler.onRead : u)(this.typeName, message, fieldNo, wireType, d);
			}
		}
		return message;
	}
	internalBinaryWrite(message, writer, options) {
		if (message.snapshotId !== "") writer.tag(1, WireType.LengthDelimited).string(message.snapshotId);
		if (message.atEventId !== "0") writer.tag(2, WireType.Varint).uint64(message.atEventId);
		if (message.pluginId !== "") writer.tag(3, WireType.LengthDelimited).string(message.pluginId);
		if (message.schemaVersion !== "") writer.tag(4, WireType.LengthDelimited).string(message.schemaVersion);
		if (message.stubHash !== "") writer.tag(5, WireType.LengthDelimited).string(message.stubHash);
		if (message.immutableWrappersHash !== "") writer.tag(6, WireType.LengthDelimited).string(message.immutableWrappersHash);
		if (message.tunablePatchHash !== "") writer.tag(7, WireType.LengthDelimited).string(message.tunablePatchHash);
		if (message.effectiveHash !== "") writer.tag(8, WireType.LengthDelimited).string(message.effectiveHash);
		if (message.timestamp) Timestamp.internalBinaryWrite(message.timestamp, writer.tag(9, WireType.LengthDelimited).fork(), options).join();
		if (message.state) Struct.internalBinaryWrite(message.state, writer.tag(10, WireType.LengthDelimited).fork(), options).join();
		let u = options.writeUnknownFields;
		if (u !== false) (u == true ? UnknownFieldHandler.onWrite : u)(this.typeName, message, writer);
		return writer;
	}
};
/**
* @generated MessageType for protobuf message operation.v1.Snapshot
*/
var Snapshot = new Snapshot$Type();
var SearchSemanticTraceRequest$Type = class extends MessageType {
	constructor() {
		super("operation.v1.SearchSemanticTraceRequest", [{
			no: 1,
			name: "limit",
			kind: "scalar",
			T: 13
		}]);
	}
	create(value) {
		const message = globalThis.Object.create(this.messagePrototype);
		message.limit = 0;
		if (value !== void 0) reflectionMergePartial(this, message, value);
		return message;
	}
	internalBinaryRead(reader, length, options, target) {
		let message = target ?? this.create(), end = reader.pos + length;
		while (reader.pos < end) {
			let [fieldNo, wireType] = reader.tag();
			switch (fieldNo) {
				case 1:
					message.limit = reader.uint32();
					break;
				default:
					let u = options.readUnknownField;
					if (u === "throw") throw new globalThis.Error(`Unknown field ${fieldNo} (wire type ${wireType}) for ${this.typeName}`);
					let d = reader.skip(wireType);
					if (u !== false) (u === true ? UnknownFieldHandler.onRead : u)(this.typeName, message, fieldNo, wireType, d);
			}
		}
		return message;
	}
	internalBinaryWrite(message, writer, options) {
		if (message.limit !== 0) writer.tag(1, WireType.Varint).uint32(message.limit);
		let u = options.writeUnknownFields;
		if (u !== false) (u == true ? UnknownFieldHandler.onWrite : u)(this.typeName, message, writer);
		return writer;
	}
};
/**
* @generated MessageType for protobuf message operation.v1.SearchSemanticTraceRequest
*/
var SearchSemanticTraceRequest = new SearchSemanticTraceRequest$Type();
var SearchSemanticTraceResponse$Type = class extends MessageType {
	constructor() {
		super("operation.v1.SearchSemanticTraceResponse", [
			{
				no: 1,
				name: "trace_id",
				kind: "scalar",
				T: 9
			},
			{
				no: 2,
				name: "mutation_index",
				kind: "scalar",
				T: 4
			},
			{
				no: 3,
				name: "matches",
				kind: "message",
				repeat: 2,
				T: () => SemanticTraceMatch
			}
		]);
	}
	create(value) {
		const message = globalThis.Object.create(this.messagePrototype);
		message.traceId = "";
		message.mutationIndex = "0";
		message.matches = [];
		if (value !== void 0) reflectionMergePartial(this, message, value);
		return message;
	}
	internalBinaryRead(reader, length, options, target) {
		let message = target ?? this.create(), end = reader.pos + length;
		while (reader.pos < end) {
			let [fieldNo, wireType] = reader.tag();
			switch (fieldNo) {
				case 1:
					message.traceId = reader.string();
					break;
				case 2:
					message.mutationIndex = reader.uint64().toString();
					break;
				case 3:
					message.matches.push(SemanticTraceMatch.internalBinaryRead(reader, reader.uint32(), options));
					break;
				default:
					let u = options.readUnknownField;
					if (u === "throw") throw new globalThis.Error(`Unknown field ${fieldNo} (wire type ${wireType}) for ${this.typeName}`);
					let d = reader.skip(wireType);
					if (u !== false) (u === true ? UnknownFieldHandler.onRead : u)(this.typeName, message, fieldNo, wireType, d);
			}
		}
		return message;
	}
	internalBinaryWrite(message, writer, options) {
		if (message.traceId !== "") writer.tag(1, WireType.LengthDelimited).string(message.traceId);
		if (message.mutationIndex !== "0") writer.tag(2, WireType.Varint).uint64(message.mutationIndex);
		for (let i = 0; i < message.matches.length; i++) SemanticTraceMatch.internalBinaryWrite(message.matches[i], writer.tag(3, WireType.LengthDelimited).fork(), options).join();
		let u = options.writeUnknownFields;
		if (u !== false) (u == true ? UnknownFieldHandler.onWrite : u)(this.typeName, message, writer);
		return writer;
	}
};
/**
* @generated MessageType for protobuf message operation.v1.SearchSemanticTraceResponse
*/
var SearchSemanticTraceResponse = new SearchSemanticTraceResponse$Type();
var SemanticTraceMatch$Type = class extends MessageType {
	constructor() {
		super("operation.v1.SemanticTraceMatch", [
			{
				no: 1,
				name: "point_id",
				kind: "scalar",
				T: 9
			},
			{
				no: 2,
				name: "score",
				kind: "scalar",
				T: 2
			},
			{
				no: 3,
				name: "payload",
				kind: "message",
				T: () => Struct
			}
		]);
	}
	create(value) {
		const message = globalThis.Object.create(this.messagePrototype);
		message.pointId = "";
		message.score = 0;
		if (value !== void 0) reflectionMergePartial(this, message, value);
		return message;
	}
	internalBinaryRead(reader, length, options, target) {
		let message = target ?? this.create(), end = reader.pos + length;
		while (reader.pos < end) {
			let [fieldNo, wireType] = reader.tag();
			switch (fieldNo) {
				case 1:
					message.pointId = reader.string();
					break;
				case 2:
					message.score = reader.float();
					break;
				case 3:
					message.payload = Struct.internalBinaryRead(reader, reader.uint32(), options, message.payload);
					break;
				default:
					let u = options.readUnknownField;
					if (u === "throw") throw new globalThis.Error(`Unknown field ${fieldNo} (wire type ${wireType}) for ${this.typeName}`);
					let d = reader.skip(wireType);
					if (u !== false) (u === true ? UnknownFieldHandler.onRead : u)(this.typeName, message, fieldNo, wireType, d);
			}
		}
		return message;
	}
	internalBinaryWrite(message, writer, options) {
		if (message.pointId !== "") writer.tag(1, WireType.LengthDelimited).string(message.pointId);
		if (message.score !== 0) writer.tag(2, WireType.Bit32).float(message.score);
		if (message.payload) Struct.internalBinaryWrite(message.payload, writer.tag(3, WireType.LengthDelimited).fork(), options).join();
		let u = options.writeUnknownFields;
		if (u !== false) (u == true ? UnknownFieldHandler.onWrite : u)(this.typeName, message, writer);
		return writer;
	}
};
/**
* @generated MessageType for protobuf message operation.v1.SemanticTraceMatch
*/
var SemanticTraceMatch = new SemanticTraceMatch$Type();
var OvsdbListDbsResponse$Type = class extends MessageType {
	constructor() {
		super("operation.v1.OvsdbListDbsResponse", [{
			no: 1,
			name: "databases",
			kind: "scalar",
			repeat: 2,
			T: 9
		}]);
	}
	create(value) {
		const message = globalThis.Object.create(this.messagePrototype);
		message.databases = [];
		if (value !== void 0) reflectionMergePartial(this, message, value);
		return message;
	}
	internalBinaryRead(reader, length, options, target) {
		let message = target ?? this.create(), end = reader.pos + length;
		while (reader.pos < end) {
			let [fieldNo, wireType] = reader.tag();
			switch (fieldNo) {
				case 1:
					message.databases.push(reader.string());
					break;
				default:
					let u = options.readUnknownField;
					if (u === "throw") throw new globalThis.Error(`Unknown field ${fieldNo} (wire type ${wireType}) for ${this.typeName}`);
					let d = reader.skip(wireType);
					if (u !== false) (u === true ? UnknownFieldHandler.onRead : u)(this.typeName, message, fieldNo, wireType, d);
			}
		}
		return message;
	}
	internalBinaryWrite(message, writer, options) {
		for (let i = 0; i < message.databases.length; i++) writer.tag(1, WireType.LengthDelimited).string(message.databases[i]);
		let u = options.writeUnknownFields;
		if (u !== false) (u == true ? UnknownFieldHandler.onWrite : u)(this.typeName, message, writer);
		return writer;
	}
};
/**
* @generated MessageType for protobuf message operation.v1.OvsdbListDbsResponse
*/
var OvsdbListDbsResponse = new OvsdbListDbsResponse$Type();
var OvsdbGetSchemaRequest$Type = class extends MessageType {
	constructor() {
		super("operation.v1.OvsdbGetSchemaRequest", [{
			no: 1,
			name: "database",
			kind: "scalar",
			T: 9
		}]);
	}
	create(value) {
		const message = globalThis.Object.create(this.messagePrototype);
		message.database = "";
		if (value !== void 0) reflectionMergePartial(this, message, value);
		return message;
	}
	internalBinaryRead(reader, length, options, target) {
		let message = target ?? this.create(), end = reader.pos + length;
		while (reader.pos < end) {
			let [fieldNo, wireType] = reader.tag();
			switch (fieldNo) {
				case 1:
					message.database = reader.string();
					break;
				default:
					let u = options.readUnknownField;
					if (u === "throw") throw new globalThis.Error(`Unknown field ${fieldNo} (wire type ${wireType}) for ${this.typeName}`);
					let d = reader.skip(wireType);
					if (u !== false) (u === true ? UnknownFieldHandler.onRead : u)(this.typeName, message, fieldNo, wireType, d);
			}
		}
		return message;
	}
	internalBinaryWrite(message, writer, options) {
		if (message.database !== "") writer.tag(1, WireType.LengthDelimited).string(message.database);
		let u = options.writeUnknownFields;
		if (u !== false) (u == true ? UnknownFieldHandler.onWrite : u)(this.typeName, message, writer);
		return writer;
	}
};
/**
* @generated MessageType for protobuf message operation.v1.OvsdbGetSchemaRequest
*/
var OvsdbGetSchemaRequest = new OvsdbGetSchemaRequest$Type();
var OvsdbGetSchemaResponse$Type = class extends MessageType {
	constructor() {
		super("operation.v1.OvsdbGetSchemaResponse", [
			{
				no: 1,
				name: "schema_json",
				kind: "scalar",
				T: 9
			},
			{
				no: 2,
				name: "name",
				kind: "scalar",
				T: 9
			},
			{
				no: 3,
				name: "version",
				kind: "scalar",
				T: 9
			}
		]);
	}
	create(value) {
		const message = globalThis.Object.create(this.messagePrototype);
		message.schemaJson = "";
		message.name = "";
		message.version = "";
		if (value !== void 0) reflectionMergePartial(this, message, value);
		return message;
	}
	internalBinaryRead(reader, length, options, target) {
		let message = target ?? this.create(), end = reader.pos + length;
		while (reader.pos < end) {
			let [fieldNo, wireType] = reader.tag();
			switch (fieldNo) {
				case 1:
					message.schemaJson = reader.string();
					break;
				case 2:
					message.name = reader.string();
					break;
				case 3:
					message.version = reader.string();
					break;
				default:
					let u = options.readUnknownField;
					if (u === "throw") throw new globalThis.Error(`Unknown field ${fieldNo} (wire type ${wireType}) for ${this.typeName}`);
					let d = reader.skip(wireType);
					if (u !== false) (u === true ? UnknownFieldHandler.onRead : u)(this.typeName, message, fieldNo, wireType, d);
			}
		}
		return message;
	}
	internalBinaryWrite(message, writer, options) {
		if (message.schemaJson !== "") writer.tag(1, WireType.LengthDelimited).string(message.schemaJson);
		if (message.name !== "") writer.tag(2, WireType.LengthDelimited).string(message.name);
		if (message.version !== "") writer.tag(3, WireType.LengthDelimited).string(message.version);
		let u = options.writeUnknownFields;
		if (u !== false) (u == true ? UnknownFieldHandler.onWrite : u)(this.typeName, message, writer);
		return writer;
	}
};
/**
* @generated MessageType for protobuf message operation.v1.OvsdbGetSchemaResponse
*/
var OvsdbGetSchemaResponse = new OvsdbGetSchemaResponse$Type();
var OvsdbTransactRequest$Type = class extends MessageType {
	constructor() {
		super("operation.v1.OvsdbTransactRequest", [
			{
				no: 1,
				name: "database",
				kind: "scalar",
				T: 9
			},
			{
				no: 2,
				name: "operations_json",
				kind: "scalar",
				T: 9
			},
			{
				no: 3,
				name: "actor_id",
				kind: "scalar",
				T: 9
			}
		]);
	}
	create(value) {
		const message = globalThis.Object.create(this.messagePrototype);
		message.database = "";
		message.operationsJson = "";
		message.actorId = "";
		if (value !== void 0) reflectionMergePartial(this, message, value);
		return message;
	}
	internalBinaryRead(reader, length, options, target) {
		let message = target ?? this.create(), end = reader.pos + length;
		while (reader.pos < end) {
			let [fieldNo, wireType] = reader.tag();
			switch (fieldNo) {
				case 1:
					message.database = reader.string();
					break;
				case 2:
					message.operationsJson = reader.string();
					break;
				case 3:
					message.actorId = reader.string();
					break;
				default:
					let u = options.readUnknownField;
					if (u === "throw") throw new globalThis.Error(`Unknown field ${fieldNo} (wire type ${wireType}) for ${this.typeName}`);
					let d = reader.skip(wireType);
					if (u !== false) (u === true ? UnknownFieldHandler.onRead : u)(this.typeName, message, fieldNo, wireType, d);
			}
		}
		return message;
	}
	internalBinaryWrite(message, writer, options) {
		if (message.database !== "") writer.tag(1, WireType.LengthDelimited).string(message.database);
		if (message.operationsJson !== "") writer.tag(2, WireType.LengthDelimited).string(message.operationsJson);
		if (message.actorId !== "") writer.tag(3, WireType.LengthDelimited).string(message.actorId);
		let u = options.writeUnknownFields;
		if (u !== false) (u == true ? UnknownFieldHandler.onWrite : u)(this.typeName, message, writer);
		return writer;
	}
};
/**
* @generated MessageType for protobuf message operation.v1.OvsdbTransactRequest
*/
var OvsdbTransactRequest = new OvsdbTransactRequest$Type();
var OvsdbTransactResponse$Type = class extends MessageType {
	constructor() {
		super("operation.v1.OvsdbTransactResponse", [
			{
				no: 1,
				name: "success",
				kind: "scalar",
				T: 8
			},
			{
				no: 2,
				name: "results_json",
				kind: "scalar",
				T: 9
			},
			{
				no: 3,
				name: "event_id",
				kind: "scalar",
				T: 4
			},
			{
				no: 4,
				name: "error",
				kind: "scalar",
				T: 9
			}
		]);
	}
	create(value) {
		const message = globalThis.Object.create(this.messagePrototype);
		message.success = false;
		message.resultsJson = "";
		message.eventId = "0";
		message.error = "";
		if (value !== void 0) reflectionMergePartial(this, message, value);
		return message;
	}
	internalBinaryRead(reader, length, options, target) {
		let message = target ?? this.create(), end = reader.pos + length;
		while (reader.pos < end) {
			let [fieldNo, wireType] = reader.tag();
			switch (fieldNo) {
				case 1:
					message.success = reader.bool();
					break;
				case 2:
					message.resultsJson = reader.string();
					break;
				case 3:
					message.eventId = reader.uint64().toString();
					break;
				case 4:
					message.error = reader.string();
					break;
				default:
					let u = options.readUnknownField;
					if (u === "throw") throw new globalThis.Error(`Unknown field ${fieldNo} (wire type ${wireType}) for ${this.typeName}`);
					let d = reader.skip(wireType);
					if (u !== false) (u === true ? UnknownFieldHandler.onRead : u)(this.typeName, message, fieldNo, wireType, d);
			}
		}
		return message;
	}
	internalBinaryWrite(message, writer, options) {
		if (message.success !== false) writer.tag(1, WireType.Varint).bool(message.success);
		if (message.resultsJson !== "") writer.tag(2, WireType.LengthDelimited).string(message.resultsJson);
		if (message.eventId !== "0") writer.tag(3, WireType.Varint).uint64(message.eventId);
		if (message.error !== "") writer.tag(4, WireType.LengthDelimited).string(message.error);
		let u = options.writeUnknownFields;
		if (u !== false) (u == true ? UnknownFieldHandler.onWrite : u)(this.typeName, message, writer);
		return writer;
	}
};
/**
* @generated MessageType for protobuf message operation.v1.OvsdbTransactResponse
*/
var OvsdbTransactResponse = new OvsdbTransactResponse$Type();
var OvsdbMonitorRequest$Type = class extends MessageType {
	constructor() {
		super("operation.v1.OvsdbMonitorRequest", [{
			no: 1,
			name: "database",
			kind: "scalar",
			T: 9
		}, {
			no: 2,
			name: "monitor_requests_json",
			kind: "scalar",
			T: 9
		}]);
	}
	create(value) {
		const message = globalThis.Object.create(this.messagePrototype);
		message.database = "";
		message.monitorRequestsJson = "";
		if (value !== void 0) reflectionMergePartial(this, message, value);
		return message;
	}
	internalBinaryRead(reader, length, options, target) {
		let message = target ?? this.create(), end = reader.pos + length;
		while (reader.pos < end) {
			let [fieldNo, wireType] = reader.tag();
			switch (fieldNo) {
				case 1:
					message.database = reader.string();
					break;
				case 2:
					message.monitorRequestsJson = reader.string();
					break;
				default:
					let u = options.readUnknownField;
					if (u === "throw") throw new globalThis.Error(`Unknown field ${fieldNo} (wire type ${wireType}) for ${this.typeName}`);
					let d = reader.skip(wireType);
					if (u !== false) (u === true ? UnknownFieldHandler.onRead : u)(this.typeName, message, fieldNo, wireType, d);
			}
		}
		return message;
	}
	internalBinaryWrite(message, writer, options) {
		if (message.database !== "") writer.tag(1, WireType.LengthDelimited).string(message.database);
		if (message.monitorRequestsJson !== "") writer.tag(2, WireType.LengthDelimited).string(message.monitorRequestsJson);
		let u = options.writeUnknownFields;
		if (u !== false) (u == true ? UnknownFieldHandler.onWrite : u)(this.typeName, message, writer);
		return writer;
	}
};
/**
* @generated MessageType for protobuf message operation.v1.OvsdbMonitorRequest
*/
var OvsdbMonitorRequest = new OvsdbMonitorRequest$Type();
var OvsdbUpdate$Type = class extends MessageType {
	constructor() {
		super("operation.v1.OvsdbUpdate", [
			{
				no: 1,
				name: "table",
				kind: "scalar",
				T: 9
			},
			{
				no: 2,
				name: "uuid",
				kind: "scalar",
				T: 9
			},
			{
				no: 3,
				name: "old_row",
				kind: "message",
				T: () => Struct
			},
			{
				no: 4,
				name: "new_row",
				kind: "message",
				T: () => Struct
			},
			{
				no: 5,
				name: "timestamp",
				kind: "message",
				T: () => Timestamp
			}
		]);
	}
	create(value) {
		const message = globalThis.Object.create(this.messagePrototype);
		message.table = "";
		message.uuid = "";
		if (value !== void 0) reflectionMergePartial(this, message, value);
		return message;
	}
	internalBinaryRead(reader, length, options, target) {
		let message = target ?? this.create(), end = reader.pos + length;
		while (reader.pos < end) {
			let [fieldNo, wireType] = reader.tag();
			switch (fieldNo) {
				case 1:
					message.table = reader.string();
					break;
				case 2:
					message.uuid = reader.string();
					break;
				case 3:
					message.oldRow = Struct.internalBinaryRead(reader, reader.uint32(), options, message.oldRow);
					break;
				case 4:
					message.newRow = Struct.internalBinaryRead(reader, reader.uint32(), options, message.newRow);
					break;
				case 5:
					message.timestamp = Timestamp.internalBinaryRead(reader, reader.uint32(), options, message.timestamp);
					break;
				default:
					let u = options.readUnknownField;
					if (u === "throw") throw new globalThis.Error(`Unknown field ${fieldNo} (wire type ${wireType}) for ${this.typeName}`);
					let d = reader.skip(wireType);
					if (u !== false) (u === true ? UnknownFieldHandler.onRead : u)(this.typeName, message, fieldNo, wireType, d);
			}
		}
		return message;
	}
	internalBinaryWrite(message, writer, options) {
		if (message.table !== "") writer.tag(1, WireType.LengthDelimited).string(message.table);
		if (message.uuid !== "") writer.tag(2, WireType.LengthDelimited).string(message.uuid);
		if (message.oldRow) Struct.internalBinaryWrite(message.oldRow, writer.tag(3, WireType.LengthDelimited).fork(), options).join();
		if (message.newRow) Struct.internalBinaryWrite(message.newRow, writer.tag(4, WireType.LengthDelimited).fork(), options).join();
		if (message.timestamp) Timestamp.internalBinaryWrite(message.timestamp, writer.tag(5, WireType.LengthDelimited).fork(), options).join();
		let u = options.writeUnknownFields;
		if (u !== false) (u == true ? UnknownFieldHandler.onWrite : u)(this.typeName, message, writer);
		return writer;
	}
};
/**
* @generated MessageType for protobuf message operation.v1.OvsdbUpdate
*/
var OvsdbUpdate = new OvsdbUpdate$Type();
var OvsdbEchoRequest$Type = class extends MessageType {
	constructor() {
		super("operation.v1.OvsdbEchoRequest", [{
			no: 1,
			name: "payload",
			kind: "scalar",
			repeat: 2,
			T: 9
		}]);
	}
	create(value) {
		const message = globalThis.Object.create(this.messagePrototype);
		message.payload = [];
		if (value !== void 0) reflectionMergePartial(this, message, value);
		return message;
	}
	internalBinaryRead(reader, length, options, target) {
		let message = target ?? this.create(), end = reader.pos + length;
		while (reader.pos < end) {
			let [fieldNo, wireType] = reader.tag();
			switch (fieldNo) {
				case 1:
					message.payload.push(reader.string());
					break;
				default:
					let u = options.readUnknownField;
					if (u === "throw") throw new globalThis.Error(`Unknown field ${fieldNo} (wire type ${wireType}) for ${this.typeName}`);
					let d = reader.skip(wireType);
					if (u !== false) (u === true ? UnknownFieldHandler.onRead : u)(this.typeName, message, fieldNo, wireType, d);
			}
		}
		return message;
	}
	internalBinaryWrite(message, writer, options) {
		for (let i = 0; i < message.payload.length; i++) writer.tag(1, WireType.LengthDelimited).string(message.payload[i]);
		let u = options.writeUnknownFields;
		if (u !== false) (u == true ? UnknownFieldHandler.onWrite : u)(this.typeName, message, writer);
		return writer;
	}
};
/**
* @generated MessageType for protobuf message operation.v1.OvsdbEchoRequest
*/
var OvsdbEchoRequest = new OvsdbEchoRequest$Type();
var OvsdbEchoResponse$Type = class extends MessageType {
	constructor() {
		super("operation.v1.OvsdbEchoResponse", [{
			no: 1,
			name: "payload",
			kind: "scalar",
			repeat: 2,
			T: 9
		}]);
	}
	create(value) {
		const message = globalThis.Object.create(this.messagePrototype);
		message.payload = [];
		if (value !== void 0) reflectionMergePartial(this, message, value);
		return message;
	}
	internalBinaryRead(reader, length, options, target) {
		let message = target ?? this.create(), end = reader.pos + length;
		while (reader.pos < end) {
			let [fieldNo, wireType] = reader.tag();
			switch (fieldNo) {
				case 1:
					message.payload.push(reader.string());
					break;
				default:
					let u = options.readUnknownField;
					if (u === "throw") throw new globalThis.Error(`Unknown field ${fieldNo} (wire type ${wireType}) for ${this.typeName}`);
					let d = reader.skip(wireType);
					if (u !== false) (u === true ? UnknownFieldHandler.onRead : u)(this.typeName, message, fieldNo, wireType, d);
			}
		}
		return message;
	}
	internalBinaryWrite(message, writer, options) {
		for (let i = 0; i < message.payload.length; i++) writer.tag(1, WireType.LengthDelimited).string(message.payload[i]);
		let u = options.writeUnknownFields;
		if (u !== false) (u == true ? UnknownFieldHandler.onWrite : u)(this.typeName, message, writer);
		return writer;
	}
};
/**
* @generated MessageType for protobuf message operation.v1.OvsdbEchoResponse
*/
var OvsdbEchoResponse = new OvsdbEchoResponse$Type();
var OvsdbDumpDbRequest$Type = class extends MessageType {
	constructor() {
		super("operation.v1.OvsdbDumpDbRequest", [{
			no: 1,
			name: "database",
			kind: "scalar",
			T: 9
		}]);
	}
	create(value) {
		const message = globalThis.Object.create(this.messagePrototype);
		message.database = "";
		if (value !== void 0) reflectionMergePartial(this, message, value);
		return message;
	}
	internalBinaryRead(reader, length, options, target) {
		let message = target ?? this.create(), end = reader.pos + length;
		while (reader.pos < end) {
			let [fieldNo, wireType] = reader.tag();
			switch (fieldNo) {
				case 1:
					message.database = reader.string();
					break;
				default:
					let u = options.readUnknownField;
					if (u === "throw") throw new globalThis.Error(`Unknown field ${fieldNo} (wire type ${wireType}) for ${this.typeName}`);
					let d = reader.skip(wireType);
					if (u !== false) (u === true ? UnknownFieldHandler.onRead : u)(this.typeName, message, fieldNo, wireType, d);
			}
		}
		return message;
	}
	internalBinaryWrite(message, writer, options) {
		if (message.database !== "") writer.tag(1, WireType.LengthDelimited).string(message.database);
		let u = options.writeUnknownFields;
		if (u !== false) (u == true ? UnknownFieldHandler.onWrite : u)(this.typeName, message, writer);
		return writer;
	}
};
/**
* @generated MessageType for protobuf message operation.v1.OvsdbDumpDbRequest
*/
var OvsdbDumpDbRequest = new OvsdbDumpDbRequest$Type();
var OvsdbDumpDbResponse$Type = class extends MessageType {
	constructor() {
		super("operation.v1.OvsdbDumpDbResponse", [{
			no: 1,
			name: "dump_json",
			kind: "scalar",
			T: 9
		}]);
	}
	create(value) {
		const message = globalThis.Object.create(this.messagePrototype);
		message.dumpJson = "";
		if (value !== void 0) reflectionMergePartial(this, message, value);
		return message;
	}
	internalBinaryRead(reader, length, options, target) {
		let message = target ?? this.create(), end = reader.pos + length;
		while (reader.pos < end) {
			let [fieldNo, wireType] = reader.tag();
			switch (fieldNo) {
				case 1:
					message.dumpJson = reader.string();
					break;
				default:
					let u = options.readUnknownField;
					if (u === "throw") throw new globalThis.Error(`Unknown field ${fieldNo} (wire type ${wireType}) for ${this.typeName}`);
					let d = reader.skip(wireType);
					if (u !== false) (u === true ? UnknownFieldHandler.onRead : u)(this.typeName, message, fieldNo, wireType, d);
			}
		}
		return message;
	}
	internalBinaryWrite(message, writer, options) {
		if (message.dumpJson !== "") writer.tag(1, WireType.LengthDelimited).string(message.dumpJson);
		let u = options.writeUnknownFields;
		if (u !== false) (u == true ? UnknownFieldHandler.onWrite : u)(this.typeName, message, writer);
		return writer;
	}
};
/**
* @generated MessageType for protobuf message operation.v1.OvsdbDumpDbResponse
*/
var OvsdbDumpDbResponse = new OvsdbDumpDbResponse$Type();
var OvsdbGetBridgeStateRequest$Type = class extends MessageType {
	constructor() {
		super("operation.v1.OvsdbGetBridgeStateRequest", [{
			no: 1,
			name: "bridge_name",
			kind: "scalar",
			T: 9
		}]);
	}
	create(value) {
		const message = globalThis.Object.create(this.messagePrototype);
		message.bridgeName = "";
		if (value !== void 0) reflectionMergePartial(this, message, value);
		return message;
	}
	internalBinaryRead(reader, length, options, target) {
		let message = target ?? this.create(), end = reader.pos + length;
		while (reader.pos < end) {
			let [fieldNo, wireType] = reader.tag();
			switch (fieldNo) {
				case 1:
					message.bridgeName = reader.string();
					break;
				default:
					let u = options.readUnknownField;
					if (u === "throw") throw new globalThis.Error(`Unknown field ${fieldNo} (wire type ${wireType}) for ${this.typeName}`);
					let d = reader.skip(wireType);
					if (u !== false) (u === true ? UnknownFieldHandler.onRead : u)(this.typeName, message, fieldNo, wireType, d);
			}
		}
		return message;
	}
	internalBinaryWrite(message, writer, options) {
		if (message.bridgeName !== "") writer.tag(1, WireType.LengthDelimited).string(message.bridgeName);
		let u = options.writeUnknownFields;
		if (u !== false) (u == true ? UnknownFieldHandler.onWrite : u)(this.typeName, message, writer);
		return writer;
	}
};
/**
* @generated MessageType for protobuf message operation.v1.OvsdbGetBridgeStateRequest
*/
var OvsdbGetBridgeStateRequest = new OvsdbGetBridgeStateRequest$Type();
var OvsdbGetBridgeStateResponse$Type = class extends MessageType {
	constructor() {
		super("operation.v1.OvsdbGetBridgeStateResponse", [{
			no: 1,
			name: "bridges",
			kind: "message",
			repeat: 2,
			T: () => OvsdbBridge
		}]);
	}
	create(value) {
		const message = globalThis.Object.create(this.messagePrototype);
		message.bridges = [];
		if (value !== void 0) reflectionMergePartial(this, message, value);
		return message;
	}
	internalBinaryRead(reader, length, options, target) {
		let message = target ?? this.create(), end = reader.pos + length;
		while (reader.pos < end) {
			let [fieldNo, wireType] = reader.tag();
			switch (fieldNo) {
				case 1:
					message.bridges.push(OvsdbBridge.internalBinaryRead(reader, reader.uint32(), options));
					break;
				default:
					let u = options.readUnknownField;
					if (u === "throw") throw new globalThis.Error(`Unknown field ${fieldNo} (wire type ${wireType}) for ${this.typeName}`);
					let d = reader.skip(wireType);
					if (u !== false) (u === true ? UnknownFieldHandler.onRead : u)(this.typeName, message, fieldNo, wireType, d);
			}
		}
		return message;
	}
	internalBinaryWrite(message, writer, options) {
		for (let i = 0; i < message.bridges.length; i++) OvsdbBridge.internalBinaryWrite(message.bridges[i], writer.tag(1, WireType.LengthDelimited).fork(), options).join();
		let u = options.writeUnknownFields;
		if (u !== false) (u == true ? UnknownFieldHandler.onWrite : u)(this.typeName, message, writer);
		return writer;
	}
};
/**
* @generated MessageType for protobuf message operation.v1.OvsdbGetBridgeStateResponse
*/
var OvsdbGetBridgeStateResponse = new OvsdbGetBridgeStateResponse$Type();
var OvsdbGetDatapathHealthRequest$Type = class extends MessageType {
	constructor() {
		super("operation.v1.OvsdbGetDatapathHealthRequest", [{
			no: 1,
			name: "bridge_name",
			kind: "scalar",
			T: 9
		}]);
	}
	create(value) {
		const message = globalThis.Object.create(this.messagePrototype);
		message.bridgeName = "";
		if (value !== void 0) reflectionMergePartial(this, message, value);
		return message;
	}
	internalBinaryRead(reader, length, options, target) {
		let message = target ?? this.create(), end = reader.pos + length;
		while (reader.pos < end) {
			let [fieldNo, wireType] = reader.tag();
			switch (fieldNo) {
				case 1:
					message.bridgeName = reader.string();
					break;
				default:
					let u = options.readUnknownField;
					if (u === "throw") throw new globalThis.Error(`Unknown field ${fieldNo} (wire type ${wireType}) for ${this.typeName}`);
					let d = reader.skip(wireType);
					if (u !== false) (u === true ? UnknownFieldHandler.onRead : u)(this.typeName, message, fieldNo, wireType, d);
			}
		}
		return message;
	}
	internalBinaryWrite(message, writer, options) {
		if (message.bridgeName !== "") writer.tag(1, WireType.LengthDelimited).string(message.bridgeName);
		let u = options.writeUnknownFields;
		if (u !== false) (u == true ? UnknownFieldHandler.onWrite : u)(this.typeName, message, writer);
		return writer;
	}
};
/**
* @generated MessageType for protobuf message operation.v1.OvsdbGetDatapathHealthRequest
*/
var OvsdbGetDatapathHealthRequest = new OvsdbGetDatapathHealthRequest$Type();
var OvsdbGetDatapathHealthResponse$Type = class extends MessageType {
	constructor() {
		super("operation.v1.OvsdbGetDatapathHealthResponse", [
			{
				no: 1,
				name: "bridge",
				kind: "scalar",
				T: 9
			},
			{
				no: 2,
				name: "fail_mode",
				kind: "scalar",
				T: 9
			},
			{
				no: 3,
				name: "controllers",
				kind: "scalar",
				repeat: 2,
				T: 9
			},
			{
				no: 4,
				name: "fallback_normal",
				kind: "scalar",
				T: 8
			},
			{
				no: 5,
				name: "fallback_priority",
				kind: "scalar",
				T: 13
			},
			{
				no: 6,
				name: "detail_json",
				kind: "scalar",
				T: 9
			}
		]);
	}
	create(value) {
		const message = globalThis.Object.create(this.messagePrototype);
		message.bridge = "";
		message.failMode = "";
		message.controllers = [];
		message.fallbackNormal = false;
		message.fallbackPriority = 0;
		message.detailJson = "";
		if (value !== void 0) reflectionMergePartial(this, message, value);
		return message;
	}
	internalBinaryRead(reader, length, options, target) {
		let message = target ?? this.create(), end = reader.pos + length;
		while (reader.pos < end) {
			let [fieldNo, wireType] = reader.tag();
			switch (fieldNo) {
				case 1:
					message.bridge = reader.string();
					break;
				case 2:
					message.failMode = reader.string();
					break;
				case 3:
					message.controllers.push(reader.string());
					break;
				case 4:
					message.fallbackNormal = reader.bool();
					break;
				case 5:
					message.fallbackPriority = reader.uint32();
					break;
				case 6:
					message.detailJson = reader.string();
					break;
				default:
					let u = options.readUnknownField;
					if (u === "throw") throw new globalThis.Error(`Unknown field ${fieldNo} (wire type ${wireType}) for ${this.typeName}`);
					let d = reader.skip(wireType);
					if (u !== false) (u === true ? UnknownFieldHandler.onRead : u)(this.typeName, message, fieldNo, wireType, d);
			}
		}
		return message;
	}
	internalBinaryWrite(message, writer, options) {
		if (message.bridge !== "") writer.tag(1, WireType.LengthDelimited).string(message.bridge);
		if (message.failMode !== "") writer.tag(2, WireType.LengthDelimited).string(message.failMode);
		for (let i = 0; i < message.controllers.length; i++) writer.tag(3, WireType.LengthDelimited).string(message.controllers[i]);
		if (message.fallbackNormal !== false) writer.tag(4, WireType.Varint).bool(message.fallbackNormal);
		if (message.fallbackPriority !== 0) writer.tag(5, WireType.Varint).uint32(message.fallbackPriority);
		if (message.detailJson !== "") writer.tag(6, WireType.LengthDelimited).string(message.detailJson);
		let u = options.writeUnknownFields;
		if (u !== false) (u == true ? UnknownFieldHandler.onWrite : u)(this.typeName, message, writer);
		return writer;
	}
};
/**
* @generated MessageType for protobuf message operation.v1.OvsdbGetDatapathHealthResponse
*/
var OvsdbGetDatapathHealthResponse = new OvsdbGetDatapathHealthResponse$Type();
var OvsdbAttachControllerSafeRequest$Type = class extends MessageType {
	constructor() {
		super("operation.v1.OvsdbAttachControllerSafeRequest", [{
			no: 1,
			name: "bridge_name",
			kind: "scalar",
			T: 9
		}, {
			no: 2,
			name: "endpoint",
			kind: "scalar",
			T: 9
		}]);
	}
	create(value) {
		const message = globalThis.Object.create(this.messagePrototype);
		message.bridgeName = "";
		message.endpoint = "";
		if (value !== void 0) reflectionMergePartial(this, message, value);
		return message;
	}
	internalBinaryRead(reader, length, options, target) {
		let message = target ?? this.create(), end = reader.pos + length;
		while (reader.pos < end) {
			let [fieldNo, wireType] = reader.tag();
			switch (fieldNo) {
				case 1:
					message.bridgeName = reader.string();
					break;
				case 2:
					message.endpoint = reader.string();
					break;
				default:
					let u = options.readUnknownField;
					if (u === "throw") throw new globalThis.Error(`Unknown field ${fieldNo} (wire type ${wireType}) for ${this.typeName}`);
					let d = reader.skip(wireType);
					if (u !== false) (u === true ? UnknownFieldHandler.onRead : u)(this.typeName, message, fieldNo, wireType, d);
			}
		}
		return message;
	}
	internalBinaryWrite(message, writer, options) {
		if (message.bridgeName !== "") writer.tag(1, WireType.LengthDelimited).string(message.bridgeName);
		if (message.endpoint !== "") writer.tag(2, WireType.LengthDelimited).string(message.endpoint);
		let u = options.writeUnknownFields;
		if (u !== false) (u == true ? UnknownFieldHandler.onWrite : u)(this.typeName, message, writer);
		return writer;
	}
};
/**
* @generated MessageType for protobuf message operation.v1.OvsdbAttachControllerSafeRequest
*/
var OvsdbAttachControllerSafeRequest = new OvsdbAttachControllerSafeRequest$Type();
var OvsdbAttachControllerSafeResponse$Type = class extends MessageType {
	constructor() {
		super("operation.v1.OvsdbAttachControllerSafeResponse", [
			{
				no: 1,
				name: "ok",
				kind: "scalar",
				T: 8
			},
			{
				no: 2,
				name: "message",
				kind: "scalar",
				T: 9
			},
			{
				no: 3,
				name: "health",
				kind: "message",
				T: () => OvsdbGetDatapathHealthResponse
			}
		]);
	}
	create(value) {
		const message = globalThis.Object.create(this.messagePrototype);
		message.ok = false;
		message.message = "";
		if (value !== void 0) reflectionMergePartial(this, message, value);
		return message;
	}
	internalBinaryRead(reader, length, options, target) {
		let message = target ?? this.create(), end = reader.pos + length;
		while (reader.pos < end) {
			let [fieldNo, wireType] = reader.tag();
			switch (fieldNo) {
				case 1:
					message.ok = reader.bool();
					break;
				case 2:
					message.message = reader.string();
					break;
				case 3:
					message.health = OvsdbGetDatapathHealthResponse.internalBinaryRead(reader, reader.uint32(), options, message.health);
					break;
				default:
					let u = options.readUnknownField;
					if (u === "throw") throw new globalThis.Error(`Unknown field ${fieldNo} (wire type ${wireType}) for ${this.typeName}`);
					let d = reader.skip(wireType);
					if (u !== false) (u === true ? UnknownFieldHandler.onRead : u)(this.typeName, message, fieldNo, wireType, d);
			}
		}
		return message;
	}
	internalBinaryWrite(message, writer, options) {
		if (message.ok !== false) writer.tag(1, WireType.Varint).bool(message.ok);
		if (message.message !== "") writer.tag(2, WireType.LengthDelimited).string(message.message);
		if (message.health) OvsdbGetDatapathHealthResponse.internalBinaryWrite(message.health, writer.tag(3, WireType.LengthDelimited).fork(), options).join();
		let u = options.writeUnknownFields;
		if (u !== false) (u == true ? UnknownFieldHandler.onWrite : u)(this.typeName, message, writer);
		return writer;
	}
};
/**
* @generated MessageType for protobuf message operation.v1.OvsdbAttachControllerSafeResponse
*/
var OvsdbAttachControllerSafeResponse = new OvsdbAttachControllerSafeResponse$Type();
var OvsdbEnsureFallbackNormalRequest$Type = class extends MessageType {
	constructor() {
		super("operation.v1.OvsdbEnsureFallbackNormalRequest", [{
			no: 1,
			name: "bridge_name",
			kind: "scalar",
			T: 9
		}]);
	}
	create(value) {
		const message = globalThis.Object.create(this.messagePrototype);
		message.bridgeName = "";
		if (value !== void 0) reflectionMergePartial(this, message, value);
		return message;
	}
	internalBinaryRead(reader, length, options, target) {
		let message = target ?? this.create(), end = reader.pos + length;
		while (reader.pos < end) {
			let [fieldNo, wireType] = reader.tag();
			switch (fieldNo) {
				case 1:
					message.bridgeName = reader.string();
					break;
				default:
					let u = options.readUnknownField;
					if (u === "throw") throw new globalThis.Error(`Unknown field ${fieldNo} (wire type ${wireType}) for ${this.typeName}`);
					let d = reader.skip(wireType);
					if (u !== false) (u === true ? UnknownFieldHandler.onRead : u)(this.typeName, message, fieldNo, wireType, d);
			}
		}
		return message;
	}
	internalBinaryWrite(message, writer, options) {
		if (message.bridgeName !== "") writer.tag(1, WireType.LengthDelimited).string(message.bridgeName);
		let u = options.writeUnknownFields;
		if (u !== false) (u == true ? UnknownFieldHandler.onWrite : u)(this.typeName, message, writer);
		return writer;
	}
};
/**
* @generated MessageType for protobuf message operation.v1.OvsdbEnsureFallbackNormalRequest
*/
var OvsdbEnsureFallbackNormalRequest = new OvsdbEnsureFallbackNormalRequest$Type();
var OvsdbEnsureFallbackNormalResponse$Type = class extends MessageType {
	constructor() {
		super("operation.v1.OvsdbEnsureFallbackNormalResponse", [{
			no: 1,
			name: "ok",
			kind: "scalar",
			T: 8
		}, {
			no: 2,
			name: "message",
			kind: "scalar",
			T: 9
		}]);
	}
	create(value) {
		const message = globalThis.Object.create(this.messagePrototype);
		message.ok = false;
		message.message = "";
		if (value !== void 0) reflectionMergePartial(this, message, value);
		return message;
	}
	internalBinaryRead(reader, length, options, target) {
		let message = target ?? this.create(), end = reader.pos + length;
		while (reader.pos < end) {
			let [fieldNo, wireType] = reader.tag();
			switch (fieldNo) {
				case 1:
					message.ok = reader.bool();
					break;
				case 2:
					message.message = reader.string();
					break;
				default:
					let u = options.readUnknownField;
					if (u === "throw") throw new globalThis.Error(`Unknown field ${fieldNo} (wire type ${wireType}) for ${this.typeName}`);
					let d = reader.skip(wireType);
					if (u !== false) (u === true ? UnknownFieldHandler.onRead : u)(this.typeName, message, fieldNo, wireType, d);
			}
		}
		return message;
	}
	internalBinaryWrite(message, writer, options) {
		if (message.ok !== false) writer.tag(1, WireType.Varint).bool(message.ok);
		if (message.message !== "") writer.tag(2, WireType.LengthDelimited).string(message.message);
		let u = options.writeUnknownFields;
		if (u !== false) (u == true ? UnknownFieldHandler.onWrite : u)(this.typeName, message, writer);
		return writer;
	}
};
/**
* @generated MessageType for protobuf message operation.v1.OvsdbEnsureFallbackNormalResponse
*/
var OvsdbEnsureFallbackNormalResponse = new OvsdbEnsureFallbackNormalResponse$Type();
var OvsdbDelControllerRequest$Type = class extends MessageType {
	constructor() {
		super("operation.v1.OvsdbDelControllerRequest", [{
			no: 1,
			name: "bridge_name",
			kind: "scalar",
			T: 9
		}]);
	}
	create(value) {
		const message = globalThis.Object.create(this.messagePrototype);
		message.bridgeName = "";
		if (value !== void 0) reflectionMergePartial(this, message, value);
		return message;
	}
	internalBinaryRead(reader, length, options, target) {
		let message = target ?? this.create(), end = reader.pos + length;
		while (reader.pos < end) {
			let [fieldNo, wireType] = reader.tag();
			switch (fieldNo) {
				case 1:
					message.bridgeName = reader.string();
					break;
				default:
					let u = options.readUnknownField;
					if (u === "throw") throw new globalThis.Error(`Unknown field ${fieldNo} (wire type ${wireType}) for ${this.typeName}`);
					let d = reader.skip(wireType);
					if (u !== false) (u === true ? UnknownFieldHandler.onRead : u)(this.typeName, message, fieldNo, wireType, d);
			}
		}
		return message;
	}
	internalBinaryWrite(message, writer, options) {
		if (message.bridgeName !== "") writer.tag(1, WireType.LengthDelimited).string(message.bridgeName);
		let u = options.writeUnknownFields;
		if (u !== false) (u == true ? UnknownFieldHandler.onWrite : u)(this.typeName, message, writer);
		return writer;
	}
};
/**
* @generated MessageType for protobuf message operation.v1.OvsdbDelControllerRequest
*/
var OvsdbDelControllerRequest = new OvsdbDelControllerRequest$Type();
var OvsdbDelControllerResponse$Type = class extends MessageType {
	constructor() {
		super("operation.v1.OvsdbDelControllerResponse", [{
			no: 1,
			name: "ok",
			kind: "scalar",
			T: 8
		}, {
			no: 2,
			name: "message",
			kind: "scalar",
			T: 9
		}]);
	}
	create(value) {
		const message = globalThis.Object.create(this.messagePrototype);
		message.ok = false;
		message.message = "";
		if (value !== void 0) reflectionMergePartial(this, message, value);
		return message;
	}
	internalBinaryRead(reader, length, options, target) {
		let message = target ?? this.create(), end = reader.pos + length;
		while (reader.pos < end) {
			let [fieldNo, wireType] = reader.tag();
			switch (fieldNo) {
				case 1:
					message.ok = reader.bool();
					break;
				case 2:
					message.message = reader.string();
					break;
				default:
					let u = options.readUnknownField;
					if (u === "throw") throw new globalThis.Error(`Unknown field ${fieldNo} (wire type ${wireType}) for ${this.typeName}`);
					let d = reader.skip(wireType);
					if (u !== false) (u === true ? UnknownFieldHandler.onRead : u)(this.typeName, message, fieldNo, wireType, d);
			}
		}
		return message;
	}
	internalBinaryWrite(message, writer, options) {
		if (message.ok !== false) writer.tag(1, WireType.Varint).bool(message.ok);
		if (message.message !== "") writer.tag(2, WireType.LengthDelimited).string(message.message);
		let u = options.writeUnknownFields;
		if (u !== false) (u == true ? UnknownFieldHandler.onWrite : u)(this.typeName, message, writer);
		return writer;
	}
};
/**
* @generated MessageType for protobuf message operation.v1.OvsdbDelControllerResponse
*/
var OvsdbDelControllerResponse = new OvsdbDelControllerResponse$Type();
var OvsdbBridge$Type = class extends MessageType {
	constructor() {
		super("operation.v1.OvsdbBridge", [
			{
				no: 1,
				name: "name",
				kind: "scalar",
				T: 9
			},
			{
				no: 2,
				name: "datapath_type",
				kind: "scalar",
				T: 9
			},
			{
				no: 3,
				name: "fail_mode",
				kind: "scalar",
				T: 9
			},
			{
				no: 4,
				name: "stp_enable",
				kind: "scalar",
				T: 8
			},
			{
				no: 5,
				name: "mcast_snooping_enable",
				kind: "scalar",
				T: 8
			},
			{
				no: 6,
				name: "other_config",
				kind: "map",
				K: 9,
				V: {
					kind: "scalar",
					T: 9
				}
			},
			{
				no: 7,
				name: "ports",
				kind: "message",
				repeat: 2,
				T: () => OvsdbPort
			},
			{
				no: 8,
				name: "fallback_normal",
				kind: "scalar",
				T: 8
			},
			{
				no: 9,
				name: "controllers",
				kind: "scalar",
				repeat: 2,
				T: 9
			}
		]);
	}
	create(value) {
		const message = globalThis.Object.create(this.messagePrototype);
		message.name = "";
		message.datapathType = "";
		message.failMode = "";
		message.stpEnable = false;
		message.mcastSnoopingEnable = false;
		message.otherConfig = {};
		message.ports = [];
		message.fallbackNormal = false;
		message.controllers = [];
		if (value !== void 0) reflectionMergePartial(this, message, value);
		return message;
	}
	internalBinaryRead(reader, length, options, target) {
		let message = target ?? this.create(), end = reader.pos + length;
		while (reader.pos < end) {
			let [fieldNo, wireType] = reader.tag();
			switch (fieldNo) {
				case 1:
					message.name = reader.string();
					break;
				case 2:
					message.datapathType = reader.string();
					break;
				case 3:
					message.failMode = reader.string();
					break;
				case 4:
					message.stpEnable = reader.bool();
					break;
				case 5:
					message.mcastSnoopingEnable = reader.bool();
					break;
				case 6:
					this.binaryReadMap6(message.otherConfig, reader, options);
					break;
				case 7:
					message.ports.push(OvsdbPort.internalBinaryRead(reader, reader.uint32(), options));
					break;
				case 8:
					message.fallbackNormal = reader.bool();
					break;
				case 9:
					message.controllers.push(reader.string());
					break;
				default:
					let u = options.readUnknownField;
					if (u === "throw") throw new globalThis.Error(`Unknown field ${fieldNo} (wire type ${wireType}) for ${this.typeName}`);
					let d = reader.skip(wireType);
					if (u !== false) (u === true ? UnknownFieldHandler.onRead : u)(this.typeName, message, fieldNo, wireType, d);
			}
		}
		return message;
	}
	binaryReadMap6(map, reader, options) {
		let len = reader.uint32(), end = reader.pos + len, key, val;
		while (reader.pos < end) {
			let [fieldNo, wireType] = reader.tag();
			switch (fieldNo) {
				case 1:
					key = reader.string();
					break;
				case 2:
					val = reader.string();
					break;
				default: throw new globalThis.Error("unknown map entry field for operation.v1.OvsdbBridge.other_config");
			}
		}
		map[key ?? ""] = val ?? "";
	}
	internalBinaryWrite(message, writer, options) {
		if (message.name !== "") writer.tag(1, WireType.LengthDelimited).string(message.name);
		if (message.datapathType !== "") writer.tag(2, WireType.LengthDelimited).string(message.datapathType);
		if (message.failMode !== "") writer.tag(3, WireType.LengthDelimited).string(message.failMode);
		if (message.stpEnable !== false) writer.tag(4, WireType.Varint).bool(message.stpEnable);
		if (message.mcastSnoopingEnable !== false) writer.tag(5, WireType.Varint).bool(message.mcastSnoopingEnable);
		for (let k of globalThis.Object.keys(message.otherConfig)) writer.tag(6, WireType.LengthDelimited).fork().tag(1, WireType.LengthDelimited).string(k).tag(2, WireType.LengthDelimited).string(message.otherConfig[k]).join();
		for (let i = 0; i < message.ports.length; i++) OvsdbPort.internalBinaryWrite(message.ports[i], writer.tag(7, WireType.LengthDelimited).fork(), options).join();
		if (message.fallbackNormal !== false) writer.tag(8, WireType.Varint).bool(message.fallbackNormal);
		for (let i = 0; i < message.controllers.length; i++) writer.tag(9, WireType.LengthDelimited).string(message.controllers[i]);
		let u = options.writeUnknownFields;
		if (u !== false) (u == true ? UnknownFieldHandler.onWrite : u)(this.typeName, message, writer);
		return writer;
	}
};
/**
* @generated MessageType for protobuf message operation.v1.OvsdbBridge
*/
var OvsdbBridge = new OvsdbBridge$Type();
var OvsdbPort$Type = class extends MessageType {
	constructor() {
		super("operation.v1.OvsdbPort", [
			{
				no: 1,
				name: "name",
				kind: "scalar",
				T: 9
			},
			{
				no: 2,
				name: "tag",
				kind: "scalar",
				T: 13
			},
			{
				no: 3,
				name: "trunks",
				kind: "scalar",
				repeat: 1,
				T: 13
			},
			{
				no: 4,
				name: "vlan_mode",
				kind: "scalar",
				T: 9
			},
			{
				no: 5,
				name: "bond_mode",
				kind: "scalar",
				T: 9
			},
			{
				no: 6,
				name: "interfaces",
				kind: "message",
				repeat: 2,
				T: () => OvsdbInterface
			}
		]);
	}
	create(value) {
		const message = globalThis.Object.create(this.messagePrototype);
		message.name = "";
		message.tag = 0;
		message.trunks = [];
		message.vlanMode = "";
		message.bondMode = "";
		message.interfaces = [];
		if (value !== void 0) reflectionMergePartial(this, message, value);
		return message;
	}
	internalBinaryRead(reader, length, options, target) {
		let message = target ?? this.create(), end = reader.pos + length;
		while (reader.pos < end) {
			let [fieldNo, wireType] = reader.tag();
			switch (fieldNo) {
				case 1:
					message.name = reader.string();
					break;
				case 2:
					message.tag = reader.uint32();
					break;
				case 3:
					if (wireType === WireType.LengthDelimited) for (let e = reader.int32() + reader.pos; reader.pos < e;) message.trunks.push(reader.uint32());
					else message.trunks.push(reader.uint32());
					break;
				case 4:
					message.vlanMode = reader.string();
					break;
				case 5:
					message.bondMode = reader.string();
					break;
				case 6:
					message.interfaces.push(OvsdbInterface.internalBinaryRead(reader, reader.uint32(), options));
					break;
				default:
					let u = options.readUnknownField;
					if (u === "throw") throw new globalThis.Error(`Unknown field ${fieldNo} (wire type ${wireType}) for ${this.typeName}`);
					let d = reader.skip(wireType);
					if (u !== false) (u === true ? UnknownFieldHandler.onRead : u)(this.typeName, message, fieldNo, wireType, d);
			}
		}
		return message;
	}
	internalBinaryWrite(message, writer, options) {
		if (message.name !== "") writer.tag(1, WireType.LengthDelimited).string(message.name);
		if (message.tag !== 0) writer.tag(2, WireType.Varint).uint32(message.tag);
		if (message.trunks.length) {
			writer.tag(3, WireType.LengthDelimited).fork();
			for (let i = 0; i < message.trunks.length; i++) writer.uint32(message.trunks[i]);
			writer.join();
		}
		if (message.vlanMode !== "") writer.tag(4, WireType.LengthDelimited).string(message.vlanMode);
		if (message.bondMode !== "") writer.tag(5, WireType.LengthDelimited).string(message.bondMode);
		for (let i = 0; i < message.interfaces.length; i++) OvsdbInterface.internalBinaryWrite(message.interfaces[i], writer.tag(6, WireType.LengthDelimited).fork(), options).join();
		let u = options.writeUnknownFields;
		if (u !== false) (u == true ? UnknownFieldHandler.onWrite : u)(this.typeName, message, writer);
		return writer;
	}
};
/**
* @generated MessageType for protobuf message operation.v1.OvsdbPort
*/
var OvsdbPort = new OvsdbPort$Type();
var OvsdbInterface$Type = class extends MessageType {
	constructor() {
		super("operation.v1.OvsdbInterface", [
			{
				no: 1,
				name: "name",
				kind: "scalar",
				T: 9
			},
			{
				no: 2,
				name: "type",
				kind: "scalar",
				T: 9
			},
			{
				no: 3,
				name: "mac_in_use",
				kind: "scalar",
				T: 9
			},
			{
				no: 4,
				name: "mac",
				kind: "scalar",
				T: 9
			},
			{
				no: 5,
				name: "admin_state",
				kind: "scalar",
				T: 9
			},
			{
				no: 6,
				name: "link_state",
				kind: "scalar",
				T: 9
			},
			{
				no: 7,
				name: "options",
				kind: "map",
				K: 9,
				V: {
					kind: "scalar",
					T: 9
				}
			}
		]);
	}
	create(value) {
		const message = globalThis.Object.create(this.messagePrototype);
		message.name = "";
		message.type = "";
		message.macInUse = "";
		message.mac = "";
		message.adminState = "";
		message.linkState = "";
		message.options = {};
		if (value !== void 0) reflectionMergePartial(this, message, value);
		return message;
	}
	internalBinaryRead(reader, length, options, target) {
		let message = target ?? this.create(), end = reader.pos + length;
		while (reader.pos < end) {
			let [fieldNo, wireType] = reader.tag();
			switch (fieldNo) {
				case 1:
					message.name = reader.string();
					break;
				case 2:
					message.type = reader.string();
					break;
				case 3:
					message.macInUse = reader.string();
					break;
				case 4:
					message.mac = reader.string();
					break;
				case 5:
					message.adminState = reader.string();
					break;
				case 6:
					message.linkState = reader.string();
					break;
				case 7:
					this.binaryReadMap7(message.options, reader, options);
					break;
				default:
					let u = options.readUnknownField;
					if (u === "throw") throw new globalThis.Error(`Unknown field ${fieldNo} (wire type ${wireType}) for ${this.typeName}`);
					let d = reader.skip(wireType);
					if (u !== false) (u === true ? UnknownFieldHandler.onRead : u)(this.typeName, message, fieldNo, wireType, d);
			}
		}
		return message;
	}
	binaryReadMap7(map, reader, options) {
		let len = reader.uint32(), end = reader.pos + len, key, val;
		while (reader.pos < end) {
			let [fieldNo, wireType] = reader.tag();
			switch (fieldNo) {
				case 1:
					key = reader.string();
					break;
				case 2:
					val = reader.string();
					break;
				default: throw new globalThis.Error("unknown map entry field for operation.v1.OvsdbInterface.options");
			}
		}
		map[key ?? ""] = val ?? "";
	}
	internalBinaryWrite(message, writer, options) {
		if (message.name !== "") writer.tag(1, WireType.LengthDelimited).string(message.name);
		if (message.type !== "") writer.tag(2, WireType.LengthDelimited).string(message.type);
		if (message.macInUse !== "") writer.tag(3, WireType.LengthDelimited).string(message.macInUse);
		if (message.mac !== "") writer.tag(4, WireType.LengthDelimited).string(message.mac);
		if (message.adminState !== "") writer.tag(5, WireType.LengthDelimited).string(message.adminState);
		if (message.linkState !== "") writer.tag(6, WireType.LengthDelimited).string(message.linkState);
		for (let k of globalThis.Object.keys(message.options)) writer.tag(7, WireType.LengthDelimited).fork().tag(1, WireType.LengthDelimited).string(k).tag(2, WireType.LengthDelimited).string(message.options[k]).join();
		let u = options.writeUnknownFields;
		if (u !== false) (u == true ? UnknownFieldHandler.onWrite : u)(this.typeName, message, writer);
		return writer;
	}
};
/**
* @generated MessageType for protobuf message operation.v1.OvsdbInterface
*/
var OvsdbInterface = new OvsdbInterface$Type();
var RuntimeGetSystemInfoResponse$Type = class extends MessageType {
	constructor() {
		super("operation.v1.RuntimeGetSystemInfoResponse", [
			{
				no: 1,
				name: "hostname",
				kind: "scalar",
				T: 9
			},
			{
				no: 2,
				name: "kernel_version",
				kind: "scalar",
				T: 9
			},
			{
				no: 3,
				name: "uptime_seconds",
				kind: "scalar",
				T: 4
			},
			{
				no: 4,
				name: "boot_timestamp",
				kind: "scalar",
				T: 4
			},
			{
				no: 5,
				name: "cpu_count",
				kind: "scalar",
				T: 13
			},
			{
				no: 6,
				name: "memory_total_bytes",
				kind: "scalar",
				T: 4
			},
			{
				no: 7,
				name: "memory_available_bytes",
				kind: "scalar",
				T: 4
			},
			{
				no: 8,
				name: "memory_used_bytes",
				kind: "scalar",
				T: 4
			},
			{
				no: 9,
				name: "init_system",
				kind: "scalar",
				T: 9
			},
			{
				no: 10,
				name: "arch",
				kind: "scalar",
				T: 9
			},
			{
				no: 11,
				name: "queried_at",
				kind: "message",
				T: () => Timestamp
			}
		]);
	}
	create(value) {
		const message = globalThis.Object.create(this.messagePrototype);
		message.hostname = "";
		message.kernelVersion = "";
		message.uptimeSeconds = "0";
		message.bootTimestamp = "0";
		message.cpuCount = 0;
		message.memoryTotalBytes = "0";
		message.memoryAvailableBytes = "0";
		message.memoryUsedBytes = "0";
		message.initSystem = "";
		message.arch = "";
		if (value !== void 0) reflectionMergePartial(this, message, value);
		return message;
	}
	internalBinaryRead(reader, length, options, target) {
		let message = target ?? this.create(), end = reader.pos + length;
		while (reader.pos < end) {
			let [fieldNo, wireType] = reader.tag();
			switch (fieldNo) {
				case 1:
					message.hostname = reader.string();
					break;
				case 2:
					message.kernelVersion = reader.string();
					break;
				case 3:
					message.uptimeSeconds = reader.uint64().toString();
					break;
				case 4:
					message.bootTimestamp = reader.uint64().toString();
					break;
				case 5:
					message.cpuCount = reader.uint32();
					break;
				case 6:
					message.memoryTotalBytes = reader.uint64().toString();
					break;
				case 7:
					message.memoryAvailableBytes = reader.uint64().toString();
					break;
				case 8:
					message.memoryUsedBytes = reader.uint64().toString();
					break;
				case 9:
					message.initSystem = reader.string();
					break;
				case 10:
					message.arch = reader.string();
					break;
				case 11:
					message.queriedAt = Timestamp.internalBinaryRead(reader, reader.uint32(), options, message.queriedAt);
					break;
				default:
					let u = options.readUnknownField;
					if (u === "throw") throw new globalThis.Error(`Unknown field ${fieldNo} (wire type ${wireType}) for ${this.typeName}`);
					let d = reader.skip(wireType);
					if (u !== false) (u === true ? UnknownFieldHandler.onRead : u)(this.typeName, message, fieldNo, wireType, d);
			}
		}
		return message;
	}
	internalBinaryWrite(message, writer, options) {
		if (message.hostname !== "") writer.tag(1, WireType.LengthDelimited).string(message.hostname);
		if (message.kernelVersion !== "") writer.tag(2, WireType.LengthDelimited).string(message.kernelVersion);
		if (message.uptimeSeconds !== "0") writer.tag(3, WireType.Varint).uint64(message.uptimeSeconds);
		if (message.bootTimestamp !== "0") writer.tag(4, WireType.Varint).uint64(message.bootTimestamp);
		if (message.cpuCount !== 0) writer.tag(5, WireType.Varint).uint32(message.cpuCount);
		if (message.memoryTotalBytes !== "0") writer.tag(6, WireType.Varint).uint64(message.memoryTotalBytes);
		if (message.memoryAvailableBytes !== "0") writer.tag(7, WireType.Varint).uint64(message.memoryAvailableBytes);
		if (message.memoryUsedBytes !== "0") writer.tag(8, WireType.Varint).uint64(message.memoryUsedBytes);
		if (message.initSystem !== "") writer.tag(9, WireType.LengthDelimited).string(message.initSystem);
		if (message.arch !== "") writer.tag(10, WireType.LengthDelimited).string(message.arch);
		if (message.queriedAt) Timestamp.internalBinaryWrite(message.queriedAt, writer.tag(11, WireType.LengthDelimited).fork(), options).join();
		let u = options.writeUnknownFields;
		if (u !== false) (u == true ? UnknownFieldHandler.onWrite : u)(this.typeName, message, writer);
		return writer;
	}
};
/**
* @generated MessageType for protobuf message operation.v1.RuntimeGetSystemInfoResponse
*/
var RuntimeGetSystemInfoResponse = new RuntimeGetSystemInfoResponse$Type();
var RuntimeListServicesRequest$Type = class extends MessageType {
	constructor() {
		super("operation.v1.RuntimeListServicesRequest", [{
			no: 1,
			name: "state_filter",
			kind: "scalar",
			T: 9
		}]);
	}
	create(value) {
		const message = globalThis.Object.create(this.messagePrototype);
		message.stateFilter = "";
		if (value !== void 0) reflectionMergePartial(this, message, value);
		return message;
	}
	internalBinaryRead(reader, length, options, target) {
		let message = target ?? this.create(), end = reader.pos + length;
		while (reader.pos < end) {
			let [fieldNo, wireType] = reader.tag();
			switch (fieldNo) {
				case 1:
					message.stateFilter = reader.string();
					break;
				default:
					let u = options.readUnknownField;
					if (u === "throw") throw new globalThis.Error(`Unknown field ${fieldNo} (wire type ${wireType}) for ${this.typeName}`);
					let d = reader.skip(wireType);
					if (u !== false) (u === true ? UnknownFieldHandler.onRead : u)(this.typeName, message, fieldNo, wireType, d);
			}
		}
		return message;
	}
	internalBinaryWrite(message, writer, options) {
		if (message.stateFilter !== "") writer.tag(1, WireType.LengthDelimited).string(message.stateFilter);
		let u = options.writeUnknownFields;
		if (u !== false) (u == true ? UnknownFieldHandler.onWrite : u)(this.typeName, message, writer);
		return writer;
	}
};
/**
* @generated MessageType for protobuf message operation.v1.RuntimeListServicesRequest
*/
var RuntimeListServicesRequest = new RuntimeListServicesRequest$Type();
var RuntimeListServicesResponse$Type = class extends MessageType {
	constructor() {
		super("operation.v1.RuntimeListServicesResponse", [{
			no: 1,
			name: "services",
			kind: "message",
			repeat: 2,
			T: () => RuntimeServiceInfo
		}]);
	}
	create(value) {
		const message = globalThis.Object.create(this.messagePrototype);
		message.services = [];
		if (value !== void 0) reflectionMergePartial(this, message, value);
		return message;
	}
	internalBinaryRead(reader, length, options, target) {
		let message = target ?? this.create(), end = reader.pos + length;
		while (reader.pos < end) {
			let [fieldNo, wireType] = reader.tag();
			switch (fieldNo) {
				case 1:
					message.services.push(RuntimeServiceInfo.internalBinaryRead(reader, reader.uint32(), options));
					break;
				default:
					let u = options.readUnknownField;
					if (u === "throw") throw new globalThis.Error(`Unknown field ${fieldNo} (wire type ${wireType}) for ${this.typeName}`);
					let d = reader.skip(wireType);
					if (u !== false) (u === true ? UnknownFieldHandler.onRead : u)(this.typeName, message, fieldNo, wireType, d);
			}
		}
		return message;
	}
	internalBinaryWrite(message, writer, options) {
		for (let i = 0; i < message.services.length; i++) RuntimeServiceInfo.internalBinaryWrite(message.services[i], writer.tag(1, WireType.LengthDelimited).fork(), options).join();
		let u = options.writeUnknownFields;
		if (u !== false) (u == true ? UnknownFieldHandler.onWrite : u)(this.typeName, message, writer);
		return writer;
	}
};
/**
* @generated MessageType for protobuf message operation.v1.RuntimeListServicesResponse
*/
var RuntimeListServicesResponse = new RuntimeListServicesResponse$Type();
var RuntimeGetServiceRequest$Type = class extends MessageType {
	constructor() {
		super("operation.v1.RuntimeGetServiceRequest", [{
			no: 1,
			name: "service_name",
			kind: "scalar",
			T: 9
		}]);
	}
	create(value) {
		const message = globalThis.Object.create(this.messagePrototype);
		message.serviceName = "";
		if (value !== void 0) reflectionMergePartial(this, message, value);
		return message;
	}
	internalBinaryRead(reader, length, options, target) {
		let message = target ?? this.create(), end = reader.pos + length;
		while (reader.pos < end) {
			let [fieldNo, wireType] = reader.tag();
			switch (fieldNo) {
				case 1:
					message.serviceName = reader.string();
					break;
				default:
					let u = options.readUnknownField;
					if (u === "throw") throw new globalThis.Error(`Unknown field ${fieldNo} (wire type ${wireType}) for ${this.typeName}`);
					let d = reader.skip(wireType);
					if (u !== false) (u === true ? UnknownFieldHandler.onRead : u)(this.typeName, message, fieldNo, wireType, d);
			}
		}
		return message;
	}
	internalBinaryWrite(message, writer, options) {
		if (message.serviceName !== "") writer.tag(1, WireType.LengthDelimited).string(message.serviceName);
		let u = options.writeUnknownFields;
		if (u !== false) (u == true ? UnknownFieldHandler.onWrite : u)(this.typeName, message, writer);
		return writer;
	}
};
/**
* @generated MessageType for protobuf message operation.v1.RuntimeGetServiceRequest
*/
var RuntimeGetServiceRequest = new RuntimeGetServiceRequest$Type();
var RuntimeServiceInfo$Type = class extends MessageType {
	constructor() {
		super("operation.v1.RuntimeServiceInfo", [
			{
				no: 1,
				name: "name",
				kind: "scalar",
				T: 9
			},
			{
				no: 2,
				name: "state",
				kind: "scalar",
				T: 9
			},
			{
				no: 3,
				name: "pid",
				kind: "scalar",
				T: 13
			},
			{
				no: 4,
				name: "enabled",
				kind: "scalar",
				T: 8
			},
			{
				no: 5,
				name: "description",
				kind: "scalar",
				T: 9
			},
			{
				no: 6,
				name: "dependencies",
				kind: "scalar",
				repeat: 2,
				T: 9
			},
			{
				no: 7,
				name: "started_at",
				kind: "message",
				T: () => Timestamp
			}
		]);
	}
	create(value) {
		const message = globalThis.Object.create(this.messagePrototype);
		message.name = "";
		message.state = "";
		message.pid = 0;
		message.enabled = false;
		message.description = "";
		message.dependencies = [];
		if (value !== void 0) reflectionMergePartial(this, message, value);
		return message;
	}
	internalBinaryRead(reader, length, options, target) {
		let message = target ?? this.create(), end = reader.pos + length;
		while (reader.pos < end) {
			let [fieldNo, wireType] = reader.tag();
			switch (fieldNo) {
				case 1:
					message.name = reader.string();
					break;
				case 2:
					message.state = reader.string();
					break;
				case 3:
					message.pid = reader.uint32();
					break;
				case 4:
					message.enabled = reader.bool();
					break;
				case 5:
					message.description = reader.string();
					break;
				case 6:
					message.dependencies.push(reader.string());
					break;
				case 7:
					message.startedAt = Timestamp.internalBinaryRead(reader, reader.uint32(), options, message.startedAt);
					break;
				default:
					let u = options.readUnknownField;
					if (u === "throw") throw new globalThis.Error(`Unknown field ${fieldNo} (wire type ${wireType}) for ${this.typeName}`);
					let d = reader.skip(wireType);
					if (u !== false) (u === true ? UnknownFieldHandler.onRead : u)(this.typeName, message, fieldNo, wireType, d);
			}
		}
		return message;
	}
	internalBinaryWrite(message, writer, options) {
		if (message.name !== "") writer.tag(1, WireType.LengthDelimited).string(message.name);
		if (message.state !== "") writer.tag(2, WireType.LengthDelimited).string(message.state);
		if (message.pid !== 0) writer.tag(3, WireType.Varint).uint32(message.pid);
		if (message.enabled !== false) writer.tag(4, WireType.Varint).bool(message.enabled);
		if (message.description !== "") writer.tag(5, WireType.LengthDelimited).string(message.description);
		for (let i = 0; i < message.dependencies.length; i++) writer.tag(6, WireType.LengthDelimited).string(message.dependencies[i]);
		if (message.startedAt) Timestamp.internalBinaryWrite(message.startedAt, writer.tag(7, WireType.LengthDelimited).fork(), options).join();
		let u = options.writeUnknownFields;
		if (u !== false) (u == true ? UnknownFieldHandler.onWrite : u)(this.typeName, message, writer);
		return writer;
	}
};
/**
* @generated MessageType for protobuf message operation.v1.RuntimeServiceInfo
*/
var RuntimeServiceInfo = new RuntimeServiceInfo$Type();
var RuntimeStreamMetricsRequest$Type = class extends MessageType {
	constructor() {
		super("operation.v1.RuntimeStreamMetricsRequest", [{
			no: 1,
			name: "interval_seconds",
			kind: "scalar",
			T: 13
		}, {
			no: 2,
			name: "categories",
			kind: "scalar",
			repeat: 2,
			T: 9
		}]);
	}
	create(value) {
		const message = globalThis.Object.create(this.messagePrototype);
		message.intervalSeconds = 0;
		message.categories = [];
		if (value !== void 0) reflectionMergePartial(this, message, value);
		return message;
	}
	internalBinaryRead(reader, length, options, target) {
		let message = target ?? this.create(), end = reader.pos + length;
		while (reader.pos < end) {
			let [fieldNo, wireType] = reader.tag();
			switch (fieldNo) {
				case 1:
					message.intervalSeconds = reader.uint32();
					break;
				case 2:
					message.categories.push(reader.string());
					break;
				default:
					let u = options.readUnknownField;
					if (u === "throw") throw new globalThis.Error(`Unknown field ${fieldNo} (wire type ${wireType}) for ${this.typeName}`);
					let d = reader.skip(wireType);
					if (u !== false) (u === true ? UnknownFieldHandler.onRead : u)(this.typeName, message, fieldNo, wireType, d);
			}
		}
		return message;
	}
	internalBinaryWrite(message, writer, options) {
		if (message.intervalSeconds !== 0) writer.tag(1, WireType.Varint).uint32(message.intervalSeconds);
		for (let i = 0; i < message.categories.length; i++) writer.tag(2, WireType.LengthDelimited).string(message.categories[i]);
		let u = options.writeUnknownFields;
		if (u !== false) (u == true ? UnknownFieldHandler.onWrite : u)(this.typeName, message, writer);
		return writer;
	}
};
/**
* @generated MessageType for protobuf message operation.v1.RuntimeStreamMetricsRequest
*/
var RuntimeStreamMetricsRequest = new RuntimeStreamMetricsRequest$Type();
var RuntimeMetricUpdate$Type = class extends MessageType {
	constructor() {
		super("operation.v1.RuntimeMetricUpdate", [
			{
				no: 1,
				name: "category",
				kind: "scalar",
				T: 9
			},
			{
				no: 2,
				name: "name",
				kind: "scalar",
				T: 9
			},
			{
				no: 3,
				name: "value",
				kind: "scalar",
				T: 1
			},
			{
				no: 4,
				name: "unit",
				kind: "scalar",
				T: 9
			},
			{
				no: 5,
				name: "labels",
				kind: "map",
				K: 9,
				V: {
					kind: "scalar",
					T: 9
				}
			},
			{
				no: 6,
				name: "timestamp",
				kind: "message",
				T: () => Timestamp
			}
		]);
	}
	create(value) {
		const message = globalThis.Object.create(this.messagePrototype);
		message.category = "";
		message.name = "";
		message.value = 0;
		message.unit = "";
		message.labels = {};
		if (value !== void 0) reflectionMergePartial(this, message, value);
		return message;
	}
	internalBinaryRead(reader, length, options, target) {
		let message = target ?? this.create(), end = reader.pos + length;
		while (reader.pos < end) {
			let [fieldNo, wireType] = reader.tag();
			switch (fieldNo) {
				case 1:
					message.category = reader.string();
					break;
				case 2:
					message.name = reader.string();
					break;
				case 3:
					message.value = reader.double();
					break;
				case 4:
					message.unit = reader.string();
					break;
				case 5:
					this.binaryReadMap5(message.labels, reader, options);
					break;
				case 6:
					message.timestamp = Timestamp.internalBinaryRead(reader, reader.uint32(), options, message.timestamp);
					break;
				default:
					let u = options.readUnknownField;
					if (u === "throw") throw new globalThis.Error(`Unknown field ${fieldNo} (wire type ${wireType}) for ${this.typeName}`);
					let d = reader.skip(wireType);
					if (u !== false) (u === true ? UnknownFieldHandler.onRead : u)(this.typeName, message, fieldNo, wireType, d);
			}
		}
		return message;
	}
	binaryReadMap5(map, reader, options) {
		let len = reader.uint32(), end = reader.pos + len, key, val;
		while (reader.pos < end) {
			let [fieldNo, wireType] = reader.tag();
			switch (fieldNo) {
				case 1:
					key = reader.string();
					break;
				case 2:
					val = reader.string();
					break;
				default: throw new globalThis.Error("unknown map entry field for operation.v1.RuntimeMetricUpdate.labels");
			}
		}
		map[key ?? ""] = val ?? "";
	}
	internalBinaryWrite(message, writer, options) {
		if (message.category !== "") writer.tag(1, WireType.LengthDelimited).string(message.category);
		if (message.name !== "") writer.tag(2, WireType.LengthDelimited).string(message.name);
		if (message.value !== 0) writer.tag(3, WireType.Bit64).double(message.value);
		if (message.unit !== "") writer.tag(4, WireType.LengthDelimited).string(message.unit);
		for (let k of globalThis.Object.keys(message.labels)) writer.tag(5, WireType.LengthDelimited).fork().tag(1, WireType.LengthDelimited).string(k).tag(2, WireType.LengthDelimited).string(message.labels[k]).join();
		if (message.timestamp) Timestamp.internalBinaryWrite(message.timestamp, writer.tag(6, WireType.LengthDelimited).fork(), options).join();
		let u = options.writeUnknownFields;
		if (u !== false) (u == true ? UnknownFieldHandler.onWrite : u)(this.typeName, message, writer);
		return writer;
	}
};
/**
* @generated MessageType for protobuf message operation.v1.RuntimeMetricUpdate
*/
var RuntimeMetricUpdate = new RuntimeMetricUpdate$Type();
var RuntimeListInterfacesResponse$Type = class extends MessageType {
	constructor() {
		super("operation.v1.RuntimeListInterfacesResponse", [{
			no: 1,
			name: "interfaces",
			kind: "message",
			repeat: 2,
			T: () => RuntimeNetworkInterface
		}]);
	}
	create(value) {
		const message = globalThis.Object.create(this.messagePrototype);
		message.interfaces = [];
		if (value !== void 0) reflectionMergePartial(this, message, value);
		return message;
	}
	internalBinaryRead(reader, length, options, target) {
		let message = target ?? this.create(), end = reader.pos + length;
		while (reader.pos < end) {
			let [fieldNo, wireType] = reader.tag();
			switch (fieldNo) {
				case 1:
					message.interfaces.push(RuntimeNetworkInterface.internalBinaryRead(reader, reader.uint32(), options));
					break;
				default:
					let u = options.readUnknownField;
					if (u === "throw") throw new globalThis.Error(`Unknown field ${fieldNo} (wire type ${wireType}) for ${this.typeName}`);
					let d = reader.skip(wireType);
					if (u !== false) (u === true ? UnknownFieldHandler.onRead : u)(this.typeName, message, fieldNo, wireType, d);
			}
		}
		return message;
	}
	internalBinaryWrite(message, writer, options) {
		for (let i = 0; i < message.interfaces.length; i++) RuntimeNetworkInterface.internalBinaryWrite(message.interfaces[i], writer.tag(1, WireType.LengthDelimited).fork(), options).join();
		let u = options.writeUnknownFields;
		if (u !== false) (u == true ? UnknownFieldHandler.onWrite : u)(this.typeName, message, writer);
		return writer;
	}
};
/**
* @generated MessageType for protobuf message operation.v1.RuntimeListInterfacesResponse
*/
var RuntimeListInterfacesResponse = new RuntimeListInterfacesResponse$Type();
var RuntimeNetworkInterface$Type = class extends MessageType {
	constructor() {
		super("operation.v1.RuntimeNetworkInterface", [
			{
				no: 1,
				name: "name",
				kind: "scalar",
				T: 9
			},
			{
				no: 2,
				name: "index",
				kind: "scalar",
				T: 13
			},
			{
				no: 3,
				name: "mac_address",
				kind: "scalar",
				T: 9
			},
			{
				no: 4,
				name: "state",
				kind: "scalar",
				T: 9
			},
			{
				no: 5,
				name: "mtu",
				kind: "scalar",
				T: 13
			},
			{
				no: 6,
				name: "ipv4_addresses",
				kind: "scalar",
				repeat: 2,
				T: 9
			},
			{
				no: 7,
				name: "ipv6_addresses",
				kind: "scalar",
				repeat: 2,
				T: 9
			},
			{
				no: 8,
				name: "rx_bytes",
				kind: "scalar",
				T: 4
			},
			{
				no: 9,
				name: "tx_bytes",
				kind: "scalar",
				T: 4
			},
			{
				no: 10,
				name: "rx_packets",
				kind: "scalar",
				T: 4
			},
			{
				no: 11,
				name: "tx_packets",
				kind: "scalar",
				T: 4
			},
			{
				no: 12,
				name: "driver",
				kind: "scalar",
				T: 9
			},
			{
				no: 13,
				name: "speed_mbps",
				kind: "scalar",
				T: 13
			}
		]);
	}
	create(value) {
		const message = globalThis.Object.create(this.messagePrototype);
		message.name = "";
		message.index = 0;
		message.macAddress = "";
		message.state = "";
		message.mtu = 0;
		message.ipv4Addresses = [];
		message.ipv6Addresses = [];
		message.rxBytes = "0";
		message.txBytes = "0";
		message.rxPackets = "0";
		message.txPackets = "0";
		message.driver = "";
		message.speedMbps = 0;
		if (value !== void 0) reflectionMergePartial(this, message, value);
		return message;
	}
	internalBinaryRead(reader, length, options, target) {
		let message = target ?? this.create(), end = reader.pos + length;
		while (reader.pos < end) {
			let [fieldNo, wireType] = reader.tag();
			switch (fieldNo) {
				case 1:
					message.name = reader.string();
					break;
				case 2:
					message.index = reader.uint32();
					break;
				case 3:
					message.macAddress = reader.string();
					break;
				case 4:
					message.state = reader.string();
					break;
				case 5:
					message.mtu = reader.uint32();
					break;
				case 6:
					message.ipv4Addresses.push(reader.string());
					break;
				case 7:
					message.ipv6Addresses.push(reader.string());
					break;
				case 8:
					message.rxBytes = reader.uint64().toString();
					break;
				case 9:
					message.txBytes = reader.uint64().toString();
					break;
				case 10:
					message.rxPackets = reader.uint64().toString();
					break;
				case 11:
					message.txPackets = reader.uint64().toString();
					break;
				case 12:
					message.driver = reader.string();
					break;
				case 13:
					message.speedMbps = reader.uint32();
					break;
				default:
					let u = options.readUnknownField;
					if (u === "throw") throw new globalThis.Error(`Unknown field ${fieldNo} (wire type ${wireType}) for ${this.typeName}`);
					let d = reader.skip(wireType);
					if (u !== false) (u === true ? UnknownFieldHandler.onRead : u)(this.typeName, message, fieldNo, wireType, d);
			}
		}
		return message;
	}
	internalBinaryWrite(message, writer, options) {
		if (message.name !== "") writer.tag(1, WireType.LengthDelimited).string(message.name);
		if (message.index !== 0) writer.tag(2, WireType.Varint).uint32(message.index);
		if (message.macAddress !== "") writer.tag(3, WireType.LengthDelimited).string(message.macAddress);
		if (message.state !== "") writer.tag(4, WireType.LengthDelimited).string(message.state);
		if (message.mtu !== 0) writer.tag(5, WireType.Varint).uint32(message.mtu);
		for (let i = 0; i < message.ipv4Addresses.length; i++) writer.tag(6, WireType.LengthDelimited).string(message.ipv4Addresses[i]);
		for (let i = 0; i < message.ipv6Addresses.length; i++) writer.tag(7, WireType.LengthDelimited).string(message.ipv6Addresses[i]);
		if (message.rxBytes !== "0") writer.tag(8, WireType.Varint).uint64(message.rxBytes);
		if (message.txBytes !== "0") writer.tag(9, WireType.Varint).uint64(message.txBytes);
		if (message.rxPackets !== "0") writer.tag(10, WireType.Varint).uint64(message.rxPackets);
		if (message.txPackets !== "0") writer.tag(11, WireType.Varint).uint64(message.txPackets);
		if (message.driver !== "") writer.tag(12, WireType.LengthDelimited).string(message.driver);
		if (message.speedMbps !== 0) writer.tag(13, WireType.Varint).uint32(message.speedMbps);
		let u = options.writeUnknownFields;
		if (u !== false) (u == true ? UnknownFieldHandler.onWrite : u)(this.typeName, message, writer);
		return writer;
	}
};
/**
* @generated MessageType for protobuf message operation.v1.RuntimeNetworkInterface
*/
var RuntimeNetworkInterface = new RuntimeNetworkInterface$Type();
var RuntimeGetNumaTopologyResponse$Type = class extends MessageType {
	constructor() {
		super("operation.v1.RuntimeGetNumaTopologyResponse", [{
			no: 1,
			name: "nodes",
			kind: "message",
			repeat: 2,
			T: () => NumaNode
		}]);
	}
	create(value) {
		const message = globalThis.Object.create(this.messagePrototype);
		message.nodes = [];
		if (value !== void 0) reflectionMergePartial(this, message, value);
		return message;
	}
	internalBinaryRead(reader, length, options, target) {
		let message = target ?? this.create(), end = reader.pos + length;
		while (reader.pos < end) {
			let [fieldNo, wireType] = reader.tag();
			switch (fieldNo) {
				case 1:
					message.nodes.push(NumaNode.internalBinaryRead(reader, reader.uint32(), options));
					break;
				default:
					let u = options.readUnknownField;
					if (u === "throw") throw new globalThis.Error(`Unknown field ${fieldNo} (wire type ${wireType}) for ${this.typeName}`);
					let d = reader.skip(wireType);
					if (u !== false) (u === true ? UnknownFieldHandler.onRead : u)(this.typeName, message, fieldNo, wireType, d);
			}
		}
		return message;
	}
	internalBinaryWrite(message, writer, options) {
		for (let i = 0; i < message.nodes.length; i++) NumaNode.internalBinaryWrite(message.nodes[i], writer.tag(1, WireType.LengthDelimited).fork(), options).join();
		let u = options.writeUnknownFields;
		if (u !== false) (u == true ? UnknownFieldHandler.onWrite : u)(this.typeName, message, writer);
		return writer;
	}
};
/**
* @generated MessageType for protobuf message operation.v1.RuntimeGetNumaTopologyResponse
*/
var RuntimeGetNumaTopologyResponse = new RuntimeGetNumaTopologyResponse$Type();
var RuntimeCheckUnixSocketsRequest$Type = class extends MessageType {
	constructor() {
		super("operation.v1.RuntimeCheckUnixSocketsRequest", [{
			no: 1,
			name: "paths",
			kind: "scalar",
			repeat: 2,
			T: 9
		}]);
	}
	create(value) {
		const message = globalThis.Object.create(this.messagePrototype);
		message.paths = [];
		if (value !== void 0) reflectionMergePartial(this, message, value);
		return message;
	}
	internalBinaryRead(reader, length, options, target) {
		let message = target ?? this.create(), end = reader.pos + length;
		while (reader.pos < end) {
			let [fieldNo, wireType] = reader.tag();
			switch (fieldNo) {
				case 1:
					message.paths.push(reader.string());
					break;
				default:
					let u = options.readUnknownField;
					if (u === "throw") throw new globalThis.Error(`Unknown field ${fieldNo} (wire type ${wireType}) for ${this.typeName}`);
					let d = reader.skip(wireType);
					if (u !== false) (u === true ? UnknownFieldHandler.onRead : u)(this.typeName, message, fieldNo, wireType, d);
			}
		}
		return message;
	}
	internalBinaryWrite(message, writer, options) {
		for (let i = 0; i < message.paths.length; i++) writer.tag(1, WireType.LengthDelimited).string(message.paths[i]);
		let u = options.writeUnknownFields;
		if (u !== false) (u == true ? UnknownFieldHandler.onWrite : u)(this.typeName, message, writer);
		return writer;
	}
};
/**
* @generated MessageType for protobuf message operation.v1.RuntimeCheckUnixSocketsRequest
*/
var RuntimeCheckUnixSocketsRequest = new RuntimeCheckUnixSocketsRequest$Type();
var RuntimeUnixSocketStatus$Type = class extends MessageType {
	constructor() {
		super("operation.v1.RuntimeUnixSocketStatus", [
			{
				no: 1,
				name: "path",
				kind: "scalar",
				T: 9
			},
			{
				no: 2,
				name: "exists",
				kind: "scalar",
				T: 8
			},
			{
				no: 3,
				name: "connectable",
				kind: "scalar",
				T: 8
			},
			{
				no: 4,
				name: "detail",
				kind: "scalar",
				T: 9
			}
		]);
	}
	create(value) {
		const message = globalThis.Object.create(this.messagePrototype);
		message.path = "";
		message.exists = false;
		message.connectable = false;
		message.detail = "";
		if (value !== void 0) reflectionMergePartial(this, message, value);
		return message;
	}
	internalBinaryRead(reader, length, options, target) {
		let message = target ?? this.create(), end = reader.pos + length;
		while (reader.pos < end) {
			let [fieldNo, wireType] = reader.tag();
			switch (fieldNo) {
				case 1:
					message.path = reader.string();
					break;
				case 2:
					message.exists = reader.bool();
					break;
				case 3:
					message.connectable = reader.bool();
					break;
				case 4:
					message.detail = reader.string();
					break;
				default:
					let u = options.readUnknownField;
					if (u === "throw") throw new globalThis.Error(`Unknown field ${fieldNo} (wire type ${wireType}) for ${this.typeName}`);
					let d = reader.skip(wireType);
					if (u !== false) (u === true ? UnknownFieldHandler.onRead : u)(this.typeName, message, fieldNo, wireType, d);
			}
		}
		return message;
	}
	internalBinaryWrite(message, writer, options) {
		if (message.path !== "") writer.tag(1, WireType.LengthDelimited).string(message.path);
		if (message.exists !== false) writer.tag(2, WireType.Varint).bool(message.exists);
		if (message.connectable !== false) writer.tag(3, WireType.Varint).bool(message.connectable);
		if (message.detail !== "") writer.tag(4, WireType.LengthDelimited).string(message.detail);
		let u = options.writeUnknownFields;
		if (u !== false) (u == true ? UnknownFieldHandler.onWrite : u)(this.typeName, message, writer);
		return writer;
	}
};
/**
* @generated MessageType for protobuf message operation.v1.RuntimeUnixSocketStatus
*/
var RuntimeUnixSocketStatus = new RuntimeUnixSocketStatus$Type();
var RuntimeCheckUnixSocketsResponse$Type = class extends MessageType {
	constructor() {
		super("operation.v1.RuntimeCheckUnixSocketsResponse", [{
			no: 1,
			name: "sockets",
			kind: "message",
			repeat: 2,
			T: () => RuntimeUnixSocketStatus
		}, {
			no: 2,
			name: "queried_at",
			kind: "message",
			T: () => Timestamp
		}]);
	}
	create(value) {
		const message = globalThis.Object.create(this.messagePrototype);
		message.sockets = [];
		if (value !== void 0) reflectionMergePartial(this, message, value);
		return message;
	}
	internalBinaryRead(reader, length, options, target) {
		let message = target ?? this.create(), end = reader.pos + length;
		while (reader.pos < end) {
			let [fieldNo, wireType] = reader.tag();
			switch (fieldNo) {
				case 1:
					message.sockets.push(RuntimeUnixSocketStatus.internalBinaryRead(reader, reader.uint32(), options));
					break;
				case 2:
					message.queriedAt = Timestamp.internalBinaryRead(reader, reader.uint32(), options, message.queriedAt);
					break;
				default:
					let u = options.readUnknownField;
					if (u === "throw") throw new globalThis.Error(`Unknown field ${fieldNo} (wire type ${wireType}) for ${this.typeName}`);
					let d = reader.skip(wireType);
					if (u !== false) (u === true ? UnknownFieldHandler.onRead : u)(this.typeName, message, fieldNo, wireType, d);
			}
		}
		return message;
	}
	internalBinaryWrite(message, writer, options) {
		for (let i = 0; i < message.sockets.length; i++) RuntimeUnixSocketStatus.internalBinaryWrite(message.sockets[i], writer.tag(1, WireType.LengthDelimited).fork(), options).join();
		if (message.queriedAt) Timestamp.internalBinaryWrite(message.queriedAt, writer.tag(2, WireType.LengthDelimited).fork(), options).join();
		let u = options.writeUnknownFields;
		if (u !== false) (u == true ? UnknownFieldHandler.onWrite : u)(this.typeName, message, writer);
		return writer;
	}
};
/**
* @generated MessageType for protobuf message operation.v1.RuntimeCheckUnixSocketsResponse
*/
var RuntimeCheckUnixSocketsResponse = new RuntimeCheckUnixSocketsResponse$Type();
var NumaNode$Type = class extends MessageType {
	constructor() {
		super("operation.v1.NumaNode", [
			{
				no: 1,
				name: "node_id",
				kind: "scalar",
				T: 13
			},
			{
				no: 2,
				name: "cpus",
				kind: "scalar",
				repeat: 1,
				T: 13
			},
			{
				no: 3,
				name: "memory_total_bytes",
				kind: "scalar",
				T: 4
			},
			{
				no: 4,
				name: "memory_free_bytes",
				kind: "scalar",
				T: 4
			},
			{
				no: 5,
				name: "memory_used_bytes",
				kind: "scalar",
				T: 4
			}
		]);
	}
	create(value) {
		const message = globalThis.Object.create(this.messagePrototype);
		message.nodeId = 0;
		message.cpus = [];
		message.memoryTotalBytes = "0";
		message.memoryFreeBytes = "0";
		message.memoryUsedBytes = "0";
		if (value !== void 0) reflectionMergePartial(this, message, value);
		return message;
	}
	internalBinaryRead(reader, length, options, target) {
		let message = target ?? this.create(), end = reader.pos + length;
		while (reader.pos < end) {
			let [fieldNo, wireType] = reader.tag();
			switch (fieldNo) {
				case 1:
					message.nodeId = reader.uint32();
					break;
				case 2:
					if (wireType === WireType.LengthDelimited) for (let e = reader.int32() + reader.pos; reader.pos < e;) message.cpus.push(reader.uint32());
					else message.cpus.push(reader.uint32());
					break;
				case 3:
					message.memoryTotalBytes = reader.uint64().toString();
					break;
				case 4:
					message.memoryFreeBytes = reader.uint64().toString();
					break;
				case 5:
					message.memoryUsedBytes = reader.uint64().toString();
					break;
				default:
					let u = options.readUnknownField;
					if (u === "throw") throw new globalThis.Error(`Unknown field ${fieldNo} (wire type ${wireType}) for ${this.typeName}`);
					let d = reader.skip(wireType);
					if (u !== false) (u === true ? UnknownFieldHandler.onRead : u)(this.typeName, message, fieldNo, wireType, d);
			}
		}
		return message;
	}
	internalBinaryWrite(message, writer, options) {
		if (message.nodeId !== 0) writer.tag(1, WireType.Varint).uint32(message.nodeId);
		if (message.cpus.length) {
			writer.tag(2, WireType.LengthDelimited).fork();
			for (let i = 0; i < message.cpus.length; i++) writer.uint32(message.cpus[i]);
			writer.join();
		}
		if (message.memoryTotalBytes !== "0") writer.tag(3, WireType.Varint).uint64(message.memoryTotalBytes);
		if (message.memoryFreeBytes !== "0") writer.tag(4, WireType.Varint).uint64(message.memoryFreeBytes);
		if (message.memoryUsedBytes !== "0") writer.tag(5, WireType.Varint).uint64(message.memoryUsedBytes);
		let u = options.writeUnknownFields;
		if (u !== false) (u == true ? UnknownFieldHandler.onWrite : u)(this.typeName, message, writer);
		return writer;
	}
};
/**
* @generated MessageType for protobuf message operation.v1.NumaNode
*/
var NumaNode = new NumaNode$Type();
var DbusCallRequest$Type = class extends MessageType {
	constructor() {
		super("operation.v1.DbusCallRequest", [
			{
				no: 1,
				name: "bus",
				kind: "scalar",
				T: 9
			},
			{
				no: 2,
				name: "destination",
				kind: "scalar",
				T: 9
			},
			{
				no: 3,
				name: "path",
				kind: "scalar",
				T: 9
			},
			{
				no: 4,
				name: "interface",
				kind: "scalar",
				T: 9
			},
			{
				no: 5,
				name: "method",
				kind: "scalar",
				T: 9
			},
			{
				no: 6,
				name: "json_body",
				kind: "scalar",
				T: 9
			}
		]);
	}
	create(value) {
		const message = globalThis.Object.create(this.messagePrototype);
		message.bus = "";
		message.destination = "";
		message.path = "";
		message.interface = "";
		message.method = "";
		message.jsonBody = "";
		if (value !== void 0) reflectionMergePartial(this, message, value);
		return message;
	}
	internalBinaryRead(reader, length, options, target) {
		let message = target ?? this.create(), end = reader.pos + length;
		while (reader.pos < end) {
			let [fieldNo, wireType] = reader.tag();
			switch (fieldNo) {
				case 1:
					message.bus = reader.string();
					break;
				case 2:
					message.destination = reader.string();
					break;
				case 3:
					message.path = reader.string();
					break;
				case 4:
					message.interface = reader.string();
					break;
				case 5:
					message.method = reader.string();
					break;
				case 6:
					message.jsonBody = reader.string();
					break;
				default:
					let u = options.readUnknownField;
					if (u === "throw") throw new globalThis.Error(`Unknown field ${fieldNo} (wire type ${wireType}) for ${this.typeName}`);
					let d = reader.skip(wireType);
					if (u !== false) (u === true ? UnknownFieldHandler.onRead : u)(this.typeName, message, fieldNo, wireType, d);
			}
		}
		return message;
	}
	internalBinaryWrite(message, writer, options) {
		if (message.bus !== "") writer.tag(1, WireType.LengthDelimited).string(message.bus);
		if (message.destination !== "") writer.tag(2, WireType.LengthDelimited).string(message.destination);
		if (message.path !== "") writer.tag(3, WireType.LengthDelimited).string(message.path);
		if (message.interface !== "") writer.tag(4, WireType.LengthDelimited).string(message.interface);
		if (message.method !== "") writer.tag(5, WireType.LengthDelimited).string(message.method);
		if (message.jsonBody !== "") writer.tag(6, WireType.LengthDelimited).string(message.jsonBody);
		let u = options.writeUnknownFields;
		if (u !== false) (u == true ? UnknownFieldHandler.onWrite : u)(this.typeName, message, writer);
		return writer;
	}
};
/**
* @generated MessageType for protobuf message operation.v1.DbusCallRequest
*/
var DbusCallRequest = new DbusCallRequest$Type();
var dbusCallResponse$Type = class extends MessageType {
	constructor() {
		super("operation.v1.dbusCallResponse", [
			{
				no: 1,
				name: "success",
				kind: "scalar",
				T: 8
			},
			{
				no: 2,
				name: "json_result",
				kind: "scalar",
				T: 9
			},
			{
				no: 3,
				name: "error",
				kind: "scalar",
				T: 9
			}
		]);
	}
	create(value) {
		const message = globalThis.Object.create(this.messagePrototype);
		message.success = false;
		message.jsonResult = "";
		message.error = "";
		if (value !== void 0) reflectionMergePartial(this, message, value);
		return message;
	}
	internalBinaryRead(reader, length, options, target) {
		let message = target ?? this.create(), end = reader.pos + length;
		while (reader.pos < end) {
			let [fieldNo, wireType] = reader.tag();
			switch (fieldNo) {
				case 1:
					message.success = reader.bool();
					break;
				case 2:
					message.jsonResult = reader.string();
					break;
				case 3:
					message.error = reader.string();
					break;
				default:
					let u = options.readUnknownField;
					if (u === "throw") throw new globalThis.Error(`Unknown field ${fieldNo} (wire type ${wireType}) for ${this.typeName}`);
					let d = reader.skip(wireType);
					if (u !== false) (u === true ? UnknownFieldHandler.onRead : u)(this.typeName, message, fieldNo, wireType, d);
			}
		}
		return message;
	}
	internalBinaryWrite(message, writer, options) {
		if (message.success !== false) writer.tag(1, WireType.Varint).bool(message.success);
		if (message.jsonResult !== "") writer.tag(2, WireType.LengthDelimited).string(message.jsonResult);
		if (message.error !== "") writer.tag(3, WireType.LengthDelimited).string(message.error);
		let u = options.writeUnknownFields;
		if (u !== false) (u == true ? UnknownFieldHandler.onWrite : u)(this.typeName, message, writer);
		return writer;
	}
};
/**
* @generated MessageType for protobuf message operation.v1.dbusCallResponse
*/
var dbusCallResponse = new dbusCallResponse$Type();
var DbusGetPropertyRequest$Type = class extends MessageType {
	constructor() {
		super("operation.v1.DbusGetPropertyRequest", [
			{
				no: 1,
				name: "bus",
				kind: "scalar",
				T: 9
			},
			{
				no: 2,
				name: "destination",
				kind: "scalar",
				T: 9
			},
			{
				no: 3,
				name: "path",
				kind: "scalar",
				T: 9
			},
			{
				no: 4,
				name: "interface",
				kind: "scalar",
				T: 9
			},
			{
				no: 5,
				name: "property",
				kind: "scalar",
				T: 9
			}
		]);
	}
	create(value) {
		const message = globalThis.Object.create(this.messagePrototype);
		message.bus = "";
		message.destination = "";
		message.path = "";
		message.interface = "";
		message.property = "";
		if (value !== void 0) reflectionMergePartial(this, message, value);
		return message;
	}
	internalBinaryRead(reader, length, options, target) {
		let message = target ?? this.create(), end = reader.pos + length;
		while (reader.pos < end) {
			let [fieldNo, wireType] = reader.tag();
			switch (fieldNo) {
				case 1:
					message.bus = reader.string();
					break;
				case 2:
					message.destination = reader.string();
					break;
				case 3:
					message.path = reader.string();
					break;
				case 4:
					message.interface = reader.string();
					break;
				case 5:
					message.property = reader.string();
					break;
				default:
					let u = options.readUnknownField;
					if (u === "throw") throw new globalThis.Error(`Unknown field ${fieldNo} (wire type ${wireType}) for ${this.typeName}`);
					let d = reader.skip(wireType);
					if (u !== false) (u === true ? UnknownFieldHandler.onRead : u)(this.typeName, message, fieldNo, wireType, d);
			}
		}
		return message;
	}
	internalBinaryWrite(message, writer, options) {
		if (message.bus !== "") writer.tag(1, WireType.LengthDelimited).string(message.bus);
		if (message.destination !== "") writer.tag(2, WireType.LengthDelimited).string(message.destination);
		if (message.path !== "") writer.tag(3, WireType.LengthDelimited).string(message.path);
		if (message.interface !== "") writer.tag(4, WireType.LengthDelimited).string(message.interface);
		if (message.property !== "") writer.tag(5, WireType.LengthDelimited).string(message.property);
		let u = options.writeUnknownFields;
		if (u !== false) (u == true ? UnknownFieldHandler.onWrite : u)(this.typeName, message, writer);
		return writer;
	}
};
/**
* @generated MessageType for protobuf message operation.v1.DbusGetPropertyRequest
*/
var DbusGetPropertyRequest = new DbusGetPropertyRequest$Type();
var DbusGetPropertyResponse$Type = class extends MessageType {
	constructor() {
		super("operation.v1.DbusGetPropertyResponse", [
			{
				no: 1,
				name: "success",
				kind: "scalar",
				T: 8
			},
			{
				no: 2,
				name: "json_value",
				kind: "scalar",
				T: 9
			},
			{
				no: 3,
				name: "error",
				kind: "scalar",
				T: 9
			}
		]);
	}
	create(value) {
		const message = globalThis.Object.create(this.messagePrototype);
		message.success = false;
		message.jsonValue = "";
		message.error = "";
		if (value !== void 0) reflectionMergePartial(this, message, value);
		return message;
	}
	internalBinaryRead(reader, length, options, target) {
		let message = target ?? this.create(), end = reader.pos + length;
		while (reader.pos < end) {
			let [fieldNo, wireType] = reader.tag();
			switch (fieldNo) {
				case 1:
					message.success = reader.bool();
					break;
				case 2:
					message.jsonValue = reader.string();
					break;
				case 3:
					message.error = reader.string();
					break;
				default:
					let u = options.readUnknownField;
					if (u === "throw") throw new globalThis.Error(`Unknown field ${fieldNo} (wire type ${wireType}) for ${this.typeName}`);
					let d = reader.skip(wireType);
					if (u !== false) (u === true ? UnknownFieldHandler.onRead : u)(this.typeName, message, fieldNo, wireType, d);
			}
		}
		return message;
	}
	internalBinaryWrite(message, writer, options) {
		if (message.success !== false) writer.tag(1, WireType.Varint).bool(message.success);
		if (message.jsonValue !== "") writer.tag(2, WireType.LengthDelimited).string(message.jsonValue);
		if (message.error !== "") writer.tag(3, WireType.LengthDelimited).string(message.error);
		let u = options.writeUnknownFields;
		if (u !== false) (u == true ? UnknownFieldHandler.onWrite : u)(this.typeName, message, writer);
		return writer;
	}
};
/**
* @generated MessageType for protobuf message operation.v1.DbusGetPropertyResponse
*/
var DbusGetPropertyResponse = new DbusGetPropertyResponse$Type();
var DbusSetPropertyRequest$Type = class extends MessageType {
	constructor() {
		super("operation.v1.DbusSetPropertyRequest", [
			{
				no: 1,
				name: "bus",
				kind: "scalar",
				T: 9
			},
			{
				no: 2,
				name: "destination",
				kind: "scalar",
				T: 9
			},
			{
				no: 3,
				name: "path",
				kind: "scalar",
				T: 9
			},
			{
				no: 4,
				name: "interface",
				kind: "scalar",
				T: 9
			},
			{
				no: 5,
				name: "property",
				kind: "scalar",
				T: 9
			},
			{
				no: 6,
				name: "json_value",
				kind: "scalar",
				T: 9
			}
		]);
	}
	create(value) {
		const message = globalThis.Object.create(this.messagePrototype);
		message.bus = "";
		message.destination = "";
		message.path = "";
		message.interface = "";
		message.property = "";
		message.jsonValue = "";
		if (value !== void 0) reflectionMergePartial(this, message, value);
		return message;
	}
	internalBinaryRead(reader, length, options, target) {
		let message = target ?? this.create(), end = reader.pos + length;
		while (reader.pos < end) {
			let [fieldNo, wireType] = reader.tag();
			switch (fieldNo) {
				case 1:
					message.bus = reader.string();
					break;
				case 2:
					message.destination = reader.string();
					break;
				case 3:
					message.path = reader.string();
					break;
				case 4:
					message.interface = reader.string();
					break;
				case 5:
					message.property = reader.string();
					break;
				case 6:
					message.jsonValue = reader.string();
					break;
				default:
					let u = options.readUnknownField;
					if (u === "throw") throw new globalThis.Error(`Unknown field ${fieldNo} (wire type ${wireType}) for ${this.typeName}`);
					let d = reader.skip(wireType);
					if (u !== false) (u === true ? UnknownFieldHandler.onRead : u)(this.typeName, message, fieldNo, wireType, d);
			}
		}
		return message;
	}
	internalBinaryWrite(message, writer, options) {
		if (message.bus !== "") writer.tag(1, WireType.LengthDelimited).string(message.bus);
		if (message.destination !== "") writer.tag(2, WireType.LengthDelimited).string(message.destination);
		if (message.path !== "") writer.tag(3, WireType.LengthDelimited).string(message.path);
		if (message.interface !== "") writer.tag(4, WireType.LengthDelimited).string(message.interface);
		if (message.property !== "") writer.tag(5, WireType.LengthDelimited).string(message.property);
		if (message.jsonValue !== "") writer.tag(6, WireType.LengthDelimited).string(message.jsonValue);
		let u = options.writeUnknownFields;
		if (u !== false) (u == true ? UnknownFieldHandler.onWrite : u)(this.typeName, message, writer);
		return writer;
	}
};
/**
* @generated MessageType for protobuf message operation.v1.DbusSetPropertyRequest
*/
var DbusSetPropertyRequest = new DbusSetPropertyRequest$Type();
var DbusSetPropertyResponse$Type = class extends MessageType {
	constructor() {
		super("operation.v1.DbusSetPropertyResponse", [{
			no: 1,
			name: "success",
			kind: "scalar",
			T: 8
		}, {
			no: 2,
			name: "error",
			kind: "scalar",
			T: 9
		}]);
	}
	create(value) {
		const message = globalThis.Object.create(this.messagePrototype);
		message.success = false;
		message.error = "";
		if (value !== void 0) reflectionMergePartial(this, message, value);
		return message;
	}
	internalBinaryRead(reader, length, options, target) {
		let message = target ?? this.create(), end = reader.pos + length;
		while (reader.pos < end) {
			let [fieldNo, wireType] = reader.tag();
			switch (fieldNo) {
				case 1:
					message.success = reader.bool();
					break;
				case 2:
					message.error = reader.string();
					break;
				default:
					let u = options.readUnknownField;
					if (u === "throw") throw new globalThis.Error(`Unknown field ${fieldNo} (wire type ${wireType}) for ${this.typeName}`);
					let d = reader.skip(wireType);
					if (u !== false) (u === true ? UnknownFieldHandler.onRead : u)(this.typeName, message, fieldNo, wireType, d);
			}
		}
		return message;
	}
	internalBinaryWrite(message, writer, options) {
		if (message.success !== false) writer.tag(1, WireType.Varint).bool(message.success);
		if (message.error !== "") writer.tag(2, WireType.LengthDelimited).string(message.error);
		let u = options.writeUnknownFields;
		if (u !== false) (u == true ? UnknownFieldHandler.onWrite : u)(this.typeName, message, writer);
		return writer;
	}
};
/**
* @generated MessageType for protobuf message operation.v1.DbusSetPropertyResponse
*/
var DbusSetPropertyResponse = new DbusSetPropertyResponse$Type();
var DbusWatchRequest$Type = class extends MessageType {
	constructor() {
		super("operation.v1.DbusWatchRequest", [
			{
				no: 1,
				name: "bus",
				kind: "scalar",
				T: 9
			},
			{
				no: 2,
				name: "destination",
				kind: "scalar",
				T: 9
			},
			{
				no: 3,
				name: "path",
				kind: "scalar",
				T: 9
			},
			{
				no: 4,
				name: "interface",
				kind: "scalar",
				T: 9
			},
			{
				no: 5,
				name: "signal_names",
				kind: "scalar",
				repeat: 2,
				T: 9
			}
		]);
	}
	create(value) {
		const message = globalThis.Object.create(this.messagePrototype);
		message.bus = "";
		message.destination = "";
		message.path = "";
		message.interface = "";
		message.signalNames = [];
		if (value !== void 0) reflectionMergePartial(this, message, value);
		return message;
	}
	internalBinaryRead(reader, length, options, target) {
		let message = target ?? this.create(), end = reader.pos + length;
		while (reader.pos < end) {
			let [fieldNo, wireType] = reader.tag();
			switch (fieldNo) {
				case 1:
					message.bus = reader.string();
					break;
				case 2:
					message.destination = reader.string();
					break;
				case 3:
					message.path = reader.string();
					break;
				case 4:
					message.interface = reader.string();
					break;
				case 5:
					message.signalNames.push(reader.string());
					break;
				default:
					let u = options.readUnknownField;
					if (u === "throw") throw new globalThis.Error(`Unknown field ${fieldNo} (wire type ${wireType}) for ${this.typeName}`);
					let d = reader.skip(wireType);
					if (u !== false) (u === true ? UnknownFieldHandler.onRead : u)(this.typeName, message, fieldNo, wireType, d);
			}
		}
		return message;
	}
	internalBinaryWrite(message, writer, options) {
		if (message.bus !== "") writer.tag(1, WireType.LengthDelimited).string(message.bus);
		if (message.destination !== "") writer.tag(2, WireType.LengthDelimited).string(message.destination);
		if (message.path !== "") writer.tag(3, WireType.LengthDelimited).string(message.path);
		if (message.interface !== "") writer.tag(4, WireType.LengthDelimited).string(message.interface);
		for (let i = 0; i < message.signalNames.length; i++) writer.tag(5, WireType.LengthDelimited).string(message.signalNames[i]);
		let u = options.writeUnknownFields;
		if (u !== false) (u == true ? UnknownFieldHandler.onWrite : u)(this.typeName, message, writer);
		return writer;
	}
};
/**
* @generated MessageType for protobuf message operation.v1.DbusWatchRequest
*/
var DbusWatchRequest = new DbusWatchRequest$Type();
var DbusSignalEvent$Type = class extends MessageType {
	constructor() {
		super("operation.v1.DbusSignalEvent", [
			{
				no: 1,
				name: "signal_name",
				kind: "scalar",
				T: 9
			},
			{
				no: 2,
				name: "path",
				kind: "scalar",
				T: 9
			},
			{
				no: 3,
				name: "interface",
				kind: "scalar",
				T: 9
			},
			{
				no: 4,
				name: "json_body",
				kind: "scalar",
				T: 9
			},
			{
				no: 5,
				name: "timestamp",
				kind: "message",
				T: () => Timestamp
			}
		]);
	}
	create(value) {
		const message = globalThis.Object.create(this.messagePrototype);
		message.signalName = "";
		message.path = "";
		message.interface = "";
		message.jsonBody = "";
		if (value !== void 0) reflectionMergePartial(this, message, value);
		return message;
	}
	internalBinaryRead(reader, length, options, target) {
		let message = target ?? this.create(), end = reader.pos + length;
		while (reader.pos < end) {
			let [fieldNo, wireType] = reader.tag();
			switch (fieldNo) {
				case 1:
					message.signalName = reader.string();
					break;
				case 2:
					message.path = reader.string();
					break;
				case 3:
					message.interface = reader.string();
					break;
				case 4:
					message.jsonBody = reader.string();
					break;
				case 5:
					message.timestamp = Timestamp.internalBinaryRead(reader, reader.uint32(), options, message.timestamp);
					break;
				default:
					let u = options.readUnknownField;
					if (u === "throw") throw new globalThis.Error(`Unknown field ${fieldNo} (wire type ${wireType}) for ${this.typeName}`);
					let d = reader.skip(wireType);
					if (u !== false) (u === true ? UnknownFieldHandler.onRead : u)(this.typeName, message, fieldNo, wireType, d);
			}
		}
		return message;
	}
	internalBinaryWrite(message, writer, options) {
		if (message.signalName !== "") writer.tag(1, WireType.LengthDelimited).string(message.signalName);
		if (message.path !== "") writer.tag(2, WireType.LengthDelimited).string(message.path);
		if (message.interface !== "") writer.tag(3, WireType.LengthDelimited).string(message.interface);
		if (message.jsonBody !== "") writer.tag(4, WireType.LengthDelimited).string(message.jsonBody);
		if (message.timestamp) Timestamp.internalBinaryWrite(message.timestamp, writer.tag(5, WireType.LengthDelimited).fork(), options).join();
		let u = options.writeUnknownFields;
		if (u !== false) (u == true ? UnknownFieldHandler.onWrite : u)(this.typeName, message, writer);
		return writer;
	}
};
/**
* @generated MessageType for protobuf message operation.v1.DbusSignalEvent
*/
var DbusSignalEvent = new DbusSignalEvent$Type();
var ModelRouteProto$Type = class extends MessageType {
	constructor() {
		super("operation.v1.ModelRouteProto", [
			{
				no: 1,
				name: "hint",
				kind: "scalar",
				T: 9
			},
			{
				no: 2,
				name: "model",
				kind: "scalar",
				T: 9
			},
			{
				no: 3,
				name: "provider",
				kind: "scalar",
				T: 9
			},
			{
				no: 4,
				name: "available",
				kind: "scalar",
				T: 8
			},
			{
				no: 5,
				name: "effort_level",
				kind: "scalar",
				T: 9
			},
			{
				no: 6,
				name: "privacy_tier",
				kind: "scalar",
				T: 9
			},
			{
				no: 7,
				name: "context_window",
				kind: "scalar",
				T: 13
			}
		]);
	}
	create(value) {
		const message = globalThis.Object.create(this.messagePrototype);
		message.hint = "";
		message.model = "";
		message.provider = "";
		message.available = false;
		message.effortLevel = "";
		message.privacyTier = "";
		message.contextWindow = 0;
		if (value !== void 0) reflectionMergePartial(this, message, value);
		return message;
	}
	internalBinaryRead(reader, length, options, target) {
		let message = target ?? this.create(), end = reader.pos + length;
		while (reader.pos < end) {
			let [fieldNo, wireType] = reader.tag();
			switch (fieldNo) {
				case 1:
					message.hint = reader.string();
					break;
				case 2:
					message.model = reader.string();
					break;
				case 3:
					message.provider = reader.string();
					break;
				case 4:
					message.available = reader.bool();
					break;
				case 5:
					message.effortLevel = reader.string();
					break;
				case 6:
					message.privacyTier = reader.string();
					break;
				case 7:
					message.contextWindow = reader.uint32();
					break;
				default:
					let u = options.readUnknownField;
					if (u === "throw") throw new globalThis.Error(`Unknown field ${fieldNo} (wire type ${wireType}) for ${this.typeName}`);
					let d = reader.skip(wireType);
					if (u !== false) (u === true ? UnknownFieldHandler.onRead : u)(this.typeName, message, fieldNo, wireType, d);
			}
		}
		return message;
	}
	internalBinaryWrite(message, writer, options) {
		if (message.hint !== "") writer.tag(1, WireType.LengthDelimited).string(message.hint);
		if (message.model !== "") writer.tag(2, WireType.LengthDelimited).string(message.model);
		if (message.provider !== "") writer.tag(3, WireType.LengthDelimited).string(message.provider);
		if (message.available !== false) writer.tag(4, WireType.Varint).bool(message.available);
		if (message.effortLevel !== "") writer.tag(5, WireType.LengthDelimited).string(message.effortLevel);
		if (message.privacyTier !== "") writer.tag(6, WireType.LengthDelimited).string(message.privacyTier);
		if (message.contextWindow !== 0) writer.tag(7, WireType.Varint).uint32(message.contextWindow);
		let u = options.writeUnknownFields;
		if (u !== false) (u == true ? UnknownFieldHandler.onWrite : u)(this.typeName, message, writer);
		return writer;
	}
};
/**
* @generated MessageType for protobuf message operation.v1.ModelRouteProto
*/
var ModelRouteProto = new ModelRouteProto$Type();
var ProviderProto$Type = class extends MessageType {
	constructor() {
		super("operation.v1.ProviderProto", [
			{
				no: 1,
				name: "id",
				kind: "scalar",
				T: 9
			},
			{
				no: 2,
				name: "route",
				kind: "scalar",
				T: 9
			},
			{
				no: 3,
				name: "kind",
				kind: "scalar",
				T: 9
			}
		]);
	}
	create(value) {
		const message = globalThis.Object.create(this.messagePrototype);
		message.id = "";
		message.route = "";
		message.kind = "";
		if (value !== void 0) reflectionMergePartial(this, message, value);
		return message;
	}
	internalBinaryRead(reader, length, options, target) {
		let message = target ?? this.create(), end = reader.pos + length;
		while (reader.pos < end) {
			let [fieldNo, wireType] = reader.tag();
			switch (fieldNo) {
				case 1:
					message.id = reader.string();
					break;
				case 2:
					message.route = reader.string();
					break;
				case 3:
					message.kind = reader.string();
					break;
				default:
					let u = options.readUnknownField;
					if (u === "throw") throw new globalThis.Error(`Unknown field ${fieldNo} (wire type ${wireType}) for ${this.typeName}`);
					let d = reader.skip(wireType);
					if (u !== false) (u === true ? UnknownFieldHandler.onRead : u)(this.typeName, message, fieldNo, wireType, d);
			}
		}
		return message;
	}
	internalBinaryWrite(message, writer, options) {
		if (message.id !== "") writer.tag(1, WireType.LengthDelimited).string(message.id);
		if (message.route !== "") writer.tag(2, WireType.LengthDelimited).string(message.route);
		if (message.kind !== "") writer.tag(3, WireType.LengthDelimited).string(message.kind);
		let u = options.writeUnknownFields;
		if (u !== false) (u == true ? UnknownFieldHandler.onWrite : u)(this.typeName, message, writer);
		return writer;
	}
};
/**
* @generated MessageType for protobuf message operation.v1.ProviderProto
*/
var ProviderProto = new ProviderProto$Type();
var ThreetchedProjection$Type = class extends MessageType {
	constructor() {
		super("operation.v1.ThreetchedProjection", [
			{
				no: 1,
				name: "schema_json",
				kind: "scalar",
				T: 9
			},
			{
				no: 2,
				name: "model_routes",
				kind: "message",
				repeat: 2,
				T: () => ModelRouteProto
			},
			{
				no: 3,
				name: "providers",
				kind: "message",
				repeat: 2,
				T: () => ProviderProto
			}
		]);
	}
	create(value) {
		const message = globalThis.Object.create(this.messagePrototype);
		message.schemaJson = "";
		message.modelRoutes = [];
		message.providers = [];
		if (value !== void 0) reflectionMergePartial(this, message, value);
		return message;
	}
	internalBinaryRead(reader, length, options, target) {
		let message = target ?? this.create(), end = reader.pos + length;
		while (reader.pos < end) {
			let [fieldNo, wireType] = reader.tag();
			switch (fieldNo) {
				case 1:
					message.schemaJson = reader.string();
					break;
				case 2:
					message.modelRoutes.push(ModelRouteProto.internalBinaryRead(reader, reader.uint32(), options));
					break;
				case 3:
					message.providers.push(ProviderProto.internalBinaryRead(reader, reader.uint32(), options));
					break;
				default:
					let u = options.readUnknownField;
					if (u === "throw") throw new globalThis.Error(`Unknown field ${fieldNo} (wire type ${wireType}) for ${this.typeName}`);
					let d = reader.skip(wireType);
					if (u !== false) (u === true ? UnknownFieldHandler.onRead : u)(this.typeName, message, fieldNo, wireType, d);
			}
		}
		return message;
	}
	internalBinaryWrite(message, writer, options) {
		if (message.schemaJson !== "") writer.tag(1, WireType.LengthDelimited).string(message.schemaJson);
		for (let i = 0; i < message.modelRoutes.length; i++) ModelRouteProto.internalBinaryWrite(message.modelRoutes[i], writer.tag(2, WireType.LengthDelimited).fork(), options).join();
		for (let i = 0; i < message.providers.length; i++) ProviderProto.internalBinaryWrite(message.providers[i], writer.tag(3, WireType.LengthDelimited).fork(), options).join();
		let u = options.writeUnknownFields;
		if (u !== false) (u == true ? UnknownFieldHandler.onWrite : u)(this.typeName, message, writer);
		return writer;
	}
};
new ThreetchedProjection$Type();
new ServiceType("operation.v1.StateSync", [
	{
		name: "Subscribe",
		serverStreaming: true,
		options: {},
		I: SubscribeRequest,
		O: StateChange
	},
	{
		name: "Mutate",
		options: {},
		I: MutateRequest,
		O: MutateResponse
	},
	{
		name: "GetState",
		options: {},
		I: GetStateRequest,
		O: GetStateResponse
	},
	{
		name: "BatchMutate",
		options: {},
		I: BatchMutateRequest,
		O: BatchMutateResponse
	}
]);
new ServiceType("operation.v1.PluginService", [
	{
		name: "ListPlugins",
		options: {},
		I: Empty,
		O: ListPluginsResponse
	},
	{
		name: "GetSchema",
		options: {},
		I: GetSchemaRequest,
		O: GetSchemaResponse
	},
	{
		name: "CallMethod",
		options: {},
		I: CallMethodRequest,
		O: CallMethodResponse
	},
	{
		name: "GetProperty",
		options: {},
		I: GetPropertyRequest,
		O: GetPropertyResponse
	},
	{
		name: "SetProperty",
		options: {},
		I: SetPropertyRequest,
		O: SetPropertyResponse
	},
	{
		name: "SubscribeSignals",
		serverStreaming: true,
		options: {},
		I: SubscribeSignalsRequest,
		O: Signal
	}
]);
new ServiceType("operation.v1.EventChainService", [
	{
		name: "GetEvents",
		options: {},
		I: GetEventsRequest,
		O: GetEventsResponse
	},
	{
		name: "SubscribeEvents",
		serverStreaming: true,
		options: {},
		I: SubscribeEventsRequest,
		O: ChainEvent
	},
	{
		name: "VerifyChain",
		options: {},
		I: VerifyChainRequest,
		O: VerifyChainResponse
	},
	{
		name: "GetProof",
		options: {},
		I: GetProofRequest,
		O: GetProofResponse
	},
	{
		name: "ProveTagImmutability",
		options: {},
		I: ProveTagImmutabilityRequest,
		O: ProveTagImmutabilityResponse
	},
	{
		name: "GetSnapshot",
		options: {},
		I: GetSnapshotRequest,
		O: GetSnapshotResponse
	},
	{
		name: "CreateSnapshot",
		options: {},
		I: CreateSnapshotRequest,
		O: CreateSnapshotResponse
	},
	{
		name: "SearchSemanticTrace",
		options: {},
		I: SearchSemanticTraceRequest,
		O: SearchSemanticTraceResponse
	}
]);
new ServiceType("operation.v1.ChatLink", [{
	name: "Exchange",
	serverStreaming: true,
	options: {},
	I: ChatLinkRequest,
	O: ChatLinkChunk
}]);
new ServiceType("operation.v1.OvsdbMirror", [
	{
		name: "ListDbs",
		options: {},
		I: Empty,
		O: OvsdbListDbsResponse
	},
	{
		name: "GetSchema",
		options: {},
		I: OvsdbGetSchemaRequest,
		O: OvsdbGetSchemaResponse
	},
	{
		name: "Transact",
		options: {},
		I: OvsdbTransactRequest,
		O: OvsdbTransactResponse
	},
	{
		name: "Monitor",
		serverStreaming: true,
		options: {},
		I: OvsdbMonitorRequest,
		O: OvsdbUpdate
	},
	{
		name: "Echo",
		options: {},
		I: OvsdbEchoRequest,
		O: OvsdbEchoResponse
	},
	{
		name: "DumpDb",
		options: {},
		I: OvsdbDumpDbRequest,
		O: OvsdbDumpDbResponse
	},
	{
		name: "GetBridgeState",
		options: {},
		I: OvsdbGetBridgeStateRequest,
		O: OvsdbGetBridgeStateResponse
	},
	{
		name: "GetDatapathHealth",
		options: {},
		I: OvsdbGetDatapathHealthRequest,
		O: OvsdbGetDatapathHealthResponse
	},
	{
		name: "AttachControllerSafe",
		options: {},
		I: OvsdbAttachControllerSafeRequest,
		O: OvsdbAttachControllerSafeResponse
	},
	{
		name: "EnsureFallbackNormal",
		options: {},
		I: OvsdbEnsureFallbackNormalRequest,
		O: OvsdbEnsureFallbackNormalResponse
	},
	{
		name: "DelController",
		options: {},
		I: OvsdbDelControllerRequest,
		O: OvsdbDelControllerResponse
	}
]);
new ServiceType("operation.v1.RuntimeMirror", [
	{
		name: "GetSystemInfo",
		options: {},
		I: Empty,
		O: RuntimeGetSystemInfoResponse
	},
	{
		name: "ListServices",
		options: {},
		I: RuntimeListServicesRequest,
		O: RuntimeListServicesResponse
	},
	{
		name: "GetService",
		options: {},
		I: RuntimeGetServiceRequest,
		O: RuntimeServiceInfo
	},
	{
		name: "StreamMetrics",
		serverStreaming: true,
		options: {},
		I: RuntimeStreamMetricsRequest,
		O: RuntimeMetricUpdate
	},
	{
		name: "ListInterfaces",
		options: {},
		I: Empty,
		O: RuntimeListInterfacesResponse
	},
	{
		name: "GetNumaTopology",
		options: {},
		I: Empty,
		O: RuntimeGetNumaTopologyResponse
	},
	{
		name: "CheckUnixSockets",
		options: {},
		I: RuntimeCheckUnixSocketsRequest,
		O: RuntimeCheckUnixSocketsResponse
	}
]);
new ServiceType("operation.v1.DbusPassthrough", [
	{
		name: "Call",
		options: {},
		I: DbusCallRequest,
		O: dbusCallResponse
	},
	{
		name: "Get",
		options: {},
		I: DbusGetPropertyRequest,
		O: DbusGetPropertyResponse
	},
	{
		name: "Set",
		options: {},
		I: DbusSetPropertyRequest,
		O: DbusSetPropertyResponse
	},
	{
		name: "Watch",
		serverStreaming: true,
		options: {},
		I: DbusWatchRequest,
		O: DbusSignalEvent
	}
]);
// src/lib/app/render-stream.ts
/** The parts to show for one message: the last data-replace when there is one. */
function shownParts(parts) {
	const replace = [...parts].reverse().find((p) => p.type === "data-replace");
	if (!replace) return parts.filter((p) => p.type !== "data-replace");
	const data = replace.data ?? {};
	const text = typeof data.text === "string" ? data.text : "";
	const patches = Array.isArray(data.patches) ? data.patches : [];
	const out = [];
	if (text) out.push({
		type: "text",
		text
	});
	for (const patch of patches) out.push({
		type: "data-spec",
		data: {
			type: "patch",
			patch
		}
	});
	return out;
}
/** A door data-state chunk as the feed reducer's frame. */
function stateFrame(data) {
	const d = data ?? {};
	if (typeof d.plugin_id !== "string" || typeof d.object_path !== "string") return null;
	const changeType = typeof d.change_type === "number" ? d.change_type : 0;
	const schema = changeType === ChangeType.SCHEMA_MIGRATION;
	const value = d.value === null ? void 0 : d.value;
	return {
		plugin_id: d.plugin_id,
		object_path: d.object_path,
		kind: "update",
		schema,
		tombstone: !schema && (changeType === ChangeType.OBJECT_REMOVED || changeType === ChangeType.PROPERTY_DELETE || value === void 0),
		value,
		schema_hash: typeof d.schema_hash === "string" ? d.schema_hash : "",
		catalog_hash: typeof d.catalog_hash === "string" ? d.catalog_hash : "",
		state_generation: BigInt(typeof d.state_generation === "string" && /^\d+$/.test(d.state_generation) ? d.state_generation : "0")
	};
}
function turnStatus(data) {
	const s = data?.status;
	return s === "starting" || s === "generating" || s === "judging" || s === "done" || s === "rejected" || s === "failed" ? s : null;
}
// src/lib/app/ChatPanel.svelte
function ChatPanel($$renderer, $$props) {
	$$renderer.component(($$renderer) => {
		let { session, onview, incoming = null } = $$props;
		let status = null;
		/** The model string sent before the picker has read this container's ZeroClaw binding. */
		const AGENT_ROUTE = "zeroclaw-agent";
		const chat = new Chat({
			transport: new DefaultChatTransport({
				api: "/api/chat",
				credentials: "omit",
				prepareSendMessagesRequest: async ({ messages }) => ({ body: {
					model: session.model ?? AGENT_ROUTE,
					messages: await convertToModelMessages(messages)
				} })
			}),
			onData: (part) => {
				if (part.type === "data-state") {
					const frame = stateFrame(part.data);
					if (frame) session.applyFrame(frame);
				} else if (part.type === "data-turn") status = turnStatus(part.data) ?? status;
			},
			onFinish: ({ message }) => {
				if (!message.parts.some((p) => p.type === "data-replace")) return;
				chat.messages = chat.messages.map((m) => m.id === message.id ? {
					...m,
					parts: shownParts(m.parts)
				} : m);
			}
		});
		let text = "";
		$$renderer.push(`<div class="chat svelte-1ya0jij"><ol class="msgs svelte-1ya0jij" role="log" aria-live="polite" aria-label="Conversation"><!--[-->`);
		const each_array = ensure_array_like(chat.messages);
		for (let $$index = 0, $$length = each_array.length; $$index < $$length; $$index++) {
			let m = each_array[$$index];
			$$renderer.push(`<li${attr_class(clsx(m.role), "svelte-1ya0jij")}><p class="bubble svelte-1ya0jij">${escape_html(getTextFromParts(shownParts(m.parts)))}</p></li>`);
		}
		$$renderer.push(`<!--]--></ol> `);
		if (chat.status === "submitted" || chat.status === "streaming") $$renderer.push(`<!--[0--><p class="display busy svelte-1ya0jij" role="status">${escape_html(status === "judging" ? "Checking it…" : "On it!")}</p>`);
		else $$renderer.push("<!--[-1-->");
		$$renderer.push(`<!--]--> `);
		if (chat.error) $$renderer.push(`<!--[0--><p class="err svelte-1ya0jij" role="alert">${escape_html(chat.error.message || "The chat request failed.")}</p>`);
		else $$renderer.push("<!--[-1-->");
		$$renderer.push(`<!--]--> <form class="svelte-1ya0jij"><textarea rows="1" aria-label="Message" placeholder="Type your question…" class="svelte-1ya0jij">`);
		const $$body = escape_html(text);
		if ($$body) $$renderer.push(`${$$body}`);
		$$renderer.push(`</textarea> <button type="submit" class="display svelte-1ya0jij" aria-label="Send">Pow!</button></form></div>`);
	});
}
// src/lib/shell/ChatDock.svelte
function ChatDock($$renderer, $$props) {
	$$renderer.component(($$renderer) => {
		const bodyId = props_id($$renderer);
		let { size = "min", title = "Chat", bottom = "0px", top = "0px", children } = $$props;
		$$renderer.push(`<aside class="dock svelte-12y3owl"${attr("data-size", size)}${attr("aria-label", title)}${attr_style("", {
			"--dock-bottom": bottom,
			"--dock-top": top
		})}><button type="button" class="tab display svelte-12y3owl"${attr("aria-expanded", size !== "min")}${attr("aria-controls", bodyId)}>${escape_html(size === "min" ? `${title} ▲` : `Close ${title} ▼`)}</button> <div class="window svelte-12y3owl"${attr("id", bodyId)}${attr("hidden", size === "min")}><header class="bar display svelte-12y3owl"><strong>${escape_html(title)}</strong> <span class="controls svelte-12y3owl"><button type="button" aria-label="Minimize chat" title="Minimize" class="svelte-12y3owl">–</button> <button type="button"${attr("aria-label", size === "max" ? "Restore chat size" : "Maximize chat")}${attr("title", size === "max" ? "Restore" : "Maximize")} class="svelte-12y3owl">${escape_html(size === "max" ? "❐" : "□")}</button></span></header> <div class="body svelte-12y3owl">`);
		children($$renderer);
		$$renderer.push(`<!----></div></div></aside>`);
		bind_props($$props, { size });
	});
}
// src/lib/shell/TopBar.svelte
function TopBar($$renderer, $$props) {
	$$renderer.component(($$renderer) => {
		const drawerId = props_id($$renderer);
		let { open = false, title = "Subsidiary", children } = $$props;
		$$renderer.push(`<header class="top svelte-1ykexak"><div class="bar svelte-1ykexak"><div class="brand svelte-1ykexak"><span class="badge display svelte-1ykexak">Pop!</span><h1 class="display svelte-1ykexak">${escape_html(title)}</h1></div> `);
		if (children) $$renderer.push(`<!--[0--><button type="button" class="toggle display svelte-1ykexak"${attr("aria-expanded", open)}${attr("aria-controls", drawerId)}>Model and mode <span aria-hidden="true">${escape_html(open ? "▲ Close" : "▼ Picker")}</span></button>`);
		else $$renderer.push("<!--[-1-->");
		$$renderer.push(`<!--]--></div> `);
		if (children) {
			$$renderer.push(`<!--[0--><div class="drawer svelte-1ykexak"${attr("id", drawerId)}${attr("hidden", !open)}>`);
			children($$renderer);
			$$renderer.push(`<!----></div> <button type="button" class="pull display svelte-1ykexak"${attr("aria-expanded", open)}${attr("aria-controls", drawerId)}>${escape_html(open ? "▲ Hide picker" : "▼ Model and mode")}</button>`);
		} else $$renderer.push("<!--[-1-->");
		$$renderer.push(`<!--]--></header>`);
		bind_props($$props, { open });
	});
}
// src/lib/shell/modes.ts
/** Chat modes the backend defines. A subsidiary exposes its own administration and UI rendering. */
var ALL_MODES = [
	"personal",
	"project",
	"control_plane",
	"accountability",
	"notebook_lm",
	"ui_render"
];
function modesFor(subsidiary) {
	return subsidiary ? ["control_plane", "ui_render"] : [...ALL_MODES];
}
var LABELS = {
	personal: "Personal",
	project: "Project",
	control_plane: "Control plane",
	accountability: "Accountability",
	notebook_lm: "Notebook",
	ui_render: "Render a view"
};
/** In a subsidiary, control_plane administers this container, not the host, so it reads as Administrative. */
var modeLabel = (m, subsidiary = false) => subsidiary && m === "control_plane" ? "Administrative" : LABELS[m];
// src/lib/shell/ModelModePicker.svelte
function ModelModePicker($$renderer, $$props) {
	$$renderer.component(($$renderer) => {
		let { session = null, subsidiary = true } = $$props;
		derived(() => modesFor(subsidiary));
		let allowedModes = [];
		let projects = [];
		let projectId = "";
		let current = "";
		let profiles = [];
		let agents = [];
		let agent = "";
		let reference = "";
		let note = "";
		const profile = derived(() => profiles.find((entry) => entry.reference === reference));
		function selectAgent(s, alias) {
			agent = alias;
			const bound = agents.find((entry) => entry.alias === alias)?.reference ?? "";
			const match = profiles.find((entry) => entry.reference === bound);
			reference = match?.reference ?? "";
			if (match) s.model = match.model;
			note = bound && !match ? `This agent is bound to ${bound}, which names no model.` : "";
		}
		function labelFor(mode) {
			return modeLabel(mode, subsidiary);
		}
		$$renderer.push(`<div class="picker svelte-by3fts"><fieldset class="group svelte-by3fts"><legend class="display svelte-by3fts">Chat mode</legend> `);
		$$renderer.push("<!--[-1-->");
		$$renderer.push(`<!--]--> <!--[-->`);
		const each_array = ensure_array_like(allowedModes);
		for (let $$index = 0, $$length = each_array.length; $$index < $$length; $$index++) {
			let m = each_array[$$index];
			$$renderer.push(`<label${attr_class("mode svelte-by3fts", void 0, { "on": m === current })}><input type="radio" name="mode"${attr("value", m)}${attr("checked", m === current, true)}${attr("disabled", !session || m === "project" && true, true)}/> ${escape_html(labelFor(m))}</label>`);
		}
		$$renderer.push(`<!--]--> `);
		if (projects.length) {
			$$renderer.push(`<!--[0--><label>Project `);
			$$renderer.select({
				value: projectId,
				class: ""
			}, ($$renderer) => {
				$$renderer.option({
					value: "",
					disabled: true
				}, ($$renderer) => {
					$$renderer.push(`Choose a project`);
				});
				$$renderer.push(`<!--[-->`);
				const each_array_1 = ensure_array_like(projects);
				for (let $$index_1 = 0, $$length = each_array_1.length; $$index_1 < $$length; $$index_1++) {
					let project = each_array_1[$$index_1];
					$$renderer.option({ value: project.project_id }, ($$renderer) => {
						$$renderer.push(`${escape_html(project.title)}`);
					});
				}
				$$renderer.push(`<!--]-->`);
			}, "svelte-by3fts");
			$$renderer.push(`</label>`);
		} else $$renderer.push("<!--[-1-->");
		$$renderer.push(`<!--]--> `);
		$$renderer.push("<!--[-1-->");
		$$renderer.push(`<!--]--></fieldset> <fieldset class="group svelte-by3fts"><legend class="display svelte-by3fts">Ordinary chat model</legend> `);
		if (agents.length > 1) {
			$$renderer.push(`<!--[0--><label>Agent `);
			$$renderer.select({
				value: agent,
				disabled: !session,
				onchange: (event) => session && selectAgent(session, event.currentTarget.value),
				class: ""
			}, ($$renderer) => {
				$$renderer.option({
					value: "",
					disabled: true
				}, ($$renderer) => {
					$$renderer.push(`Choose an agent`);
				});
				$$renderer.push(`<!--[-->`);
				const each_array_2 = ensure_array_like(agents);
				for (let $$index_2 = 0, $$length = each_array_2.length; $$index_2 < $$length; $$index_2++) {
					let entry = each_array_2[$$index_2];
					$$renderer.option({ value: entry.alias }, ($$renderer) => {
						$$renderer.push(`${escape_html(entry.alias)}`);
					});
				}
				$$renderer.push(`<!--]-->`);
			}, "svelte-by3fts");
			$$renderer.push(`</label>`);
		} else $$renderer.push("<!--[-1-->");
		$$renderer.push(`<!--]--> <label>Model `);
		$$renderer.select({
			value: reference,
			disabled: !session || !agent || profiles.length === 0,
			class: ""
		}, ($$renderer) => {
			$$renderer.option({
				value: "",
				disabled: true
			}, ($$renderer) => {
				$$renderer.push(`${escape_html("Choose a model")}`);
			});
			$$renderer.push(`<!--[-->`);
			const each_array_3 = ensure_array_like(profiles);
			for (let $$index_3 = 0, $$length = each_array_3.length; $$index_3 < $$length; $$index_3++) {
				let entry = each_array_3[$$index_3];
				$$renderer.option({ value: entry.reference }, ($$renderer) => {
					$$renderer.push(`${escape_html(entry.model)} (${escape_html(entry.reference)})`);
				});
			}
			$$renderer.push(`<!--]-->`);
		}, "svelte-by3fts");
		$$renderer.push(`</label> <button type="button" class="set display svelte-by3fts"${attr("disabled", !session || !agent || !profile(), true)}>Set model</button></fieldset> `);
		if (!session) $$renderer.push(`<!--[0--><p class="note svelte-by3fts">Not connected yet.</p>`);
		else if (note) $$renderer.push(`<!--[1--><p class="note svelte-by3fts" role="status">${escape_html(note)}</p>`);
		else $$renderer.push("<!--[-1-->");
		$$renderer.push(`<!--]--></div>`);
	});
}
// src/lib/shell/skeleton.ts
var builtInSkeleton = {
	skeleton: 1,
	slots: [
		{
			id: "canvas",
			kind: "canvas",
			render: "chatbot"
		},
		{
			id: "picker",
			kind: "drawer",
			edge: "top",
			open: false,
			height: .3,
			holds: "model_mode"
		},
		{
			id: "chat",
			kind: "drawer",
			edge: "bottom",
			open: false,
			height: .4,
			holds: "chat"
		},
		{
			id: "nav",
			kind: "row",
			edge: "bottom",
			below: "chat",
			render: "chatbot"
		}
	]
};
/** Split one chatbot spec across slots: an element keyed by a chatbot-rendered slot id (other
* than the canvas) is that slot's view; everything else stays on the canvas. */
function splitSpec(spec, slotIds) {
	const flat = spec;
	if (!flat?.elements || typeof flat.root !== "string") return {
		canvas: spec,
		slots: {}
	};
	const taken = slotIds.filter((id) => id in flat.elements && id !== flat.root);
	if (!taken.length) return {
		canvas: spec,
		slots: {}
	};
	const slots = Object.fromEntries(taken.map((id) => [id, {
		...flat,
		root: id
	}]));
	const elements = Object.fromEntries(Object.entries(flat.elements).map(([k, el]) => [k, Array.isArray(el.children) ? {
		...el,
		children: el.children.filter((c) => !taken.includes(c))
	} : el]));
	return {
		canvas: {
			...flat,
			elements
		},
		slots
	};
}
// src/lib/shell/ChatCanvas.svelte
function ChatCanvas($$renderer, $$props) {
	$$renderer.component(($$renderer) => {
		let { session = null } = $$props;
		let spec = null;
		let feeds = {};
		let skeleton = builtInSkeleton;
		let navHeight = 0;
		let topHeight = 0;
		const drawer = (holds) => skeleton.slots.find((s) => s.kind === "drawer" && s.holds === holds);
		const picker = derived(() => drawer("model_mode"));
		const chat = derived(() => drawer("chat"));
		const nav = derived(() => skeleton.slots.find((s) => s.kind === "row"));
		const views = derived(() => splitSpec(spec, nav() ? [nav().id] : []));
		const navSpec = derived(() => nav() ? views().slots[nav().id] ?? null : null);
		const components = derived(() => session?.components ?? []);
		let pickerOpen = false;
		let chatSize = "min";
		function pickerView($$renderer) {
			ModelModePicker($$renderer, { session });
		}
		let $$settled = true;
		let $$inner_renderer;
		function $$render_inner($$renderer) {
			$$renderer.push(`<div class="page svelte-r5ndha"${attr_style("", { "--nav-h": `${stringify(navSpec() ? navHeight : 0)}px` })}><div>`);
			TopBar($$renderer, {
				children: picker() ? pickerView : void 0,
				get open() {
					return pickerOpen;
				},
				set open($$value) {
					pickerOpen = $$value;
					$$settled = false;
				}
			});
			$$renderer.push(`<!----></div> <main class="canvas svelte-r5ndha" aria-label="Canvas"><div class="column svelte-r5ndha">`);
			Canvas($$renderer, {
				spec: views().canvas,
				components: components(),
				feeds
			});
			$$renderer.push(`<!----></div></main> `);
			if (chat()) {
				$$renderer.push("<!--[0-->");
				ChatDock($$renderer, {
					title: "Chat",
					bottom: `${stringify(navSpec() ? navHeight : 0)}px`,
					top: `${stringify(topHeight)}px`,
					get size() {
						return chatSize;
					},
					set size($$value) {
						chatSize = $$value;
						$$settled = false;
					},
					children: ($$renderer) => {
						if (session) {
							$$renderer.push("<!--[0-->");
							ChatPanel($$renderer, {
								session,
								onview: (s) => spec = s
							});
						} else $$renderer.push(`<!--[-1--><p class="placeholder svelte-r5ndha">Not connected yet.</p>`);
						$$renderer.push(`<!--]-->`);
					},
					$$slots: { default: true }
				});
			} else $$renderer.push("<!--[-1-->");
			$$renderer.push(`<!--]--> `);
			if (nav() && navSpec()) {
				$$renderer.push(`<!--[0--><nav class="nav-row svelte-r5ndha" aria-label="Navigation">`);
				Canvas($$renderer, {
					spec: navSpec(),
					components: components(),
					label: "Navigation",
					compact: true
				});
				$$renderer.push(`<!----></nav>`);
			} else $$renderer.push("<!--[-1-->");
			$$renderer.push(`<!--]--></div>`);
		}
		do {
			$$settled = true;
			$$inner_renderer = $$renderer.copy();
			$$render_inner($$inner_renderer);
		} while (!$$settled);
		$$renderer.subsume($$inner_renderer);
	});
}
// src/routes/+page.svelte
function _page($$renderer, $$props) {
	$$renderer.component(($$renderer) => {
		ChatCanvas($$renderer, { session: null });
	});
}
export { _page as default };

//# sourceMappingURL=_page.svelte.js.map