import { describe, expect, it } from 'vitest';
import { fallbackLayout, gridColumns } from './layout';

describe('fallbackLayout', () => {
  it('all panels are shown by default', () => {
    expect(fallbackLayout).toEqual({ chat: true, picker: true, nav: true });
  });
});

describe('gridColumns', () => {
  it('all open: fixed nav, canvas 1fr, fixed chat', () => {
    expect(gridColumns({ chat: true, picker: true, nav: true })).toBe('14rem 1fr 26rem');
  });
  it('chat collapsed gives its space to the canvas', () => {
    expect(gridColumns({ chat: false, picker: true, nav: true })).toBe('14rem 1fr 0');
  });
  it('nav collapsed gives its space to the canvas', () => {
    expect(gridColumns({ chat: true, picker: true, nav: false })).toBe('0 1fr 26rem');
  });
  it('both collapsed: canvas takes everything', () => {
    expect(gridColumns({ chat: false, picker: true, nav: false })).toBe('0 1fr 0');
  });
});
