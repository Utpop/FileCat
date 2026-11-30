//! 按文件**内容**识别真实类型，给「扩展名纠错」规则用。
//!
//! 只读文件头几十个字节，不解析元数据、不解压、不联网 —— 这一步发生在改名
//! 循环里，慢一次就是几千次慢。识别不出就原样放过，绝不猜。
//!
//! `accepts()` 才是关键：容器格式（zip / 3mf / matroska…）下面挂着几十种扩展名，
//! 见到 PK\x03\x04 就把 .docx 改成 .zip 是灾难。所以每种类型都带一张「可接受
//! 扩展名」表，只有当前扩展名不在表里时才动手 —— 这正是 压缩包.jpg → .zip 的判据。

use std::io::Read;

/// 读文件头时最多看多少字节。
const HEAD_BYTES: usize = 64;

fn head(path: &str) -> Vec<u8> {
    let mut file = match std::fs::File::open(path) {
        Ok(f) => f,
        Err(_) => return Vec::new(),
    };
    let mut buf = vec![0u8; HEAD_BYTES];
    let mut got = 0usize;
    loop {
        match file.read(&mut buf[got..]) {
            Ok(0) => break,
            Ok(n) => {
                got += n;
                if got >= HEAD_BYTES {
                    break;
                }
            }
            Err(_) => return Vec::new(),
        }
    }
    buf.truncate(got);
    buf
}

fn starts_with(data: &[u8], sig: &[u8]) -> bool {
    data.len() >= sig.len() && &data[..sig.len()] == sig
}

fn at(data: &[u8], offset: usize, sig: &[u8]) -> bool {
    data.len() >= offset + sig.len() && &data[offset..offset + sig.len()] == sig
}

/// 每种类型「本来就该长这样」的扩展名（小写、不含点）。
fn accepted_exts(kind: &str) -> &'static [&'static str] {
    match kind {
        // Office / OpenDocument / 电子书 / 安装包本质都是 zip 容器
        "zip" => &[
            "zip", "docx", "docm", "xlsx", "xlsm", "pptx", "pptm", "odt", "ods", "odp",
            "jar", "apk", "aar", "epub", "cbz", "xpi", "vsix", "whl", "ipa", "kmz", "3mf",
            "sketch", "fig",
        ],
        "rar" => &["rar", "cbr"],
        "7z" => &["7z"],
        "gz" => &["gz", "tgz"],
        "bz2" => &["bz2", "tbz2"],
        "xz" => &["xz", "txz"],
        "pdf" => &["pdf"],
        "png" => &["png"],
        "jpg" => &["jpg", "jpeg", "jpe", "jfif", "jfi"],
        "gif" => &["gif"],
        "webp" => &["webp"],
        "bmp" => &["bmp", "dib"],
        "tif" => &["tif", "tiff"],
        "ico" => &["ico"],
        "psd" => &["psd"],
        "heic" => &["heic", "heif"],
        "avif" => &["avif"],
        // ISO-BMFF 家族：mp4 / mov / 3gp 共用 ftyp
        "mp4" => &["mp4", "m4v", "m4a", "mov", "3gp", "3g2", "f4v", "m4b"],
        // Matroska 家族：mkv / webm 同源
        "mkv" => &["mkv", "webm", "mka"],
        "avi" => &["avi"],
        "flv" => &["flv"],
        "wmv" => &["wmv", "asf"],
        "mp3" => &["mp3", "mp2"],
        "flac" => &["flac"],
        "wav" => &["wav"],
        "ogg" => &["ogg", "oga", "opus", "ogv"],
        "aac" => &["aac"],
        "exe" => &["exe", "dll", "sys", "ocx", "cpl", "scr", "efi"],
        "iso" => &["iso", "img"],
        "sqlite" => &["sqlite", "sqlite3", "db", "db3"],
        "woff" => &["woff"],
        "woff2" => &["woff2"],
        "ttf" => &["ttf"],
        "otf" => &["otf"],
        _ => &[],
    }
}

