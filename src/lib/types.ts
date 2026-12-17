export type Mode = 'graceful' | 'force';
export interface Identity { pid: number; startedAt: string }
export interface ProcessInfo {
  identity: Identity; name: string; executablePath: string; ownerId: string;
  isCurrentUser: boolean; parentPid: number; createdAtMs: number;
}
export interface SocketRow {
  pid: number | null; protocol: 'tcp' | 'udp'; family: 'ipv4' | 'ipv6';
  localAddress: string; localPort: number;
}
export interface Description { text: string; source: 'user' | 'process' | 'port-convention' | 'unknown' }
export interface PortEntry extends SocketRow {
  key: string; scope: 'loopback' | 'wildcard' | 'specific' | 'unknown';
  state: 'listening' | 'bound'; process: ProcessInfo | null; descriptions: Description[];
  termination: 'allowed' | 'requires-admin' | 'protected' | 'unavailable'; noteKey: string;
}
export interface Snapshot {
  id: string; observedAt: number; platform: string; elevated: boolean;
  warnings: string[]; entries: PortEntry[];
}
export interface Plan {
  token: string; expiresAt: number; process: ProcessInfo; mode: Mode;
  affected: SocketRow[]; requiresAdmin: boolean; warning: string | null;
}
export interface Outcome { status: string; message: string; warnings: string[] }
export interface Settings { version: number; refreshMs: number; theme: 'system' | 'light' | 'dark'; notes: Record<string, string> }
export interface Activity { at: number; pid: number; processName: string; mode: Mode; elevated: boolean; status: string; message: string }
export interface AppError { code: string; message: string }
export const defaults = (): Settings => ({ version: 1, refreshMs: 2000, theme: 'system', notes: {} });
