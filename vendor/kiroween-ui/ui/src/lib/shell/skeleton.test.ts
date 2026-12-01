import { describe, expect, it } from 'vitest';
import { builtInSkeleton, pageSurfaces, skeletonFrom, splitSpec, surfacesFrom } from './skeleton';

const shell = { path: '/', name: 'Shell', schema: 'json_render.chatbot', purpose: JSON.stringify(builtInSkeleton) };
const chat = { path: '/chat', name: 'Chat', schema: 'chat_router.chat', purpose: 'vite' };

describe('page skeleton', () => {
  it('reads the Shell surface purpose', () => {
    expect(skeletonFrom([chat, shell])).toEqual(builtInSkeleton);
  });
  it('has no canvas: the chatbot fills the window', () => {
    expect(builtInSkeleton.slots.some((s) => (s as { kind: string }).kind === 'canvas')).toBe(false);
    expect(builtInSkeleton.slots[0]).toMatchObject({ kind: 'chatbot', fills: 'window' });
  });
  it('returns null without a Shell surface, with a bad purpose, or with the old version', () => {
    expect(skeletonFrom([chat])).toBeNull();
    expect(skeletonFrom([{ ...shell, purpose: 'not json' }])).toBeNull();
    expect(skeletonFrom([{ ...shell, purpose: JSON.stringify({ skeleton: 1, slots: [] }) }])).toBeNull();
  });
  it('lists the sealed surfaces and leaves the Shell out of navigation', () => {
    const list = surfacesFrom([shell, chat, { path: '/models', name: 'Models' }, 'junk']);
    expect(list?.map((s) => s.path)).toEqual(['/', '/chat', '/models']);
    expect(pageSurfaces(list ?? []).map((s) => s.path)).toEqual(['/chat', '/models']);
    expect(surfacesFrom([])).toBeNull();
  });
  it('moves the nav element out of the chatbot view', () => {
    const spec = {
      root: 'page',
      elements: {
        page: { type: 'Stack', props: {}, children: ['hello', 'nav'] },
        hello: { type: 'Text', props: { text: 'Hi' } },
        nav: { type: 'ButtonGroup', props: {}, children: [] }
      }
    };
    const { chatbot, slots } = splitSpec(spec as never, ['nav']);
    expect((slots.nav as unknown as { root: string }).root).toBe('nav');
    expect((chatbot as unknown as typeof spec).elements.page.children).toEqual(['hello']);
  });
  it('leaves a spec without slot elements on the chatbot', () => {
    const spec = { root: 'a', elements: { a: { type: 'Text', props: { text: 'x' } } } };
    expect(splitSpec(spec as never, ['nav'])).toEqual({ chatbot: spec, slots: {} });
  });
});
