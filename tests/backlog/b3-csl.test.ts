import { describe, it, expect } from 'vitest';
import { cslRequest, cslStyles } from '../../src/lib/reference-features';
describe('b3 CSL 渲染', () => {
  it('exposes author-date and numeric styles and builds request payloads', () => {
    expect(cslStyles.map(s => s.id)).toEqual(['apa', 'numeric']);
    expect(cslRequest(['a', 'b'], 'numeric')).toEqual({ action: 'render_csl', ids: ['a', 'b'], style: 'numeric' });
    const ids = ['a'];
    const req = cslRequest(ids, 'apa');
    req.ids.push('c');
    expect(ids).toEqual(['a']);
  });
});
