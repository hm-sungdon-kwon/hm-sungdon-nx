# Pixio Video Player

매장·전시·사무실 디스플레이용 멀티 스크린 영상 플레이어입니다. 한 화면을 최대 6개로 나눠 각각 다른 재생 목록을 돌리고, 배경음악을 얹을 수 있습니다.

두 가지 형태로 배포합니다.

| 구분 | 파일 | 용도 |
|---|---|---|
| Windows 앱 | `Pixio Video Player_2.1.0_x64-setup.exe` (NSIS) / `.msi` | 영상 파일 더블클릭 연결, 지난 재생 목록 복원, 코덱 판별·변환 |
| 브라우저판 | `Pixio Video Player.html` | 설치 없이 Chrome/Edge에서 바로 실행. 파일 연결·세션 복원 없음 |

## 1. 설치 파일 만들기

소스에는 실행 파일이 들어 있지 않습니다. 아래 둘 중 한 방법으로 빌드합니다.

### 방법 A. GitHub Actions (권장, 로컬에 아무것도 설치하지 않음)

1. 저장소의 **Actions** 탭 → **Pixio Video Player - Windows build** → **Run workflow**. `pixio-video-player/` 폴더가 바뀐 채로 main에 푸시되어도 자동으로 빌드됩니다.
2. 10분 안팎 뒤 **Artifacts**의 `pixio-video-player-windows`를 내려받습니다. 안에 `.exe`, `.msi`, `.html`이 들어 있습니다.
3. 태그를 `pixio-video-player-v2.1.0`처럼 붙여 푸시하면 Releases 페이지에 자동으로 올라갑니다.

워크플로우 파일은 저장소 루트의 `.github/workflows/pixio-video-player.yml`입니다.

빌드 중에 ffmpeg(LGPL 빌드)를 내려받아 동봉하므로 "H.264로 변환" 기능이 포함됩니다.

### 방법 B. Windows PC에서 직접 빌드

