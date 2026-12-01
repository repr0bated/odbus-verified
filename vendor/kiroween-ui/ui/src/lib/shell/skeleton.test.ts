import { describe, expect, it } from 'vitest';
import { atPointer, builtInSkeleton, pageSurfaces, pickerFrom, propertyRef, servedByDoor, skeletonFrom, splitSpec, surfacesFrom } from './skeleton';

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

describe('picker and door-served surfaces', () => {
  const picker = {
    picker: 1,
    text: 'set the chat mode and the model the backend uses',
    properties: [
      { name: 'mode', read: 'project.get_context#/mode', allowed: 'project.get_context#/allowed_modes', set: 'project.select_context' },
      { name: 'provider', read: 'chat_router.GetState#/state/selected_provider', set: 'chat_router.SetSelection' }
    ]
  };
  const models = { path: '/models', name: 'Models', schema: 'chat_router.providers', purpose: JSON.stringify(picker) };
  const compliance = {
    path: '/compliance', name: 'Compliance', schema: 'oscal_subid_registry',
    purpose: JSON.stringify({ app: 1, api: '/compliance/api', served_by: 'door' })
  };
  it('reads the picker from the Models surface purpose', () => {
    expect(pickerFrom([chat, models, shell])).toEqual(picker);
  });
  it('returns null for a plain-text Models purpose or another version', () => {
    expect(pickerFrom([{ ...models, purpose: 'set the chat mode' }])).toBeNull();
    expect(pickerFrom([{ ...models, purpose: JSON.stringify({ ...picker, picker: 2 }) }])).toBeNull();
  });
  it('splits property references and follows JSON pointers', () => {
    expect(propertyRef('chat_router.GetState#/state/selected_provider')).toEqual({ plugin: 'chat_router', method: 'GetState', pointer: '/state/selected_provider' });
    expect(propertyRef('project.select_context')).toEqual({ plugin: 'project', method: 'select_context', pointer: '' });
    expect(propertyRef('not a ref')).toBeNull();
    expect(atPointer({ state: { selected_provider: 'p' } }, '/state/selected_provider')).toBe('p');
  });
  it('marks only door-served apps for a full page load', () => {
    expect(servedByDoor(compliance)).toBe(true);
    expect(servedByDoor(models)).toBe(false);
    expect(servedByDoor(chat)).toBe(false);
  });
});
