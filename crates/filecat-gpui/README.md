# FileCat 4.2.0

FileCat 原生桌面端：Windows 10/11 x64，Rust + 官方 GPUI 0.3 渲染，单个 `FileCat.exe`，原生 GUI 无控制台窗口，无需额外运行环境。

## 使用

解压后双击 `FileCat.exe`。默认数据目录 `%APPDATA%\FileCat`，可用 `NAMECAT_LOG_DIR` 重定向。

- **文件重命名**：后台扫描/校验/落盘、确认框绑定计划快照、24 种规则、整批失败回滚、撤销日志原子写入且不淘汰未完成记录、越界编号与 Windows UTF-16 文件名校验、预设管理、CSV；预览卡右上角可放大预览占满整页，再点或按 `Esc` 还原。
- **文件提取**：按目标目录完整分组、单组/全部展开折叠（只作用于当前筛选可见组）、筛选、搬运方式/深度/类型/冲突策略、后台执行、进度与速率、停止、覆盖确认与备份、撤销上次、CSV。
- **执行记录**：两类日志合并、筛选、展开明细、后台撤销、异常状态提示；崩溃遗留的 running 日志显示为异常中断而非永久执行中。
- **供应商配置**：协议/预设/模型下拉、手动添加模型、自定义请求头、整理要求、DPAPI 密钥、测试连接、获取模型列表、取消等待。
- **快捷键**：`Ctrl+1…4` 切页、`F5` 重扫、`Ctrl+Enter` 执行确认、放大预览时 `Esc` 还原。

高级筛选的「保存要求」只保存条件，点击「开始扫描」或按 `F5` 后生效。

默认数据文件：`gui.json`、`Name_backup\rename_*.json`、`Extract\Rollback_Log\rollback_*.json`、`Extract\Rollback_Log\backups\`、`presets\*.json`、`llm_provider.json`、`llm_instruction.txt`、`llm_credential.dat`。

## 构建

需要 Rust nightly 与 Windows MSVC：

```powershell
cargo +nightly test --workspace
cargo +nightly build --release -p filecat-gpui
powershell -File tools/build_gpui_release.ps1
```

项目与详细说明：<https://github.com/Utpop/FileCat>
