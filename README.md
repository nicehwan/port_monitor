# Port Monitor

개인 PC에서 사용 중인 네트워크 포트와 소유 프로세스를 확인하고, 필요한 경우 프로세스를 종료하는 데스크톱 도구.

[배포 파일 다운로드](https://github.com/nicehwan/port_monitor/releases/tag/v0.1.0) · [자동 빌드 상태](https://github.com/nicehwan/port_monitor/actions)

**Tauri 2 + Rust + Svelte 5 + TypeScript**로 구현했습니다. macOS와 Windows가 같은 UI·정책·설정 형식을 사용하며, 운영체제별 수집·종료·인증 코드는 별도 모듈에 있습니다.

- TCP 수신 대기, UDP 바인딩, IPv4·IPv6 조회
- 포트·프로세스·PID·설명 검색, 소유자·프로토콜·바인딩 범위 필터
- 프로세스 상세, 같은 프로세스의 다른 포트, 설명의 근거, 사용자 메모
- 정상 종료 / 별도로 확인하는 강제 종료 / 요청별 관리자 인증
- 1·2·5·10초 자동 갱신, 일시 정지, 복사, 로컬 활동 기록, 라이트·다크 테마

## 실행

개발에 Node.js 22.12 이상(권장 24 LTS), 최신 Rust stable이 필요합니다. 사용자는 완성된 설치 파일을 실행할 때 Node.js나 Rust를 설치할 필요가 없습니다.

macOS: Xcode Command Line Tools 및 macOS 13 이상. Windows: Windows 10/11, Visual Studio Build Tools의 **Desktop development with C++**와 Windows SDK, WebView2 런타임이 필요합니다. 자세한 환경 설정은 [Tauri 공식 문서](https://v2.tauri.app/start/prerequisites/)를 참고하세요.

```sh
npm ci
npm run app:dev
```

프로젝트 내부 `.tools`에 설치한 Rust가 있으면 실행 스크립트가 자동으로 사용합니다. 그 외에는 시스템의 Cargo를 사용합니다.

```sh
# 브라우저에서 화면만 확인 (예제 데이터, 실제 조회·종료 불가)
npm run dev

# 현재 운영체제의 배포 패키지 빌드
npm run app:build

# macOS .app만 / Windows 설치 파일만 빌드
npm run app:build -- --bundles app
npm run app:build -- --bundles nsis
```

기본 빌드 결과물: `src-tauri/target/release/bundle/`. macOS 배포본은 Mac에서 빌드하며, Windows 설치 파일은 Windows 네이티브 빌드 또는 Mac의 교차 빌드를 지원합니다. [GitHub Actions](.github/workflows/build.yml)가 push·pull request 이후 두 운영체제의 검사·빌드 및 artifact 업로드를 실행합니다.

다른 PC에 전달할 배포 파일은 아래 명령으로 만듭니다. 결과는 `releases/v0.1.3/`에 설치 안내와 SHA-256 해시를 포함해 모입니다.

```sh
npm run release:macos    # Intel + Apple Silicon 공용 DMG
npm run release:windows  # Windows x64 설치 EXE
```

Mac에서 Windows 교차 빌드하는 방법과 서명 상태는 [배포 문서](docs/distribution.md)에 정리했습니다. 현재 배포 파일은 macOS ad-hoc 서명·미공증, Windows 게시자 미서명 상태입니다.

## 관리자 종료와 운영체제 차이

UI는 기본 일반 권한으로 실행됩니다. 종료 확인창의 **관리자 인증으로 실행**을 선택하면 macOS 인증창 / Windows UAC로 해당 요청만 승인합니다. 별도 상주 서비스나 비밀번호 저장은 없습니다. 설치 파일의 코드 서명·공증은 배포자가 별도로 설정해야 합니다.

- macOS 정상 종료는 SIGTERM, 강제 종료는 SIGKILL입니다.
- Windows의 주 종료 버튼은 **강제 종료**이며, 확인창에서 승인한 뒤 실제 프로세스를 종료해 포트를 해제합니다. **정상 종료 요청**은 보조 버튼으로 제공합니다.
- Windows 정상 종료는 해당 프로세스 창에 WM_CLOSE를 보냅니다. 창이 없는 콘솔·서버 프로세스는 지원하지 않을 수 있으며, 이 경우 **강제 종료**를 별도로 선택해야 합니다. 강제 종료는 검증한 프로세스 핸들로 수행합니다.
- 핵심 시스템 프로세스·앱 자신·앱의 상위 프로세스를 보호합니다. OS의 보호·권한 거부를 우회하지 않습니다.
- 일반 권한으로 숨겨진 소켓이나 프로세스 정보는 완전하게 조회하지 못할 수 있습니다. Windows에서 상세 정보를 열 수 없는 항목은 관리자 권한으로 앱을 실행해 확인할 수 있습니다.
- 같은 프로세스를 종료하면 그 프로세스의 다른 포트와 작업도 함께 중단됩니다. 포트 번호의 일반적 용도는 실제 서비스 확정 정보와 구분해 표시합니다.

## 검증

```sh
npm run build
npm test
npm run test:native
npm run check:native
node scripts/cargo.mjs fmt --manifest-path src-tauri/Cargo.toml --check
```

통합 테스트는 직접 띄운 TCP·UDP 테스트 프로세스만 종료합니다. 로컬 포트 바인딩과 자식 프로세스 실행을 허용하는 환경에서 실행하세요. `fixture_server`의 ignored 표시는 다른 테스트가 실행하는 전용 자식 프로세스 진입점이며 누락된 테스트가 아닙니다.

읽기 전용 JSON 조회도 가능합니다.

```sh
node scripts/cargo.mjs run --manifest-path src-tauri/Cargo.toml --no-default-features --bin port-monitor-cli -- snapshot
```

## 구조와 문서

```text
src/                    Svelte UI, IPC 클라이언트, 목록 필터
src-tauri/src/
  platform/macos.rs     lsof 수집, libproc 식별, Unix 신호, 관리자 인증
  platform/windows.rs   Windows 소켓 API, 프로세스 핸들, WM_CLOSE, UAC
  monitor.rs            스냅샷, 영향 범위, 일회용 종료 계획
  termination.rs        재검증, 결과 관찰, 요청별 권한 상승
  storage.rs            원자적 설정 저장, 최대 1,000건 활동 기록
src-tauri/tests/        실제 TCP·UDP 조회·프로세스 종료 통합 테스트
```

- [구현 구조와 검증 범위](docs/implementation.md)
- [초기 설계 및 구현 변경 사항](docs/design.md)
- [승인한 화면 시안](docs/ui-preview.html)

설정과 기록은 Tauri의 앱 데이터 디렉터리에 저장합니다. macOS는 `~/Library/Application Support/dev.portmonitor.desktop/`, Windows는 `%APPDATA%/dev.portmonitor.desktop/` 아래의 `settings.json`, `activity.json`입니다. 프로세스 목록·경로를 외부로 전송하지 않습니다.
