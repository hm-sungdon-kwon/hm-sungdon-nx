//! 영상 파일의 컨테이너·코덱을 외부 라이브러리 없이 판별한다.
//! 재생 실패 시 사용자에게 "왜 안 되는지, 무엇을 설치/변환해야 하는지" 안내하는 용도이므로
//! 완전한 파서가 아니라 헤더만 읽는 가벼운 판별기다.

use std::fs::File;
use std::io::{Read, Seek, SeekFrom};
use std::path::Path;

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
pub struct MediaInfo {
    /// mp4 | mov | mkv | webm | avi | asf | flv | mpeg-ts | mpeg-ps | ogg | unknown
    pub container: String,
    /// h264 | hevc | av1 | vp9 | vp8 | mpeg4 | mpeg2 | mpeg1 | prores | wmv | mjpeg | theora | dv | h263 | dnxhd | 알 수 없으면 None
    pub video: Option<String>,
    /// aac | mp3 | ac3 | eac3 | dts | truehd | opus | vorbis | flac | pcm | wma | alac | "none"(오디오 없음) | 알 수 없으면 None
    pub audio: Option<String>,
}

const SCAN_LIMIT: usize = 6 * 1024 * 1024;

pub fn probe(path: &str) -> std::io::Result<MediaInfo> {
    let mut f = File::open(Path::new(path))?;
    let len = f.metadata()?.len();
    let mut head = vec![0u8; 16.min(len as usize)];
    f.read_exact(&mut head)?;
    f.seek(SeekFrom::Start(0))?;

    if head.len() >= 12 && &head[4..8] == b"ftyp" {
        return probe_mp4(&mut f, len, &head[8..12]);
    }
    if head.len() >= 8 && (&head[4..8] == b"moov" || &head[4..8] == b"mdat" || &head[4..8] == b"wide" || &head[4..8] == b"skip") {
        return probe_mp4(&mut f, len, b"qt  ");
    }
    if head.starts_with(&[0x1A, 0x45, 0xDF, 0xA3]) {
        return Ok(probe_matroska(&mut f, len));
    }
    if head.starts_with(b"RIFF") && head.len() >= 12 && &head[8..12] == b"AVI " {
        return Ok(probe_avi(&mut f, len));
    }
    if head.starts_with(&[0x30, 0x26, 0xB2, 0x75, 0x8E, 0x66, 0xCF, 0x11]) {
        return Ok(probe_asf(&mut f, len));
    }
    if head.starts_with(b"FLV") {
        return Ok(MediaInfo { container: "flv".into(), video: None, audio: None });
    }
    if head.starts_with(b"OggS") {
        return Ok(probe_ogg(&mut f, len));
    }
    if head.first() == Some(&0x47) && len >= 376 {
        let mut b = vec![0u8; 376.min(len as usize)];
        f.read_exact(&mut b)?;
        if b.get(188) == Some(&0x47) {
            return Ok(MediaInfo { container: "mpeg-ts".into(), video: None, audio: None });
        }
    }
    if head.starts_with(&[0x00, 0x00, 0x01, 0xBA]) {
        return Ok(MediaInfo { container: "mpeg-ps".into(), video: Some("mpeg2".into()), audio: None });
    }
    Ok(MediaInfo { container: "unknown".into(), video: None, audio: None })
}

fn read_at(f: &mut File, off: u64, n: usize) -> std::io::Result<Vec<u8>> {
    f.seek(SeekFrom::Start(off))?;
    let mut b = vec![0u8; n];
    let got = f.read(&mut b)?;
    b.truncate(got);
    Ok(b)
}
fn be32(b: &[u8], i: usize) -> u64 {
    if i + 4 > b.len() { return 0; }
    u32::from_be_bytes([b[i], b[i + 1], b[i + 2], b[i + 3]]) as u64
}
fn be64(b: &[u8], i: usize) -> u64 {
    if i + 8 > b.len() { return 0; }
    u64::from_be_bytes([b[i], b[i + 1], b[i + 2], b[i + 3], b[i + 4], b[i + 5], b[i + 6], b[i + 7]])
}

