//! filetype 检测回归：真实魔数 → 规范扩展名，且**不误伤正常文件**。
//!
//! 两类断言同等重要：
//!   1. 认得出（压缩包.jpg → zip、OLE2 按流名分 doc/xls/ppt）；
//!   2. 不乱改（.kra/.sb3/.usdz 这些同属 zip 容器的正常后缀必须放过）。
//!
//! 第 2 类曾经整片漏掉：白名单只列了 23 个 zip 家族的扩展名，其余全被判成
//! 「扩展名不对」改成 .zip —— 用户正常的工程文件被改名。

use namecat_core::filetype::{accepts, detect};
use std::fs;
use std::path::PathBuf;

fn tmpdir(tag: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!("filecat_ft_{tag}_{}", std::process::id()));
    let _ = fs::remove_dir_all(&d);
    fs::create_dir_all(&d).expect("建临时目录");
    d
}

fn put(dir: &PathBuf, name: &str, data: &[u8]) -> String {
    let p = dir.join(name);
    fs::write(&p, data).expect("写样本");
    p.to_string_lossy().to_string()
}

/// 构造一个最小可解析的 OLE2 复合文档：头 512B + FAT 扇区 + 目录扇区。
///
/// 真实文件里目录项散落在多个扇区，这里只需要「头合法 + 目录项里有指定流名」
/// 就能验证 ole2_kind 的分支。参数是要伪装成的流名。
fn ole2_with_stream(stream: &str) -> Vec<u8> {
    const SECTOR: usize = 512;
    let mut buf = vec![0u8; SECTOR * 3];
    // 魔数
    buf[0..8].copy_from_slice(&[0xd0, 0xcf, 0x11, 0xe0, 0xa1, 0xb1, 0x1a, 0xe1]);
    // sector shift = 9（512 字节）
    buf[0x1e..0x20].copy_from_slice(&9u16.to_le_bytes());
    // mini sector shift = 6（规范要求）
    buf[0x20..0x22].copy_from_slice(&6u16.to_le_bytes());
    // 目录首扇区 = 1（0 号扇区是 FAT）
    buf[0x30..0x34].copy_from_slice(&1u32.to_le_bytes());
    // FAT 首扇区 = 0
    buf[0x4c..0x50].copy_from_slice(&0u32.to_le_bytes());
    // FAT 扇区（偏移 512）：表项 0 = FATSECT，表项 1 = ENDOFCHAIN
    let fat = SECTOR;
    buf[fat..fat + 4].copy_from_slice(&0xffff_fffd_u32.to_le_bytes());
    buf[fat + 4..fat + 8].copy_from_slice(&0xffff_fffe_u32.to_le_bytes());
    // 目录扇区（偏移 1024）：第一个目录项就是目标流
    let dir = SECTOR * 2;
    let utf16: Vec<u8> = stream
        .encode_utf16()
        .flat_map(|u| u.to_le_bytes())
        .collect();
    buf[dir..dir + utf16.len()].copy_from_slice(&utf16);
    let name_len = (utf16.len() + 2) as u16;
    buf[dir + 64..dir + 66].copy_from_slice(&name_len.to_le_bytes());
    buf[dir + 66] = 2; // 类型：流
    buf
}
#[test]
fn detects_common_formats() {
    let d = tmpdir("common");
    let cases: &[(&str, &[u8], &str)] = &[
        ("a.jpg", b"PK\x03\x04\x00\x00", "zip"),
        ("a.png", b"\x89PNG\r\n\x1a\n", "png"),
        ("a.txt", b"%PDF-1.7\n", "pdf"),
        ("a.png", b"GIF89a", "gif"),
        ("a.jpg", b"RIFF\x00\x00\x00\x00WEBPVP8 ", "webp"),
        ("a.mp3", b"RIFF\x00\x00\x00\x00WAVEfmt ", "wav"),
        ("a.mp4", b"RIFF\x00\x00\x00\x00AVI LIST", "avi"),
        (
            "a.png",
            b"BM\x00\x00\x00\x00\x00\x00\x00\x00\x36\x00\x00\x00",
            "bmp",
        ),
        ("a.jpg", b"II*\x00", "tif"),
        ("a.png", b"8BPS", "psd"),
        ("a.mp3", b"fLaC", "flac"),
        ("a.mp3", b"OggS", "ogg"),
        ("a.flac", b"ID3\x03\x00\x00\x00", "mp3"),
        ("a.mp4", b"\x1aE\xdf\xa3", "mkv"),
        ("a.mp4", b"FLV\x01", "flv"),
        ("a.avi", b"\x30\x26\xb2\x75\x8e\x66\xcf\x11", "wmv"),
        ("a.rar", b"7z\xbc\xaf\x27\x1c", "7z"),
        ("a.zip", b"Rar!\x1a\x07\x01\x00", "rar"),
        ("a.zip", b"\x1f\x8b\x08", "gz"),
        ("a.zip", b"BZh9", "bz2"),
        ("a.zip", b"\xfd7zXZ\x00", "xz"),
        ("a.zip", b"MSCF\x00\x00\x00\x00", "cab"),
        ("a.png", b"\x00\x00\x01\x00", "ico"),
        ("a.ttf", b"wOFF", "woff"),
        ("a.woff", b"wOF2", "woff2"),
        ("a.ttf", b"OTTO", "otf"),
        ("a.otf", b"\x00\x01\x00\x00\x05\x00\x00\x00", "ttf"),
        ("a.ttf", b"ttcf\x00\x01\x00\x00", "ttc"),
        ("a.db", b"SQLite format 3\x00", "sqlite"),
        ("a.txt", b"{\\rtf1\\ansi", "rtf"),
        ("a.txt", b"ITSF\x03\x00\x00\x00", "chm"),
        ("a.mp3", b"MThd\x00\x00\x00\x06", "midi"),
        ("a.mp3", b"MAC ", "ape"),
        ("a.mp3", b"#!AMR\n", "amr"),
        ("a.jpg", b"\xff\x0a", "jxl"),
        ("a.jpg", b"\x00\x00\x00\x0cjP  \x0d\x0a\x87\x0a", "jp2"),
        ("a.png", b"DDS ", "dds"),
        ("a.bin", b"\x00asm\x01\x00\x00\x00", "wasm"),
        ("a.jar", b"\xca\xfe\xba\xbe", "class"),
        ("a.bin", b"dex\n035\x00", "dex"),
    ];
    let mut fails = Vec::new();
    for (name, data, want) in cases {
        let path = put(&d, name, data);
        let got = detect(&path).unwrap_or("(none)");
        if got != *want {
            fails.push(format!("{name}: 期望 {want}，实得 {got}"));
        }
    }
    assert!(
        fails.is_empty(),
        "{} 例不符：\n{}",
        fails.len(),
        fails.join("\n")
    );
}

