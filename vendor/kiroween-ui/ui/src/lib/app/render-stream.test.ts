import { describe, expect, it } from 'vitest';
import { shownParts, stateFrame, turnStatus } from './render-stream';

describe('render stream', () => {
  it('shows streamed parts until a replace arrives', () => {
    const streamed = [{ type: 'text', text: 'hi' }, { type: 'data-spec', data: { type: 'patch', patch: { op: 'add', path: '/root', value: 'a' } } }];
    expect(shownParts(streamed)).toEqual(streamed);
  });
  it('a replace stands for the whole rendered turn', () => {
    const parts = [
      { type: 'text', text: 'streamed' },
      { type: 'data-spec', data: { type: 'patch', patch: { op: 'add', path: '/root', value: 'a' } } },
      { type: 'data-replace', data: { text: 'JEV rejected this answer (content_refused).', patches: [] } }
    ];
    expect(shownParts(parts)).toEqual([{ type: 'text', text: 'JEV rejected this answer (content_refused).' }]);
  });
  it('maps a state chunk to a feed frame', () => {
    const f = stateFrame({ plugin_id: 'p', object_path: '/x', change_type: 1, value: { a: 1 }, schema_hash: 'h', catalog_hash: 'c', state_generation: '7' });
    expect(f?.state_generation).toBe(7n);
    expect(f?.value).toEqual({ a: 1 });
    expect(stateFrame({})).toBeNull();
  });
  it('reads turn status', () => {
    expect(turnStatus({ status: 'judging' })).toBe('judging');
    expect(turnStatus({ status: 'nope' })).toBeNull();
  });
});