/* ---------------- MP4 / MOV ---------------- */
fn probe_mp4(f: &mut File, len: u64, brand: &[u8]) -> std::io::Result<MediaInfo> {
    let container = if brand == b"qt  " { "mov" } else { "mp4" }.to_string();
    // 최상위 박스를 순회하며 moov를 찾는다 (moov가 파일 끝에 있는 경우도 처리)
    let mut off = 0u64;
    let mut moov: Option<Vec<u8>> = None;
    while off + 8 <= len {
        let h = read_at(f, off, 16)?;
        if h.len() < 8 { break; }
        let mut size = be32(&h, 0);
        let typ = &h[4..8];
        let mut hdr = 8u64;
        if size == 1 { size = be64(&h, 8); hdr = 16; }
        if size == 0 { size = len - off; }
        if size < hdr { break; }
        if typ == b"moov" {
            let n = (size as usize).min(SCAN_LIMIT);
            moov = Some(read_at(f, off, n)?);
            break;
        }
        off += size;
    }
    let mut info = MediaInfo { container, video: None, audio: None };
    let Some(moov) = moov else { return Ok(info) };
    let mut vcodecs = Vec::new();
    let mut acodecs = Vec::new();
    walk_boxes(&moov[8..], &mut |typ, body| {
        if typ == b"trak" { collect_trak(body, &mut vcodecs, &mut acodecs); }
    });
    info.video = vcodecs.first().cloned();
    info.audio = Some(acodecs.first().cloned().unwrap_or_else(|| "none".into()));
    Ok(info)
}

fn walk_boxes(buf: &[u8], cb: &mut dyn FnMut(&[u8], &[u8])) {
    let mut i = 0usize;
    while i + 8 <= buf.len() {
        let mut size = be32(buf, i) as usize;
        let typ = &buf[i + 4..i + 8];
        let mut hdr = 8;
        if size == 1 { size = be64(buf, i + 8) as usize; hdr = 16; }
        if size == 0 { size = buf.len() - i; }
        if size < hdr || i + size > buf.len() { break; }
        cb(typ, &buf[i + hdr..i + size]);
        i += size;
    }
}

fn collect_trak(trak: &[u8], v: &mut Vec<String>, a: &mut Vec<String>) {
    let mut handler = [0u8; 4];
    let mut entries: Vec<[u8; 4]> = Vec::new();
    walk_boxes(trak, &mut |t, body| {
        if t == b"mdia" {
            walk_boxes(body, &mut |t2, b2| {
                if t2 == b"hdlr" && b2.len() >= 12 { handler.copy_from_slice(&b2[8..12]); }
                if t2 == b"minf" {
                    walk_boxes(b2, &mut |t3, b3| {
                        if t3 == b"stbl" {
                            walk_boxes(b3, &mut |t4, b4| {
                                if t4 == b"stsd" && b4.len() >= 16 {
                                    // version(1) flags(3) entry_count(4) 다음부터 샘플 엔트리
                                    let mut e = [0u8; 4];
                                    e.copy_from_slice(&b4[12..16]);
                                    entries.push(e);
                                }
                            });
                        }
                    });
                }
            });
        }
    });
    let Some(e) = entries.first() else { return };
    let fourcc = String::from_utf8_lossy(e).to_string();
    let id = map_fourcc(&fourcc);
    match &handler {
        b"vide" => v.push(id),
        b"soun" => a.push(id),
        _ => { if is_video_fourcc(&fourcc) { v.push(id) } else if is_audio_fourcc(&fourcc) { a.push(id) } }
    }
}

fn is_video_fourcc(c: &str) -> bool {
    matches!(c, "avc1" | "avc3" | "hvc1" | "hev1" | "dvh1" | "dvhe" | "av01" | "vp09" | "vp08" | "mp4v" | "ap4h" | "ap4x" | "apch" | "apcn" | "apcs" | "apco" | "mjpa" | "mjpb" | "jpeg" | "s263" | "h263" | "dvc " | "dvcp" | "dvhp" | "AVdn" | "AVdh" | "xd5c" | "mp2v" | "mpeg" | "cvid" | "png " | "rle ")
}
fn is_audio_fourcc(c: &str) -> bool {
    matches!(c, "mp4a" | "ac-3" | "ec-3" | "alac" | "Opus" | "fLaC" | "twos" | "sowt" | "lpcm" | "in24" | "in32" | "fl32" | "fl64" | "samr" | "sawb" | ".mp3" | "dtsc" | "dtsh" | "dtsl" | "dtse" | "mlpa" | "ulaw" | "alaw" | "ima4")
}
fn map_fourcc(c: &str) -> String {
    match c {
        "avc1" | "avc3" => "h264",
        "hvc1" | "hev1" | "dvh1" | "dvhe" => "hevc",
        "av01" => "av1",
        "vp09" => "vp9",
        "vp08" => "vp8",
        "mp4v" => "mpeg4",
        "mp2v" | "mpeg" => "mpeg2",
        "ap4h" | "ap4x" | "apch" | "apcn" | "apcs" | "apco" => "prores",
        "mjpa" | "mjpb" | "jpeg" => "mjpeg",
        "s263" | "h263" => "h263",
        "dvc " | "dvcp" | "dvhp" => "dv",
        "AVdn" | "AVdh" => "dnxhd",
        "mp4a" => "aac",
        ".mp3" => "mp3",
        "ac-3" => "ac3",
        "ec-3" => "eac3",
        "dtsc" | "dtsh" | "dtsl" | "dtse" => "dts",
        "mlpa" => "truehd",
        "alac" => "alac",
        "Opus" => "opus",
        "fLaC" => "flac",
        "twos" | "sowt" | "lpcm" | "in24" | "in32" | "fl32" | "fl64" | "ulaw" | "alaw" | "ima4" => "pcm",
        other => return other.trim().to_lowercase(),
    }
    .to_string()
}

