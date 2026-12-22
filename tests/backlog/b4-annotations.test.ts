import { describe, it, expect } from 'vitest';
import { annotationColor, parseAnnotationRect } from '../../src/lib/reference-features';
describe('b4 PDF 标注', () => {
  it('normalizes rectangles and falls back to yellow', () => {
    expect(parseAnnotationRect('30,40,10,20')).toEqual([10, 20, 30, 40]);
    expect(parseAnnotationRect('bad')).toEqual([0, 0, 0, 0]);
    expect(parseAnnotationRect('1,2,3')).toEqual([0, 0, 0, 0]);
    expect(annotationColor('green')).toBe('green');
    expect(annotationColor('neon')).toBe('yellow');
  });
});
