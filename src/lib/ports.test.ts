import { describe, expect, it } from 'vitest';
import { endpoint, filterEntries, asError } from './ports';
import { previewSnapshot } from './preview';
import type { Filters } from './ports';

const filters: Filters = { query: '', protocol: 'all', mine: false, wildcard: false, ascending: true };
describe('port list interactions', () => {
  it('combines process and port search terms without mutating the snapshot', () => {
    const entries = previewSnapshot().entries;
    const before = entries.map((e) => e.key);
    expect(filterEntries(entries, { ...filters, query: 'NODE 3000' }).map((e) => e.localPort)).toEqual([3000]);
    filterEntries(entries, { ...filters, ascending: false });
    expect(entries.map((e) => e.key)).toEqual(before);
  });
  it('filters protocol, ownership and binding scope independently', () => {
    const entries = previewSnapshot().entries;
    expect(filterEntries(entries, { ...filters, protocol: 'udp' })).toHaveLength(0);
    expect(filterEntries(entries, { ...filters, mine: true, wildcard: true }).map((e) => e.localPort)).toEqual([8080]);
    entries[0].process = null;
    expect(filterEntries(entries, { ...filters, mine: true }).some((e) => e.localPort === 3000)).toBe(false);
  });
  it('searches Korean descriptions and handles empty results', () => {
    const entries = previewSnapshot().entries;
    expect(filterEntries(entries, { ...filters, query: '데이터베이스' }).map((e) => e.localPort)).toEqual([5432]);
    expect(filterEntries(entries, { ...filters, query: '없는 서비스' })).toEqual([]);
  });
  it('formats IPv6 endpoints without an ambiguous port separator', () => {
    expect(endpoint({ localAddress: '::1', localPort: 3000 })).toBe('[::1]:3000');
    expect(endpoint({ localAddress: '127.0.0.1', localPort: 3000 })).toBe('127.0.0.1:3000');
  });
  it('preserves structured native errors', () => {
    expect(asError({ code: 'permission_denied', message: '권한 필요' })).toEqual({ code: 'permission_denied', message: '권한 필요' });
    expect(asError('취소')).toEqual({ code: 'unknown', message: '취소' });
  });
});
