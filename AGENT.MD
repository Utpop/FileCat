# AGENT.MD — FileCat 最新维护指南

> 最后核对：2026-12-19，分支 `R_GPUI`（基于 `main` 的 `b5e0855` / v3.0.14）。本文件只记录当前仍成立的事实；历史审计、已修复缺陷与旧版路径已移除。迁移进度唯一明细见 [`docs/GPUI_MIGRATION.md`](docs/GPUI_MIGRATION.md)。

## 1. 当前目标与版本

- **当前开发分支**：`R_GPUI`。目标是把原 Python + PySide6 桌面 GUI 全量迁移为**纯 Rust + GPUI**；四页功能、布局、文案、交互需与 Python 版一致。
- **当前版本**：`3.0.14`。`Cargo.toml` 的 workspace package version、`engine/__init__.py:APP_VER` 一致；原生应用显示 `FileCat v3.0.14`。
- **技术栈事实**：官方 `gpui` / `gpui_platform` crates.io 最新正式版是 **0.3.0**（没有 1.0.0；1.0.0 是社区组件库 gpui-component）。GPUI 0.3 的 `gpui-macros` 需要 nightly（`trim_prefix_suffix`），根 `rust-toolchain.toml` 已固定 `nightly`。仅编译需要 nightly，产物是普通原生 exe。
- **迁移尚未完成**：不要声称已经达到与 Python 版完全一致，也不要标记整个目标完成。以 `docs/GPUI_MIGRATION.md` 的进度矩阵为准。

## 2. 仓库地图

| 路径 | 现状与职责 |
|---|---|
| `crates/filecat-gpui/` | **新纯 Rust GPUI 应用**，package `filecat-gpui`，bin `FileCat`。只依赖 GPUI + `namecat-core` + `namecat-extract-core`，**不依赖 `namecat-py`、不加载 Python/PySide6** |
| `crates/namecat-core/` | 纯 Rust 重命名核心：scan / rules / context / plan / validate / rename / logs / presets / llm / provider / secrets / http 等。GPUI 后端直接复用 |
| `crates/namecat-extract-core/` | 纯 Rust 文件提取核心：plan / execute / rollback / csv。GPUI 提取页直接复用 |
| `crates/namecat-py/` | PyO3 绑定，供旧 Python 入口与既有脚本使用；纯 Rust 应用不链接 |
| `engine/` `ui/` `adapters/` `workers/` `main.py` | 旧 Python/PySide6 实现，当前仍保留在分支中作为视觉/行为迁移对照；不是纯 Rust 发布路径 |
| `verify/` | 旧 Python 验证脚本；`verify/history_detail_smoke.py` 含 v3.0.14 的撤销/日志列回归 |
| `build_exe.py` `rust_build.py` | 旧 Python 打包 / PyO3 引擎构建脚本，属于旧路径 |
| `docs/GPUI_MIGRATION.md` | GPUI 迁移进度矩阵、已完成/待补项、验证钩子 |
| `docs/` 其它旧文档 | HANDOFF / TEST_REPORT / DESIGN 等为历史资料，可能过时，不作为当前事实来源 |

### `crates/filecat-gpui` 模块

