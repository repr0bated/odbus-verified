import { describe, expect, it } from 'vitest';
import type { Hex } from './client';
import { checkLink, ledgerPointId, type ChainEvent, type Link, type PublicRef } from './link';

// The link odbus-verified's `op-public-record link` writes for the shared record vector
// (public_link_tests.rs checks it byte for byte).
const TEXT = '{"bubble":{"closesAt":1795860300,"opensAt":1795859995},"entryHash":"0xf7c0fb89e1ae43539f5a16ceb090a040d647c79b310896878acbdf4c4c867890","hashchain":{"eventHash":"cccccccccccccccccccccccccccccccccccccccccccccccccccccccccccccccc","eventId":1024,"time":1795860042},"public":{"blockHash":"0xbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb","blockNumber":7,"blockTime":1795860000,"chainId":31337,"contract":"0x5fbdb2315678afecb367f032d93f642f64180aa3","recordId":1,"root":"0x99e2f8cc8681e2b207d3b8862993558ddbbb031bbd4f8cde53ddc5875911591d","txHash":"0xaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa"},"vector":{"ledgerPointId":"99dfeafe-d6fa-5d7d-b60d-570f1f7eb43f"},"version":"subsidiary.link/1"}';
const salt = (b: string) => `0x${b.repeat(32)}` as Hex;
const link = (): Link => JSON.parse(TEXT);
const pub = (): PublicRef => link().public;
const event: ChainEvent = { event_id: 1024, event_hash: 'c'.repeat(64), timestamp: '2026-11-28T10:00:42.123Z' };
// 2026-11-28T10:00:00Z
const T = 1_795_860_000;

describe('ledgerPointId', () => {
  it("matches op-state-store's ledger_point_id (UUIDv5, Python uuid.uuid5 as reference)", async () => {
    // python3 -c "import uuid;print(uuid.uuid5(uuid.UUID('3c0b91e4-5a27-4d6f-8b12-e6f409d3a751'),'ledger:abc'))"
    expect(await ledgerPointId('abc')).toBe('0415f5fc-1672-5a0d-b073-3c7e8e46a6a8');
    expect(await ledgerPointId('c'.repeat(64))).toBe(link().vector.ledgerPointId);
  });
});

describe('checkLink', () => {
  it('passes the link against both sides as they are', async () => {
    expect(link().bubble).toEqual({ opensAt: T - 5, closesAt: T + 300 });
    expect(await checkLink(link(), { pub: pub(), event })).toEqual([]);
  });

  it('catches each side changing after the link was made', async () => {
    expect(await checkLink(link(), { pub: { ...pub(), blockHash: salt('ee') } })).toEqual(['public chain says something else']);
    expect(await checkLink(link(), { event: { ...event, event_hash: 'd'.repeat(64) } })).toEqual(['hash-chain event id or hash differs']);
    expect(await checkLink(link(), { event: { ...event, timestamp: '2026-11-28T10:00:43Z' } })).toEqual(['hash-chain event time differs']);
    expect(await checkLink({ ...link(), vector: { ledgerPointId: '00000000-0000-5000-8000-000000000000' } })).toEqual([
      'vector id is not the ledger point id of the event hash'
    ]);
  });

  it('refuses a link whose event is outside its bubble', async () => {
    const l = link();
    l.hashchain.time = T + 301;
    expect(await checkLink(l)).toEqual(['hash-chain event time is outside the bubble']);
  });
});
