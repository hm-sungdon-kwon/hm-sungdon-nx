# ffmpeg sidecar

변환 기능("H.264로 변환")에 쓰는 ffmpeg 실행 파일을 이 폴더에 둡니다.
GitHub Actions 빌드는 자동으로 내려받아 배치하므로 수동 빌드 때만 필요합니다.

파일 이름은 반드시 대상 플랫폼 triple을 붙여야 합니다.

- Windows x64: `ffmpeg-x86_64-pc-windows-msvc.exe`

권장 빌드: BtbN FFmpeg-Builds의 `ffmpeg-master-latest-win64-lgpl.zip` (LGPL, 상용 배포 가능)
https://github.com/BtbN/FFmpeg-Builds/releases

이 파일이 없으면 앱은 정상 동작하되 변환 버튼 대신 HandBrake 안내가 표시됩니다.
