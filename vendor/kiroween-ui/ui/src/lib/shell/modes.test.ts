import { describe, expect, it } from 'vitest';
import { modesFor } from './modes';

describe('mode picker', () => {
  it('offers only Administrative and UI Render to a subsidiary', () => {
    expect(modesFor(true)).toEqual(['control_plane', 'ui_render']);
    expect(modesFor(false)).toContain('personal');
  });
});

import { modeLabel } from './modes';
describe('mode labels', () => {
  it('are human readable', () => {
    expect(modeLabel('control_plane')).toBe('Control plane');
  });
  it('call a subsidiary control plane Administrative', () => {
    expect(modeLabel('control_plane', true)).toBe('Administrative');
  });
});