#[test]
fn ftyp_brands_are_split() {
    let d = tmpdir("ftyp");
    // 长度(4) + "ftyp" + brand(4) + 版本(4) + compatible brands…
    let box_of = |brand: &[u8; 4], compat: &[u8]| -> Vec<u8> {
        let mut v = Vec::new();
        v.extend_from_slice(&[0, 0, 0, 0x20]);
        v.extend_from_slice(b"ftyp");
        v.extend_from_slice(brand);
        v.extend_from_slice(&[0, 0, 0, 0]);
        v.extend_from_slice(compat);
        v.resize(64, 0);
        v
    };
    let cases: Vec<(&str, Vec<u8>, &str)> = vec![
        ("a.jpg", box_of(b"heic", b"heicmif1"), "heic"),
        ("a.jpg", box_of(b"heix", b"heicmif1"), "heic"),
        ("a.webp", box_of(b"avif", b"avifmif1"), "avif"),
        ("a.jpg", box_of(b"mif1", b"mif1avif"), "avif"),
        ("a.jpg", box_of(b"mif1", b"mif1heic"), "heic"),
        ("a.mkv", box_of(b"isom", b"isomiso2"), "mp4"),
        ("a.mp3", box_of(b"M4A ", b"M4A mp42"), "m4a"),
        ("a.mp3", box_of(b"M4B ", b"M4B mp42"), "m4a"),
        ("a.mp4", box_of(b"qt  ", b"qt  "), "mov"),
        ("a.mp4", box_of(b"3gp4", b"3gp4"), "3gp"),
        ("a.mp4", box_of(b"mp42", b"mp42isom"), "mp4"),
    ];
    let mut fails = Vec::new();
    for (name, data, want) in cases {
        let path = put(&d, name, &data);
        let got = detect(&path).unwrap_or("(none)");
        if got != want {
            fails.push(format!("{name}: 期望 {want}，实得 {got}"));
        }
    }
    assert!(
        fails.is_empty(),
        "{} 例不符：\n{}",
        fails.len(),
        fails.join("\n")
    );
}

