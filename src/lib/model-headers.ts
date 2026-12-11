export type ModelHeaders = Record<string, string>;
type Translate = (source: string, parameters?: Record<string, unknown>) => string;

const HEADER_NAME = /^[!#$%&'*+\-.^_`|~0-9A-Za-z]+$/;
const RESERVED = new Set(['host', 'content-length', 'transfer-encoding', 'connection', 'content-type']);
const encoder = new TextEncoder();

export function formatModelHeaders(headers: ModelHeaders | null | undefined): string {
  return Object.entries(headers ?? {}).map(([name, value]) => `${name}: ${value}`).join('\n');
}

/** One `Name: Value` per line. Throws a message the caller can translate. */
export function parseModelHeaders(text: string, t: Translate = source => source): ModelHeaders {
  const headers: ModelHeaders = {};
  const seen = new Set<string>();
  let total = 0;
  for (const raw of text.split('\n')) {
    const line = raw.trim();
    if (!line) continue;
    const at = line.indexOf(':');
    if (at <= 0) throw new Error(t('请求头格式应为“名称: 值”'));
    const name = line.slice(0, at).trim();
    const value = line.slice(at + 1).trim();
    if (!HEADER_NAME.test(name)) throw new Error(t('请求头名称无效：{value0}', { value0: name }));
    const lower = name.toLowerCase();
    if (lower === 'authorization') throw new Error(t('鉴权请填写 API 密钥，不支持自定义 Authorization 请求头'));
    if (RESERVED.has(lower)) throw new Error(t('不支持自定义请求头：{value0}', { value0: name }));
    if (seen.has(lower)) throw new Error(t('请求头重复：{value0}', { value0: name }));
    if (/[\u0000-\u0008\u000a-\u001f\u007f]/.test(value)) throw new Error(t('请求头 {value0} 的值不能包含控制字符', { value0: name }));
    seen.add(lower);
    headers[name] = value;
    total += encoder.encode(name).length + encoder.encode(value).length;
  }
  if (Object.keys(headers).length > 32) throw new Error(t('自定义请求头最多 32 项'));
  if (total > 8192) throw new Error(t('自定义请求头总长度不能超过 8 KiB'));
  return headers;
}
