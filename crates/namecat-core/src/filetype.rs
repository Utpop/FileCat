//! 按文件**内容**识别真实类型，给「扩展名纠错」规则用。
//!
//! 只读文件头几十个字节，不解析元数据、不解压、不联网 —— 这一步发生在改名
//! 循环里，慢一次就是几千次慢。识别不出就原样放过，绝不猜。
//!
//! 只有 OLE2（老 Office 复合文档）会多读一点：光看魔数只能知道"这是个复合
//! 文档"，doc / xls / ppt / msg / msi 长得一模一样，必须读目录项里的流名才分得清。
//! 目录扇区链最多跳 DIR_HOPS 跳，读不到就当作认不出。
//!
//! accepts() 才是关键：容器格式（zip / 3mf / matroska…）下面挂着几十种扩展名，
//! 见到 PK\x03\x04 就把 .docx 改成 .zip 是灾难。所以每种类型都带一张「可接受
//! 扩展名」表，只有当前扩展名不在表里时才动手 —— 这正是 压缩包.jpg → .zip 的判据。
//!
//! 白名单必须**宽**：漏一个 .kra / .sb3 / .usdz，用户正常的工程文件就会被改成
//! .zip。宁可少认一种格式，也不能改错一个正常文件。

use std::io::{Read, Seek, SeekFrom};

/// 读文件头时最多看多少字节。
///
/// 128 而不是 64：Palm 系电子书（.mobi / .azw）的 "BOOKMOBI" 标识落在偏移 60，
/// 8 个字节要读到 68 才完整 —— 64 字节会把它截断，整类文件认不出来。
const HEAD_BYTES: usize = 128;

/// OLE2（复合文档）头固定 512 字节。
const OLE2_HEADER: usize = 512;

/// 追目录扇区链最多跳几跳：正常复合文档的目录链都很短，跳太多说明文件有问题。
const DIR_HOPS: usize = 16;

/// 从指定偏移读一段（文件短了就返回实际读到的部分）。
fn read_at(path: &str, offset: u64, len: usize) -> Vec<u8> {
    let mut file = match std::fs::File::open(path) {
        Ok(f) => f,
        Err(_) => return Vec::new(),
    };
    if offset > 0 && file.seek(SeekFrom::Start(offset)).is_err() {
        return Vec::new();
    }
    let mut buf = vec![0u8; len];
    let mut got = 0usize;
    loop {
        if got >= len {
            break;
        }
        match file.read(&mut buf[got..]) {
            Ok(0) => break,
            Ok(n) => got += n,
            Err(_) => return Vec::new(),
        }
    }
    buf.truncate(got);
    buf
}

fn head(path: &str) -> Vec<u8> {
    read_at(path, 0, HEAD_BYTES)
}

fn starts_with(data: &[u8], sig: &[u8]) -> bool {
    data.len() >= sig.len() && &data[..sig.len()] == sig
}

fn at(data: &[u8], offset: usize, sig: &[u8]) -> bool {
    data.len() >= offset + sig.len() && &data[offset..offset + sig.len()] == sig
}

fn u16_at(data: &[u8], offset: usize) -> Option<u16> {
    if data.len() < offset + 2 {
        return None;
    }
    Some(u16::from_le_bytes([data[offset], data[offset + 1]]))
}

fn u32_at(data: &[u8], offset: usize) -> Option<u32> {
    if data.len() < offset + 4 {
        return None;
    }
    Some(u32::from_le_bytes([
        data[offset],
        data[offset + 1],
        data[offset + 2],
        data[offset + 3],
    ]))
}

/// 把目录项里的 UTF-16LE 名字转成 String（遇到 NUL 停）。
fn utf16_name(raw: &[u8], len_bytes: usize) -> String {
    let end = len_bytes.min(raw.len()) & !1;
    let mut out = String::new();
    let mut i = 0;
    while i + 1 < end {
        let unit = u16::from_le_bytes([raw[i], raw[i + 1]]);
        if unit == 0 {
            break;
        }
        out.push(char::from_u32(unit as u32).unwrap_or('?'));
        i += 2;
    }
    out
}
/// 中央目录里最多读多少个条目名。一份 zip 动辄上千个文件，全读完没必要 ——
/// 判断类型只需要头几个（mimetype 必须排第一，Office 的 [Content_Types].xml
/// 和 APK 的 AndroidManifest.xml 也都在最前面）。
const ZIP_SCAN_ENTRIES: usize = 48;

