import { describe, expect, it } from 'vitest';
import { BURSTS, burstFor } from './bursts';
import type { BackendEvent } from './bursts';

const ALL_EVENTS: BackendEvent[] = [
  'call_written', 'receipt_returned', 'contract_accepted',
  'head_anchored', 'receipt_verified', 'candidate_registered', 'host_refused'
];

describe('BURSTS', () => {
  it('has an entry for every BackendEvent', () => {
    for (const event of ALL_EVENTS) {
      expect(BURSTS).toHaveProperty(event);
    }
  });
  it('every burst has a non-empty word and label', () => {
    for (const [, burst] of Object.entries(BURSTS)) {
      expect(burst.word.length).toBeGreaterThan(0);
      expect(burst.label.length).toBeGreaterThan(0);
    }
  });
  it('every burst color is one of the allowed values', () => {
    const allowed = new Set(['red', 'yellow', 'blue']);
    for (const [, burst] of Object.entries(BURSTS)) {
      expect(allowed.has(burst.color)).toBe(true);
    }
  });
});

describe('burstFor', () => {
  it('returns the same object as BURSTS lookup', () => {
    for (const event of ALL_EVENTS) {
      expect(burstFor(event)).toBe(BURSTS[event]);
    }
  });
});
