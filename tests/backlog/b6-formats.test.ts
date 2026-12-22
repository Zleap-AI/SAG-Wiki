import { describe, it, expect } from 'vitest';
import { exportFilename, exportFormats } from '../../src/lib/reference-features';
describe('b6 扩展导出格式', () => {
  it('lists supported formats with extensions and filenames', () => {
    expect(exportFormats.map(f => f.id)).toEqual(['biblatex', 'zotero', 'endnote', 'ris']);
    expect(exportFilename('biblatex')).toBe('references.bib');
    expect(exportFilename('zotero')).toBe('references.json');
    expect(exportFilename('endnote')).toBe('references.xml');
    expect(exportFilename('ris')).toBe('references.ris');
    expect(exportFilename('unknown')).toBe('references.txt');
  });
});