#[test]
fn ole2_streams_are_split() {
    let d = tmpdir("ole2");
    let cases = [
        ("WordDocument", "doc"),
        ("Book", "xls"),
        ("Workbook", "xls"),
        ("PowerPoint Document", "ppt"),
        ("__properties_version1.0", "msg"),
        ("_StringPool", "msi"),
    ];
    let mut fails = Vec::new();
    for (stream, want) in cases {
        let path = put(&d, "f.txt", &ole2_with_stream(stream));
        let got = detect(&path).unwrap_or("(none)");
        if got != want {
            fails.push(format!("流 {stream:?}: 期望 {want}，实得 {got}"));
        }
    }
    // 认不出的复合文档（如 Visio）必须原样放过，不能瞎猜
    let path = put(&d, "f.txt", &ole2_with_stream("VisioDocument"));
    assert_eq!(detect(&path), None, "认不出的 OLE2 应当返回 None");
    assert!(
        fails.is_empty(),
        "{} 例不符：\n{}",
        fails.len(),
        fails.join("\n")
    );
}

#[test]
fn zip_family_whitelist_is_wide() {
    // 这些扩展名本来就是 zip 容器，绝不能被改成 .zip
    const LEGIT: &[&str] = &[
        "zip", "docx", "docm", "dotx", "xlsx", "xlsm", "xltx", "pptx", "potx", "ppsx", "vsdx",
        "xps", "odt", "ods", "odp", "odg", "jar", "apk", "aar", "aab", "whl", "egg", "xpi", "crx",
        "vsix", "nupkg", "ipa", "kmz", "epub", "cbz", "3mf", "usdz", "sketch", "fig", "kra", "ora",
        "sb3", "love", "watch", "pages", "numbers", "key",
    ];
    let mut fails = Vec::new();
    for ext in LEGIT {
        if !accepts("zip", ext) {
            fails.push(*ext);
        }
    }
    assert!(
        fails.is_empty(),
        "这些正常扩展名会被误判成「不是 zip」并改成 .zip：{fails:?}"
    );
}

#[test]
fn iso_family_does_not_cross_react() {
    // 同一个 ftyp 家族的兄弟扩展名不能互相判错
    let ok: &[(&str, &str)] = &[
        ("m4a", "m4a"),
        ("m4a", "m4b"),
        ("m4a", "mp4"),
        ("mp4", "m4v"),
        ("mp4", "m4a"),
        ("mp4", "mov"),
        ("mov", "mov"),
        ("3gp", "3g2"),
        ("heic", "heif"),
        ("mkv", "webm"),
        ("zip", "3mf"),
        ("doc", "dot"),
        ("xls", "xlt"),
        ("ppt", "pps"),
        ("ttf", "ttf"),
    ];
    for (kind, ext) in ok {
        assert!(accepts(kind, ext), "{kind} 应当接受 .{ext}");
    }
    // 明确不该接受的
    let bad: &[(&str, &str)] = &[
        ("zip", "jpg"),
        ("png", "jpg"),
        ("pdf", "txt"),
        ("mp3", "flac"),
        ("doc", "xls"),
        ("heic", "mp4"),
        ("ttf", "otf"),
    ];
    for (kind, ext) in bad {
        assert!(!accepts(kind, ext), "{kind} 不该接受 .{ext}");
    }
}

