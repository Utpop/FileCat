# FileCat 4.0.0

**FileCat** 是一款面向 Windows 10/11 x64 的本地文件整理工具：批量重命名、文件提取、执行记录与可撤销操作。4.0.0 是完全由 **Rust + 官方 GPUI 0.3** 编写的原生桌面版本——单个 `FileCat.exe`，原生渲染、无控制台窗口，运行期不依赖 Python、PySide6 或 PyO3。

[下载 4.0.0](https://github.com/Utpop/FileCat/releases/tag/v4.0.0) · [构建与验证记录](docs/GPUI_MIGRATION.md) · [维护事实](AGENT.MD)

## 下载与运行

1. 打开 [Releases](https://github.com/Utpop/FileCat/releases)，下载 `FileCat-4.0.0-gpui-win64.zip`（或单文件 `FileCat.exe`）。
2. 解压后双击 `FileCat.exe`，无需安装，也没有 CMD 窗口。
3. 选择文件夹或直接拖入文件，按需添加规则、预览确认，再执行。

界面最小尺寸约 1240×720。所有扫描、改名、提取、日志和网络请求都在本机完成；只有你主动使用 LLM 功能时才会访问所配置的供应商地址。

## 四个页面

### 1. 文件重命名

- 支持选择目录、拖入路径、类型筛选（全部/文件夹/图片/视频/图片+视频）、包含子文件夹、包含隐藏项与**高级筛选**。
- 高级筛选支持文件名包含/不含、只扫描/排除扩展名、最大深度和内容校验；点「保存要求」只保存条件，之后由「开始扫描」或 F5 应用，不会擅自重扫。
- **24 种规则**：插入文字、删除文字、删除指定字符集、文本替换、正则替换、按分隔符切取、大小写、去首尾空白与尾点、合并重复字符、规范化为 URL 安全名、转写、简繁转换、Windows 文件名清理、移动字符位置、数字补零、编号、音视频文件序列化、随机化、插入日期、模板、追加文件校验值、按真实类型改正扩展名、扩展名、LLM 精简。
- 添加规则打开按用途分组的 24 种规则选择器；所有选项为**真下拉菜单**，可一次直接选中，不再点击轮换。
- 规则属性按当前规则只展示真正需要的字段；编号类采用紧凑首行 `起始值 / 步长 / 补零宽度`，标签右对齐、输入左对齐；内容超出时显示可见滚动条。
- 规则可启用/停用、上移、下移、复制、删除；停用规则以中性灰底和「未启用」徽标明确区分。
- 支持作用范围（整个名字、定位文字之后/之前、从…起/到…止、字符区间）、定位文字、第几次出现、保留扩展名不变等高级能力。
- 先**预览变更**并校验：待重命名、名称未变、冲突、无效、已跳过及说明；可单独取消勾选某些行，未勾选行不会落盘；执行前有确认层。
- 真实落盘使用不覆盖已有目标的移动语义，并生成重命名撤销日志，可从工作台或执行记录撤销。
- 预设：加载内置/自定义、保存当前规则链、编辑名称说明、内置另存、删除/隐藏与恢复、导入/导出、打开预设目录。
- 支持将当前扫描/计划导出为 UTF-8 BOM CSV。

### 2. 文件提取

- 将散落文件按类型/扩展名整理到目标目录，生成分组计划。
- 支持搬运方式（一次到底/逐级上移）、扫描深度、类型（全部/图片/视频）、排除目录/扩展名、同名冲突策略（自动改名/跳过/覆盖）。
- 支持组折叠、全部展开/折叠、实时文件名/路径/状态筛选、模拟运行与后台真实执行。
- 展示真实进度、百分比、耗时、平均速率，可中途协作停止：已完成的保留，未处理的保持不动。
- 覆盖已有文件前必须经过危险确认，旧目标先备份；「撤销上次」恢复源文件、旧目标并清理新生成的空目录。
- 支持导出提取明细 CSV。

### 3. 执行记录

- 合并展示重命名撤销日志与文件提取回滚日志。
- 支持目录筛选、行展开查看逐条文件明细、确认后逐条撤销。
- 对已撤销、损坏、缺失的日志给出明确状态，不把已撤销记录误报为损坏。

### 4. 供应商配置与 LLM 精简

- 支持 OpenAI Chat Completions、OpenAI Responses、Anthropic Messages 协议，以及内置供应商预设和自定义地址。
- 协议、预设、模型均为真下拉选择；支持手动添加模型、自定义请求头、整理要求逐行编辑。
- API Key 输入掩码显示，只保存在内存与 Windows DPAPI 加密文件中；不进入配置 JSON、预设或日志。
- 支持后台测试连接、获取并保存模型列表、取消等待；工作台 LLM 规则将无意义文件名批量精简后再进入规则链，并重新校验预览。
- 取消后不再重试或发送下一批，迟到结果不会回写当前界面。

## 交互细节

- `Ctrl+1` 文件重命名 · `Ctrl+2` 文件提取 · `Ctrl+3` 执行记录 · `Ctrl+4` 供应商配置。
- 工作台 `F5` 重新扫描、`Ctrl+Enter` 打开执行确认。
- 可滚动区域显示明确滚动条；规则属性为滚动条预留独立槽位，不与输入框重叠。
- 所有菜单/弹层和应用主体分层渲染，打开弹层不会改变页面、预览或摘要栏尺寸。

## 数据与隐私

默认数据根：`%APPDATA%\FileCat`。调试或便携测试可设置环境变量 `NAMECAT_LOG_DIR` 指向隔离目录。

| 路径 | 用途 |
|---|---|
| `gui.json` | 上次工作目录、隐藏的内置预设等偏好 |
| `Name_backup\rename_*.json` | 重命名撤销日志 |
| `Extract\Rollback_Log\rollback_*.json` | 文件提取撤销日志 |
| `Extract\Rollback_Log\backups\` | 覆盖前备份的旧文件 |
| `presets\*.json` | 自定义预设，不含密钥 |
| `llm_provider.json` | 供应商配置，不含 API Key |
| `llm_instruction.txt` | 全局整理要求 |
| `llm_credential.dat` | Windows DPAPI 加密的 API Key |

FileCat 不会上传文件内容；重命名和提取均在本机磁盘完成。启用 LLM 精简时发送的是规则指定的文件名称片段，不发送文件内容。

## 从源码构建

需要 Rust nightly（根目录 `rust-toolchain.toml` 固定）与 Windows MSVC 构建工具。

```powershell
# 运行全部纯 Rust 测试
cargo +nightly test --workspace

# 开发构建
cargo +nightly build -p filecat-gpui

# 优化 release 并生成 zip + SHA-256
powershell -File tools/build_gpui_release.ps1
```

产物：

- `target/release/FileCat.exe`
- `dist/gpui/FileCat-4.0.0-gpui-win64.zip`（只含 `FileCat.exe` 与说明文件）

nightly 仅用于编译 GPUI 0.3 的宏，成品是普通原生 Windows GUI exe。格式化可用 `cargo +stable fmt --package filecat-gpui`。

## 仓库结构

```text
crates/
  filecat-gpui/           GPUI 原生窗口、四页、控件、下拉/弹层、主题、后端桥
  namecat-core/           重命名核心：扫描、规则链、模板、校验、落盘、日志、预设、LLM、DPAPI、HTTP
  namecat-extract-core/   提取核心：计划、执行、覆盖备份、协作停止、回滚、CSV
assets/                   应用图标
tools/build_gpui_release.ps1   测试 + release 构建 + zip
tools/gpui_background.ps1      离屏无激活回归辅助
docs/GPUI_MIGRATION.md         迁移、逐项验证证据与已知边界
```

工作区仅包含三个纯 Rust crate，`Cargo.lock` 不含 `pyo3` / `namecat-py`。

## 验证

- `cargo +nightly test --workspace`：全部通过，其中 `filecat-gpui` 35 项、工作区合计 196 项。
- 真实原生 GUI 链路覆盖扫描、预览、确认落盘、撤销、覆盖备份、停止、日志明细、预设/CSV 原生对话框、下拉单选。
- LLM 使用本机回环兼容服务验证成功/失败/取消/鉴权，并完成过真实 DeepSeek API 的测连与单文件精简。
- 详细证据与已披露体验边界见 [docs/GPUI_MIGRATION.md](docs/GPUI_MIGRATION.md)。

## 版本

当前版本 **4.0.0**：规则属性按规则类型自适应排版并全面中文化、真下拉菜单、可见滚动条、停用规则样式、供应商页完善，以及从 Python/PySide6 到纯 Rust GPUI 的完整迁移。

项目主页：<https://github.com/Utpop/FileCat>
