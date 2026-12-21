# FileCat 4.0.0

原生 Rust + 官方 GPUI 0.3 桌面端。单个 `FileCat.exe` 直接渲染，无控制台窗口，不依赖 Python、PySide6、PyO3，也不读取外部前端资源。

## 使用

解压后双击 `FileCat.exe`。默认数据位于 `%APPDATA%\FileCat`，可用 `NAMECAT_LOG_DIR` 重定向到隔离目录。

- **文件重命名**：真实扫描/拖入、24 种规则、真下拉选择、按规则类型排版的属性、LLM 精简、原生校验预览、勾选排除、确认落盘、撤销日志、CSV、预设管理。
- **文件提取**：分组计划、折叠/筛选、模拟与后台真实执行、进度/速率、协作停止、覆盖危险确认与备份、撤销上次、CSV。
- **执行记录**：重命名/提取两类日志、筛选、展开明细、逐条撤销。
- **供应商配置**：协议/预设/模型下拉、请求头、整理要求、DPAPI 密钥、测连/拉取模型/取消。
- **快捷键**：Ctrl+1…4 切页、F5 重扫、Ctrl+Enter 执行确认。

默认数据文件：`gui.json`、`Name_backup\rename_*.json`、`Extract\Rollback_Log\rollback_*.json`、`Extract\Rollback_Log\backups\`、`presets\*.json`、`llm_provider.json`、`llm_instruction.txt`、`llm_credential.dat`（DPAPI 加密，不含明文）。

## 从源码构建

需要 Rust nightly 与 Windows MSVC：

```powershell
cargo +nightly test --workspace
cargo +nightly build --release -p filecat-gpui
```

或在仓库根运行 `tools/build_gpui_release.ps1` 生成 `dist/gpui/FileCat-4.0.0-gpui-win64.zip` 并输出 SHA-256。

回归辅助环境变量（正常启动无需设置）：`FILECAT_GPUI_NO_ACTIVATE=1`、`FILECAT_GPUI_HIDDEN=1`、`FILECAT_GPUI_START_PAGE=workspace|extract|history|llm`、`FILECAT_GPUI_START_ROOT=<目录>`、`FILECAT_GPUI_AUTOSCAN=1`。

详细功能、数据路径、验证范围与构建说明见仓库根 `README.md`、`docs/GPUI_MIGRATION.md` 和 `AGENT.MD`。

项目主页：<https://github.com/Utpop/FileCat>