/// 从中央目录里读文件名的上限：越界说明文件坏了，及时收手。
const ZIP_CD_LIMIT: u64 = 8 * 1024 * 1024;

/// zip 容器细分：读中央目录，按里面的文件名 / mimetype 判断是哪一种。
///
/// 光看魔数只能知道「这是个 zip」，docx 与 apk 与 kra 在字节层面没有区别。
/// 真正的区分点在条目名上：
///   · mimetype（EPUB / ODF / Krita 都有这个未压缩的条目，内容是 MIME 串）
///   · [Content_Types].xml 里的 Override 部分（docx / xlsx / pptx）
///   · AndroidManifest.xml（apk / aab）、META-INF/（jar / apk / whl）
///
/// 认不出来就返回 "zip"（原样放过 .zip，其它扩展名按白名单判断）。
fn zip_kind(path: &str) -> &'static str {
    let mut file = match std::fs::File::open(path) {
        Ok(f) => f,
        Err(_) => return "zip",
    };
    let size = match file.metadata() {
        Ok(m) => m.len(),
        Err(_) => return "zip",
    };
    if size < 22 {
        return "zip";
    }
    // EOCD 在文件尾，最长 22 + 65535 字节注释
    let tail_len = size.min(22 + 65_535);
    let tail = read_at(path, size - tail_len, tail_len as usize);
    if tail.len() < 22 {
        return "zip";
    }
    // 从后往前找 EOCD 签名
    let mut eocd = None;
    for i in (0..=tail.len() - 22).rev() {
        if &tail[i..i + 4] == b"PK\x05\x06" {
            eocd = Some(i);
            break;
        }
    }
    let eocd = match eocd {
        Some(i) => i,
        None => return "zip",
    };
    let cd_size = u32::from_le_bytes([
        tail[eocd + 12],
        tail[eocd + 13],
        tail[eocd + 14],
        tail[eocd + 15],
    ]) as u64;
    let cd_off = u32::from_le_bytes([
        tail[eocd + 16],
        tail[eocd + 17],
        tail[eocd + 18],
        tail[eocd + 19],
    ]) as u64;
    if cd_size == 0 || cd_size > ZIP_CD_LIMIT || cd_off >= size {
        return "zip";
    }
    if file.seek(SeekFrom::Start(cd_off)).is_err() {
        return "zip";
    }
    let cd = read_at(path, cd_off, cd_size.min(ZIP_CD_LIMIT) as usize);
    if cd.len() < 4 {
        return "zip";
    }

    // 顺便把 mimetype 条目的内容读出来（未压缩时就在条目数据里）
    let mut has_mimetype = false;
    let mut has_content_types = false;
    let mut has_android = false;
    let mut has_meta_inf = false;
    let mut has_mimetype_app = false;
    let mut has_index = false;
    let mut has_3mf_model = false;

    let mut p = 0usize;
    let mut seen = 0usize;
    while p + 46 <= cd.len() && seen < ZIP_SCAN_ENTRIES {
        if &cd[p..p + 4] != b"PK\x01\x02" {
            break;
        }
        let name_len = u16::from_le_bytes([cd[p + 28], cd[p + 29]]) as usize;
        let extra_len = u16::from_le_bytes([cd[p + 30], cd[p + 31]]) as usize;
        let comment_len = u16::from_le_bytes([cd[p + 32], cd[p + 33]]) as usize;
        let method = u16::from_le_bytes([cd[p + 10], cd[p + 11]]);
        let local_off = u32::from_le_bytes([cd[p + 42], cd[p + 43], cd[p + 44], cd[p + 45]]) as u64;
        let name_start = p + 46;
        if name_start + name_len > cd.len() {
            break;
        }
        let name = String::from_utf8_lossy(&cd[name_start..name_start + name_len]).to_string();
        seen += 1;

        let lower = name.to_lowercase();
        if lower == "mimetype" {
            has_mimetype = true;
            // mimetype 规范要求不压缩：method 0 且后面就是内容
            if method == 0 {
                let body = read_at(path, local_off + 30 + name_len as u64, 64);
                let mime = String::from_utf8_lossy(&body).to_lowercase();
                if mime.starts_with("application/epub+zip") {
                    return "epub";
                }
                if mime.starts_with("application/vnd.oasis.opendocument") {
                    if mime.contains("text") {
                        return "odt";
                    }
                    if mime.contains("spreadsheet") {
                        return "ods";
                    }
                    if mime.contains("presentation") {
                        return "odp";
                    }
                    if mime.contains("graphics") {
                        return "odg";
                    }
                    return "odf";
                }
                if mime.starts_with("application/x-krita") {
                    return "kra";
                }
                if mime.starts_with("image/openraster") {
                    return "ora";
                }
                if mime.starts_with("application/vnd.3mf") {
                    return "3mf";
                }
                if mime.contains("mozilla") || mime.contains("x-xpinstall") {
                    has_mimetype_app = true;
                }
            }
        } else if name == "[Content_Types].xml" {
            has_content_types = true;
            // Office 的三个家族靠两路证据认：ContentType 里的 *ml 关键词，
            // 以及 PartName 的目录（/word/ /xl/ /ppt/）。两路都看是因为不同
            // 工具写出的 [Content_Types].xml 措辞不一 —— 有的只写 Override
            // 路径不写完整 ContentType 名。
            let body = read_at(path, local_off + 30 + name_len as u64, 4096);
            let text = String::from_utf8_lossy(&body).to_lowercase();
            if text.contains("wordprocessingml") || text.contains("partname=\"/word/") {
                return "docx";
            }
            if text.contains("spreadsheetml") || text.contains("partname=\"/xl/") {
                return "xlsx";
            }
            if text.contains("presentationml") || text.contains("partname=\"/ppt/") {
                return "pptx";
            }
        } else if name == "AndroidManifest.xml" {
            has_android = true;
        } else if lower.starts_with("meta-inf/") {
            has_meta_inf = true;
        } else if (lower == "index.html" || lower == "index.htm") && !lower.starts_with("web/") {
            has_index = true;
        } else if lower.starts_with("3d/3dmodel.model") {
            has_3mf_model = true;
        } else if lower.starts_with("content.xml") || lower.starts_with("mimetype") {
            // ODF 结构
        }

        p = name_start + name_len + extra_len + comment_len;
    }

    // —— 按证据强弱逐条判定 ——
    if has_3mf_model {
        return "3mf";
    }
    if has_android {
        // aab（Android App Bundle）与 apk 都有清单；aab 的清单在 base/manifest/
        return "apk";
    }
    if has_content_types {
        // 有 [Content_Types].xml 但没匹配到具体 part（.vsdx / .xps 这类）。
        // 不能默认当成 docx —— 那会把 Visio 图纸改成 .docx。回到 zip，
        // 交给白名单判断：原后缀合法就不动。
        return "zip";
    }
    if has_mimetype_app {
        return "xpi";
    }
    if has_meta_inf {
        return "jar";
    }
    if has_index && !has_mimetype {
        return "epub";
    }
    if has_mimetype {
        return "epub";
    }
    "zip"
}