```text
Cargo.toml            gpui 0.3 / gpui_platform 0.3 / rfd 0.15 / ureq 3 / unicode-segmentation 1
assets/icons/*.svg    从 ui/base.py ICONS 导出的 33 个线性图标（include_bytes 内嵌）
assets/app_icon.png   应用图标（内嵌）
build.rs              winresource 嵌入仓库 assets/app_icon.ico 与产品版本资源
src/main.rs           入口：注册 TextInput 按键、打开 1440x900 窗口（最小 1240x720）、加载内嵌 Assets
src/app.rs            根视图/状态：顶栏、侧栏四页切换、状态栏、LLM 气泡、待执行/撤销/提取确认弹层与监听
src/assets.rs         AssetSource：icons/<name>.svg 与 app_icon.png 全部内嵌
src/theme.rs          Python ui/base.py 色板/圆角/窗格尺寸/语气色
src/widgets.rs        原生文本、按钮 7 kind、Badge、Chip、Check、Select、Input 外观、PageHead、EmptyState
src/input.rs          通用单行 TextInput（官方 input 示例 IME/选区/剪贴板实现 + FileCat 皮肤；masked 密钥模式）
src/backend/mod.rs    数据根解析：NAMECAT_LOG_DIR 优先，否则 %APPDATA%\FileCat；重命名日志在其 Name_backup
src/backend/prefs.rs  gui.json 读写（last_root），过滤敏感键
src/backend/history.rs 读取/归并两类真实日志，结果口径/颜色/可撤销判定
src/backend/rename.rs 原生重命名服务：scan_root、compute_plan、apply_plan、export_csv
src/backend/llm_transport.rs UreqTransport：ureq 3 实现 core http::Transport
src/backend/llm_client.rs 原生 LLM 批量精简服务：core payload/extract/parse + UreqTransport
src/pages/workspace.rs 文件重命名页
src/pages/extract.rs   文件提取页
src/pages/history.rs   执行记录页
src/pages/llm.rs       供应商配置页
```

## 3. 构建、运行与验证

```powershell
cargo +nightly build -p filecat-gpui     # 开发构建 → target/debug/FileCat.exe
cargo +nightly test  -p filecat-gpui     # 当前 16 个原生单测/后端集成测试
cargo +nightly run   -p filecat-gpui     # 启动原生窗口
```

- 根 `rust-toolchain.toml` 已固定 nightly；`cargo +stable fmt --package filecat-gpui` 可用于格式化（nightly 未装 rustfmt）。
- 最近验证结果：`cargo +nightly build -p filecat-gpui` 成功且无 warning；`cargo +nightly test -p filecat-gpui` **16 passed / 0 failed**（LLM 客户端 mock 服务路径/Bearer/解析/缺 Key 不联网、LLM 映射注入 compute_plan_with_llm 校验、LLM 默认/skip_ext/失效签名；另覆盖规则默认值/高级属性/skip_ext/keep_sep、请求头解析+粘贴规整、CSV、提取与重命名真实落盘撤销、ureq、拖放去重）。
- 单测覆盖：重命名 kinds 映射、原生扫描零改动、文本规则算名+真校验、number 编号、真实落盘→撤销日志→core undo 还原、CSV BOM/CRLF/表头/转义；提取默认值、原生扫描/dry-run 零改动、真实执行→日志→undo_path 恢复；历史结果口径优先 exec；ureq Transport 本机 HTTP 请求/响应。
- 原生调试 exe `dist/gpui/FileCat-gpui-debug.exe` 与优化 exe `dist/gpui/FileCat-3.0.14-win64-gpui.exe`（`cargo +nightly build --release -p filecat-gpui`，约 18.3MB，实机启动存活）均在忽略目录；`dist/`、`target/`、`_vendor/`、`build/` 等均为忽略生成物。build.rs 用 winresource 嵌入仓库 `assets/app_icon.ico` 与版本资源（FileVersion 3.0.14.0 / ProductVersion 3.0.14 / ProductName FileCat / FileDescription FileCat 纯 Rust GPUI 桌面端），ExtractAssociatedIcon 可读图标。`tools/build_gpui_release.ps1`（可选 -SkipTests）跑测试+release 构建并把 exe 与 `crates/filecat-gpui/README.md` 压成 `dist/gpui/FileCat-3.0.14-gpui-win64.zip`（7.89MB，最新 SHA-256 3FEDF16940FB5434CB3BFECD85C5EE4B538C710A4A33B229B895DC078DE3AE46；最新优化 exe 已实机启动存活，标题 FileCat 3.0.14、工作集约43.9MB、stderr 无输出；旧 zip 曾解压验证）。R_GPUI 尚未创建纯 Rust GitHub Release，最终验收/发布动作待用户确认；`main` 的 v3.0.14 Release 是旧 Python 打包产物。
- 截图回归钩子（仅验证用环境变量，正常启动不设置）：`FILECAT_GPUI_START_PAGE=workspace|extract|history|llm`、`FILECAT_GPUI_START_ROOT=<目录>`、`FILECAT_GPUI_AUTOSCAN=1`（workspace 启动扫描）、`FILECAT_GPUI_DEMO_RULE=1`（workspace 演示 replace a→A）。提取页以 `extract` 启动且给根时会立即生成计划。
- 验证口径：后端逻辑有单测才可说“已验证”；UI 只启动冒烟的要明确写“点击链路未自动实测”。不要编造未运行的测试结果。

