import { describe, expect, it } from 'vitest';
import { isFeedPath } from './feed-path';

describe('isFeedPath', () => {
  it('accepts the plugins root and children', () => {
    expect(isFeedPath('/plugins')).toBe(true);
    expect(isFeedPath('/plugins/foo')).toBe(true);
    expect(isFeedPath('/plugins/foo/bar')).toBe(true);
  });
  it('rejects other paths, prefixes and empty', () => {
    expect(isFeedPath('/plugin')).toBe(false); // not a prefix match
    expect(isFeedPath('/plugins2')).toBe(false); // startsWith would catch it
    expect(isFeedPath('/canvas')).toBe(false);
    expect(isFeedPath('')).toBe(false);
  });
  it('rejects undefined', () => {
    expect(isFeedPath(undefined)).toBe(false);
  });
});