/// ISO-BMFF 家族的全部扩展名。同族互认，理由见 accepted_exts 里 "mp4" 那段。
const ISO_BMFF_EXTS: &[&str] = &[
    "mp4", "m4v", "m4a", "m4b", "m4p", "f4a", "f4b", "f4v", "mov", "qt", "3gp", "3g2", "3gs",
    "3gg", "heic", "heif", "avif",
];

/// zip 容器家族的全部扩展名（小写、不含点）。
///
/// Office / OpenDocument / 电子书 / 安装包 / 绘图工程 本质都是 zip 容器。
/// 这张表要尽量全：漏一个就是「把用户的正常文件改成 .zip」。
const ZIPPED_EXTS: &[&str] = &[
    // Microsoft Office 与模板
    "zip", "docx", "docm", "dotx", "dotm", "xlsx", "xlsm", "xltx", "xltm", "xlsb", "pptx", "pptm",
    "potx", "potm", "ppsx", "ppsm", "vsdx", "vssx", "vstx", "xps", "oxps",
    // OpenDocument
    "odt", "ods", "odp", "odg", "odf", "odb", "odc", "ott", "ots", "otp",
    // 运行时包 / 安装包
    "jar", "apk", "aar", "aab", "whl", "egg", "xpi", "crx", "vsix", "nupkg", "ipa", "kmz",
    // 电子书 / 漫画
    "epub", "cbz", // 3D / 设计 / 创作工程
    "3mf", "usdz", "sketch", "fig", "kra", "ora", "sb3", "love", "watch",
    // Apple iWork
    "pages", "numbers", "key",
];

