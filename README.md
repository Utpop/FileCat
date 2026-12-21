# FileCat

FileCat 是面向 Windows 10/11 x64 的本地文件整理工具，用于批量重命名、文件提取、执行记录与撤销。桌面端使用 **Rust + 官方 GPUI 0.3** 原生渲染，以单个 `FileCat.exe` 运行，无需安装额外运行环境，也没有控制台窗口。

当前版本：**4.0.0** · [下载最新版本](https://github.com/Utpop/FileCat/releases/latest) · [查看全部发布](https://github.com/Utpop/FileCat/releases)

## 下载与运行

1. 从 Releases 下载 `FileCat-4.0.0-gpui-win64.zip` 或单文件 `FileCat.exe`。
2. 解压后双击 `FileCat.exe`。
3. 选择文件夹或拖入文件，配置规则，预览并确认后执行。

界面最小尺寸约 1240×720。扫描、重命名、提取、日志与网络请求均在本机执行。

## 功能

### 文件重命名

- 选择目录或拖入路径；按全部/文件夹/图片/视频筛选，支持子文件夹、隐藏项。
- **高级筛选**支持文件名包含/不含、只扫描/排除扩展名、最大深度、按文件内容校验格式。点「保存要求」只保存条件与徽标；点击「开始扫描」或按 `F5` 才应用。
- **24 种规则**：插入文字、删除文字、删除指定字符集、文本替换、正则替换、按分隔符切取、大小写转换、去首尾空白与尾点、合并重复字符、URL 安全名、转写、简繁转换、Windows 文件名清理、移动字符位置、数字补零、编号、音视频序列化、随机化、插入日期、模板、追加文件校验值、按真实类型改正扩展名、扩展名处理、LLM 精简。
- 添加规则时按用途分组展示全部类型；规则属性只显示当前规则生效的字段，编号/序列化使用紧凑的起始值、步长、补零宽度首行。
- 所有枚举选项使用下拉菜单。规则属性、标题区类型选择、扫描对象、排序方式、提取方式/深度/冲突策略、供应商协议/预设/模型均直接点选。
- 规则可启用/停用、上移、下移、复制、删除；未启用规则以中性灰底和「未启用」徽标区分。
- 支持作用范围、定位文字、字符区间、出现次数、保留扩展名、保留分隔符等高级属性。
- 预览阶段校验待重命名、名称未变、冲突、无效、已跳过状态；可取消勾选单行，仅对勾选行执行。
- 执行前确认，真实落盘不覆盖已有目标，并生成可撤销的重命名日志。
- 预设支持内置/自定义加载、保存当前、编辑、内置另存、隐藏恢复、删除确认、导入导出与打开目录。
- 支持导出工作台 CSV（UTF-8 BOM，8 列）。

### 文件提取

- 按目标目录分组生成提取计划；支持一次到底/逐级上移、深度、全部/图片/视频、排除目录与扩展名。
- 同名冲突支持自动改名、跳过、覆盖；覆盖前需危险确认并备份旧目标。
- 支持组折叠、全部展开折叠、实时文本筛选、模拟运行与后台真实执行。
- 展示进度、百分比、耗时、平均速率，可中途停止；停止后已完成保留，未处理保持原状。
- 撤销上次可恢复源文件与旧目标，并清理本次生成的空目录。
- 支持导出提取 CSV（UTF-8 BOM，10 列）。

### 执行记录

- 合并显示重命名和文件提取两类撤销日志。
- 支持目录筛选、展开逐条明细、确认后逐条撤销。
- 明确区分可撤销、已撤销、日志损坏与文件缺失。

### 供应商配置与 LLM 精简

- 支持 OpenAI Chat Completions、OpenAI Responses、Anthropic Messages 协议及内置供应商预设。
- 协议、预设、模型均为下拉选择；支持手动添加模型、自定义请求头和整理要求编辑。
- API Key 掩码输入，仅保存在内存与 Windows DPAPI 加密文件中，不写入配置 JSON、预设或日志。
- 支持后台测试连接、获取并保存模型列表、取消等待。
- LLM 规则可在工作台后台批量精简文件名并重新校验预览；取消后停止重试与后续批次，迟到结果不会回写。

## 界面与交互

- `Ctrl+1` 文件重命名、`Ctrl+2` 文件提取、`Ctrl+3` 执行记录、`Ctrl+4` 供应商配置。
- 工作台 `F5` 重新扫描；`Ctrl+Enter` 打开执行确认。
- 规则属性标签右对齐、输入控件左对齐；不同规则使用一致的标签留白。
- 内容超出时显示可见滚动条；规则属性为滚动条预留槽位，控件与滚动条不重叠。
- 弹层与页面主体分层绘制，打开菜单或高级筛选不会改变页面布局。

## 数据位置

默认数据目录：`%APPDATA%\FileCat`。设置环境变量 `NAMECAT_LOG_DIR` 可改用独立目录。

| 路径 | 内容 |
|---|---|
| `gui.json` | 上次工作目录、隐藏的内置预设等偏好 |
| `Name_backup\rename_*.json` | 重命名撤销日志 |
| `Extract\Rollback_Log\rollback_*.json` | 文件提取撤销日志 |
| `Extract\Rollback_Log\backups\` | 覆盖前备份的旧文件 |
| `presets\*.json` | 自定义预设（不含密钥） |
| `llm_provider.json` | 供应商配置（不含 API Key） |
| `llm_instruction.txt` | 全局整理要求 |
| `llm_credential.dat` | Windows DPAPI 加密的 API Key |

FileCat 只在本机处理文件。仅在用户主动使用 LLM 精简时向所配置的供应商发送规则指定的文件名称片段，不发送文件内容。

## 构建与测试

需要 Rust nightly（`rust-toolchain.toml` 已固定）与 Windows MSVC 构建工具。

```powershell
cargo +nightly test --workspace
cargo +nightly build -p filecat-gpui
cargo +nightly build --release -p filecat-gpui
powershell -File tools/build_gpui_release.ps1
```

优化产物位于 `target/release/FileCat.exe`；打包脚本生成 `dist/gpui/FileCat-4.0.0-gpui-win64.zip` 并输出 SHA-256。

## 仓库结构

```text
crates/
  filecat-gpui/           GPUI 原生界面、四页、控件、下拉/弹层、主题与后端桥
  namecat-core/           重命名核心：扫描、规则、模板、校验、落盘、日志、预设、LLM、DPAPI、HTTP
  namecat-extract-core/   提取核心：计划、执行、覆盖备份、停止、回滚、CSV
assets/                   应用图标
tools/build_gpui_release.ps1   构建、测试、打包
tools/gpui_background.ps1      离屏回归辅助
docs/GPUI_MIGRATION.md         详细验证记录与已知边界
```

项目主页：<https://github.com/Utpop/FileCat>
