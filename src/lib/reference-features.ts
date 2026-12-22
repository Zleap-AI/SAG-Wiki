export type CollectionItem = { id: string; name: string; parent?: string | null; sort?: number };
export type CollectionNode = CollectionItem & { children: CollectionNode[] };

export function buildCollectionTree(items: CollectionItem[]): CollectionNode[] {
  const nodes = new Map<string, CollectionNode>();
  for (const item of items) nodes.set(item.id, { ...item, children: [] });
  const roots: CollectionNode[] = [];
  for (const node of nodes.values()) {
    const parent = node.parent ? nodes.get(node.parent) : undefined;
    if (parent) parent.children.push(node);
    else roots.push(node);
  }
  const bySort = (a: CollectionNode, b: CollectionNode) =>
    (a.sort ?? 0) - (b.sort ?? 0) || a.name.localeCompare(b.name) || a.id.localeCompare(b.id);
  const sortTree = (list: CollectionNode[]) => {
    list.sort(bySort);
    for (const node of list) sortTree(node.children);
    return list;
  };
  return sortTree(roots);
}

export function collectionPath(items: CollectionItem[], id: string): string[] {
  const byId = new Map(items.map(item => [item.id, item]));
  const names: string[] = [];
  let current = byId.get(id);
  const seen = new Set<string>();
  while (current && !seen.has(current.id)) {
    seen.add(current.id);
    names.unshift(current.name);
    current = current.parent ? byId.get(current.parent) : undefined;
  }
  return names;
}

export function notePayload(itemId: string, title: string, content: string) {
  return { item_id: itemId, title: title.trim() || '笔记', content };
}

export function notePreview(content: string, max = 80): string {
  const text = content.replace(/\s+/g, ' ').trim();
  return text.length > max ? text.slice(0, max - 1) + '…' : text;
}

export const referenceFields = ['title', 'authors', 'year', 'venue', 'volume', 'issue', 'pages', 'publisher', 'isbn', 'language', 'doi', 'url', 'summary', 'tags', 'collections', 'extra'] as const;

export function normalizeTagClient(tag: string): string {
  return tag.replace(/\s+/g, ' ').trim().toLowerCase();
}

export const cslStyles = [
  { id: 'apa', label: 'APA (author-date)' },
  { id: 'numeric', label: 'IEEE (numeric)' },
] as const;

export function cslRequest(ids: string[], style: string) {
  return { action: 'render_csl', ids: [...ids], style };
}

export function parseAnnotationRect(rect: string): [number, number, number, number] {
  const parts = rect.split(',').map(Number);
  if (parts.length !== 4 || parts.some(n => !Number.isFinite(n))) return [0, 0, 0, 0];
  const [x1, y1, x2, y2] = parts;
  return [Math.min(x1, x2), Math.min(y1, y2), Math.max(x1, x2), Math.max(y1, y2)];
}

export const annotationColors = ['yellow', 'green', 'blue', 'red', 'purple'] as const;
export function annotationColor(name: string): string {
  return (annotationColors as readonly string[]).includes(name) ? name : 'yellow';
}

export const exportFormats = [
  { id: 'biblatex', ext: 'bib', label: 'BibLaTeX', mime: 'application/x-bibtex' },
  { id: 'zotero', ext: 'json', label: 'Zotero JSON', mime: 'application/json' },
  { id: 'endnote', ext: 'xml', label: 'EndNote XML', mime: 'application/xml' },
  { id: 'ris', ext: 'ris', label: 'RIS', mime: 'application/x-research-info-systems' },
] as const;

export function exportFilename(format: string): string {
  const found = exportFormats.find(f => f.id === format);
  return `references.${found ? found.ext : 'txt'}`;
}