/// 能靠中央目录细分出来的 zip 子类型（zip_kind 的返回池）。
///
/// 它们共用 ZIPPED_EXTS 那张白名单。理由和 ISO-BMFF 家族一样：把 .docm 存成
/// .docx、把 .apk 存成 .zip 都是常规操作，文件本身完全合法 —— 细分只用来回答
/// 「该改成哪个规范后缀」，不用来判断「当前的规范后缀对不对」。
const ZIP_FAMILY_KINDS: &[&str] = &[
    "zip", "docx", "xlsx", "pptx", "odt", "ods", "odp", "odg", "epub", "apk", "aab", "jar", "whl",
    "kra", "ora", "3mf", "xpi", "vsix",
];

/// 每种类型「本来就该长这样」的扩展名（小写、不含点）。
fn accepted_exts(kind: &str) -> &'static [&'static str] {
    if ZIP_FAMILY_KINDS.contains(&kind) {
        return ZIPPED_EXTS;
    }
    match kind {
        "rar" => &["rar", "cbr"],
        "7z" => &["7z"],
        "gz" => &["gz", "tgz"],
        "bz2" => &["bz2", "tbz2"],
        "xz" => &["xz", "txz"],
        "cab" => &["cab"],
        // ---- 文档 ----
        "pdf" => &["pdf"],
        "rtf" => &["rtf"],
        "chm" => &["chm"],
        "mobi" => &["mobi", "azw", "azw3", "prc"],
        "fb2" => &["fb2"],
        // ---- OLE2 复合文档 ----
        "doc" => &["doc", "dot", "wps"],
        "xls" => &["xls", "xlt", "xla"],
        "ppt" => &["ppt", "pps", "pot"],
        "msg" => &["msg"],
        "msi" => &["msi", "msp", "mst"],
        // ---- 图片 ----
        "png" => &["png"],
        "jpg" => &["jpg", "jpeg", "jpe", "jfif", "jfi"],
        "gif" => &["gif"],
        "webp" => &["webp"],
        "bmp" => &["bmp", "dib"],
        "tif" => &["tif", "tiff"],
        "ico" => &["ico"],
        "psd" => &["psd"],
        "heic" => &["heic", "heif", "hif"],
        "avif" => &["avif"],
        "dds" => &["dds"],
        "exr" => &["exr"],
        "jp2" => &["jp2", "jpx", "j2k", "jpf"],
        "jxl" => &["jxl"],
        // ---- 视频 ----
        // ISO-BMFF 家族（mp4 / m4a / mov / 3gp / f4v）共用 ftyp，容器本身完全同源：
        // 把 .mov 换个 brand 存成 .mp4、把 .m4a 装进 .f4v 都是常规操作，文件长得
        // 完全合法。所以**家族内全部互认** —— brand 只用来回答"该改成哪个规范后缀"，
        // 不用来判断"当前后缀对不对"。分得太细会把正常文件改成 .m4a。
        "mp4" => ISO_BMFF_EXTS,
        "m4a" => ISO_BMFF_EXTS,
        "mov" => ISO_BMFF_EXTS,
        "3gp" => ISO_BMFF_EXTS,
        // Matroska 家族：mkv / webm 同源
        "mkv" => &["mkv", "webm", "mka"],
        "avi" => &["avi"],
        "flv" => &["flv"],
        "wmv" => &["wmv", "asf"],
        "ts" => &["ts", "m2ts", "mts"],
        // ---- 音频 ----
        "mp3" => &["mp3", "mp2"],
        "flac" => &["flac"],
        "wav" => &["wav"],
        "ogg" => &["ogg", "oga", "opus", "ogv"],
        "aac" => &["aac"],
        "midi" => &["mid", "midi", "rmi"],
        "ape" => &["ape"],
        "wv" => &["wv"],
        "amr" => &["amr", "awb"],
        // ---- 可执行 / 系统 ----
        "exe" => &["exe", "dll", "sys", "ocx", "cpl", "scr", "efi"],
        "lnk" => &["lnk"],
        "iso" => &["iso", "img"],
        // ---- 数据 / 字体 / 编程产物 ----
        "sqlite" => &["sqlite", "sqlite3", "db", "db3"],
        "woff" => &["woff"],
        "woff2" => &["woff2"],
        "ttf" => &["ttf"],
        "ttc" => &["ttc"],
        "otf" => &["otf"],
        "eot" => &["eot"],
        "wasm" => &["wasm"],
        "class" => &["class"],
        "dex" => &["dex"],
        "glb" => &["glb"],
        _ => &[],
    }
}

