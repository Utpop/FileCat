//! Windows 资源：把仓库已有的 FileCat 图标与版本信息嵌入纯 Rust exe。

fn main() {
    println!("cargo:rerun-if-changed=../../assets/app_icon.ico");
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("windows") {
        return;
    }
    let version = std::env::var("CARGO_PKG_VERSION").unwrap_or_else(|_| "0.0.0".into());
    let mut res = winresource::WindowsResource::new();
    res.set_icon("../../assets/app_icon.ico");
    res.set("ProductName", "FileCat");
    res.set("FileDescription", "FileCat 纯 Rust GPUI 桌面端");
    res.set("ProductVersion", &version);
    res.set("FileVersion", &format!("{version}.0"));
    res.set("OriginalFilename", "FileCat.exe");
    res.set("LegalCopyright", "FileCat");
    if let Err(err) = res.compile() {
        panic!("嵌入 Windows 图标/版本资源失败：{err}");
    }
}