/* ---------------- Matroska / WebM ---------------- */
fn probe_matroska(f: &mut File, len: u64) -> MediaInfo {
    let buf = read_at(f, 0, (len as usize).min(SCAN_LIMIT)).unwrap_or_default();
    let container = if find(&buf, b"webm").is_some() && find(&buf, b"matroska").is_none() { "webm" } else { "mkv" };
    // CodecID는 ASCII 문자열로 들어 있어 스캔으로 충분하다
    const VIDEO: &[(&[u8], &str)] = &[
        (b"V_MPEG4/ISO/AVC", "h264"), (b"V_MPEGH/ISO/HEVC", "hevc"), (b"V_AV1", "av1"), (b"V_VP9", "vp9"), (b"V_VP8", "vp8"),
        (b"V_MPEG4/ISO/ASP", "mpeg4"), (b"V_MPEG4/ISO/SP", "mpeg4"), (b"V_MPEG4/MS/V3", "mpeg4"), (b"V_MS/VFW/FOURCC", "mpeg4"),
        (b"V_MPEG2", "mpeg2"), (b"V_MPEG1", "mpeg1"), (b"V_PRORES", "prores"), (b"V_THEORA", "theora"), (b"V_MJPEG", "mjpeg"), (b"V_DNXHD", "dnxhd"),
    ];
    const AUDIO: &[(&[u8], &str)] = &[
        (b"A_AAC", "aac"), (b"A_MPEG/L3", "mp3"), (b"A_MPEG/L2", "mp3"), (b"A_AC3", "ac3"), (b"A_EAC3", "eac3"), (b"A_DTS", "dts"), (b"A_TRUEHD", "truehd"),
        (b"A_OPUS", "opus"), (b"A_VORBIS", "vorbis"), (b"A_FLAC", "flac"), (b"A_PCM", "pcm"), (b"A_ALAC", "alac"), (b"A_MS/ACM", "wma"),
    ];
    let first = |tbl: &[(&[u8], &str)]| -> Option<String> {
        tbl.iter().filter_map(|(k, v)| find(&buf, k).map(|p| (p, *v))).min_by_key(|(p, _)| *p).map(|(_, v)| v.to_string())
    };
    let video = first(VIDEO);
    let audio = first(AUDIO).or_else(|| if video.is_some() { Some("none".into()) } else { None });
    MediaInfo { container: container.into(), video, audio }
}

/* ---------------- AVI ---------------- */
fn probe_avi(f: &mut File, len: u64) -> MediaInfo {
    let buf = read_at(f, 0, (len as usize).min(1024 * 1024)).unwrap_or_default();
    let mut video = None;
    let mut audio = None;
    // 'strh' 청크: fccType(4) fccHandler(4) …  / 'strf'(video): BITMAPINFOHEADER의 biCompression(+16)
    let mut i = 0;
    while let Some(p) = find(&buf[i..], b"strh") {
        let s = i + p;
        if s + 16 > buf.len() { break; }
        let fcc_type = &buf[s + 8..s + 12];
        let handler = String::from_utf8_lossy(&buf[s + 12..s + 16]).to_string();
        if fcc_type == b"vids" && video.is_none() {
            let mut id = map_avi_video(&handler);
            if id.is_none() {
                if let Some(q) = find(&buf[s..], b"strf") {
                    let c = s + q + 8 + 16;
                    if c + 4 <= buf.len() { id = map_avi_video(&String::from_utf8_lossy(&buf[c..c + 4])); }
                }
            }
            video = Some(id.unwrap_or_else(|| "mpeg4".into()));
        } else if fcc_type == b"auds" && audio.is_none() {
            if let Some(q) = find(&buf[s..], b"strf") {
                let c = s + q + 8;
                if c + 2 <= buf.len() {
                    let tag = u16::from_le_bytes([buf[c], buf[c + 1]]);
                    audio = Some(match tag { 0x0001 | 0x0003 => "pcm", 0x0055 => "mp3", 0x2000 => "ac3", 0x00FF => "aac", 0x0161 | 0x0162 | 0x0163 => "wma", 0x2001 => "dts", _ => "unknown" }.to_string());
                }
            }
        }
        i = s + 4;
    }
    if video.is_some() && audio.is_none() { audio = Some("none".into()); }
    MediaInfo { container: "avi".into(), video, audio }
}
fn map_avi_video(h: &str) -> Option<String> {
    let u = h.to_ascii_uppercase();
    Some(match u.as_str() {
        "H264" | "X264" | "AVC1" | "DAVC" => "h264",
        "HEVC" | "H265" | "X265" | "HVC1" => "hevc",
        "XVID" | "DIVX" | "DX50" | "FMP4" | "MP4V" | "DIV3" | "DIV4" | "DIV5" | "MP43" | "MP42" | "3IV2" => "mpeg4",
        "MJPG" | "JPEG" => "mjpeg",
        "MPG2" | "MPEG" => "mpeg2",
        "DVSD" | "DVHD" => "dv",
        "VP80" => "vp8", "VP90" => "vp9", "AV01" => "av1",
        "WMV1" | "WMV2" | "WMV3" | "WVC1" => "wmv",
        _ => return None,
    }.into())
}

