// Generates an SDK package's surface from its own TypeScript declarations:
// every export with its declaration text, and, for each function whose
// arguments and result can cross a JSON call, the JSON Schemas of both. The
// binary prints this document for \`--surface\`; \`opblob seal-shm\` seals it and
// turns each command into a plugin method.
//
// Run from the binary's package directory, at build time only:
//   node ../sdk-surface/generate.mjs <package> > surface.json
import { createHash } from "node:crypto";
import { mkdtempSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import { join } from "node:path";
import ts from "typescript";
import * as TJS from "typescript-json-schema";

const FORMAT = "opdbus.sdk-surface.v1";
// A value that cannot cross a JSON call: a function, a cancellation handle or a stream.
const LIVE_TYPES = new Set(["AbortSignal", "ReadableStream", "AsyncIterable", "AsyncIterableIterator", "AsyncGenerator"]);
// Option keys that are runtime handles, not data.
const SKIPPED_KEYS = ["abortSignal", "_internal"];
const COMMAND_NAME = /^[A-Za-z][A-Za-z0-9_]*$/;
const OPTIONS = {
  strict: true,
  module: ts.ModuleKind.NodeNext,
  moduleResolution: ts.ModuleResolutionKind.NodeNext,
  target: ts.ScriptTarget.ES2022,
  skipLibCheck: true,
  noEmit: true,
};

function fail(message) {
  process.stderr.write(`${message}\n`);
  process.exit(1);
}

const name = process.argv[2];
if (!name) fail("usage: generate.mjs <package>");
const root = process.cwd();
const { version } = JSON.parse(readFileSync(join(root, "node_modules", name, "package.json"), "utf8"));
// Inside the package directory, so the SDK resolves from its node_modules.
const work = mkdtempSync(join(root, ".surface-"));
try {
  const exportsFile = join(work, "exports.ts");
  writeFileSync(exportsFile, `export * from ${JSON.stringify(name)};\n`);
  const program = ts.createProgram([exportsFile], OPTIONS);
  const checker = program.getTypeChecker();
  const moduleSymbol = checker.getSymbolAtLocation(program.getSourceFile(exportsFile));
  if (!moduleSymbol) fail(`${name} has no module declarations`);

  // Members still generic over the function's type parameters (for example
  // `ToolsContextSettings<TOOLS>`) do not decide an intersection's shape.
  const GENERIC = ts.TypeFlags.Conditional | ts.TypeFlags.TypeParameter | ts.TypeFlags.IndexedAccess | ts.TypeFlags.Substitution;
  const isRecord = (type) => {
    const value = checker.getNonNullableType(type);
    if (value.isUnion()) return value.types.every(isRecord);
    if (value.isIntersection()) {
      const concrete = value.types.filter((member) => (member.flags & GENERIC) === 0);
      return concrete.length > 0 && concrete.every(isRecord);
    }
    return (value.flags & ts.TypeFlags.Object) !== 0 && !checker.isArrayType(value) && !checker.isTupleType(value)
      && value.getCallSignatures().length === 0;
  };
  // Standard-library types (URL, Uint8Array, Date, Buffer) are data at a JSON
  // boundary even though they have methods.
  const LIBRARY = /[\\/]typescript[\\/]lib[\\/]lib\.|[\\/]@types[\\/]node[\\/]/;
  const isLibrary = (type) => (type.getSymbol()?.declarations ?? [])
    .some((declaration) => LIBRARY.test(declaration.getSourceFile().fileName));
  // Whether a value of this type carries a function anywhere: a callback, a
  // tool's `execute`, a live model object's `doGenerate`. A result reached
  // through a cycle is not cached as false, because the cycle may still bear one.
  const bearing = new Map();
  const active = new Set();
  let cycled = false;
  const bearsFunction = (type) => {
    const value = checker.getNonNullableType(type);
    const known = bearing.get(value);
    if (known !== undefined) return known;
    if (active.has(value) || active.size > 64) {
      cycled = true;
      return false;
    }
    active.add(value);
    const outer = cycled;
    cycled = false;
    let result;
    if (value.isUnion() || value.isIntersection()) {
      result = value.types.some(bearsFunction);
    } else if (value.getCallSignatures().length > 0 || LIVE_TYPES.has(value.getSymbol()?.getName() ?? "")) {
      result = true;
    } else if (value.flags & GENERIC) {
      // A type parameter (`TOOLS`, `OUTPUT`) bears what its constraint bears.
      const constraint = checker.getBaseConstraintOfType(value);
      result = Boolean(constraint && constraint !== value && bearsFunction(constraint));
    } else if ((value.flags & ts.TypeFlags.Object) === 0) {
      result = false;
    } else if (checker.isArrayType(value) || checker.isTupleType(value)) {
      result = checker.getTypeArguments(value).some(bearsFunction);
    } else if (isLibrary(value) && !value.aliasTypeArguments?.length
      && (value.objectFlags & ts.ObjectFlags.Mapped) === 0) {
      // A standard-library value type (URL, Uint8Array, Date, Buffer) is data;
      // a library container (`Record`, `Partial`) bears what it holds.
      result = false;
    } else {
      result = checker.getPropertiesOfType(value).some((property) => bearsFunction(checker.getTypeOfSymbol(property)))
        || checker.getIndexInfosOfType(value).some((info) => bearsFunction(info.type));
    }
    active.delete(value);
    if (result || !cycled) bearing.set(value, result);
    cycled = outer || (cycled && !result);
    return result;
  };
  // How one option or parameter crosses a JSON call: dropped when every
  // branch carries a function, narrowed to a string when the rest is a string
  // (a model given by its id, including the open `string & {}` form),
  // otherwise kept.
  const isString = (type) => (type.flags & ts.TypeFlags.StringLike) !== 0
    || (type.isIntersection() && type.types.some(isString));
  const decide = (type) => {
    const value = checker.getNonNullableType(type);
    const members = value.isUnion() ? value.types : [value];
    const data = members.filter((member) => !bearsFunction(member));
    if (data.length === members.length) return "keep";
    if (data.length === 0) return "drop";
    return data.every(isString) ? "string" : "keep";
  };
  // An options type's parts: union branches and intersection members, with a
  // generic part (a deferred conditional on `OUTPUT`) read through its constraint.
  const parts = (type, seen = new Set()) => {
    const value = checker.getNonNullableType(type);
    if (seen.has(value)) return [];
    seen.add(value);
    if (value.isUnion() || value.isIntersection()) return value.types.flatMap((member) => parts(member, seen));
    if (value.flags & GENERIC) {
      const constraint = checker.getBaseConstraintOfType(value);
      return constraint && constraint !== value ? parts(constraint, seen) : [];
    }
    return [value];
  };
  // The decisions for an options object. A required option with no JSON form
  // makes the function uncallable.
  const optionDecisions = (type) => {
    const decisions = new Map();
    for (const member of parts(type)) {
      for (const property of checker.getPropertiesOfType(member)) {
        const option = property.getName();
        if (SKIPPED_KEYS.includes(option)) continue;
        const decision = decide(checker.getTypeOfSymbol(property));
        if (decision === "keep") continue;
        if (decision === "drop" && (property.flags & ts.SymbolFlags.Optional) === 0) return { required: option };
        if (decisions.get(option) !== "drop") decisions.set(option, decision);
      }
    }
    return { decisions };
  };
  const kindOf = (symbol, type) => {
    const flags = symbol.flags;
    if (flags & ts.SymbolFlags.Function) return "function";
    if (flags & ts.SymbolFlags.Class) return "class";
    if (flags & ts.SymbolFlags.Interface) return "interface";
    if (flags & ts.SymbolFlags.TypeAlias) return "type";
    if (flags & ts.SymbolFlags.Enum) return "enum";
    if (flags & ts.SymbolFlags.Variable) return type?.getCallSignatures().length ? "function" : "variable";
    if (flags & (ts.SymbolFlags.Namespace | ts.SymbolFlags.Module)) return "namespace";
    return "other";
  };

  const exports = [];
  const candidates = [];
  const symbols = checker.getExportsOfModule(moduleSymbol).sort((a, b) => a.getName().localeCompare(b.getName()));
  for (const symbol of symbols) {
    const target = symbol.flags & ts.SymbolFlags.Alias ? checker.getAliasedSymbol(symbol) : symbol;
    const declarations = target.declarations ?? [];
    const valueType = declarations.length && target.flags & ts.SymbolFlags.Value
      ? checker.getTypeOfSymbolAtLocation(target, declarations[0])
      : undefined;
    const kind = kindOf(target, valueType);
    const entry = {
      name: symbol.getName(),
      kind,
      declaration: declarations.map((declaration) => declaration.getText()).join("\n"),
      command: false,
    };
    exports.push(entry);
    if (kind !== "function" || !valueType) continue;
    const signatures = valueType.getCallSignatures();
    // `Parameters<typeof f>` reads the last overload, so the call form does too.
    const signature = signatures[signatures.length - 1];
    const parameters = signature.getParameters().map((parameter) => {
      const declaration = parameter.valueDeclaration;
      return {
        name: parameter.getName(),
        type: checker.getTypeOfSymbolAtLocation(parameter, declaration),
        optional: declaration ? checker.isOptionalParameter(declaration) : false,
        rest: declaration ? ts.isParameter(declaration) && Boolean(declaration.dotDotDotToken) : false,
      };
    });
    if (!COMMAND_NAME.test(entry.name)) {
      entry.reason = "name is not a command word";
    } else if (parameters.some((parameter) => parameter.rest)) {
      entry.reason = "rest parameters";
    } else if (parameters.length === 1 && isRecord(parameters[0].type)) {
      const { required, decisions } = optionDecisions(parameters[0].type);
      if (required) entry.reason = `required ${required} has no JSON form`;
      else candidates.push({ entry, call: "object", params: [parameters[0].name], decisions });
    } else {
      const decisions = new Map(parameters
        .map((parameter) => [parameter.name, decide(parameter.type)])
        .filter(([, decision]) => decision !== "keep"));
      const live = parameters.find((parameter) => !parameter.optional && decisions.get(parameter.name) === "drop");
      if (live) entry.reason = `required ${live.name} has no JSON form`;
      else candidates.push({ entry, call: "positional", params: parameters.map((parameter) => [parameter.name, parameter.optional]), decisions });
    }
  }

  // The SDK's own types, with the members that cannot cross a JSON call removed.
  const live = "((...args: any) => any) | AbortSignal | ReadableStream<any> | AsyncIterable<any>";
  const lines = [
    `import type * as sdk from ${JSON.stringify(name)};`,
    `type Live = ${live};`,
    `type JsonIn<T> = T extends unknown ? { [K in keyof T as K extends ${SKIPPED_KEYS.map((key) => JSON.stringify(key)).join(" | ")} ? never : NonNullable<T[K]> extends Live ? never : K]: T[K] } : never;`,
    "type JsonOut<T> = T extends object ? { [K in keyof T as NonNullable<T[K]> extends Live ? never : K]: Awaited<T[K]> } : T;",
    "type JsonArg<T> = T extends Live ? never : T extends readonly unknown[] ? T : T extends object ? JsonIn<T> : T;",
  ];
  for (const { entry, call, params } of candidates) {
    const fn = `typeof sdk.${entry.name}`;
    lines.push(call === "object"
      ? `export type In__${entry.name} = JsonArg<NonNullable<Parameters<${fn}>[0]>>;`
      : `export type In__${entry.name} = { ${params.map(([param, optional], index) => `${JSON.stringify(param)}${optional ? "?" : ""}: JsonArg<Parameters<${fn}>[${index}]>`).join("; ")} };`);
    lines.push(`export type Out__${entry.name} = JsonOut<Awaited<ReturnType<${fn}>>>;`);
  }
  const typesFile = join(work, "commands.ts");
  writeFileSync(typesFile, lines.join("\n") + "\n");
  const generator = TJS.buildGenerator(
    TJS.getProgramFromFiles([typesFile], { strict: true, module: "nodenext", moduleResolution: "nodenext", target: "es2022", skipLibCheck: true }, root),
    { required: true, noExtraProps: true, ignoreErrors: true, ref: true, aliasRef: false, topRef: false, titles: false, defaultProps: false, strictNullChecks: true },
  );
  if (!generator) fail("typescript-json-schema could not build a generator");

  const commands = {};
  for (const { entry, call, params, decisions } of candidates) {
    try {
      const input = applyDecisions(stabilize(generator.getSchemaForSymbol(`In__${entry.name}`)), decisions);
      const output = stabilize(generator.getSchemaForSymbol(`Out__${entry.name}`));
      commands[entry.name] = { call, params: params.map((param) => (Array.isArray(param) ? param[0] : param)), input, output };
      entry.command = true;
    } catch (error) {
      entry.reason = `schema: ${error instanceof Error ? error.message.split("\n")[0] : String(error)}`;
    }
  }
  const surface = { format: FORMAT, package: { name, version }, exports, commands };
  const text = JSON.stringify(surface);
  process.stderr.write(`${name}@${version}: ${exports.length} exports, ${Object.keys(commands).length} commands, ${text.length} bytes\n`);
  process.stdout.write(`${text}\n`);
} finally {
  rmSync(work, { recursive: true, force: true });
}

// typescript-json-schema names definitions after their declaring file, which
// includes the build directory. Rename them after the package module instead,
// with only [A-Za-z0-9_.-], and move them to \`$defs\`, so every build of one
// package version seals the same schema.
function stabilize(schema) {
  const definitions = schema.definitions ?? {};
  const names = new Map();
  const used = new Set();
  for (const key of Object.keys(definitions).sort()) {
    const full = key
      .replace(/import\("([^"]+)"[^)]*\)\./g, (_, path) => `${moduleName(path)}.`)
      .replace(/[^A-Za-z0-9_.-]/g, "_");
    // Anonymous types are named after their whole structure; keep a readable
    // prefix and a digest of the rest.
    const base = full.length > 96 ? `${full.slice(0, 64)}_${createHash("sha256").update(full).digest("hex").slice(0, 16)}` : full;
    let stable = base;
    for (let n = 2; used.has(stable); n += 1) stable = `${base}_${n}`;
    used.add(stable);
    names.set(key, stable);
  }
  const walk = (node) => {
    if (Array.isArray(node)) return node.map(walk);
    if (!node || typeof node !== "object") return node;
    const out = {};
    for (const [key, value] of Object.entries(node)) {
      if (key === "$ref" && typeof value === "string" && value.startsWith("#/definitions/")) {
        const target = names.get(decodeURIComponent(value.slice("#/definitions/".length)));
        if (!target) throw new Error(`unresolved reference ${value}`);
        out.$ref = `#/$defs/${target}`;
      } else {
        out[key] = walk(value);
      }
    }
    return out;
  };
  const { $schema: _schema, definitions: _definitions, ...body } = schema;
  const result = walk(body);
  if (names.size) {
    result.$defs = Object.fromEntries([...names].sort(([, a], [, b]) => a.localeCompare(b)).map(([key, stable]) => [stable, walk(definitions[key])]));
  }
  return result;
}

function moduleName(path) {
  const index = path.lastIndexOf("node_modules/");
  const local = index === -1 ? "surface" : path.slice(index + "node_modules/".length);
  return local.replace(/\.d\.[cm]?ts$|\.[cm]?ts$/, "").replaceAll("/", ".");
}
// Apply the option decisions to a command's input schema: its top-level
// object, through union branches and local references. Dropped options leave
// the schema and its required list; a model given by id becomes a string.
function applyDecisions(schema, decisions) {
  if (!decisions.size) return schema;
  const seen = new Set();
  const visit = (node) => {
    if (!node || typeof node !== "object" || seen.has(node)) return;
    seen.add(node);
    if (typeof node.$ref === "string" && node.$ref.startsWith("#/$defs/")) {
      visit(schema.$defs?.[node.$ref.slice("#/$defs/".length)]);
    }
    for (const branch of [...(node.anyOf ?? []), ...(node.oneOf ?? []), ...(node.allOf ?? [])]) visit(branch);
    if (!node.properties) return;
    for (const [option, decision] of decisions) {
      if (!Object.hasOwn(node.properties, option)) continue;
      if (decision === "drop") {
        delete node.properties[option];
        if (Array.isArray(node.required)) node.required = node.required.filter((required) => required !== option);
      } else {
        const { description } = node.properties[option];
        node.properties[option] = description ? { type: "string", description } : { type: "string" };
      }
    }
  };
  visit(schema);
  return pruneDefs(schema);
}

// Keep only the definitions the schema still references.
function pruneDefs(schema) {
  if (!schema.$defs) return schema;
  const reachable = new Set();
  const visit = (node) => {
    if (Array.isArray(node)) return node.forEach(visit);
    if (!node || typeof node !== "object") return;
    for (const [key, value] of Object.entries(node)) {
      if (key === "$ref" && typeof value === "string" && value.startsWith("#/$defs/")) {
        const target = value.slice("#/$defs/".length);
        if (!reachable.has(target)) {
          reachable.add(target);
          visit(schema.$defs[target]);
        }
      } else if (key !== "$defs") {
        visit(value);
      }
    }
  };
  visit(schema);
  schema.$defs = Object.fromEntries(Object.entries(schema.$defs).filter(([definition]) => reachable.has(definition)));
  if (Object.keys(schema.$defs).length === 0) delete schema.$defs;
  return schema;
}