## 4. 原生实现当前事实

### 外壳与控制

- 顶栏、四项侧栏导航、状态栏、左下 LLM 气泡（最高优先工作台 LLM 精简运行/错误状态；其次供应商页后台测连/拉取；未测过才显示本机配置态；配置/规则编辑清除过期结论）、帮助按钮已接原生帮助弹层（列数据/日志/预设/LLM要求文件路径与项目主页，知道了关闭）。
- 已确认弹层：重命名执行确认、执行记录撤销确认、提取覆盖策略的危险操作确认（仅 conflict=overwrite；rename/skip 直接后台执行，对齐 Python）、提取撤销上次确认。确认层为 GPUI 绝对定位遮罩。
- 内置 TextInput：焦点/光标/选区、鼠标定位、Ctrl+A/C/V/X、退格/删除/Home/End、IME 标记；固定宽度有框皮肤，宽度参数 <=0 时 flex_1（默认无框供外层画框，`flexible_framed()` 保留自身有框皮肤）；`masked()` 只显示与字节等长的 `*`，真实值留内存。
- 快捷键：TextInput 自身编辑绑定 + 根视图 on_key_down 的 Ctrl+1..4 切页、工作台 F5 重扫/重算、Ctrl+Enter 有待执行 ok 时弹重命名确认；实际按键链路未自动化实测，其它页专属快捷键未做。拖放：工作台/提取页 on_drop(ExternalPaths)；工作台对齐 Python add_paths（按 normcase 口径去重；≤64 逐项验存在并过滤，>64 首尾各8个采样验存在但保留全部；单个目录→根全扫；多路径/单文件→父目录与所选目录的公共祖先为根，原始路径交 core ScanOptions.selected；跨盘无公共祖先时 strict_selected=true、根取首项父目录），拖入立即原生扫描/按规则重算并写 last_root；提取页运行中拒绝、空闲清旧结果并提示扫描。真实系统多文件拖放 UI 未自动化实测，core selected 过滤/路径去重有单测。加载预设/保存为预设/帮助弹层已实现。

### 文件重命名（workspace）

