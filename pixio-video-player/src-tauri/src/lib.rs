mod codec;

use std::path::{Path, PathBuf};
use std::sync::Mutex;
use tauri::{AppHandle, Emitter, Manager, State};
use tauri_plugin_shell::process::CommandEvent;
use tauri_plugin_shell::ShellExt;

const VIDEO_EXT: &[&str] = &["mp4", "m4v", "mov", "webm", "mkv", "avi", "ogv", "ts", "m2ts", "wmv", "flv", "mpg", "mpeg"];

/// 실행 인자로 넘어온 파일 (더블클릭·연결 프로그램·"보내기")
struct Launch(Mutex<Vec<String>>);

fn video_args<I: IntoIterator<Item = String>>(args: I) -> Vec<String> {
    args.into_iter()
        .skip(1)
        .filter(|a| !a.starts_with('-'))
        .filter(|a| {
            let p = Path::new(a);
            p.is_file()
                && p.extension()
                    .and_then(|e| e.to_str())
                    .map(|e| VIDEO_EXT.contains(&e.to_ascii_lowercase().as_str()))
                    .unwrap_or(false)
        })
        .map(|a| std::fs::canonicalize(&a).map(|p| strip_verbatim(&p)).unwrap_or(a))
        .collect()
}

/// `\\?\C:\…` 형태를 일반 경로로
fn strip_verbatim(p: &Path) -> String {
    let s = p.to_string_lossy().to_string();
    s.strip_prefix(r"\\?\").map(|x| x.to_string()).unwrap_or(s)
}

#[tauri::command]
fn launch_files(state: State<Launch>) -> Vec<String> {
    state.0.lock().map(|mut v| v.drain(..).collect()).unwrap_or_default()
}

#[tauri::command]
fn file_exists(path: String) -> bool {
    Path::new(&path).is_file()
}

#[tauri::command]
fn probe_codec(path: String) -> Result<codec::MediaInfo, String> {
    codec::probe(&path).map_err(|e| e.to_string())
}

#[tauri::command]
fn ffmpeg_available(app: AppHandle) -> bool {
    app.shell().sidecar("ffmpeg").is_ok()
}

fn parse_ts(s: &str) -> Option<f64> {
    // HH:MM:SS.xx
    let mut it = s.trim().split(':');
    let h: f64 = it.next()?.parse().ok()?;
    let m: f64 = it.next()?.parse().ok()?;
    let sec: f64 = it.next()?.parse().ok()?;
    Some(h * 3600.0 + m * 60.0 + sec)
}

async fn run_ffmpeg(app: &AppHandle, args: &[String], src: &str) -> Result<(), String> {
    let cmd = app.shell().sidecar("ffmpeg").map_err(|e| format!("ffmpeg sidecar not found: {e}"))?;
    let (mut rx, _child) = cmd.args(args).spawn().map_err(|e| format!("ffmpeg spawn failed: {e}"))?;
    let mut duration = 0f64;
    let mut log = String::new();
    while let Some(ev) = rx.recv().await {
        match ev {
            CommandEvent::Stderr(b) | CommandEvent::Stdout(b) => {
                let s = String::from_utf8_lossy(&b).to_string();
                if duration == 0.0 {
                    if let Some(i) = s.find("Duration: ") {
                        duration = parse_ts(&s[i + 10..(i + 21).min(s.len())]).unwrap_or(0.0);
                    }
                }
                if let Some(i) = s.rfind("time=") {
                    if let Some(tm) = parse_ts(&s[i + 5..(i + 16).min(s.len())]) {
                        if duration > 0.0 {
                            let pct = ((tm / duration) * 100.0).clamp(0.0, 99.0).round() as u32;
                            let _ = app.emit("convert-progress", serde_json::json!({ "path": src, "percent": pct }));
                        }
                    }
                }
                if log.len() < 20_000 { log.push_str(&s); }
            }
            CommandEvent::Terminated(p) => {
                return if p.code == Some(0) { Ok(()) } else { Err(last_lines(&log)) };
            }
            CommandEvent::Error(e) => return Err(e),
            _ => {}
        }
    }
    Err("ffmpeg ended unexpectedly".into())
}

fn last_lines(log: &str) -> String {
    log.lines().rev().filter(|l| !l.trim().is_empty()).take(3).collect::<Vec<_>>().into_iter().rev().collect::<Vec<_>>().join(" | ")
}

/// 재생 불가 파일을 H.264/AAC MP4로 변환. 원본 옆에 `<이름>_h264.mp4`로 저장.
#[tauri::command]
async fn convert_h264(app: AppHandle, path: String) -> Result<String, String> {
    let src = PathBuf::from(&path);
    if !src.is_file() { return Err("source file not found".into()); }
    let stem = src.file_stem().and_then(|s| s.to_str()).unwrap_or("video");
    let mut out = src.with_file_name(format!("{stem}_h264.mp4"));
    let mut n = 1;
    while out.exists() { out = src.with_file_name(format!("{stem}_h264 ({n}).mp4")); n += 1; }
    let out_s = out.to_string_lossy().to_string();

    let common = |enc: &str| -> Vec<String> {
        let mut a: Vec<String> = ["-y", "-hide_banner", "-nostdin", "-i", &path, "-map", "0:v:0", "-map", "0:a:0?", "-sn", "-dn",
            "-c:v", enc, "-pix_fmt", "yuv420p", "-vf", "scale=trunc(iw/2)*2:trunc(ih/2)*2"]
            .iter().map(|s| s.to_string()).collect();
        if enc == "h264_mf" { a.extend(["-rate_control", "quality", "-quality", "70", "-b:v", "8M"].iter().map(|s| s.to_string())); }
        else { a.extend(["-crf", "20", "-preset", "medium"].iter().map(|s| s.to_string())); }
        a.extend(["-c:a", "aac", "-b:a", "192k", "-movflags", "+faststart", &out_s].iter().map(|s| s.to_string()));
        a
    };
    // 1순위: Windows Media Foundation 하드웨어/OS 인코더, 2순위: libx264
    match run_ffmpeg(&app, &common("h264_mf"), &path).await {
        Ok(()) => return Ok(out_s),
        Err(e1) => {
            let _ = std::fs::remove_file(&out);
            match run_ffmpeg(&app, &common("libx264"), &path).await {
                Ok(()) => Ok(out_s),
                Err(e2) => { let _ = std::fs::remove_file(&out); Err(format!("{e1} // {e2}")) }
            }
        }
    }
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .plugin(tauri_plugin_single_instance::init(|app, argv, _cwd| {
            // 이미 실행 중일 때 다른 파일을 더블클릭하면 기존 창으로 전달
            let files = video_args(argv);
            if let Some(w) = app.get_webview_window("main") {
                let _ = w.unminimize();
                let _ = w.set_focus();
                if !files.is_empty() { let _ = w.emit("open-files", files); }
            }
        }))
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_opener::init())
        .plugin(tauri_plugin_shell::init())
        .manage(Launch(Mutex::new(video_args(std::env::args()))))
        .invoke_handler(tauri::generate_handler![launch_files, file_exists, probe_codec, ffmpeg_available, convert_h264])
        .run(tauri::generate_context!())
        .expect("error while running Pixio Video Player");
}
