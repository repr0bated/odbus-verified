import { describe, expect, it } from 'vitest';
import { comicCatalogComponents, withComicComponents } from './comic-components';
import type { SealedComponent } from './sealed-catalog';

describe('comicCatalogComponents', () => {
  it('exports exactly three components', () => {
    expect(comicCatalogComponents).toHaveLength(3);
  });
  it('component names are Burst, SpeechBalloon and ReceiptCard', () => {
    const names = comicCatalogComponents.map((c) => c.name);
    expect(names).toContain('Burst');
    expect(names).toContain('SpeechBalloon');
    expect(names).toContain('ReceiptCard');
  });
  it('Burst props_schema includes event enum values', () => {
    const burst = comicCatalogComponents.find((c) => c.name === 'Burst')!;
    const schema = burst.props_schema as { type: string; properties: { event: { type: string; enum: string[] } } };
    expect(schema.properties.event.enum.length).toBeGreaterThan(0);
  });
});

describe('withComicComponents', () => {
  it('appends comic components to an empty list', () => {
    const result = withComicComponents([]);
    expect(result).toHaveLength(3);
  });
  it('does not duplicate a name already present', () => {
    const existing: SealedComponent[] = [{
      name: 'Burst', category: 'feedback', description: 'custom',
      slots: [], props_schema: { type: 'object', properties: {}, required: [] }
    }];
    const result = withComicComponents(existing);
    const bursts = result.filter((c) => c.name === 'Burst');
    expect(bursts).toHaveLength(1);
    // the custom one wins (stays at index 0)
    expect(bursts[0].description).toBe('custom');
  });
  it('preserves sealed entries that have no comic counterpart', () => {
    const existing: SealedComponent[] = [{
      name: 'FooBar', category: 'custom', description: 'x',
      slots: [], props_schema: { type: 'object', properties: {}, required: [] }
    }];
    const result = withComicComponents(existing);
    expect(result.find((c) => c.name === 'FooBar')).toBeDefined();
    expect(result).toHaveLength(4);
  });
});
