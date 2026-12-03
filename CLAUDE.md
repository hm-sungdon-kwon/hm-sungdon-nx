# hm-sungdon-nx

권성돈(하미글로벌 NX사업부 Product 1팀, QC/QA·CS) 업무용 저장소. 프로젝트마다 최상위 폴더를 나눈다.
응답과 문서는 한국어, 업무 결과물은 '~습니다'체. 커밋 메시지는 영어로 써도 된다.

## pixio-video-player/

매장·전시·사무실 디스플레이용 멀티 스크린 영상 플레이어. 현재 v2.1.0.
상세 사용·빌드 방법은 `pixio-video-player/README.md`.

### 구조
- `src/index.html` — 플레이어 본체. 앱과 브라우저판이 공유하는 단일 소스(HTML+CSS+JS 한 파일, 외부 의존 없음).
  `window.__TAURI__`가 있으면 앱 모드(`IS_APP`), 없으면 브라우저 모드로 동작한다.
- `src-tauri/` — Windows 앱(Tauri 2, Rust).
  - `src/lib.rs`: 실행 인자로 받은 파일(`launch_files`), 단일 인스턴스(`open-files` 이벤트), `probe_codec`, `convert_h264`(ffmpeg sidecar, h264_mf → libx264 순서), `file_exists`
  - `src/codec.rs`: 의존성 없는 컨테이너·코덱 판별기(MP4/MOV, MKV/WebM, AVI, ASF, Ogg, TS, PS)
  - `tauri.conf.json`: CSP, 파일 연결 13개 확장자, NSIS/MSI, WebView2 부트스트래퍼, ffmpeg externalBin
  - `capabilities/default.json`: 웹뷰 권한 최소화(파일 선택, Store·HandBrake URL 열기만)
- `scripts/build_standalone.py` — `src/index.html`에 스크립트 SHA-256 해시 CSP를 넣어 `dist-html/Pixio Video Player.html` 생성.
  **index.html의 `<script>`를 고치면 브라우저판은 반드시 이 스크립트로 다시 만들어야 한다**(해시 불일치 시 실행 안 됨).
- `tests/test_player.py` — Playwright(Chrome) 63개 시나리오. 브라우저판 + `__TAURI__` 모의 객체로 앱 모드 검증.
- `tests/media/` — ffmpeg로 만든 1초 샘플(코덱 판별·재생 테스트용).
- 빌드: 루트 `.github/workflows/pixio-video-player.yml` (windows-latest, ffmpeg LGPL 자동 동봉). `pixio-video-player/**` 변경 푸시 시 자동 실행, 태그 `pixio-video-player-v*`면 Release 생성.

### 테스트
```bash
cd pixio-video-player
python scripts/build_standalone.py
python tests/test_player.py          # 63/63 통과 상태 (CHROME 환경변수로 브라우저 경로 지정 가능)
cd src-tauri && cargo test codec     # 코덱 판별 10/10 통과 상태
```

### 사용자가 정한 사항 (바꾸지 말 것)
- 제품명 **Pixio Video Player**, 기본 언어 **한국어**, 지원 언어 한·영·중·일(I18N 객체에 4개 모두 추가해야 함)
- 화면 사이 경계선 없음(grid gap 0), 레이아웃 10종(가로 3·4칸 포함)
- "영상 가운데로 붙이기"(object-position으로 각 칸 영상을 중앙 쪽에 붙임), 재생 중 영상 교체 메뉴
- 디자인: 짙은 회색 바탕 + 앰버(#e3a72f) 단일 강조색, 화려한 색·불필요한 음영 지양, 맑은 고딕 우선
- 재생 불가 코덱은 상용 플레이어처럼 원인과 해결(Store 확장 설치 / H.264 변환)을 안내
- 보안 고려 필수: CSP 유지, 파일명은 textContent로만 삽입, 웹뷰 권한 최소
- 화면 클릭: 컨트롤이 떠 있으면 컨트롤만 숨김, 숨어 있으면 클릭한 화면 일시정지/재생. 컨트롤은 마우스 이동(12px 이상)으로 표시. 더블클릭 = 전체화면 토글(첫 클릭은 250ms 대기 후 처리)
- Esc: 메뉴 닫기 → 전체화면 종료 → 크게 보기 해제. 앱은 창 전체화면(`getCurrentWindow().setFullscreen`)을 씀
- 진행 막대 미리보기, 프레임 이동(버튼, `,` `.` 키), 전체 배속 + 화면별 배속

### 진행 경과
- 2026-11-13 단일 HTML 플레이어 최적화 → v3 개편(분할·i18n·재생 제어) → 경계선 제거·가로 분할·교체 메뉴·가운데 붙이기 → 이름 변경·CSP
- 2026-11-16 Tauri 앱 전환(파일 연결, 코덱 안내·변환, 세션 복원, 자동 시작), GitHub Actions 빌드 성공
- 2026-12-01 이 저장소로 이전, Actions 빌드 성공(run 46547590349)
- 2026-12-03 v2.1.0: 클릭 일시정지·더블클릭 전체화면·Esc 전체화면 종료(앱은 창 전체화면으로 전환), 진행 막대 미리보기, 프레임 이동, 화면별 배속. 다음 영상으로 넘어갈 때 배속이 1배로 돌아가던 문제 수정(defaultPlaybackRate)

### 남은 일
1. **코드 서명**: Windows 11 스마트 앱 컨트롤이 서명 없는 exe를 차단함(예외 허용 불가). 회사 명의 Azure Trusted Signing 계정이 준비되면 워크플로우에 서명 단계 추가.
   임시로는 테스트 PC에서 스마트 앱 컨트롤을 끄면 실행됨(끄면 재설치 전까지 다시 켤 수 없으므로 전산 담당 확인 후).
2. 실제 Windows에서 확인 필요: 파일 더블클릭 연결, HEVC 촬영본 안내 창, "H.264로 변환" 완료까지, v2.1.0의 창 전체화면·Esc 해제. Tauri 쪽은 CI 빌드만 통과했고 실기기 실행은 아직 미확인.
3. 릴리스 보관: `pixio-video-player-v2.1.0` 태그 푸시(Actions 아티팩트는 90일 후 만료).
