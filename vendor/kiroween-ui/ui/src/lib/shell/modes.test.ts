import { describe, expect, it } from 'vitest';
import { modesFor } from './modes';
import { gridColumns } from './layout';

describe('mode picker', () => {
  it('offers only Administrative and UI Render to a subsidiary', () => {
    expect(modesFor(true)).toEqual(['control_plane', 'ui_render']);
    expect(modesFor(false)).toContain('personal');
  });
});

describe('shell layout', () => {
  it('gives a collapsed panel its space to the canvas', () => {
    expect(gridColumns({ chat: false, picker: true, nav: false })).toBe('0 1fr 0');
    expect(gridColumns({ chat: true, picker: true, nav: true })).toBe('14rem 1fr 26rem');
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
