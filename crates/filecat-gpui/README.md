# FileCat · 纯 Rust GPUI 桌面端（3.0.14 · R_GPUI）

这是 FileCat 的原生 GPUI 重写版本：单个 `FileCat.exe`，使用 GPUI 0.3 原生渲染，
只链接纯 Rust 的 `namecat-core` 与 `namecat-extract-core`，不加载 Python、PySide6 或 PyO3 扩展。

## 运行

解压后直接双击 `FileCat.exe`。数据与旧版共用 `%APPDATA%\FileCat`：

- `gui.json`：上次工作目录等界面偏好
- `Name_backup\rename_*.json`：重命名撤销日志
- `Extract\Rollback_Log\rollback_*.json`：文件提取撤销日志与备份
- `presets\*.json`：自定义预设
- `llm_provider.json` / `llm_instruction.txt`：供应商配置与整理要求（密钥由 Windows DPAPI 单独保存）
- 设置环境变量 `NAMECAT_LOG_DIR` 可把日志/数据根重定向到隔离目录，便于验证。

## 已实现的主要能力

- 工作台：真实扫描目录、可编辑路径、按目标/类型展示清单、行勾选与全选/全不选、19 种规则属性、
  编号/模板算名、原生校验预览、预设加载/保存/删除/导入/导出、执行重命名（确认后真实落盘并写撤销日志）、
  导出 CSV、F5 重扫、Ctrl+Enter 弹执行确认。
- 文件提取：真实计划、分组/折叠/全部折叠展开、实时文本筛选、模拟运行、后台真实执行、
  进度条/百分比/耗时/平均速率、协作停止、原生撤销上次、导出 CSV。
- 执行记录：读取两类真实日志、按目录筛选、刷新、逐行原生撤销。
- 供应商配置：真实读取配置、遮蔽密钥输入、协议/预设/模型选择、手动添加模型、保存配置（DPAPI 单独保存密钥）、
  后台测试连接与拉取模型、整理要求重新加载/恢复默认/保存、配置目录打开。
- 全局：Ctrl+1..4 切页、帮助弹层、多类原生确认弹层。

完整进度、已验证范围与剩余差距以仓库 `docs/GPUI_MIGRATION.md` 为准；该迁移仍在进行中，
不是所有 Python 版交互都已达到完全等价。

## 从源码构建

需要 Rust nightly（仓库根 `rust-toolchain.toml` 已固定）与 Windows MSVC 构建工具：

```powershell
cargo +nightly test -p filecat-gpui
cargo +nightly build --release -p filecat-gpui
```

产物：`target/release/FileCat.exe`。或运行仓库脚本 `tools/build_gpui_release.ps1` 生成带版本号的 zip。

项目主页：https://github.com/Utpop/FileCat
