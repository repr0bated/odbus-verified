import type { Hex } from './client';
import { keccak256 } from './keccak';
import { canonicalJson } from './terms';

/**
 * The public check of a public record. A record starts on the public chain
 * (web3/src/EtchedRecord.sol) as one root over all of its fields, with a bundle that shows only
 * what may be shown. Building a record, and everything that touches the private side (the full
 * record with every salt, which 3tched's hash chain keeps), is in Rust in odbus-verified:
 * crates/op-state-store/src/public_record.rs, with the `op-public-record` command. This module
 * only checks what anyone can see: that a published bundle proves into its root, and that a
 * field someone was shown proves into it too.
 *
 * What shows comes from 3tched's field classification (`protection_floor` per field):
 *   none    -> public    value and salt in the bundle, anyone can check it against the root
 *   private -> redacted  only the field's name and salted leaf hash in the bundle
 *   secret  -> withheld  nowhere in the bundle; only inside the root (counted, not named)
 *
 * Encoding, identical to EtchedRecord.sol and public_record.rs:
 *   leaf = keccak256(0x00 || keccak256(path) || salt || keccak256(canonicalJson(value)))
 *   node = keccak256(0x01 || min(a, b) || max(a, b))
 */

export type FieldClass = 'public' | 'redacted' | 'withheld';

export const BUNDLE_VERSION = 'subsidiary.record/1';

export type BundleField =
  | { path: string; class: 'public'; value: unknown; salt: Hex; proof: Hex[] }
  | { path: string; class: 'redacted'; leaf: Hex; proof: Hex[] };

/** The public side, published as canonical JSON with EtchedRecord.publish. */
export interface PublicBundle {
  version: typeof BUNDLE_VERSION;
  root: Hex;
  fields: BundleField[];
  /** How many fields are inside the root but not shown at all. */
  withheld: number;
}

/** One field shown to someone off the public chain, with its proof (`op-public-record reveal`). */
export interface Reveal {
  path: string;
  value: unknown;
  salt: Hex;
  proof: Hex[];
}

const HEX32 = /^0x[0-9a-f]{64}$/;

export function hexToBytes(hex: string): Uint8Array {
  if (!/^0x([0-9a-fA-F]{2})*$/.test(hex)) throw new Error(`not hex bytes: ${hex}`);
  const out = new Uint8Array((hex.length - 2) / 2);
  for (let i = 0; i < out.length; i++) out[i] = parseInt(hex.slice(2 + 2 * i, 4 + 2 * i), 16);
  return out;
}

export function bytesToHex(bytes: Uint8Array): Hex {
  let s = '0x';
  for (const b of bytes) s += b.toString(16).padStart(2, '0');
  return s as Hex;
}

function concat(...parts: Uint8Array[]): Uint8Array {
  const out = new Uint8Array(parts.reduce((n, p) => n + p.length, 0));
  let off = 0;
  for (const p of parts) {
    out.set(p, off);
    off += p.length;
  }
  return out;
}

function bytes32(hex: string, what: string): Uint8Array {
  if (!HEX32.test(hex)) throw new Error(`${what} must be 32 bytes of lowercase hex`);
  return hexToBytes(hex);
}

/** keccak256 of the value's canonical JSON. */
export function valueHash(value: unknown): Hex {
  return keccak256(canonicalJson(value));
}

/** The leaf for one field, as EtchedRecord.leafHash computes it. */
export function leafHash(path: string, salt: Hex, vHash: Hex): Hex {
  return keccak256(concat(new Uint8Array([0x00]), hexToBytes(keccak256(path)), bytes32(salt, 'salt'), bytes32(vHash, 'value hash')));
}

/** The inner node over two children, in sorted order, as EtchedRecord.nodeHash computes it. */
export function nodeHash(a: Hex, b: Hex): Hex {
  const [lo, hi] = a < b ? [a, b] : [b, a];
  return keccak256(concat(new Uint8Array([0x01]), bytes32(lo, 'node'), bytes32(hi, 'node')));
}

/** Fold a proof from a leaf up to a root, as EtchedRecord.verifyLeaf does. */
export function foldProof(leaf: Hex, proof: Hex[]): Hex {
  return proof.reduce<Hex>((h, sibling) => nodeHash(h, sibling), leaf);
}

/** The exact text that is published and whose keccak256 EtchedRecord keeps as bundleHash. */
export function bundleText(bundle: PublicBundle): string {
  return canonicalJson(bundle);
}

export function bundleHash(bundle: PublicBundle): Hex {
  return keccak256(bundleText(bundle));
}

/** Check a public bundle on its own: every shown or redacted field proves into its root. */
export function verifyBundle(bundle: PublicBundle): string[] {
  const problems: string[] = [];
  if (bundle?.version !== BUNDLE_VERSION) return [`unknown bundle version ${String(bundle?.version)}`];
  if (!HEX32.test(bundle.root)) problems.push('root is not 32 bytes of lowercase hex');
  if (!Number.isSafeInteger(bundle.withheld) || bundle.withheld < 0) problems.push('withheld is not a count');
  const seen = new Set<string>();
  for (const f of bundle.fields ?? []) {
    if (seen.has(f.path)) problems.push(`field ${f.path} appears twice`);
    seen.add(f.path);
    try {
      const leaf = f.class === 'public' ? leafHash(f.path, f.salt, valueHash(f.value)) : f.class === 'redacted' ? f.leaf : null;
      if (leaf === null) problems.push(`field ${f.path} has unknown class`);
      else if (foldProof(leaf, f.proof) !== bundle.root) problems.push(`field ${f.path} does not prove into the root`);
    } catch (e) {
      problems.push(`field ${f.path}: ${(e as Error).message}`);
    }
  }
  return problems;
}

/** Check a revealed field against a public root. */
export function verifyReveal(root: Hex, reveal: Reveal): boolean {
  return foldProof(leafHash(reveal.path, reveal.salt, valueHash(reveal.value)), reveal.proof) === root;
}
