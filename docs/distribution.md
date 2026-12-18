# 배포 파일 만들기

배포 폴더는 `releases/v0.1.3/`입니다. 사용자 PC에는 개발 도구 없이 설치 파일만 전달하면 됩니다.

| 파일 | 대상 |
| --- | --- |
| `PortMonitor-0.1.3-macos-universal.dmg` | macOS 13 이상, Apple Silicon 및 Intel |
| `PortMonitor-0.1.3-windows-x64-setup.exe` | Windows 10/11 x64 |
| `설치안내.txt` | 설치 순서·런타임·서명 상태 |
| `SHA256SUMS.txt` | 각 설치 파일의 SHA-256 해시 |
| `manifest.json` | 버전·파일 크기·아키텍처·서명 상태 |

현재 버전의 macOS 앱은 ad-hoc 서명이며 Developer ID 서명·Apple 공증은 되어 있지 않습니다. Windows EXE는 게시자 인증서로 서명하지 않았습니다. 다른 PC에서는 운영체제의 최초 실행 확인이나 실행 제한이 나타날 수 있습니다. SHA-256은 전송 무결성 확인용이며 게시자 인증을 대신하지 않습니다.

## macOS Universal

```sh
rustup target add aarch64-apple-darwin x86_64-apple-darwin
npm ci
npm run release:macos
```

프로젝트 내부 `.tools`에 Rust를 설치했다면 타깃 추가도 해당 Rust 도구의 `RUSTUP_HOME`, `CARGO_HOME`을 사용해야 합니다. 기존 `scripts/toolchain.mjs`가 앱 빌드 시 프로젝트 내부 도구를 자동 선택합니다.

UI는 정적 번들로 앱 안에 포함됩니다. Tauri가 주 실행 파일을 Universal로 결합하고, `prepare-bundle.mjs`가 추가 읽기 전용 CLI도 양쪽 아키텍처로 결합한 뒤 번들에 포함합니다. 배포용 이미지에는 앱과 Applications 폴더로 가는 설치 경로가 들어갑니다.

## Windows에서 Windows 설치 파일 빌드

Node.js 24 LTS, Rust stable의 `x86_64-pc-windows-msvc` 타깃, Visual Studio C++ Build Tools·Windows SDK가 있는 환경에서 실행합니다.

```powershell
npm ci
npm run release:windows
```

NSIS 설치 파일은 현재 사용자 계정에 설치됩니다. WebView2가 없으면 설치 중 Microsoft에서 bootstrapper를 내려받으므로 인터넷이 필요합니다. WebView2가 이미 있는 PC에서는 개발 런타임을 따로 설치할 필요가 없습니다. Windows 빌드는 VC 런타임 정적 링크 설정을 사용합니다.

## Mac에서 Windows 교차 빌드

원격 Windows 러너를 사용할 수 없는 경우의 대안입니다. 실제 Windows에서 빌드·실행 검증하는 것이 권장됩니다. [Tauri 공식 교차 빌드 문서](https://tauri.app/distribute/windows-installer/)를 참고하세요.

```sh
brew install llvm lld nsis
rustup target add x86_64-pc-windows-msvc
cargo install --locked cargo-xwin
npm run release:windows
```

`cargo-xwin`은 MSVC CRT·Windows SDK를 내려받습니다. 사용 시 해당 Microsoft SDK 라이선스가 적용됩니다. 이 프로젝트는 다운로드 캐시를 `.tools/xwin-cache/`에 둡니다. 릴리스 스크립트는 빌드 프로세스의 PATH만 조정하며 셸 설정 파일을 수정하지 않습니다.

## 배포 파일 다시 모으기

```sh
npm run release:collect
```

이미 생성한 macOS Universal DMG와 Windows x64 설치 EXE를 표준 이름으로 복사하고 해시·설치 안내를 갱신합니다. 설치 파일 생성에 실패한 경우 수집만으로 해당 운영체제의 빌드가 완료되지는 않습니다.

## CI

[build.yml](../.github/workflows/build.yml)은 각각 macOS·Windows 러너에서 테스트와 정적 검사를 실행한 뒤 `release:macos`, `release:windows`를 실행합니다. 설치 파일과 해시·안내 파일은 `port-monitor-macos-universal`, `port-monitor-windows-x64` artifact로 저장합니다. 이 작업은 공개 Release를 게시하지 않습니다.

## 공개 배포용 서명

현재 출력은 개인 간 전달·시험용 빌드입니다. OS에서 게시자를 검증하는 공개 배포본이 필요하면 다음 자격 증명을 CI 또는 로컬 보안 환경에 별도로 구성해야 합니다.

- macOS: Developer ID Application 인증서와 Apple 공증 자격 증명. 빌드의 `APPLE_SIGNING_IDENTITY` 및 공증 관련 환경 변수를 설정합니다.
- Windows: 코드 서명 인증서 또는 승인된 서명 서비스. Tauri Windows 서명 설정을 추가합니다.

인증서와 비밀 키는 소스나 배포 폴더에 넣지 않습니다. 현재 빌드는 인증서를 만들거나 구매하지 않습니다.

## 확인 범위

로컬에서는 설치 파일 생성, macOS 양쪽 아키텍처 포함 여부, 앱 서명 무결성, DMG 무결성, Windows PE 아키텍처·DLL 의존성, 배포 파일 SHA-256을 확인합니다. 다른 실제 PC에서 설치·첫 실행·UAC 및 macOS 관리자 인증을 승인·취소하는 동작은 별도 확인해야 합니다.
