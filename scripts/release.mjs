import { existsSync, mkdirSync, readdirSync, readFileSync, copyFileSync, writeFileSync } from 'node:fs';
import { createHash } from 'node:crypto';
import { basename, delimiter, join, resolve } from 'node:path';
import { run } from './toolchain.mjs';

const root = resolve(import.meta.dirname, '..');
process.chdir(root);
const { version } = JSON.parse(readFileSync('package.json', 'utf8'));
const output = join(root, 'releases', `v${version}`);
const platform = process.argv[2];
const cli = resolve('node_modules/@tauri-apps/cli/tauri.js');

function findFiles(directory, extension) {
  if (!existsSync(directory)) return [];
  return readdirSync(directory, { withFileTypes: true }).flatMap((entry) => {
    const path = join(directory, entry.name);
    return entry.isDirectory() ? findFiles(path, extension) : entry.name.endsWith(extension) ? [path] : [];
  });
}

function collect() {
  mkdirSync(output, { recursive: true });
  const currentVersion = (path) => basename(path).includes(`_${version}_`);
  const mac = findFiles('src-tauri/target/universal-apple-darwin/release/bundle/dmg', '.dmg').filter(currentVersion);
  const win = findFiles('src-tauri/target/x86_64-pc-windows-msvc/release/bundle/nsis', '-setup.exe').filter(currentVersion);
  for (const [files, name] of [[mac, `PortMonitor-${version}-macos-universal.dmg`], [win, `PortMonitor-${version}-windows-x64-setup.exe`]]) {
    if (files.length > 1) throw new Error(`여러 버전의 배포 파일이 있습니다. 경로를 정리해 주세요: ${files.join(', ')}`);
    if (files[0]) copyFileSync(files[0], join(output, name));
  }
  const artifacts = readdirSync(output).filter((name) => /\.(dmg|exe)$/.test(name)).sort().map((name) => {
    const bytes = readFileSync(join(output, name));
    return { file: name, bytes: bytes.length, sha256: createHash('sha256').update(bytes).digest('hex'),
      platform: name.endsWith('.dmg') ? 'macos' : 'windows',
      architecture: name.endsWith('.dmg') ? 'universal (arm64 + x86_64)' : 'x86_64',
      signing: name.endsWith('.dmg') ? 'ad-hoc app signature; not notarized' : 'unsigned' };
  });
  if (!artifacts.length) throw new Error('수집할 설치 파일이 없습니다. 먼저 배포 빌드를 실행해 주세요.');
  writeFileSync(join(output, 'SHA256SUMS.txt'), artifacts.map((a) => `${a.sha256}  ${a.file}`).join('\n') + '\n');
  writeFileSync(join(output, 'manifest.json'), JSON.stringify({ product: 'Port Monitor', version, generatedAt: new Date().toISOString(), artifacts }, null, 2) + '\n');
  writeFileSync(join(output, '설치안내.txt'), `Port Monitor ${version}\n\n` +
    'macOS: macOS 13 이상, Intel 및 Apple Silicon 지원.\nDMG를 열고 Port Monitor 앱을 Applications 폴더로 복사합니다.\n앱은 ad-hoc 서명이며 Apple Developer ID 서명·공증은 되어 있지 않습니다.\n다른 Mac에서는 최초 실행 시 운영체제의 보안 확인 또는 실행 제한이 나타날 수 있습니다.\n\n' +
    'Windows: Windows 10/11 x64용 설치 EXE를 실행합니다.\n사용자 계정에 설치하며 시작 메뉴와 제거 항목을 제공합니다.\nWebView2가 없으면 설치 중 Microsoft에서 자동 다운로드하므로 인터넷이 필요합니다.\n이 설치 파일에는 게시자 코드 서명이 없어 Windows 보안 확인이 나타날 수 있습니다.\n\n' +
    'Node.js, Rust, Python 또는 개발 도구를 설치할 필요가 없습니다.\n관리자 프로세스 종료는 앱 안에서 관리자 인증 옵션을 선택한 경우에만 OS 승인을 요청합니다.\nWindows 실기·UAC와 macOS 인증창 승인·취소는 별도 검증이 필요합니다.\n\n' +
    'SHA256SUMS.txt는 파일이 전달 중 바뀌었는지 확인하는 해시이며 게시자 신원을 보증하는 서명이 아닙니다.\n' +
    '이 빌드는 개인 간 전달·시험용입니다. 공개 배포 시에는 코드 서명과 macOS 공증을 별도로 구성하세요.\n');
  for (const artifact of artifacts) console.log(`${artifact.file} (${(artifact.bytes / 1024 / 1024).toFixed(2)} MiB)`);
  console.log(`배포 폴더: ${output}`);
}

if (platform === 'collect') {
  collect();
} else if (platform === 'macos') {
  if (process.platform !== 'darwin') throw new Error('macOS 배포 빌드는 Mac에서 실행해 주세요.');
  const code = await run(process.execPath, [cli, 'build', '--target', 'universal-apple-darwin', '--bundles', 'app,dmg', '--ci']);
  if (code === 0) collect();
} else if (platform === 'windows') {
  const args = [cli, 'build', '--target', 'x86_64-pc-windows-msvc', '--bundles', 'nsis', '--ci'];
  const env = {};
  if (process.platform !== 'win32') {
    const llvm = [process.env.PORT_MONITOR_LLVM_BIN, '/opt/homebrew/opt/llvm/bin', '/usr/local/opt/llvm/bin'].find((path) => path && existsSync(join(path, 'llvm-rc')));
    const lld = [process.env.PORT_MONITOR_LLD_BIN, '/opt/homebrew/opt/lld/bin', '/usr/local/opt/lld/bin', llvm].find((path) => path && existsSync(join(path, 'lld-link')));
    if (!llvm || !lld) throw new Error('Mac 교차 빌드에는 LLVM·LLD·NSIS가 필요합니다. docs/distribution.md를 참고하세요.');
    args.push('--runner', 'cargo-xwin');
    env.PATH = `${llvm}${delimiter}${lld}${delimiter}${process.env.PATH || ''}`;
    env.XWIN_CACHE_DIR = resolve('.tools/xwin-cache');
  }
  const code = await run(process.execPath, args, env);
  if (code === 0) collect();
} else {
  console.error('Usage: node scripts/release.mjs macos|windows|collect');
  process.exitCode = 2;
}