/// OLE2 复合文档：按目录项里的**流名**分辨是哪一种。
///
/// 光看魔数只能知道「这是个复合文档」，doc / xls / ppt / msg / msi 长得一模一样。
/// 真正的区分点在目录项：Word 有 WordDocument 流，Excel 有 Workbook，
/// PowerPoint 有 PowerPoint Document，Outlook 邮件有 __properties_version1.0，
/// Windows Installer 有 _StringPool / _Tables 这些表流。
///
/// 认不出来（Visio、Publisher、手写复合文档等）就返回 None —— 原样放过。
fn ole2_kind(path: &str) -> Option<&'static str> {
    let hdr = read_at(path, 0, OLE2_HEADER);
    if hdr.len() < OLE2_HEADER {
        return None;
    }
    let shift = u16_at(&hdr, 0x1e)? as u32;
    if shift < 7 || shift > 14 {
        return None;
    }
    let sector = 1u64 << shift;
    let first_fat = u32_at(&hdr, 0x4c)? as u64;
    let mut dir_sector = u32_at(&hdr, 0x30)? as u64;

    // FAT 用来追目录扇区链。读不到 FAT（小文件 / 只读一次）就先只看首扇区。
    let fat = if first_fat < 0xffff_fffa {
        read_at(path, (first_fat + 1) * sector, sector as usize)
    } else {
        Vec::new()
    };

    let mut hops = 0;
    while dir_sector < 0xffff_fffa && hops < DIR_HOPS {
        hops += 1;
        let buf = read_at(path, (dir_sector + 1) * sector, sector as usize);
        if buf.len() < 128 {
            return None;
        }
        for entry in buf.chunks_exact(128) {
            let name_len = u16_at(entry, 64).unwrap_or(0) as usize;
            if name_len < 2 || name_len > 64 {
                continue;
            }
            let name = utf16_name(entry, name_len);
            match name.as_str() {
                "WordDocument" => return Some("doc"),
                "Workbook" | "Book" => return Some("xls"),
                "PowerPoint Document" => return Some("ppt"),
                "__properties_version1.0" | "__nameid_version1.0" => return Some("msg"),
                "_StringPool" | "_Tables" | "_Streams" | "_StringData" => return Some("msi"),
                _ => {}
            }
        }
        // 沿 FAT 跳下一个目录扇区
        let idx = dir_sector as usize * 4;
        if idx + 4 > fat.len() {
            return None;
        }
        dir_sector =
            u32::from_le_bytes([fat[idx], fat[idx + 1], fat[idx + 2], fat[idx + 3]]) as u64;
    }
    None
}