#[test]
fn mobi_and_mpeg_ts_need_longer_reads() {
    let d = tmpdir("deep");
    // Palm 电子书：BOOKMOBI 在偏移 60，超出最初 64 字节的读取窗口
    let mut mobi = vec![0u8; 80];
    mobi[60..68].copy_from_slice(b"BOOKMOBI");
    let path = put(&d, "书.txt", &mobi);
    assert_eq!(
        detect(&path),
        Some("mobi"),
        "偏移 60 的 BOOKMOBI 应当认出来"
    );

    // MPEG-TS：188 字节一包的同步字节 0x47，必须多点确认
    let mut ts = vec![0u8; 600];
    for off in [0usize, 188, 376] {
        ts[off] = 0x47;
    }
    let path = put(&d, "节目.mp4", &ts);
    assert_eq!(detect(&path), Some("ts"));

    // 只是以 'G' 开头的普通文本不能判成 TS
    let path = put(
        &d,
        "G开头.txt",
        b"Great news, this is plain text, not video.",
    );
    assert_eq!(detect(&path), None, "以 G 开头的文本不能被判成 MPEG-TS");
}

#[test]
fn unknown_input_stays_unknown() {
    let d = tmpdir("unknown");
    // 纯文本没有任何魔数，必须返回 None（交给规则层的「保持不变」策略）
    let path = put(&d, "note.txt", b"hello world, plain text file");
    assert_eq!(detect(&path), None);
    // 空文件同理
    let path = put(&d, "empty.jpg", b"");
    assert_eq!(detect(&path), None);
    // 不存在的路径不 panic
    assert_eq!(detect("C:/definitely/not/here.jpg"), None);
    // MZ 开头但没有合法 PE 头（纯文本）：不能当成 exe
    let path = put(&d, "fake.txt", b"MZ this is not a real executable");
    assert_eq!(detect(&path), None);
}

/// 造一个最小 zip：中央目录 + EOCD，条目只写文件名（内容可选）。
///
/// zip_kind 只看条目名和 mimetype 内容，不需要真的能解压，所以这里手搓
/// 结构而不是引入 zip crate —— 测试要保持零额外依赖。
fn make_zip(entries: &[(&str, &[u8], bool)]) -> Vec<u8> {
    let mut out = Vec::new();
    let mut cd = Vec::new();
    for (name, body, stored) in entries {
        let off = out.len() as u32;
        let method: u16 = if *stored { 0 } else { 8 };
        let crc: u32 = 0;
        let nlen = name.len() as u16;
        // local file header
        out.extend_from_slice(b"PK\x03\x04");
        out.extend_from_slice(&20u16.to_le_bytes()); // version
        out.extend_from_slice(&0u16.to_le_bytes()); // flags
        out.extend_from_slice(&method.to_le_bytes());
        out.extend_from_slice(&0u16.to_le_bytes()); // time
        out.extend_from_slice(&0u16.to_le_bytes()); // date
        out.extend_from_slice(&crc.to_le_bytes());
        out.extend_from_slice(&(body.len() as u32).to_le_bytes()); // comp size
        out.extend_from_slice(&(body.len() as u32).to_le_bytes()); // uncomp size
        out.extend_from_slice(&nlen.to_le_bytes());
        out.extend_from_slice(&0u16.to_le_bytes()); // extra len
        out.extend_from_slice(name.as_bytes());
        out.extend_from_slice(body);
        // central directory entry
        cd.extend_from_slice(b"PK\x01\x02");
        cd.extend_from_slice(&20u16.to_le_bytes()); // version made by
        cd.extend_from_slice(&20u16.to_le_bytes()); // version needed
        cd.extend_from_slice(&0u16.to_le_bytes()); // flags
        cd.extend_from_slice(&method.to_le_bytes());
        cd.extend_from_slice(&0u16.to_le_bytes());
        cd.extend_from_slice(&0u16.to_le_bytes());
        cd.extend_from_slice(&crc.to_le_bytes());
        cd.extend_from_slice(&(body.len() as u32).to_le_bytes());
        cd.extend_from_slice(&(body.len() as u32).to_le_bytes());
        cd.extend_from_slice(&nlen.to_le_bytes());
        cd.extend_from_slice(&0u16.to_le_bytes()); // extra
        cd.extend_from_slice(&0u16.to_le_bytes()); // comment
        cd.extend_from_slice(&0u16.to_le_bytes()); // disk
        cd.extend_from_slice(&0u16.to_le_bytes()); // internal attrs
        cd.extend_from_slice(&0u32.to_le_bytes()); // external attrs
        cd.extend_from_slice(&off.to_le_bytes());
        cd.extend_from_slice(name.as_bytes());
    }
    let cd_off = out.len() as u32;
    let cd_size = cd.len() as u32;
    out.extend_from_slice(&cd);
    out.extend_from_slice(b"PK\x05\x06");
    out.extend_from_slice(&0u16.to_le_bytes());
    out.extend_from_slice(&0u16.to_le_bytes());
    out.extend_from_slice(&(entries.len() as u16).to_le_bytes());
    out.extend_from_slice(&(entries.len() as u16).to_le_bytes());
    out.extend_from_slice(&cd_size.to_le_bytes());
    out.extend_from_slice(&cd_off.to_le_bytes());
    out.extend_from_slice(&0u16.to_le_bytes());
    out
}

