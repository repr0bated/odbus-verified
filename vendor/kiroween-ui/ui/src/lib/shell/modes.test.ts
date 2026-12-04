import { describe, expect, it } from 'vitest';
import { modesFor } from './modes';
import { gridColumns } from './layout';

describe('mode picker', () => {
  it('offers a subsidiary Admin, Accountability, Notebook and UI Render, without Personal', () => {
    expect(modesFor(true)).toEqual(['control_plane', 'accountability', 'notebook_lm', 'ui_render']);
    expect(modesFor(true)).not.toContain('personal');
    expect(modesFor(false)).toContain('personal');
  });
  it('offers Project to no one until projects are implemented', () => {
    expect(modesFor(true)).not.toContain('project');
    expect(modesFor(false)).not.toContain('project');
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
  it('call a subsidiary control plane Admin (guest root)', () => {
    expect(modeLabel('control_plane', true)).toBe('Admin');
  });
});
