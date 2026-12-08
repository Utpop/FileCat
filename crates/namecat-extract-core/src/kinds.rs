//! 提取类型筛选：全部 / 视频 / 图片。
//!
//! 与「排除扩展名」是**两个独立的减法**，不合并成一张表：
//!   1. 排除目录（目录名命中即整棵子树跳过）；
//!   2. 排除扩展名（文件名后缀命中即跳过）；
//!   3. 提取类型（不在所选类别里的跳过）。
//! 排除永远先跑、永远优先：类型筛选只会缩小候选集，绝不会把被排除的文件加回来。
//!
//! 判据沿用 [`crate::scan`] 的 excluded_ext：对**文件名末尾**做大小写不敏感的后缀
//! 匹配。不用 `Path::extension` —— 隐藏文件（形如 `.mp4`）在 Path 语义里属于
//! 「没有扩展名」，而排除表会把它当成 .mp4 命中；两套口径不一致，用户会看到
//! 「排除扩展名写了 .mp4，可 .mp4 还是被当成视频提走了」这种解释不通的结果。

use crate::model::ExtractKind;

/// 视频类扩展名（含全部小写、带点，供 ends_with 匹配）。
pub const VIDEO_EXTS: &[&str] = &[
    ".mp4", ".m4v", ".mkv", ".avi", ".mov", ".wmv", ".flv", ".f4v", ".webm",
    ".mpg", ".mpeg", ".m2v", ".ts", ".m2ts", ".mts", ".vob", ".ogv", ".ogm",
    ".rm", ".rmvb", ".3gp", ".3g2", ".asf", ".divx", ".mxf", ".dv", ".mod",
];

/// 图片类扩展名（含全部小写、带点，供 ends_with 匹配）。
pub const IMAGE_EXTS: &[&str] = &[
    ".jpg", ".jpeg", ".jpe", ".jfif", ".png", ".gif", ".bmp", ".dib", ".webp",
    ".tif", ".tiff", ".heic", ".heif", ".avif", ".svg", ".ico", ".cur",
    ".raw", ".cr2", ".cr3", ".nef", ".arw", ".dng", ".orf", ".rw2", ".raf",
    ".srw", ".pef", ".psd", ".ai", ".eps",
];

/// 某个类型对应的扩展名表；「全部」没有表（不筛）。
pub fn exts_for(kind: ExtractKind) -> &'static [&'static str] {
    match kind {
        ExtractKind::All => &[],
        ExtractKind::Video => VIDEO_EXTS,
        ExtractKind::Image => IMAGE_EXTS,
    }
}

/// 文件名是否符合所选提取类型。「全部」一律通过。
pub fn accepts(name: &str, kind: ExtractKind) -> bool {
    let exts = exts_for(kind);
    if exts.is_empty() {
        return true;
    }
    let lower = name.to_ascii_lowercase();
    exts.iter().any(|e| lower.ends_with(e))
}
