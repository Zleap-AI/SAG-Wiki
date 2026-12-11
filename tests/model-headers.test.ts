import { describe, expect, it } from 'vitest';
import { formatModelHeaders, parseModelHeaders } from '../src/lib/model-headers';

describe('model request headers', () => {
  it('round-trips saved headers one per line', () => {
    const headers = { 'x-opencode-session': 'sag-wiki', 'X-Title': 'SAG Wiki' };
    const text = formatModelHeaders(headers);
    expect(text).toBe('x-opencode-session: sag-wiki\nX-Title: SAG Wiki');
    expect(parseModelHeaders(text)).toEqual(headers);
  });

  it('treats a missing value as an empty editable field', () => {
    expect(formatModelHeaders(null)).toBe('');
    expect(formatModelHeaders(undefined)).toBe('');
    expect(parseModelHeaders('')).toEqual({});
    expect(parseModelHeaders('\n\n')).toEqual({});
  });

  it('keeps colons inside values', () => {
    expect(parseModelHeaders('X-Example: a:b:c')).toEqual({ 'X-Example': 'a:b:c' });
  });

  it('allows an empty header value', () => {
    expect(parseModelHeaders('X-Empty:')).toEqual({ 'X-Empty': '' });
  });

  it('rejects malformed lines and names', () => {
    expect(() => parseModelHeaders('x-opencode-session')).toThrow('请求头格式应为');
    expect(() => parseModelHeaders(': value')).toThrow('请求头格式应为');
    expect(() => parseModelHeaders('bad name: value')).toThrow('请求头名称无效');
  });

  it('rejects reserved headers and a custom Authorization', () => {
    expect(() => parseModelHeaders('host: example.com')).toThrow('不支持自定义请求头');
    expect(() => parseModelHeaders('Content-Type: text/plain')).toThrow('不支持自定义请求头');
    expect(() => parseModelHeaders('authorization: Bearer x')).toThrow('API 密钥');
  });

  it('rejects duplicate names regardless of case', () => {
    expect(() => parseModelHeaders('X-Title: a\nx-title: b')).toThrow('请求头重复');
  });

  it('rejects control characters', () => {
    expect(() => parseModelHeaders('X-Test: a\u0001b')).toThrow('控制字符');
  });

  it('caps the header count and total size', () => {
    const many = Array.from({ length: 33 }, (_, index) => `X-${index}: value`).join('\n');
    expect(() => parseModelHeaders(many)).toThrow('最多 32 项');
    expect(() => parseModelHeaders(`X-Large: ${'a'.repeat(8200)}`)).toThrow('8 KiB');
  });
});
