# FileCat v3.0.14

FileCat 是 Windows 10/11 64 位的批量重命名、文件提取与执行记录管理工具。当前仓库是**纯 Rust 原生桌面应用**：界面由官方 GPUI 0.3 渲染，业务、网络、密钥与日志全部在 Rust 内完成；运行期不依赖 Python、PySide6 或 PyO3。

## 下载与运行

免安装版发布包只含 `FileCat.exe` 与 `README.md`，解压后双击即可。界面最小尺寸 1240×720，建议 1440×900 或更大。

也可以从源码构建：

```powershell
cargo +nightly test --workspace
cargo +nightly build --release -p filecat-gpui
powershell -File tools/build_gpui_release.ps1
```

仓库根 `rust-toolchain.toml` 固定 nightly（GPUI 0.3 的宏需要 nightly 编译，产物仍是普通 Windows exe）。优化输出在 `target/release/FileCat.exe`，打包脚本生成 `dist/gpui/FileCat-3.0.14-gpui-win64.zip` 并打印 SHA-256。

## 功能

- **文件重命名工作台**：真实扫描目录/拖入路径、类型筛选、包含子文件夹与隐藏项、多列清单、行勾选和全选/全不选。24 种规则（增删/切取/修饰/编号/模板/编码/哈希/扩展名/随机串/日期/LLM 精简等）；支持 A/B/C、编号步长/范围/倒序/前后锚点、作用范围/字符/出现次数、`skip_ext`、`keep_sep`。先预览算名并原生校验（待重命名/名称未变/冲突/无效/已跳过），确认后真实落盘并写撤销日志；未勾选的项不会执行。支持加载/保存/编辑/隐藏恢复/删除/导入/导出预设，导出工作台 CSV。
- **文件提取**：扫描生成按目标目录分组的计划，支持一次到底/逐级上移、深度、类型、排除目录/扩展名、冲突策略（自动改名/跳过/覆盖）、清理空目录。支持组折叠、全部展开/折叠、实时文本筛选、后台执行与真实进度/耗时/速率、协作停止、撤销上次；覆盖前必须确认并备份旧目标，撤销恢复旧目标与源文件。支持导出提取 CSV。
- **执行记录**：读取重命名与提取两类真实撤销日志，目录筛选、行展开查看逐条明细、确认后按日志撤销，已撤销/损坏/缺失日志有明确提示。
- **供应商与智能精简**：OpenAI Chat Completions / Responses / Anthropic Messages 协议配置，供应商预设、协议与模型循环选择、手动添加模型、自定义请求头、整理要求编辑与保存、测试连接、获取模型列表、取消等待。API Key 仅保存在内存与 Windows DPAPI 密文中，掩码输入不回显；工作台 LLM 规则后台批量请求并按条目注入算名，成功/部分成功/全失败状态明确，取消后不再重试或续批。
- **通用交互**：Ctrl+1…4 切页、F5 工作台重扫、Ctrl+Enter 打开执行确认；原生确认层；左下角真实状态气泡（测连/精简中/成功/失败）。

## 数据位置

默认数据根为 `%APPDATA%\FileCat`；设置 `NAMECAT_LOG_DIR` 可改用隔离目录（测试/便携使用）。

| 路径 | 内容 |
|---|---|
| `gui.json` | 上次工作目录、隐藏的内置预设等界面偏好 |
| `Name_backup\rename_*.json` | 重命名撤销日志 |
| `Extract\Rollback_Log\rollback_*.json`、`backups\` | 文件提取撤销日志与覆盖备份 |
| `presets\*.json` | 自定义预设（不含密钥） |
| `llm_provider.json`、`llm_instruction.txt` | 供应商配置、整理要求 |
| `llm_credential.dat` | Windows DPAPI 加密的 API Key（不写入配置/预设/日志） |

## 仓库结构

```text
crates/filecat-gpui/          原生 GPUI 应用、页面、控件、后端桥
crates/namecat-core/          纯 Rust 重命名/规则/计划/校验/落盘/日志/预设/LLM/密钥核心
crates/namecat-extract-core/  纯 Rust 提取计划/执行/回滚/CSV 核心
tools/build_gpui_release.ps1 测试 + release 构建 + zip + SHA-256
tools/gpui_background.ps1    离屏、无激活回归辅助（仅测试）
docs/GPUI_MIGRATION.md       迁移与验证记录
```

项目主页：https://github.com/Utpop/FileCat