/// ftyp 盒子的 brand → 具体类型。
///
/// 同一个 ftyp 既可能是 mp4 也可能是 heic / avif / m4a / mov / 3gp，
/// 只看「有 ftyp」就判 mp4 会把一张 HEIC 照片改成 .mp4。
fn ftyp_kind(brand: &[u8], data: &[u8]) -> &'static str {
    let eq = |b: &[u8; 4]| brand == b;
    // HEIF 家族
    if eq(b"heic")
        || eq(b"heix")
        || eq(b"hevc")
        || eq(b"hevx")
        || eq(b"heim")
        || eq(b"heis")
        || eq(b"hevm")
        || eq(b"hevs")
    {
        return "heic";
    }
    // mif1 / msf1：compatible brands 里有 avif 才算 AVIF，否则按 HEIF 认
    if eq(b"mif1") || eq(b"msf1") {
        let mut i = 16;
        while i + 4 <= data.len() {
            if &data[i..i + 4] == b"avif" || &data[i..i + 4] == b"avis" {
                return "avif";
            }
            i += 4;
        }
        return "heic";
    }
    if eq(b"avif") || eq(b"avis") {
        return "avif";
    }
    // 纯音频：M4A / M4B / M4P / F4A / F4B（品牌名带尾空格，是规范的一部分）
    if eq(b"M4A ") || eq(b"M4B ") || eq(b"M4P ") || eq(b"F4A ") || eq(b"F4B ") {
        return "m4a";
    }
    // QuickTime
    if eq(b"qt  ") {
        return "mov";
    }
    // 3GPP / 3GPP2
    if eq(b"3gp4")
        || eq(b"3gp5")
        || eq(b"3gp6")
        || eq(b"3gp7")
        || eq(b"3gs7")
        || eq(b"3gg6")
        || eq(b"3g2a")
        || eq(b"3g2b")
        || eq(b"3g2c")
    {
        return "3gp";
    }
    // 其余（isom / mp41 / mp42 / avc1 / dash / mmp4 / MSNV…）都按 mp4 认
    "mp4"
}