- 已完成：与 Python 实机对照的空态/工具栏/规则双卡(240)/预览/摘要布局；gui.json last_root 回填；rfd 目录选择；可编辑路径框（改动清空旧清单并同步状态栏路径）；原生清单扫描 `backend::rename::scan_root_selected`（core `scan::scan`，kinds/recursive/include_hidden/sort_mode/selected/strict_selected 对齐 Python；普通扫描清空 selected，拖放扫描用当前 drop_selected/drop_strict；wrapper scan_root 保留供测试）；扫描清单表 8 列；行勾选框真实可点（unchecked HashSet），「全选」清空排除、「全不选」全排除，重扫清空；摘要待重命名/已跳过按勾选修正；未勾选的 ok 项执行时改标 skip 不落盘（Ctrl+Enter 同样扣除）。
- 规则链：原生 `Rule`；可添加 replace 规则、选择、启停、上移下移、复制（`make_rule` 新 id）、删除；行内动作 stop_propagation。「加载预设」支持内置+自定义并应用规则/plan overrides/完整 scan.kinds；自定义行有重命名（铅笔→原生输入层→core presets::load/改 name/preset_path/save，路径变化后 delete 旧文件并分别报告）、导出（rfd 保存框写原始 JSON）与删除（core `presets::delete`）图标；内置行删除只写 `gui.json.deleted_builtin` 隐藏（对齐 Python prefs 口径，prefs helpers hidden_builtin_presets/set/restore），标题栏「恢复内置」清空隐藏列表、「打开目录」打开 presets；「导入…」rfd JSON→core load_value/from_dict/save；「保存为预设」原生输入保存当前规则/plan/扫描档/说明。仍缺 Python PresetDialog 的编辑内置另存自定义、编辑说明（当前重命名只改名）、列布局/删除二次确认。
- 属性面板：三个 TextInput 写回 a/b/c；类型下拉开放全部 24 种（含 llm，默认 extras instruction=""/lang=zh/max_len=24/style=natural，skip_ext=false；A/B/C 标签整理要求/输出语言/名字最大长度，llm 额外显示 `rule_style_input` 名字风格，均回写 extras）。`default_rule(kind)` 对齐 Python DEFAULTS；添加/切换/复制保留字段与 extras。number/renumber 额外显示步长/范围/倒序；其它高级输入 selector/charset/occurrence、skip_ext/keep_sep 复选已接；属性内容区可滚动；选择/添加/切换统一 sync_rule_fields。`llm_chain_signature` 覆盖所有启用 LLM 的 id/instruction/lang/max_len/style；规则变化 refresh_plan 清建议/错误并作废旧代。
- 原生 LLM 精简接线（对齐 Python engine/llm_resolve）：`backend::rename::build_llm_call` 对每条启用 LLM 按当前条目先应用前缀规则并 split_ext/selector/charset/occurrence 取片段；工作台由 `FileCatApp::start_workspace_llm` 后台顺序读取规则 instruction（空读要求文件）/lang/style/max_len（style 由属性面板 `rule_style_input` 编辑并纳入签名），用真实本机配置/DPAPI 调 `suggest_names_with_options`。模型映射按 segment 写 `workspace.llm_item_by_rule[item_idx][rule_id]=got`，后续规则前缀可消费先前 LLM 结果；`compute_plan_with_item_llm` 的 NativeVarSource.extra_dict_get("llm_by_rule", rule.id) 按条目返回建议再原生校验（旧的按原主干 rule map/global map API 保留兼容）。签名覆盖全部启用 LLM 参数；缺 Key 不联网，取消/generation 忽略迟到结果（ureq 仍超时）。限制：多规则顺序请求、请求不可中断；真实 LLM UI 链路未自动化实测。
- 算名：`backend::rename::compute_plan` = core `rules::apply_chain` + `validate::validate_items(RealFs)`；`NativeVarSource`（RefCell<NameCtx> 实现 VarSource）+ `plan::with_number_rule/assign_numbers` 支持模板变量与全局编号；返回 new_name/status/note；文本/编号/模板/多数简单规则可用，分组编号 extras/LLM 未完整透传。预览表真实显示新名/状态色/说明，摘要显示 ok/same/conflict/error/skip 真实计数；点「预览变更」或带规则扫描触发，改规则/属性等清空旧计划。
- 真正执行：`apply_plan(root,items,planned,chain,log_dir)` 仅取 ok 项 → core `rename::execute`（非覆盖/失败整批回滚）→ core `logs::save_log` 写撤销日志；不可写日志明确 warning。UI「执行重命名」按已勾选 ok 数启用→确认层显示待改/跳过数→`workspace.execute_plan` 把未勾选 ok 克隆改标 skip 后调用原生执行→成功后重扫并清空旧计划/勾选→状态栏报告结果。
- 导出 CSV：`export_csv` 8 列同 Python，UTF-8 BOM+CRLF+RFC4180，core `ops::csv_text`；UI rfd 保存框。**UI 点击执行/保存框链路未自动化实测**，后端落盘→日志→undo 已单测真实验证。

### 文件提取（extract）