/* ---------------- ASF (WMV/WMA) ---------------- */
fn probe_asf(f: &mut File, len: u64) -> MediaInfo {
    let buf = read_at(f, 0, (len as usize).min(1024 * 1024)).unwrap_or_default();
    let video = if find(&buf, b"WVC1").is_some() || find(&buf, b"WMV3").is_some() || find(&buf, b"WMV2").is_some() || find(&buf, b"WMV1").is_some() { Some("wmv".to_string()) } else { None };
    MediaInfo { container: "asf".into(), video, audio: Some("wma".into()) }
}

/* ---------------- Ogg ---------------- */
fn probe_ogg(f: &mut File, len: u64) -> MediaInfo {
    let buf = read_at(f, 0, (len as usize).min(512 * 1024)).unwrap_or_default();
    let video = if find(&buf, b"theora").is_some() { Some("theora".to_string()) } else { None };
    let audio = if find(&buf, b"vorbis").is_some() { Some("vorbis".to_string()) } else if find(&buf, b"OpusHead").is_some() { Some("opus".to_string()) } else if find(&buf, b"FLAC").is_some() { Some("flac".to_string()) } else if video.is_some() { Some("none".into()) } else { None };
    MediaInfo { container: "ogg".into(), video, audio }
}

fn find(hay: &[u8], needle: &[u8]) -> Option<usize> {
    if needle.is_empty() || hay.len() < needle.len() { return None; }
    hay.windows(needle.len()).position(|w| w == needle)
}

#[cfg(test)]
mod tests {
    use super::*;
    fn p(name: &str) -> MediaInfo {
        let path = std::env::var("PIXIO_TEST_MEDIA").unwrap_or_else(|_| "tests/media".into());
        probe(&format!("{path}/{name}")).expect("probe")
    }
    #[test] fn mp4_h264() { let i = p("h264_aac.mp4"); assert_eq!(i.container, "mp4"); assert_eq!(i.video.as_deref(), Some("h264")); assert_eq!(i.audio.as_deref(), Some("aac")); }
    #[test] fn mp4_hevc() { let i = p("hevc.mp4"); assert_eq!(i.video.as_deref(), Some("hevc")); }
    #[test] fn mov_prores() { let i = p("prores.mov"); assert_eq!(i.container, "mov"); assert_eq!(i.video.as_deref(), Some("prores")); assert_eq!(i.audio.as_deref(), Some("pcm")); }
    #[test] fn mkv_h264_ac3() { let i = p("h264_ac3.mkv"); assert_eq!(i.container, "mkv"); assert_eq!(i.video.as_deref(), Some("h264")); assert_eq!(i.audio.as_deref(), Some("ac3")); }
    #[test] fn webm_vp9() { let i = p("vp9.webm"); assert_eq!(i.container, "webm"); assert_eq!(i.video.as_deref(), Some("vp9")); assert_eq!(i.audio.as_deref(), Some("opus")); }
    #[test] fn avi_xvid() { let i = p("xvid.avi"); assert_eq!(i.container, "avi"); assert_eq!(i.video.as_deref(), Some("mpeg4")); assert_eq!(i.audio.as_deref(), Some("mp3")); }
    #[test] fn asf_wmv() { let i = p("wmv.wmv"); assert_eq!(i.container, "asf"); assert_eq!(i.video.as_deref(), Some("wmv")); }
    #[test] fn mp4_moov_at_end() { let i = p("h264_noFaststart.mp4"); assert_eq!(i.video.as_deref(), Some("h264")); }
    #[test] fn garbage() { let i = p("garbage.mp4"); assert_eq!(i.container, "unknown"); }
    #[test] fn ts_h264() { let i = p("h264.ts"); assert_eq!(i.container, "mpeg-ts"); }
}
