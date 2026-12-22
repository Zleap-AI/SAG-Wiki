import { describe, it, expect } from 'vitest';
import { notePayload, notePreview } from '../../src/lib/reference-features';
describe('b2 条目笔记关联', () => {
  it('normalizes note payloads and previews long content', () => {
    expect(notePayload('ref-1', '  ', '正文')).toEqual({ item_id: 'ref-1', title: '笔记', content: '正文' });
    expect(notePayload('ref-2', ' 想法 ', '摘录')).toEqual({ item_id: 'ref-2', title: '想法', content: '摘录' });
    expect(notePreview('  第一行\n\n  第二行  ')).toBe('第一行 第二行');
    expect(notePreview('abcdefghij', 5)).toBe('abcd…');
  });
});