- 已完成：布局/空态/选项/分段选择/底部进度条+胶囊+按钮对齐；选项切换（类型/搬运/深度/同名/清空空目录）；排除目录/扩展名真实 TextInput 接 `ExtractOptions::parse_list`（编辑后清空旧计划待重扫）；清单筛选为弹性有框 TextInput，按名称/路径/状态/说明实时内存过滤（不改计划/磁盘）。
- 原生 `ExtractPage::scan`：core `plan::build_plan` 真实生成计划并填充按目标父目录分组的清单（列宽/状态色/大小）；夹具验证 5 文件 → 4 可执行+1 跳过。组头显示折叠箭头/目录/项数，点击切换 collapsed_groups；「全部折叠/全部展开」按状态启用并批量切换；文本筛选在分组前作用于可见行。
- `dry_run`：core `execute(dry_run=true)` 零改动。`start_real(overwrite_confirmed)`：std::thread 后台执行 core execute(real)（catch_unwind 兜底；危险覆盖需确认、写 rollback 日志），UiProgress + 80ms 轮询刷新进度条/百分比/耗时/速率与计数；完成/失败含耗时与平均速率；运行中禁用重复执行/模拟/扫描入口并启用「停止」（StopFlag 文件间协作取消）；执行后消费旧计划。开始提取仅 overwrite 弹原生「确认危险操作」层（Python danger note + backups 路径，确认后 confirmed=true），rename/skip 直接 start_real(false)；「撤销上次」确认层已接，`undo_latest_native` core rollback::undo_latest，打开目录/撤销日志用资源管理器；apply_real 保留备用。真实 UI 运行/停止/确认点击未自动化实测；指定某条日志撤销待补。
- CSV：「导出 CSV」有结果时启用，rfd 保存框 → core `csv::export_to_path`。

### 执行记录（history）

- 已完成：真实读取 `%APPDATA%\FileCat\Name_backup` 与 `Extract\Rollback_Log`（或 `NAMECAT_LOG_DIR` 覆盖；NAMECAT_LOG_DIR 直接作为重命名目录与提取 program_root）。本机实测 34 条=重命名22+提取12，按时间倒序。
- 8 列布局与 Python 一致：时间150/类型84居中/目标目录1fr/数量96/结果按文字定宽/日志200/操作90右内边距44；日志列用 Fixed/Preferred 策略防重叠。结果口径颜色同 Python（exec 优先，其次 summary；提取 result/state）。
- 交互：刷新、全部目录、rfd 选目录、用工作台目录；行可撤销按钮弹确认层→core `logs::undo`（重命名）或 `rollback::undo_path`（提取）→刷新；无撤销项显示「—」。行展开详情、结果列宽度像素级微调、完整虚拟滚动待补。日志文本尾部省略号有细微差异。

### 供应商配置（llm）

- 已完成首屏布局与真实配置读取：`provider::effective_provider_config(config_path,secret_path)`；显示当前生效明细（名称/协议/基础URL/密钥仅已保存与否/模型/模型数/配置来源）；`llm_instruction.txt` 真实内容只读展示+行数+路径。
- 可编辑：供应商名称、基础URL、模型列表URL、手动模型名（固定宽 TextInput）；API Key 为 masked TextInput（留空沿用已保存）；自定义请求头为单行 TextInput，格式 `Key: Value`，多条以 `;` 分隔，`parse_headers/format_headers` 往返有单测，随 sync_from_inputs 进入 cfg.headers 并保存/测连/拉模型生效；reload 时格式化回填。`semicolon_newlines()`：Ctrl+V 粘贴 CRLF/LF 多行文本自动换为 `; `（可直接从 Python 多行框粘贴），回车也插入 `; `；普通输入仍把换行变空格。限制：值内含分号不支持、显示仍是单行，不等价 Python 可见多行编辑域。
- 协议下拉轮换 core `PROTOCOLS`；预设下拉轮换 `PROVIDER_PRESETS` + core `apply_preset` 回填输入框；模型下拉轮换 `cfg.models`；「添加」手动模型去重入列表并选中。改动会点亮「有未保存的修改」。
- 「保存配置」：core `provider::save_config` 写 `llm_provider.json`，密钥输入非空时经 core `secrets`(DPAPI) 单独保存，留空 None 不动；成功后清输入/标脏/回状态。**未在真实用户配置上点击保存测试**。
- 「打开配置目录」资源管理器打开数据根；整理要求重新加载/恢复默认/保存要求已接 core；新增「在记事本中编辑…」按钮，经 core `llm::ensure_instruction_file` 确保文件存在后启动 notepad 打开真实要求文件，保存后点重新加载回填。这只是外部编辑通道，应用内仍是只读展示、不是 Python 等价的多行编辑域；真实点击未自动化实测。
- 「测试连接」调 core `provider::test_connection` + `backend::llm_transport::UreqTransport`（ureq3 纯 Rust），在 `cx.spawn` + `background_executor().spawn` 后台线程执行；运行中防重复点击，徽章与左下气泡显示测试中…/已连接(绿点)/连接失败(红点)/未就绪，完成回主线程写状态栏与 last_test；「获取模型列表」同样后台调用 core `provider::list_models`，完成后替换 cfg.models、空模型选首个、标脏并提示保存。两行各有「取消」按钮，取消或任意配置输入编辑会递增 probe_generation/fetch_generation 并清忙态，迟到结果被丢弃；底层 ureq 请求仍运行至超时，非真实网络中断。真实点击取消未自动化实测。
- 工作台 LLM 精简在左下气泡中也可见：`workspace.llm_running` 时优先显示蓝点「LLM 精简中…」与可取消提示；工作台精简错误（排除用户已取消）红点显示原因；供应商页自身测连/拉取状态在其后。

