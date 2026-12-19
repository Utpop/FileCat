//! 重命名的纯 Rust 服务层：直接调用 `namecat_core::scan`，不经过 PyO3。

use namecat_core::scan::{self, ScanOptions, ScanResult};

/// 与 Python `ONLY_ORDER` 一一对应的 kinds 映射。
pub fn kinds_for(only_idx: usize) -> Vec<String> {
    let kinds: &[&str] = match only_idx {
        1 => &["dir"],
        2 => &["image"],
        3 => &["video"],
        4 => &["image", "video"],
        _ => &["file"],
    };
    kinds.iter().map(|s| s.to_string()).collect()
}

pub fn scan_root(
    root: &str,
    only_idx: usize,
    recursive: bool,
    include_hidden: bool,
    sort_idx: usize,
) -> ScanResult {
    let modes = scan::sort_modes();
    let sort_mode = modes.get(sort_idx).map(|m| m.0).unwrap_or("path_asc");
    let opts = ScanOptions {
        root: root.trim().to_string(),
        kinds: kinds_for(only_idx),
        recursive,
        include_hidden,
        sort_mode: sort_mode.to_string(),
        ..ScanOptions::default()
    };
    let mut progress = |_: &str| {};
    scan::scan(&opts, &mut progress)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;
    use std::time::{SystemTime, UNIX_EPOCH};

    #[test]
    fn kinds_match_python_only_order() {
        assert_eq!(kinds_for(0), vec!["file"]);
        assert_eq!(kinds_for(1), vec!["dir"]);
        assert_eq!(kinds_for(2), vec!["image"]);
        assert_eq!(kinds_for(3), vec!["video"]);
        assert_eq!(kinds_for(4), vec!["image", "video"]);
    }

    #[test]
    fn scan_only_reads_real_tree_without_renaming() {
        let stamp = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0);
        let base = std::env::temp_dir().join(format!(
            "filecat_gpui_scan_{}_{}",
            std::process::id(),
            stamp
        ));
        fs::create_dir_all(base.join("sub")).expect("create temp tree");
        let files = [
            base.join("a.jpg"),
            base.join("sub").join("b.txt"),
            base.join("sub").join("c.mp4"),
        ];
        for f in &files {
            fs::write(f, b"x").expect("write fixture");
        }
        let root = base.to_string_lossy().into_owned();
        let all = scan_root(&root, 0, true, false, 8);
        assert_eq!(
            all.total(),
            3,
            "recursive file kind includes images/videos/ordinary files"
        );
        let images = scan_root(&root, 2, true, false, 8);
        assert_eq!(images.total(), 1);
        let non_recursive = scan_root(&root, 0, false, false, 8);
        assert_eq!(non_recursive.total(), 1);
        assert!(
            files.iter().all(|f| f.exists()),
            "scan must never rename or delete"
        );
        let _ = fs::remove_dir_all(&base);
    }
}