/// 识别真实类型，返回规范扩展名（不含点）。识别不出返回 None。
///
/// 顺序有讲究：先认结构最强的魔数，再认弱的。同一个 ftyp 盒子既可能是 mp4
/// 也可能是 heic/avif，按 brand 再分一次，否则一张 HEIC 会被改判成 mp4。
pub fn detect(path: &str) -> Option<&'static str> {
    let data = head(path);
    if data.is_empty() {
        return None;
    }
    if starts_with(&data, b"PK\x03\x04") || starts_with(&data, b"PK\x05\x06")
        || starts_with(&data, b"PK\x07\x08")
    {
        return Some("zip");
    }
    if starts_with(&data, b"Rar!\x1a\x07") {
        return Some("rar");
    }
    if starts_with(&data, b"7z\xbc\xaf\x27\x1c") {
        return Some("7z");
    }
    if starts_with(&data, b"\x1f\x8b") {
        return Some("gz");
    }
    if starts_with(&data, b"BZh") {
        return Some("bz2");
    }
    if starts_with(&data, b"\xfd7zXZ\x00") {
        return Some("xz");
    }
    if starts_with(&data, b"%PDF") {
        return Some("pdf");
    }
    if starts_with(&data, b"\x89PNG\r\n\x1a\n") {
        return Some("png");
    }
    if starts_with(&data, b"\xff\xd8\xff") {
        return Some("jpg");
    }
    if starts_with(&data, b"GIF87a") || starts_with(&data, b"GIF89a") {
        return Some("gif");
    }
    if starts_with(&data, b"RIFF") {
        if at(&data, 8, b"WEBP") {
            return Some("webp");
        }
        if at(&data, 8, b"WAVE") {
            return Some("wav");
        }
        if at(&data, 8, b"AVI ") {
            return Some("avi");
        }
    }
    if starts_with(&data, b"BM") && data.len() >= 14 {
        return Some("bmp");
    }
    if starts_with(&data, b"II*\x00") || starts_with(&data, b"MM\x00*") {
        return Some("tif");
    }
    if starts_with(&data, b"\x00\x00\x01\x00") {
        return Some("ico");
    }
    if starts_with(&data, b"8BPS") {
        return Some("psd");
    }
    if at(&data, 4, b"ftyp") && data.len() >= 12 {
        let brand = &data[8..12];
        if brand == b"heic" || brand == b"heix" || brand == b"hevc" || brand == b"heim"
            || brand == b"heis" || brand == b"mif1" || brand == b"msf1"
        {
            return Some("heic");
        }
        if brand == b"avif" || brand == b"avis" {
            return Some("avif");
        }
        return Some("mp4");
    }
    if starts_with(&data, b"\x1aE\xdf\xa3") {
        return Some("mkv");
    }
    if starts_with(&data, b"FLV\x01") {
        return Some("flv");
    }
    if starts_with(&data, b"\x30\x26\xb2\x75\x8e\x66\xcf\x11") {
        return Some("wmv");
    }
    if starts_with(&data, b"ID3") {
        return Some("mp3");
    }
    if data.len() >= 2 && data[0] == 0xff && (data[1] & 0xE0) == 0xE0 {
        // MPEG 音频帧同步字：0xFFEx。图层位为 0 的按 AAC 认。
        if (data[1] & 0x06) == 0 {
            return Some("aac");
        }
        return Some("mp3");
    }
    if starts_with(&data, b"fLaC") {
        return Some("flac");
    }
    if starts_with(&data, b"OggS") {
        return Some("ogg");
    }
    if starts_with(&data, b"MZ") && data.len() >= 0x40 {
        // PE 头偏移在 0x3C 处，只有合法偏移才算 exe，纯文本的 "MZ..." 不碰
        let off = u32::from_le_bytes([data[0x3c], data[0x3d], data[0x3e], data[0x3f]]) as usize;
        if off + 4 <= data.len() && &data[off..off + 4] == b"PE\x00\x00" {
            return Some("exe");
        }
    }
    if starts_with(&data, b"SQLite format 3\x00") {
        return Some("sqlite");
    }
    if starts_with(&data, b"wOFF") {
        return Some("woff");
    }
    if starts_with(&data, b"wOF2") {
        return Some("woff2");
    }
    if starts_with(&data, b"OTTO") {
        return Some("otf");
    }
    None
}

/// 当前扩展名（不含点、小写）是否与识别出的类型相容。
pub fn accepts(kind: &str, ext: &str) -> bool {
    if ext.is_empty() {
        return false;
    }
    accepted_exts(kind).iter().any(|e| *e == ext)
}