#[test]
fn zip_container_is_narrowed_by_central_directory() {
    let d = tmpdir("zipkind");
    let ct = |kind: &str| -> Vec<u8> {
        format!("<?xml version=\"1.0\"?><Types><Override PartName=\"/{kind}\"/></Types>")
            .into_bytes()
    };
    let cases: Vec<(&str, Vec<u8>, &str)> = vec![
        (
            "a.jpg",
            make_zip(&[("mimetype", b"application/epub+zip", true)]),
            "epub",
        ),
        (
            "a.jpg",
            make_zip(&[("mimetype", b"application/x-krita", true)]),
            "kra",
        ),
        (
            "a.jpg",
            make_zip(&[("mimetype", b"image/openraster", true)]),
            "ora",
        ),
        (
            "a.jpg",
            make_zip(&[("mimetype", b"application/vnd.oasis.opendocument.text", true)]),
            "odt",
        ),
        (
            "a.jpg",
            make_zip(&[(
                "mimetype",
                b"application/vnd.oasis.opendocument.spreadsheet",
                true,
            )]),
            "ods",
        ),
        (
            "a.jpg",
            make_zip(&[(
                "[Content_Types].xml",
                &ct("wordprocessingml.document"),
                false,
            )]),
            "docx",
        ),
        (
            "a.jpg",
            make_zip(&[("[Content_Types].xml", &ct("spreadsheetml.sheet"), false)]),
            "xlsx",
        ),
        (
            "a.jpg",
            make_zip(&[(
                "[Content_Types].xml",
                &ct("presentationml.presentation"),
                false,
            )]),
            "pptx",
        ),
        (
            "a.jpg",
            make_zip(&[("AndroidManifest.xml", b"x", false)]),
            "apk",
        ),
        (
            "a.jpg",
            make_zip(&[("META-INF/MANIFEST.MF", b"x", false)]),
            "jar",
        ),
        (
            "a.jpg",
            make_zip(&[("3D/3dmodel.model", b"x", false)]),
            "3mf",
        ),
        // 认不出的 zip：老老实实回到 zip
        ("a.jpg", make_zip(&[("random.txt", b"hello", false)]), "zip"),
    ];
    let mut fails = Vec::new();
    for (name, data, want) in cases {
        let path = put(&d, name, &data);
        let got = detect(&path).unwrap_or("(none)");
        if got != want {
            fails.push(format!("{name}: 期望 {want}，实得 {got}"));
        }
    }
    assert!(
        fails.is_empty(),
        "{} 例不符：\n{}",
        fails.len(),
        fails.join("\n")
    );
}

#[test]
fn zip_family_extensions_stay_put() {
    // 细分出来的子类型共用同一张白名单：合法后缀一律不动
    let d = tmpdir("zipfam");
    let epub = make_zip(&[("mimetype", b"application/epub+zip", true)]);
    for ext in ["epub", "zip"] {
        let name = format!("书.{ext}");
        let path = put(&d, &name, &epub);
        assert_eq!(detect(&path), Some("epub"));
        assert!(
            accepts("epub", ext),
            ".{ext} 是合法的 epub 家族后缀，不该被改"
        );
    }
    // 但 .jpg 不是
    assert!(!accepts("epub", "jpg"));
}