준비물: [Rust](https://rustup.rs) (stable), [Node.js 20+](https://nodejs.org), Visual Studio Build Tools(C++ 데스크톱 워크로드), WebView2 런타임(Windows 11은 기본 내장).

```powershell
npm i -g @tauri-apps/cli@^2
# 변환 기능을 넣으려면 ffmpeg.exe를 아래 이름으로 복사 (없으면 tauri.conf.json의 "externalBin" 줄을 지우고 빌드)
#   src-tauri\binaries\ffmpeg-x86_64-pc-windows-msvc.exe
tauri build
```

결과: `src-tauri\target\release\bundle\nsis\*.exe`, `...\msi\*.msi`

브라우저판만 필요하면 `python scripts\build_standalone.py` → `dist-html\Pixio Video Player.html`

## 2. 설치·배포 시 알아둘 점

- **SmartScreen 경고**: 코드 서명을 하지 않았으므로 첫 실행 때 "Windows의 PC 보호" 창이 뜹니다. **추가 정보 → 실행**으로 넘깁니다. 외부 배포까지 생각하면 회사 코드 서명 인증서로 서명하세요 (`src-tauri/tauri.conf.json`의 `bundle.windows.certificateThumbprint`).
- **파일 연결**: 설치하면 mp4, m4v, mov, webm, mkv, avi, ogv, ts, m2ts, wmv, flv, mpg, mpeg가 등록됩니다. 기본 프로그램으로 쓰려면 Windows 설정 → 앱 → 기본 앱에서 지정하거나, 파일 우클릭 → 연결 프로그램 → 항상 사용에서 고릅니다.
- **WebView2 런타임**: 설치 파일에 부트스트래퍼가 포함되어 없으면 자동 설치합니다.
- **설정 저장 위치**: `%LOCALAPPDATA%\com.hameeglobal.pixio.videoplayer\` (화면 분할, 옵션, 언어, 지난 재생 목록 경로). 영상 파일 자체는 복사하지 않습니다.

## 3. 코덱 안내 동작

재생 엔진은 Windows 내장 WebView2(Edge)입니다. 지원 범위는 Edge와 같습니다.

| 영상 코덱 | 동작 |
|---|---|
| H.264, VP8, VP9, AV1(최근 Windows) | 바로 재생 |
| HEVC(H.265) | 재생 불가 → "Microsoft Store 열기" 버튼으로 HEVC 비디오 확장(유료) 설치 안내, 또는 "H.264로 변환" |
| AV1(구형 Windows), MPEG-2 | Store 무료 확장 설치 안내 |
| MPEG-4 Part 2(DivX/Xvid), WMV, ProRes, MJPEG, DV | 설치로 해결 불가 → "H.264로 변환" 안내 |
| AC-3/E-AC-3/DTS/TrueHD 오디오 | 영상은 되나 소리 불가 → 변환 안내 |

파일을 추가하는 순간 미리 검사해 목록에 빨간 "재생 불가" 표시를 붙이고, 표시를 클릭하면 위 안내 창이 뜹니다. 재생 중에 실패한 파일은 건너뛰고 화면에 "원인 보기" 링크를 띄웁니다.

변환은 원본 옆에 `<이름>_h264.mp4`로 저장되며 원본은 그대로 둡니다. Windows 내장 인코더(h264_mf)를 먼저 쓰고 실패하면 소프트웨어 인코더로 다시 시도합니다.

## 4. 사용법 요약

- **설정 화면**: 왼쪽에서 화면 분할·옵션·언어 선택, 오른쪽 화면별 칸에 영상을 끌어다 놓거나 + 버튼으로 추가. 음악 파일을 떨어뜨리면 배경음악으로 들어갑니다.
- **플레이어**: 마우스를 움직이면 컨트롤이 나타나고 3초 뒤 사라집니다(모두 일시정지 중에는 유지). `?` 키로 단축키 목록.
  - **클릭**: 컨트롤이 떠 있으면 컨트롤만 숨기고, 숨어 있으면 클릭한 화면을 일시정지합니다. 다시 클릭하면 재생합니다. 모든 화면이 멈추면 배경음악도 멈춥니다.
  - **더블클릭**: 전체화면 / 해제. **Esc**: 열린 메뉴 닫기 → 전체화면 종료 → 크게 보기 해제 순서로 동작합니다.
  - **진행 막대**: 마우스를 올리거나 끌면 그 위치 장면을 미리보기로 보여줍니다.
  - **프레임 이동**: 각 화면 컨트롤의 ◀| / |▶ 버튼, 또는 `,` `.` 키(보이는 모든 화면). 누르면 일시정지되고, 시간은 1/100초까지 표시됩니다. 프레임 길이는 재생 중 실제 프레임 간격으로 계산하며, 재생 전이면 30fps로 봅니다.
  - **배속**: 위쪽 "전체 배속"은 모든 화면에 같은 배속을 적용합니다(화면별 설정도 덮어씀). 각 화면 컨트롤의 배속 선택은 그 화면에만 적용됩니다. 0.25×~2×.
  - **앱 전체화면**: 앱판은 창 자체를 전체화면으로 바꿉니다. "시작할 때 전체화면"도 자동 시작 때 그대로 동작합니다.
- **더블클릭으로 연 파일**: 기본값은 1화면으로 바로 재생. 설정의 "영상 파일을 열면 바로 재생"을 끄면 설정 화면에 목록만 넣습니다.
- **자동 시작**: "앱 실행 시 지난 목록 자동 재생"을 켜고, Windows 시작 프로그램에 앱 바로 가기를 넣으면 부팅 후 바로 재생됩니다.

## 5. 테스트

```bash
# 코덱 판별 (Rust, 의존성 없음)
cd src-tauri && cargo test codec
# 플레이어 동작 (Playwright + Chrome, 63개 시나리오)
python scripts/build_standalone.py && python tests/test_player.py
```

`tests/media/`의 샘플은 ffmpeg로 만든 1초짜리 파일입니다.

## 6. 폴더 구조

```
src/index.html                 플레이어 본체 (앱·브라우저 공용 소스)
src-tauri/                     Windows 앱 (Tauri 2)
  src/lib.rs                   파일 연결·단일 인스턴스·코덱 판별·ffmpeg 변환 명령
  src/codec.rs                 컨테이너·코덱 판별기
  tauri.conf.json              창·보안(CSP)·파일 연결·설치 옵션
  capabilities/default.json    웹뷰에 허용한 기능 (파일 선택, Store·HandBrake 링크 열기만)
scripts/build_standalone.py    브라우저판 생성 (스크립트 해시 CSP 삽입)
tests/                         테스트
(루트) .github/workflows/pixio-video-player.yml   Windows 설치 파일 자동 빌드
```

## 7. 보안

- 웹뷰 CSP: 자체 리소스와 로컬 영상(asset 프로토콜)만 허용, 외부 연결 차단.
- 웹뷰가 호출할 수 있는 네이티브 기능은 파일 선택 대화상자, 지정 URL(Microsoft Store, HandBrake) 열기, 코덱 판별, 변환 명령뿐입니다. 임의 명령 실행·파일 쓰기 권한은 주지 않았습니다.
- 브라우저판은 스크립트 SHA-256 해시로 잠겨 있어 파일이 변조되면 실행되지 않습니다.
- 파일명은 항상 텍스트로만 표시합니다(HTML 해석 안 함).
