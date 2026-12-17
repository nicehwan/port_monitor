import type { AppError, PortEntry } from './types';
export interface Filters { query: string; protocol: string; mine: boolean; wildcard: boolean; ascending: boolean }
export function filterEntries(entries: PortEntry[], filters: Filters): PortEntry[] {
  const words = filters.query.trim().toLocaleLowerCase().split(/\s+/).filter(Boolean);
  return entries.filter((entry) => {
    if (filters.protocol !== 'all' && entry.protocol !== filters.protocol) return false;
    if (filters.mine && !entry.process?.isCurrentUser) return false;
    if (filters.wildcard && entry.scope !== 'wildcard') return false;
    const searchable = [entry.localPort, entry.pid ?? '', entry.protocol, entry.localAddress,
      entry.process?.name ?? '', ...entry.descriptions.map((d) => d.text)].join(' ').toLocaleLowerCase();
    return words.every((word) => searchable.includes(word));
  }).sort((a,b) => (a.localPort - b.localPort || a.key.localeCompare(b.key)) * (filters.ascending ? 1 : -1));
}
export const scopeLabel = (scope: string): string => ({ loopback: '루프백', wildcard: '모든 인터페이스', specific: '특정 주소', unknown: '확인 불가' })[scope] ?? scope;
export const sourceLabel = (source: string): string => ({ user: '사용자 메모', process: '프로세스 기반', 'port-convention': '포트 기반 추정', unknown: '정보 없음' })[source] ?? source;
export function endpoint(entry: Pick<PortEntry, 'localAddress' | 'localPort'>): string {
  return `${entry.localAddress.includes(':') ? `[${entry.localAddress}]` : entry.localAddress}:${entry.localPort}`;
}
export function asError(error: unknown): AppError {
  if (typeof error === 'object' && error !== null && 'message' in error) {
    return { code: 'code' in error ? String(error.code) : 'unknown', message: String(error.message) };
  }
  return { code: 'unknown', message: typeof error === 'string' ? error : '작업을 완료하지 못했습니다.' };
}
