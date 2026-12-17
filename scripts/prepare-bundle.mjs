import { existsSync } from 'node:fs';
import { execFileSync } from 'node:child_process';
import { resolve } from 'node:path';

// Tauri merges the primary executable for universal builds. Merge our additional
// read-only CLI as well before the bundler copies and signs all executables.
if (process.env.TAURI_ENV_TARGET_TRIPLE === 'universal-apple-darwin') {
  const target = resolve(import.meta.dirname, '../src-tauri/target');
  const profile = process.env.TAURI_ENV_DEBUG === 'true' ? 'debug' : 'release';
  for (const name of ['port-monitor-cli']) {
    const arm = resolve(target, 'aarch64-apple-darwin', profile, name);
    const intel = resolve(target, 'x86_64-apple-darwin', profile, name);
    const output = resolve(target, 'universal-apple-darwin', profile, name);
    if (!existsSync(arm) || !existsSync(intel)) throw new Error(`Universal 빌드 입력이 없습니다: ${name}`);
    execFileSync('/usr/bin/lipo', ['-create', arm, intel, '-output', output], { stdio: 'inherit' });
    const architectures = execFileSync('/usr/bin/lipo', ['-archs', output], { encoding: 'utf8' }).trim().split(/\s+/);
    if (!architectures.includes('arm64') || !architectures.includes('x86_64')) throw new Error(`Universal 아키텍처 확인 실패: ${name}`);
  }
}
