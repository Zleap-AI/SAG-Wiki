import { describe, it, expect } from 'vitest';
import { normalizeTagClient, referenceFields } from '../../src/lib/reference-features';
describe('b5 字段与规范化', () => {
  it('exposes the full field set and normalizes tags', () => {
    expect(referenceFields).toEqual(expect.arrayContaining(['volume', 'issue', 'pages', 'publisher', 'isbn', 'language', 'extra']));
    expect(normalizeTagClient('  Deep   Learning ')).toBe('deep learning');
    expect(normalizeTagClient('NLP')).toBe('nlp');
  });
});
