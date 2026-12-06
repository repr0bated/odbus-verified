import { describe, expect, it } from 'vitest';
import { bundleHash, bundleText, foldProof, leafHash, nodeHash, valueHash, verifyBundle, verifyReveal, type PublicBundle } from './disclosure';
import type { Hex } from './client';

// Shared test vector. odbus-verified's public_record_tests.rs builds this bundle, byte for byte,
// from { status: 'delivered', client: 'Ada Lovelace', design: { patent: 'pending' } } with
// status none, client private, design unclassified and salts 0x11.., 0x22.., 0x33.. by path;
// web3/test/EtchedRecord.t.sol rebuilds the same tree in Solidity and must get the same root.
const salt = (b: string) => `0x${b.repeat(32)}` as Hex;
const TEXT = '{"fields":[{"class":"redacted","leaf":"0x753684795253aade0c689233d7f9c8c12f4dfd7742d9ad01d13a9837d9b5e2f3","path":"client","proof":["0x8a98dbbab0ea6a198c5c29dd30e26617443b21bb591734b0e99ec93618940bdb","0xf75689bb4abba5003627237483dcf289ecb2f346c5c618ea2af052dc86c8104c"]},{"class":"public","path":"status","proof":["0xc65cce2193afa3c019d581dfa6aebb38ecd06c51ce50b534a2e020388def1c76"],"salt":"0x3333333333333333333333333333333333333333333333333333333333333333","value":"delivered"}],"root":"0x99e2f8cc8681e2b207d3b8862993558ddbbb031bbd4f8cde53ddc5875911591d","version":"subsidiary.record/1","withheld":1}';
const ROOT = '0x99e2f8cc8681e2b207d3b8862993558ddbbb031bbd4f8cde53ddc5875911591d';
const BUNDLE_HASH = '0x0e077debe0e39ed68ea92e6f92df17198712072a0381133db09ea19a97a89634';
// The withheld field and the redacted one, as op-public-record reveal hands them out.
const DESIGN_PROOF = ['0x753684795253aade0c689233d7f9c8c12f4dfd7742d9ad01d13a9837d9b5e2f3', '0xf75689bb4abba5003627237483dcf289ecb2f346c5c618ea2af052dc86c8104c'] as Hex[];
const bundle = (): PublicBundle => JSON.parse(TEXT);

describe('verifyBundle', () => {
  it('passes the shared test vector and hashes its exact text', () => {
    expect(verifyBundle(bundle())).toEqual([]);
    expect(bundle().root).toBe(ROOT);
    expect(bundleText(bundle())).toBe(TEXT);
    expect(bundleHash(bundle())).toBe(BUNDLE_HASH);
  });

  it('shows the public field, redacts the private one and only counts the withheld one', () => {
    expect(bundle().fields.map((f) => [f.path, f.class])).toEqual([
      ['client', 'redacted'],
      ['status', 'public']
    ]);
    expect(bundle().withheld).toBe(1);
    expect(TEXT).not.toContain('Ada Lovelace');
    expect(TEXT).not.toContain('pending');
  });

  it('catches a changed public value', () => {
    const b = bundle();
    const f = b.fields[1];
    if (f.class === 'public') f.value = 'cancelled';
    expect(verifyBundle(b)).toEqual(['field status does not prove into the root']);
  });

  it('catches a swapped redacted leaf and a different root', () => {
    const b = bundle();
    const f = b.fields[0];
    if (f.class === 'redacted') f.leaf = salt('44');
    expect(verifyBundle(b)).toEqual(['field client does not prove into the root']);
    expect(verifyBundle({ ...bundle(), root: salt('55') })).toEqual([
      'field client does not prove into the root',
      'field status does not prove into the root'
    ]);
  });

  it('refuses an unknown version and a bad count', () => {
    expect(verifyBundle({ ...bundle(), version: 'x' as never })).toEqual(['unknown bundle version x']);
    expect(verifyBundle({ ...bundle(), withheld: -1 })).toEqual(['withheld is not a count']);
  });
});

describe('verifyReveal', () => {
  it('proves a withheld field someone was shown, off the public chain', () => {
    const r = { path: 'design', value: { patent: 'pending' }, salt: salt('22'), proof: DESIGN_PROOF };
    expect(verifyReveal(ROOT, r)).toBe(true);
    expect(verifyReveal(ROOT, { ...r, value: { patent: 'granted' } })).toBe(false);
    expect(verifyReveal(ROOT, { ...r, salt: salt('23') })).toBe(false);
  });
});

describe('hashes', () => {
  it('sorts node children and separates leaves from nodes', () => {
    const a = salt('01');
    const b = salt('02');
    expect(nodeHash(a, b)).toBe(nodeHash(b, a));
    expect(leafHash('x', a, b)).not.toBe(nodeHash(a, b));
    expect(foldProof(a, [])).toBe(a);
  });

  it('hashes values as canonical JSON', () => {
    expect(valueHash({ b: 1, a: [2] })).toBe(valueHash({ a: [2], b: 1 }));
  });
});