/// 识别真实类型，返回规范扩展名（不含点）。识别不出返回 None。
///
/// 顺序有讲究：先认结构最强的魔数，再认弱的；OLE2 放最后（它要读磁盘）。
pub fn detect(path: &str) -> Option<&'static str> {
    let data = head(path);
    if data.is_empty() {
        return None;
    }
    // ---- 容器 / 压缩 ----
    if starts_with(&data, b"PK\x03\x04")
        || starts_with(&data, b"PK\x05\x06")
        || starts_with(&data, b"PK\x07\x08")
    {
        // 光靠魔数只能知道「这是个 zip」；再读一次中央目录，能分出 docx / apk /
        // epub / kra 这些 —— 否则一个 .jpg 里装着 docx 会被改成「.zip」而不是
        // 它真正的格式。zips 的同族判断仍由 accepted_exts 的白名单兜底。
        return Some(zip_kind(path));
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
    if starts_with(&data, b"MSCF") {
        return Some("cab");
    }
    // ---- 文档 ----
    if starts_with(&data, b"%PDF") {
        return Some("pdf");
    }
    if starts_with(&data, b"{\\rtf") {
        return Some("rtf");
    }
    if starts_with(&data, b"ITSF") {
        return Some("chm");
    }
    // Palm 电子书：PalmDOC 头里 "BOOKMOBI" 在偏移 60
    if starts_with(&data, b"BOOKMOBI") || at(&data, 60, b"BOOKMOBI") {
        return Some("mobi");
    }
    // ---- 图片 ----
    if starts_with(&data, b"\x89PNG\r\n\x1a\n") {
        return Some("png");
    }
    if starts_with(&data, b"\xff\xd8\xff") {
        return Some("jpg");
    }
    // JPEG XL：裸码流（0xFF0A）与容器两种写法
    if starts_with(&data, b"\xff\x0a") {
        return Some("jxl");
    }
    if at(&data, 4, b"JXL \x0d\x0a\x87\x0a") {
        return Some("jxl");
    }
    // JPEG 2000（.jp2）
    if at(&data, 4, b"jP  \x0d\x0a\x87\x0a") {
        return Some("jp2");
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
    if starts_with(&data, b"DDS ") {
        return Some("dds");
    }
    if starts_with(&data, b"v/1\x01") {
        return Some("exr");
    }
    // ---- ISO-BMFF：按 brand 细分 ----
    if at(&data, 4, b"ftyp") && data.len() >= 12 {
        return Some(ftyp_kind(&data[8..12], &data));
    }
    // ---- 视频 ----
    if starts_with(&data, b"\x1aE\xdf\xa3") {
        return Some("mkv");
    }
    if starts_with(&data, b"FLV\x01") {
        return Some("flv");
    }
    // MPEG-TS：第 0 字节是同步字节 0x47，之后每 188 字节重复一次。
    // 只看第一个字节会误判任何以 'G' 开头的文本，所以至少要在 0/188/376 三处都见到。
    // 这一步要额外 seek，放在其它视频判定之后。
    if data[0] == 0x47 && read_at(path, 188, 1) == [0x47] && read_at(path, 376, 1) == [0x47] {
        return Some("ts");
    }
    if starts_with(&data, b"\x30\x26\xb2\x75\x8e\x66\xcf\x11") {
        return Some("wmv");
    }
    // ---- 音频 ----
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
    if starts_with(&data, b"MThd") {
        return Some("midi");
    }
    if starts_with(&data, b"MAC ") {
        return Some("ape");
    }
    if starts_with(&data, b"wvpk") {
        return Some("wv");
    }
    if starts_with(&data, b"#!AMR") {
        return Some("amr");
    }
    // ---- 可执行 / 系统 ----
    if starts_with(&data, b"MZ") && data.len() >= 0x40 {
        // PE 头偏移在 0x3C 处，只有合法偏移才算 exe，纯文本的 "MZ..." 不碰
        let off = u32::from_le_bytes([data[0x3c], data[0x3d], data[0x3e], data[0x3f]]) as usize;
        if off + 4 <= data.len() && &data[off..off + 4] == b"PE\x00\x00" {
            return Some("exe");
        }
    }
    if starts_with(&data, b"L\x00\x00\x00") && at(&data, 4, b"\x01\x14\x02\x00") {
        return Some("lnk");
    }
    if starts_with(&data, b"SQLite format 3\x00") {
        return Some("sqlite");
    }
    // ---- 字体 ----
    if starts_with(&data, b"wOFF") {
        return Some("woff");
    }
    if starts_with(&data, b"wOF2") {
        return Some("woff2");
    }
    if starts_with(&data, b"OTTO") {
        return Some("otf");
    }
    if starts_with(&data, b"ttcf") {
        return Some("ttc");
    }
    // TrueType：sfntVersion = 0x00010000，后接表数量。要求合理的表数，
    // 免得把恰好前四字节是 00 01 00 00 的任意二进制当成字体。
    if starts_with(&data, b"\x00\x01\x00\x00") {
        if let Some(n) = u16_at(&data, 4) {
            if (1..=512).contains(&n) {
                return Some("ttf");
            }
        }
    }
    // EOT：头部第 34 字节起是 "LP" 魔数
    if data.len() >= 36 && at(&data, 34, b"LP") && data[0] == 0 {
        return Some("eot");
    }
    // ---- 编程产物 ----
    if starts_with(&data, b"\x00asm") {
        return Some("wasm");
    }
    if starts_with(&data, b"\xca\xfe\xba\xbe") {
        return Some("class");
    }
    if starts_with(&data, b"dex\n") {
        return Some("dex");
    }
    if starts_with(&data, b"glTF") {
        return Some("glb");
    }
    // ---- 光盘镜像：ISO9660 的卷描述符在 0x8000 扇区，"CD001" 在 0x8001 ----
    // 它在文件开头 32 KB 之后，只能单读一次。放在最后：认得出前面的就不必多读，
    // 认不出的文件（文本、未知二进制）才付这一次 seek 的代价。
    if read_at(path, 0x8001, 5) == b"CD001" {
        return Some("iso");
    }
    // ---- OLE2 复合文档：doc / xls / ppt / msg / msi，按目录项流名区分 ----
    if starts_with(&data, b"\xd0\xcf\x11\xe0\xa1\xb1\x1a\xe1") {
        return ole2_kind(path);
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

/// 给「扩展名纠错」用的识别入口：先按扩展名做一次快速排除。
///
/// zip 的中央目录解析要读文件尾和目录区，比读 128 字节头贵得多。而绝大多数
/// 文件本来就带正确后缀 —— 先看头上是不是 zip 魔数、当前后缀在不在白名单里，
/// 是就不必再解析目录。否则每扫几千个 .docx/.apk 都白付一次 seek。
pub fn detect_for(path: &str, ext: &str) -> Option<&'static str> {
    let data = head(path);
    if data.is_empty() {
        return None;
    }
    let is_zip = starts_with(&data, b"PK\x03\x04")
        || starts_with(&data, b"PK\x05\x06")
        || starts_with(&data, b"PK\x07\x08");
    if is_zip {
        let e = ext.trim_start_matches('.').to_lowercase();
        if !e.is_empty() && ZIPPED_EXTS.contains(&e.as_str()) {
            // 后缀本来就合法，不必细分
            return Some("zip");
        }
    }
    detect(path)
}
