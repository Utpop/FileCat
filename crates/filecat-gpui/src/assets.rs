//! 内嵌资源：图标与应用图标随可执行文件一起编译，运行时不依赖外部目录。

use std::borrow::Cow;
use std::path::Path;

use gpui::{AssetSource, SharedString};

pub struct Assets;

impl AssetSource for Assets {
    fn load(&self, path: &str) -> anyhow::Result<Option<Cow<'static, [u8]>>> {
        let bytes: Option<&'static [u8]> = match path {
            "icons/arrdown.svg" => Some(include_bytes!("../assets/icons/arrdown.svg")),
            "icons/cat.svg" => Some(include_bytes!("../assets/icons/cat.svg")),
            "icons/check.svg" => Some(include_bytes!("../assets/icons/check.svg")),
            "icons/check_square.svg" => Some(include_bytes!("../assets/icons/check_square.svg")),
            "icons/copy.svg" => Some(include_bytes!("../assets/icons/copy.svg")),
            "icons/doc.svg" => Some(include_bytes!("../assets/icons/doc.svg")),
            "icons/down.svg" => Some(include_bytes!("../assets/icons/down.svg")),
            "icons/expand.svg" => Some(include_bytes!("../assets/icons/expand.svg")),
            "icons/file.svg" => Some(include_bytes!("../assets/icons/file.svg")),
            "icons/folder.svg" => Some(include_bytes!("../assets/icons/folder.svg")),
            "icons/grip.svg" => Some(include_bytes!("../assets/icons/grip.svg")),
            "icons/help.svg" => Some(include_bytes!("../assets/icons/help.svg")),
            "icons/history.svg" => Some(include_bytes!("../assets/icons/history.svg")),
            "icons/inbox.svg" => Some(include_bytes!("../assets/icons/inbox.svg")),
            "icons/info.svg" => Some(include_bytes!("../assets/icons/info.svg")),
            "icons/left.svg" => Some(include_bytes!("../assets/icons/left.svg")),
            "icons/open.svg" => Some(include_bytes!("../assets/icons/open.svg")),
            "icons/pencil.svg" => Some(include_bytes!("../assets/icons/pencil.svg")),
            "icons/play.svg" => Some(include_bytes!("../assets/icons/play.svg")),
            "icons/plus.svg" => Some(include_bytes!("../assets/icons/plus.svg")),
            "icons/preset.svg" => Some(include_bytes!("../assets/icons/preset.svg")),
            "icons/refresh.svg" => Some(include_bytes!("../assets/icons/refresh.svg")),
            "icons/right.svg" => Some(include_bytes!("../assets/icons/right.svg")),
            "icons/save.svg" => Some(include_bytes!("../assets/icons/save.svg")),
            "icons/scan.svg" => Some(include_bytes!("../assets/icons/scan.svg")),
            "icons/shield.svg" => Some(include_bytes!("../assets/icons/shield.svg")),
            "icons/shrink.svg" => Some(include_bytes!("../assets/icons/shrink.svg")),
            "icons/spark.svg" => Some(include_bytes!("../assets/icons/spark.svg")),
            "icons/square.svg" => Some(include_bytes!("../assets/icons/square.svg")),
            "icons/trash.svg" => Some(include_bytes!("../assets/icons/trash.svg")),
            "icons/up.svg" => Some(include_bytes!("../assets/icons/up.svg")),
            "icons/workspace.svg" => Some(include_bytes!("../assets/icons/workspace.svg")),
            "icons/x.svg" => Some(include_bytes!("../assets/icons/x.svg")),
            "app_icon.png" => Some(include_bytes!("../assets/app_icon.png")),
            _ => None,
        };
        Ok(bytes.map(Cow::Borrowed))
    }

    fn list(&self, path: &str) -> anyhow::Result<Vec<SharedString>> {
        let names = match Path::new(path).file_name().and_then(|n| n.to_str()) {
            Some("icons") => ICON_NAMES
                .iter()
                .map(|n| SharedString::from(format!("{n}.svg")))
                .collect(),
            _ => Vec::new(),
        };
        Ok(names)
    }
}

const ICON_NAMES: &[&str] = &[
    "arrdown",
    "cat",
    "check",
    "check_square",
    "copy",
    "doc",
    "down",
    "expand",
    "file",
    "folder",
    "grip",
    "help",
    "history",
    "inbox",
    "info",
    "left",
    "open",
    "pencil",
    "play",
    "plus",
    "preset",
    "refresh",
    "right",
    "save",
    "scan",
    "shield",
    "shrink",
    "spark",
    "square",
    "trash",
    "up",
    "workspace",
    "x",
];
