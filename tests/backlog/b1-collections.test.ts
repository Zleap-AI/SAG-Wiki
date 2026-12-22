import { describe, it, expect } from 'vitest';
import { buildCollectionTree, collectionPath } from '../../src/lib/reference-features';
describe('b1 集合实体表', () => {
  const items = [
    { id: 'inbox', name: '收件箱', parent: null, sort: 0 },
    { id: 'empty', name: '空集合', parent: null, sort: 5 },
    { id: 'methods', name: '方法', parent: 'inbox', sort: 2 },
    { id: 'experiments', name: '实验', parent: 'inbox', sort: 1 },
    { id: 'nested', name: '实验', parent: 'methods', sort: 0 },
  ];
  it('builds nested tree keeping empty collections and duplicate names', () => {
    const tree = buildCollectionTree(items);
    expect(tree.map(n => n.id)).toEqual(['inbox', 'empty']);
    const inbox = tree[0];
    expect(inbox.children.map(n => n.id)).toEqual(['experiments', 'methods']);
    expect(inbox.children[1].children.map(n => n.id)).toEqual(['nested']);
    expect(inbox.children[1].children[0].name).toBe('实验');
    expect(inbox.children[0].name).toBe('实验');
  });
  it('resolves path by id even with duplicate names', () => {
    expect(collectionPath(items, 'nested')).toEqual(['收件箱', '方法', '实验']);
    expect(collectionPath(items, 'empty')).toEqual(['空集合']);
    expect(collectionPath(items, 'missing')).toEqual([]);
  });
});
