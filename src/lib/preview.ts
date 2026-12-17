import type { PortEntry, Snapshot } from './types';

// Browser development only. No fake rows are merged into native snapshots.
export function previewSnapshot(): Snapshot {
  const rows = [
    [3000, 'node', 18420, '127.0.0.1', 'Node.js 프로세스'],
    [5432, 'postgres', 9201, '127.0.0.1', 'PostgreSQL 데이터베이스'],
    [6379, 'redis-server', 9305, '127.0.0.1', 'Redis 데이터 저장소'],
    [8080, 'python3', 20142, '0.0.0.0', 'Python 프로세스'],
    [24678, 'node', 18420, '127.0.0.1', 'Node.js 프로세스'],
  ] as const;
  const entries: PortEntry[] = rows.map(([port, name, pid, address, description]) => ({
    key: `preview:${port}`, pid, localPort: port, protocol: 'tcp', family: 'ipv4', localAddress: address,
    scope: address === '0.0.0.0' ? 'wildcard' : 'loopback', state: 'listening',
    process: { identity: { pid, startedAt: 'preview' }, name, executablePath: `/example/bin/${name}`, ownerId: 'example', isCurrentUser: true, parentPid: 0, createdAtMs: Date.now() - 3600000 },
    descriptions: [{ text: description, source: 'process' }], termination: 'allowed', noteKey: `tcp:${port}:${name}`,
  }));
  return { id: 'preview', observedAt: Date.now(), platform: 'preview', elevated: false, warnings: [], entries };
}
