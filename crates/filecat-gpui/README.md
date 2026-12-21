# FileCat · 原生 Rust GPUI 桌面端

版本 `3.0.14`。单个 `FileCat.exe` 使用 GPUI 0.3 原生渲染，仅链接工作区内纯 Rust 的 `namecat-core`、`namecat-extract-core` 及 GPUI/网络等 Rust 依赖；不加载 Python、PySide6 或 PyO3。

## 运行

解压发布包后直接双击 `FileCat.exe`。默认数据位于 `%APPDATA%\FileCat`，设置 `NAMECAT_LOG_DIR` 可重定向到隔离目录：

- `gui.json`：界面偏好
- `Name_backup\rename_*.json`：重命名撤销日志
- `Extract\Rollback_Log\rollback_*.json` 与 `backups\`：提取撤销日志与覆盖备份
- `presets\*.json`：自定义预设
- `llm_provider.json`、`llm_instruction.txt`：供应商配置与整理要求
- `llm_credential.dat`：Windows DPAPI 加密的 API Key

## 主要能力

- **文件重命名**：真实扫描/拖入、24 种规则、编号/模板/高级属性、LLM 精简、预览校验、行勾选排除、确认落盘、撤销日志、CSV、预设完整管理。
- **文件提取**：真实计划、分组折叠/全部展开折叠、筛选、模拟与后台真实执行、进度/耗时/速率、协作停止、危险覆盖确认与备份、撤销上次、CSV。
- **执行记录**：两类日志、筛选、行展开、逐条撤销。
- **供应商配置**：协议/预设/模型、自定义请求头、整理要求、DPAPI 密钥、后台测连/拉取模型/取消等待。
- **快捷键**：Ctrl+1…4、F5、Ctrl+Enter；离屏测试可用 `FILECAT_GPUI_NO_ACTIVATE=1`、`FILECAT_GPUI_HIDDEN=1` 控制窗口激活/显示（正常启动不设置）。

完整验证范围与已知限制见仓库 `docs/GPUI_MIGRATION.md` 和 `AGENT.MD`。

## 从源码构建

需要 Rust nightly（根目录 `rust-toolchain.toml`）与 Windows MSVC 构建工具：

```powershell
cargo +nightly test -p filecat-gpui
cargo +nightly build --release -p filecat-gpui
```

产物：`target/release/FileCat.exe`。或在仓库根运行 `tools/build_gpui_release.ps1` 生成 zip。

项目主页：https://github.com/Utpop/FileCat