## 5. 当前未完成清单（按优先级）

1. 重命名规则余量：独立预设管理页（加载、保存当前、删除、导入导出、重命名已完成）、LLM 智能精简、执行前更丰富确认摘要细节（selector/charset/occurrence、skip_ext/keep_sep 与编号锚点已接）。
2. 提取：指定某条日志撤销、导出/后台执行/停止/覆盖确认的实际点击自动化验证（后台执行+进度/耗时/速率+协作停止、overwrite-only 确认、分组折叠、筛选、CSV 已接）。
3. 历史：行展开详情面板、日志记录缺失/坏日志提示细节、虚拟滚动。
4. LLM：后台建议按条目/规则解析、style 属性编辑、计划注入已接；真实网络 UI 验证、可中断请求/细粒度超时、多规则并行、测试详情对齐 Python、整理要求与请求头可见多行编辑、完整消息文案。
5. 外壳：预设管理余项（编辑内置另存自定义/说明编辑/独立大窗列布局/删除确认；隐藏内置与恢复、自定义增删改导入导出已接）、更多全局快捷键等（路径拖放与 exe 图标/版本资源已嵌入）。
6. 最终交付：纯 Rust GitHub Release 发布与最终验收（优化 exe/图标版本资源/打包脚本/本地 zip 已就绪）；移除或明确隔离旧 Python 运行期资产。

## 6. 硬约束与工程约定

- 交流中文、结论先行；只写真实完成与验证过的内容，未验证项明确标注。
- 改动尽量小且可逆；不要把真实用户目录/真实日志当测试夹具：测试用 `std::env::temp_dir()` 下带 pid+时间戳的隔离目录并清理；不要覆盖/删除 `%APPDATA%\FileCat` 真实配置与日志。
- 密钥只在内存与 core DPAPI secrets 中；界面用 masked 输入，不回显明文，不写日志/预设。
- 数据位置：`%APPDATA%\FileCat\gui.json`、`llm_provider.json`、`llm_instruction.txt`、`Name_backup\rename_*.json`、`Extract\Rollback_Log\rollback_*.json`；环境变量 `NAMECAT_LOG_DIR` 可覆盖数据根（验证时常用，避免污染真实日志）。
- 原生视觉令牌尽量从 `theme.rs`/`widgets.rs` 取，不要页面内自造近似色；对照 Python `ui/base.py` 与实机截图。
- Git：在 `R_GPUI` 分支提交并推送 `origin R_GPUI`，不动 `main`、不合并、不发 Release，除非用户明确要求。提交信息中文说明改动/根因/验证。生成物不入库。
