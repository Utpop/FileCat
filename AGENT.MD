# AGENT.MD — FileCat 最新维护指南

> 最后核对：2026-12-20，分支 `R_GPUI`（基于 `main` 的 `b5e0855` / v3.0.14）。本文件只记录当前仍成立的事实；历史审计、已修复缺陷与旧版路径已移除。迁移进度唯一明细见 [`docs/GPUI_MIGRATION.md`](docs/GPUI_MIGRATION.md)。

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
src/input.rs          通用单行 TextInput（官方 input 示例 IME/选区/剪贴板实现 + FileCat 皮肤；masked 密钥模式；根节点 overflow_hidden；scroll_x 按光标位置水平滚动视口并同步行/光标/选区绘制与鼠标/IME 坐标）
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
cargo +nightly test  -p filecat-gpui     # 当前 29 个原生单测/后端集成测试
cargo +nightly run   -p filecat-gpui     # 启动原生窗口
```

- 根 `rust-toolchain.toml` 已固定 nightly；`cargo +stable fmt --package filecat-gpui` 可用于格式化（nightly 未装 rustfmt）。
- 最近验证结果：`cargo +nightly build -p filecat-gpui` 成功且无 warning；`cargo +nightly test -p filecat-gpui` **29 passed / 0 failed**（新增 llm::has_unsaved_changes 配置/整理要求独立脏态单测，及 CancellableTransport：已取消不建 TCP/测连取消阻止兜底对话两单测，以及 llm_client 协作取消：inflight 500 后不重试/不续批/不追加失败单测；workspace::rule_a_placeholder 各规则提示非空/LLM≠替换单测、app::root_shortcut 映射/作用域/Ctrl+F5不误触单测与 llm_refine_status 三态；另覆盖已撤销提取空明细、TextInput 水平滚动、历史两类明细、结果列字宽、整理要求拼接、请求头逐行解析、LLM mock/映射/签名、规则高级属性、CSV、真实落盘撤销、ureq、拖放去重）。
- 单测覆盖：重命名 kinds 映射、原生扫描零改动、文本规则算名+真校验、number 编号、真实落盘→撤销日志→core undo 还原、CSV BOM/CRLF/表头/转义；提取默认值、原生扫描/dry-run 零改动、真实执行→日志→undo_path 恢复；历史结果口径优先 exec；ureq Transport 本机 HTTP 请求/响应。
- 纯 Rust 交付审计（headless）：cargo tree -p filecat-gpui --depth 1 --edges normal 直接依赖 anyhow/chrono/gpui 0.3.0/gpui_platform 0.3.0/namecat-core/namecat-extract-core/rfd 0.15.4/serde/serde_json/unicode-segmentation/ureq 3.6.0；完整树匹配 namecat-py|pyo3|python|pyside 为 0。zip 解开仅 FileCat.exe（19,790,336 字节）与 README.md（2405 字节）。nightly 未安装 clippy 组件，未执行 -D warnings clippy；常规 cargo build/test 无 warning。
- 原生调试 exe `dist/gpui/FileCat-gpui-debug.exe` 与优化 exe `dist/gpui/FileCat-3.0.14-win64-gpui.exe`（`cargo +nightly build --release -p filecat-gpui`，约 18.3MB，实机启动存活）均在忽略目录；`dist/`、`target/`、`_vendor/`、`build/` 等均为忽略生成物。build.rs 用 winresource 嵌入仓库 `assets/app_icon.ico` 与版本资源（FileVersion 3.0.14.0 / ProductVersion 3.0.14 / ProductName FileCat / FileDescription FileCat 纯 Rust GPUI 桌面端），ExtractAssociatedIcon 可读图标。`tools/build_gpui_release.ps1`（可选 -SkipTests）跑测试+release 构建并把 exe 与 `crates/filecat-gpui/README.md` 压成 `dist/gpui/FileCat-3.0.14-gpui-win64.zip`（7.95MB，最新 SHA-256 8EA8D3BB3AE973EF73054148C17DB19DE70BD58D09187EB908D3D1E051D08633；最新优化 exe 已实机启动存活，标题 FileCat 3.0.14、工作集约43.9MB、stderr 无输出；旧 zip 曾解压验证）。R_GPUI 尚未创建纯 Rust GitHub Release，最终验收/发布动作待用户确认；`main` 的 v3.0.14 Release 是旧 Python 打包产物。
- 截图回归钩子（仅验证用环境变量，正常启动不设置）：`FILECAT_GPUI_START_PAGE=workspace|extract|history|llm`、`FILECAT_GPUI_START_ROOT=<目录>`、`FILECAT_GPUI_AUTOSCAN=1`（workspace 启动扫描）、`FILECAT_GPUI_DEMO_RULE=1`（workspace 演示 replace a→A）。提取页以 `extract` 启动且给根时会立即生成计划。
- 验证口径：后端逻辑有单测才可说“已验证”；UI 只启动冒烟的要明确写“点击链路未自动实测”。不要编造未运行的测试结果。

## 4. 原生实现当前事实

### 外壳与控制

- 顶栏、四项侧栏导航、状态栏、左下 LLM 气泡（最高优先工作台 LLM 精简运行/错误状态；其次供应商页后台测连/拉取；未测过才显示本机配置态；配置/规则编辑清除过期结论）、帮助按钮已接原生帮助弹层（列数据/日志/预设/LLM要求文件路径与项目主页，知道了关闭）。
- 已确认弹层：重命名执行确认、执行记录撤销确认、提取覆盖策略的危险操作确认（仅 conflict=overwrite；rename/skip 直接后台执行，对齐 Python）、提取撤销上次确认。确认层为 GPUI 绝对定位遮罩。
- 内置 TextInput：焦点/光标/选区、鼠标定位、Ctrl+A/C/V/X、退格/删除/Home/End、IME 标记；固定宽度有框皮肤，宽度参数 <=0 时 flex_1（默认无框供外层画框，`flexible_framed()` 保留自身有框皮肤）；`masked()` 只显示与字节等长的 `*`，真实值留内存。
- 快捷键：TextInput 自身编辑绑定 + 根视图 on_key_down 的 Ctrl+1..4 切页、工作台 F5 重扫/重算、Ctrl+Enter 有待执行 ok 时弹重命名确认。F5 已后台 PostMessage 真键实测：夹具运行中新增 new-after-scan.txt，按键后清单 5→6 项并显示新文件（dist/gpui/shortcut-f5-rescan.png，设置 FILECAT_GPUI_NO_ACTIVATE=1 不激活前台）。Ctrl+1..4/Ctrl+Enter 已抽出纯 root_shortcut(key,control,active) 并被根 on_key_down 直接调用，单测覆盖四页映射、工作台作用域及 Ctrl+F5 不误触 F5。**离屏真实快捷键验证（不抢前台）**：普通 PostMessage 的 Ctrl 修饰不生效；改用仅线程本地 `AttachThreadInput(当前pwsh线程,目标UI线程)+SetKeyboardState` 临时把 VK_CONTROL/左Ctrl高字节置位，再 PostMessage WM_KEYDOWN/UP（从未调用全局 SendInput/keybd_event/SetForegroundWindow），每步恢复旧状态并分离。真实依次 Ctrl+2→提取页、Ctrl+3→执行记录、Ctrl+4→供应商配置、Ctrl+1→回工作台，截图 bg-shortcut-ctrl2/3/4/1.png，GetForegroundWindow 始终不变。模板{n}预设预览5项后 Ctrl+Enter：弹出「执行重命名」确认层「将按当前预览名称真正重命名 5 项」及冲突/回滚说明，背后 plan cover.jpg→1.jpg、a.jpg→2.jpg、notes.txt→3.txt 等5项待重命名（dist/gpui/bg-shortcut-ctrl-enter.png）；未点确认、夹具未改。离屏 WS_EX_NOACTIVATE 下再测 F5：新增 offscreen-f5-new.txt 后清单5→6（bg-shortcut-f5-offscreen.png）。其它页专属快捷键未做。拖放：工作台/提取页 on_drop(ExternalPaths)；工作台对齐 Python add_paths（按 normcase 口径去重；≤64 逐项验存在并过滤，>64 首尾各8个采样验存在但保留全部；单个目录→根全扫；多路径/单文件→父目录与所选目录的公共祖先为根，原始路径交 core ScanOptions.selected；跨盘无公共祖先时 strict_selected=true、根取首项父目录），拖入立即原生扫描/按规则重算并写 last_root；提取页运行中拒绝、空闲清旧结果并提示扫描。真实系统多文件拖放 UI 未自动化实测，core selected 过滤/路径去重有单测。加载预设/保存为预设/帮助弹层已实现。

### 文件重命名（workspace）

- 已完成：与 Python 实机对照的空态/工具栏/规则双卡(240)/预览/摘要布局；gui.json last_root 回填；rfd 目录选择；可编辑路径框（改动清空旧清单并同步状态栏路径）；原生清单扫描 `backend::rename::scan_root_selected`（core `scan::scan`，kinds/recursive/include_hidden/sort_mode/selected/strict_selected 对齐 Python；普通扫描清空 selected，拖放扫描用当前 drop_selected/drop_strict；wrapper scan_root 保留供测试）；扫描清单表 8 列；行勾选框真实可点（unchecked HashSet），「全选」清空排除、「全不选」全排除，重扫清空；摘要待重命名/已跳过按勾选修正；未勾选的 ok 项执行时改标 skip 不落盘（Ctrl+Enter 同样扣除）。**真实窗口消息驱动验证**：临时夹具+START_ROOT/AUTOSCAN 启动最新 debug，PrintWindow 截已扫描 5 行；PostMessage 点击「添加规则」得规则链1条+默认文本替换属性；点「预览变更」得名称全部未变摘要5且执行禁用（workspace-verified/rule-added/preview-clicked.png）。随后真实点击查找框/替换框并 WM_CHAR 输入 `a`→`z`，预览显示 `a.jpg → z.jpg`「待重命名」、其余4未变、执行重命名启用（workspace-real-compute.png）；点击执行进入确认层显示待改1/跳过0/失败整批回滚（workspace-execute-confirm.png，中止时夹具未改）。最后在独立临时夹具+`NAMECAT_LOG_DIR`=临时日志目录完整确认执行：状态栏「重命名完成：成功 1 项，已写入撤销日志」，重扫后 `album\z.jpg` 存在、`a.jpg` 消失、其余4项不变，临时日志目录生成 rename_*.json（workspace-ui-executed.png）。未触碰真实用户文件/日志。
- **行勾选排除与真实落盘离屏验证（新二进制，不抢前台）**：隔离数据根含模板 `{n}` 预设，原生工作台扫描5项、加载预设并预览得 cover.jpg→1.jpg / a.jpg→2.jpg / notes.txt→3.txt / b.jpg→4.jpg / clip.mp4→5.mp4；后台点击第1行勾选框取消 cover，UI变空框/行淡灰，摘要待重命名4、已跳过1、对象5，期间磁盘5文件未改（dist/gpui/bg-workspace-checkbox-unchecked-first.png）。Ctrl+Enter 弹出确认层显示「将按当前预览名称真正重命名 4 项」「冲突、无效或已跳过的 1 项不会执行」（bg-workspace-ctrl-enter-excluded.png）；真实点击确认后状态栏「重命名完成：成功 4 项，已写入撤销日志」，重扫预览已清空规则尚未重应用。磁盘实测原 cover.jpg 保留未动，其余4项变为 album\2.jpg、album\3.txt、album\raw\4.jpg、video\5.mp4，临时日志根新增 rename_*.json 1504字节（bg-workspace-executed-excluding-first.png）。全程 GetForegroundWindow 不变。
- 规则链：原生 `Rule`；各类属性/作用域/复选/LLM 编辑与原生算名校验已接。「加载预设」720宽弹层每行来源+规则数/名称/说明+操作；铅笔→「编辑预设」（名称+说明两输入）；删除/隐藏先确认；坏 JSON 保留坏行；底部汇总；恢复内置/打开目录/导入导出/保存为预设已接。**实机窗口消息驱动验证（独立临时数据根）**：① 点加载预设见4条内置与汇总4/4/0/0（preset-ui-list.png）；点第一条删除弹隐藏确认，确认前未写盘；确认后列表3条且临时gui.json deleted_builtin:["照片序号（四位）"]（preset-hide-confirm.png、preset-ui-hidden.png）；点恢复内置后 gui.json变[]并恢复4条（preset-ui-restored.png）；点第一条内置加载后规则链1条模板{n}、类型筛选变图片+视频、状态栏已加载预设（preset-ui-applied.png）。② 点第一条内置铅笔弹「编辑预设」（preset-edit-builtin.png）；直接保存生成自定义副本状态栏含临时路径，列表内置4条+自定义1条（preset-ui-saved-copy.png）；磁盘JSON实测照片序号（四位）.json 617字节 name/note/rules=1。③ 再打开内置编辑，真实点击名称框末尾 WM_CHAR 输入 `-copy`、点击说明中部输入 ` test`，弹层实时显示名称「照片序号（四位）-copy」、说明「按文件夹各自从 0001 起编号，扩展 test名不变」（preset-edit-typed.png）；点保存后状态栏显示新路径（preset-ui-edited-saved.png），临时目录新增 照片序号（四位）-copy.json 627字节，解析 name=照片序号（四位）-copy、note=…扩展 test名不变、rules=1；原同名自定义副本仍存在。仍缺 Python 独立大窗/表头列完全一致布局；自定义导出、rfd导入/打开目录未逐项点击验证。⑤ 真实点击顶部「保存为预设」：打开原生弹层含标题、说明、名称输入（预填 我的预设）、取消/保存；原来440宽导致 nowrap 长说明溢出弹层与底层文字重叠，截图发现后加宽至640，重拍确认整句「把当前 0 条规则与编号/格式选项保存到本机预设目录；不包含密钥，也不会自动执行。」完整在弹层内且无重叠（preset-save-current-modal.png）。⑥ 真实点击该弹层「保存」：弹层关闭，状态栏「已保存预设「我的预设」：<临时数据根>\presets\我的预设.json」（preset-save-current-saved.png）；磁盘实测新增我的预设.json 177字节，解析 name=我的预设、note=""、rules=0。④ 真实点击临时列表底部自定义「照片序号（四位）-copy」行删除图标：弹「删除自定义预设」确认，说明对应JSON会从本机目录移除且无法通过恢复内置找回；确认前两文件均存在（preset-delete-custom-confirm.png）；点「删除」后状态栏「已删除自定义预设「照片序号（四位）-copy」」，列表仅剩原自定义副本「照片序号（四位）」，磁盘确认 -copy.json 已移除、原617字节副本保留（preset-ui-custom-deleted.png）。
- 属性面板：三个 TextInput 写回 a/b/c；类型下拉开放全部 24 种（含 llm，默认 extras instruction=""/lang=zh/max_len=24/style=natural，skip_ext=false；A/B/C 标签整理要求/输出语言/名字最大长度，llm 额外显示 `rule_style_input` 名字风格，均回写 extras）。`default_rule(kind)` 对齐 Python DEFAULTS；添加/切换/复制保留字段与 extras。number/renumber 额外显示步长/范围/倒序；其它高级输入 selector/charset/occurrence、skip_ext/keep_sep 复选已接；属性内容区可滚动；选择/添加/切换统一 sync_rule_fields。`llm_chain_signature` 覆盖所有启用 LLM 的 id/instruction/lang/max_len/style；规则变化 refresh_plan 清建议/错误并作废旧代。
- 原生 LLM 精简接线（对齐 Python engine/llm_resolve）：`build_llm_call` 按前缀规则与 split_ext/selector/charset/occurrence 逐条目取片段；`start_workspace_llm` 后台顺序用规则 instruction/lang/style/max_len 调 `suggest_names_with_options`，结果写 `llm_item_by_rule[item_idx][rule_id]=got`，由 `compute_plan_with_item_llm` 原生校验。`llm_context_signature` 覆盖全部启用 LLM 参数 + 完整规则链 to_dict + plan_overrides + 扫描条目（DefaultHasher）；任意变化清建议/作废旧代。`llm_has_result` 在成功完成（含零建议）时置 true，作为缓存命中依据；缺 Key/取消/签名变化置 false，避免模型未改名的成功结果被反复请求。缺 Key 不联网，取消/generation 忽略迟到结果（ureq 仍超时）。限制：多规则顺序请求、请求不可中断。**真实 UI 联调验证（仅本机回环 mock，不代表外部供应商）**：临时数据根写入 openai_chat 协议/kind=ollama 免密钥配置与自定义 LLM 预设；原生工作台 AUTOSCAN 夹具5文件后真实点击加载该预设，规则链1条 LLM 智能精简[zh][24]、类型筛选变图片+视频、属性显示语言zh/最大长度24；真实点击预览，「取消 LLM」曾启用，mock stderr 记录真实 POST /v1/chat/completions 200；完成后状态栏「LLM 精简完成：采用 5 项建议，已重新校验预览」，预览实际 cover.jpg→封面.jpg、a.jpg→甲图.jpg、notes.txt→笔记.txt、b.jpg→乙图.jpg、clip.mp4→片段.mp4，五项状态「待重命名/将按预览名落盘」，摘要待重命名5、名称未变0（llm-ui-refined.png）。未执行该批重命名。**停止 mock 后再次真实加载预设+预览**：后台失败降级不 panic，左下红点气泡 mock-vision「5 项请求失败：网络请求失败…」、状态栏「LLM 精简部分完成：采用 0 项，1 批失败」；预览保持原名 cover.jpg/a.jpg/notes.txt/b.jpg/clip.mp4，状态全部名称未变、规则未改变名称，摘要名称未变5、执行重命名禁用（llm-ui-refine-failed.png）。实机发现该零建议全失败场景原状态文案称「部分完成」，已在 app 抽出 llm_refine_status(used,failed_batches)：failed=0→完成；used=0且有失败→「LLM 精简失败：采用 0 项，N 批失败」；used>0且有失败→部分完成；单测覆盖三态，重拍失败状态栏确认为「LLM 精简失败：采用 0 项，1 批失败」（llm-ui-refine-failed.png）。**工作台「取消 LLM…」真实点击已验证（同一8秒慢回环 mock）**：运行中按钮「取消 LLM…」启用、左气泡蓝点「LLM 精简中…/后台批量请求，可在摘要条取消…」、状态栏「正在后台请求 LLM 精简（1条规则/5个条目）…」；点取消立即清忙态、气泡回橙点 mock-vision「已配置，尚未测试」、取消按钮禁用、状态栏「已取消等待 LLM 精简（后台请求将在超时后结束）」、预览保持原名（llm-ui-refine-canceled.png）；mock stderr 证实取消后后台仍继续 POST/重试，而等待9秒后重拍与取消时字节一致（同 6f2abaee…，llm-ui-refine-canceled-late.png），迟到结果被 generation 忽略。未测外部真实供应商/鉴权/多协议；该次实测的是改进前二进制，取消时仅丢 generation，mock 观察到重试延续。**后续协作取消改进（headless 单测 + 离屏后台 GUI 实测）**：WorkspacePage 持 `llm_cancel: Arc<AtomicBool>`，每次新请求换新标记，取消按钮/规则变化置 true；`llm_client::suggest_names_with_options_cancel` 在当前阻塞请求返回后检查标记，不再发起下一次重试或下一批，也不再追加取消错误；新单测本机 mock 回 500 同时置取消，确认仅 1 次请求、cancelled=true、errors 为空。正在进行的单个 ureq 请求仍不能被网络层中断。**新二进制离屏 GUI 复测**：对 2 秒后才回 503 的回环 mock 加载 LLM 预设并点预览，约 0.5s 点「取消 LLM…」；界面回未就绪/取消禁用/状态已取消等待、预览保持原名；等待4秒后截图与取消时文件 SHA-256 相同（C4FDFF42…5FFC），mock 日志只新增一次 POST /v1/chat/completions 503，没有旧版的重试续发（dist/gpui/bg-workspace-llm-cancel-new.png、-late.png）。
- 算名：`backend::rename::compute_plan` = core `rules::apply_chain` + `validate::validate_items(RealFs)`；`NativeVarSource`（RefCell<NameCtx> 实现 VarSource）+ `plan::with_number_rule/assign_numbers` 支持模板变量与全局编号；24 种规则参数/extras/selector/charset/occurrence 与 LLM 逐条目建议已透传，返回 new_name/status/note 并走原生校验。预览表真实显示新名/状态色/说明，摘要显示 ok/same/conflict/error/skip 真实计数；点「预览变更」或带规则扫描触发，改规则/属性等清空旧计划并因上下文指纹变化作废旧 LLM 建议。
- 真正执行：`apply_plan(root,items,planned,chain,log_dir)` 仅取 ok 项 → core `rename::execute`（非覆盖/失败整批回滚）→ core `logs::save_log` 写撤销日志；不可写日志明确 warning。UI「执行重命名」按已勾选 ok 数启用→确认层显示待改/跳过数→`workspace.execute_plan` 把未勾选 ok 克隆改标 skip 后调用原生执行→成功后重扫并清空旧计划/勾选→状态栏报告结果。
- 导出 CSV：`export_csv` 8 列同 Python，UTF-8 BOM+CRLF+RFC4180，core `ops::csv_text`；UI rfd 保存框。**UI 导出保存框仍未实测**；重命名真实 UI 输入→预览→确认→落盘→日志已按上条实机验证，落盘→undo 亦有单测。

### 文件提取（extract）

- 已完成：布局/空态/选项/分段选择/底部进度条+胶囊+按钮对齐；选项切换（类型/搬运/深度/同名/清空空目录）；排除目录/扩展名真实 TextInput 接 `ExtractOptions::parse_list`（编辑后清空旧计划待重扫）；清单筛选为弹性有框 TextInput，按名称/路径/状态/说明实时内存过滤（不改计划/磁盘）。
- 原生 `ExtractPage::scan`：core `plan::build_plan` 真实生成计划并填充按目标父目录分组的清单（列宽/状态色/大小）；夹具验证 5 文件 → 4 可执行+1 跳过。组头显示折叠箭头/目录/项数，点击切换 collapsed_groups；「全部折叠/全部展开」按状态启用并批量切换；文本筛选在分组前作用于可见行。
- `dry_run`：core `execute(dry_run=true)` 零改动。`start_real(overwrite_confirmed)`：std::thread 后台执行 core execute(real)（catch_unwind 兜底；危险覆盖需确认、写 rollback 日志），UiProgress + 80ms 轮询刷新进度条/百分比/耗时/速率与计数；完成/失败含耗时与平均速率；运行中禁用重复执行/模拟/扫描入口并启用「停止」（StopFlag 文件间协作取消）；执行后消费旧计划。开始提取仅 overwrite 弹原生「确认危险操作」层，rename/skip 直接 start_real(false)。**真实窗口消息驱动验证（隔离临时夹具 + 临时 NAMECAT_LOG_DIR）**：打开提取页自动扫描 5 文件，清单显示可执行4（a.jpg/notes.txt/b.jpg/clip.mp4）+跳过1（cover.jpg 已在目标），摘要共5/待处理4/跳过1/完成0/失败0，按钮初始状态正确（extract-ui-loaded.png）；真实点击「开始提取」（自动改名，无多余确认）后台执行，完成后进度条绿色满、「提取完成：成功4·跳过1·失败0·清理空目录3·耗时0.1s·平均61.8项/s」，状态栏含真实 rollback 日志全路径，行状态 a/b/clip/notes=完成、cover=跳过，夹具变成根目录5文件且3个空子目录清除，临时日志目录生成 Extract\Rollback_Log\rollback_*.json 2539字节（extract-ui-executed.png）。重新打开点「撤销上次」弹确认层说明读取最新可撤销记录/冲突跳过备份（extract-ui-undo-confirm.png），真实点确认后状态栏「文件提取撤销完成：成功4·跳过0·失败0·恢复目录3」，夹具恢复 album/a.jpg、album/notes.txt、album/raw/b.jpg、video/clip.mp4 与 album、album\raw、video 目录及根 cover.jpg，日志仍在但缩为747字节（extract-ui-undone.png）。**危险覆盖真实点击已验证（隔离夹具+临时日志根）**：夹具额外预置根 a.jpg(10字节 OLD-ROOT-A) 与 notes.txt(14字节 OLD-ROOT-NOTES)，7文件计划默认自动改名为4可执行+3跳过；真实点击同名处理两次从自动改名→跳过→覆盖（危险），点击扫描预览得待处理4/跳过3，a.jpg(3B) 与 notes.txt(3B) 两行标「危险：将覆盖目标…」（extract-overwrite-plan.png）。真实点开始提取只弹「确认危险操作」层：覆盖会替换目标同名文件/先备份原目标可撤销/备份到 Extract\Rollback_Log\backups；确认前夹具大小未变（extract-overwrite-confirm.png）。真实点确认后完成：成功4/跳过3/失败0/清理空目录3/耗时0.1s/平均86.4项/s；根 a.jpg/notes.txt 均变3字节「x」，备份目录生成 *_a.jpg(10B)=OLD-ROOT-A 与 *_notes.txt(14B)=OLD-ROOT-NOTES，rollback日志2826字节（extract-overwrite-done.png）。再点撤销上次→确认：状态栏「文件提取撤销完成：成功4·跳过0·失败0·恢复目录3」，根 a.jpg恢复10B OLD-ROOT-A、notes.txt恢复14B OLD-ROOT-NOTES，原album/album\raw/video与4源文件恢复，备份文件仍保留、日志缩758字节已撤销（extract-overwrite-undone.png）。**运行中真实点击停止已验证**：另建1200文件（12目录×100）夹具+临时日志根；开始提取后约35ms点击停止，完成画面「提取已停止：成功 198 · 跳过 0 · 失败 0 · 清理空目录 0 · 耗时 0.7s · 平均 293.5 项/s」，底部共1200/待处理0/完成198/失败0，清单前10行均绿色完成，状态栏含真实 rollback 日志路径；磁盘实测根目录198文件、12原目录及1002嵌套文件未动，rollback JSON 91230字节（extract-stop-result.png）。再真实点撤销上次确认：状态栏「文件提取撤销完成：成功 198 · 跳过 0 · 失败 0 · 恢复目录 0」，磁盘恢复根0、1200嵌套文件全部回原12目录，日志缩455字节已撤销（extract-stop-undone.png）。**离屏后台GUI实测分组折叠/展开/筛选**：5文件同组，点组头行后箭头向右、5行明细隐藏、仅留组头「…fc_gpui_fixture 5项」，全部折叠禁用/全部展开启用（dist/gpui/bg-extract-group-collapsed.png）；点全部展开后画面与初始逐字节SHA-256一致（bg-extract-groups.png / bg-extract-group-expanded.png 均379C5C1F…31FF）。点筛选框逐字符 PostMessage WM_CHAR 输入 clip 后仅显示 clip.mp4 一行、输入框显示 clip 与光标，底部统计仍共5/待处理4/跳过1（bg-extract-filter-clip.png）；全程前景窗口未变。仅剩 CSV 保存框未真实点击；历史页可逐条撤销提取日志。
- CSV：「导出 CSV」有结果时启用，rfd 保存框 → core `csv::export_to_path`。

### 执行记录（history）

- 已完成：真实读取 `%APPDATA%\FileCat\Name_backup` 与 `Extract\Rollback_Log`（或 `NAMECAT_LOG_DIR` 覆盖；NAMECAT_LOG_DIR 直接作为重命名目录与提取 program_root）。本机实测 34 条=重命名22+提取12，按时间倒序。
- 8 列布局与 Python 一致：时间150/类型84居中/目标目录1fr/数量96/结果按文字定宽/日志200/操作90右内边距44；日志列用 Fixed/Preferred 策略防重叠。结果口径颜色同 Python（exec 优先，其次 summary；提取 result/state）。
- 交互：刷新、全部目录、rfd 选目录、用工作台目录；撤销确认后调用 core undo 并 reload；reload 保留仍存在的展开行并从最新日志重读明细。点击行/箭头展开 load_details 明细；空/坏/缺失提示，>300 条仅前300并提示原日志。结果列宽用 estimate_history_text_width 近似 QFontMetrics.horizontalAdvance 权重 +16 clamp40..200 ceil，仍非真实字体度量，像素对拍/完整虚拟滚动待补。**真实窗口消息驱动验证（隔离临时日志）**：① 重命名：载入工作台 UI 刚生成日志显示1条重命名/成功，点击行展开 `album\a.jpg → album\z.jpg`「已重命名」；撤销确认层显示类型/目标目录/日志/时间/可还原1项；确认后状态栏「重命名撤销完成」，夹具恢复 a.jpg、z.jpg消失，历史0条且日志被消费（history-ui-log-loaded/expanded/undo-confirm/undone.png）。② 提取：用工作台提取页 UI 真实执行生成的下一次日志，历史页显示「文件提取/成功/4项」；点击行展开4条 source→target、状态「完成·已完成」（history-extract-expanded.png）；点击撤销弹确认显示类型文件提取/目标目录/日志名/时间/可还原4项与冲突跳过说明（history-extract-undo-confirm.png）；确认后状态栏「文件提取撤销完成：成功4·跳过0·失败0·恢复目录3」，临时夹具3目录与原4文件全部恢复、日志清空 entries 缩为752字节/state=undone；历史行变数量0/结果已撤销/操作—（history-extract-undone.png）。实测发现已撤销提取日志空 entries 被旧消息误称可能损坏，已修为 empty_detail_message(true,"已撤销")→「该提取记录已撤销：原目录与文件已恢复，日志中的执行明细已清空，不再可撤销。」并重拍确认；单测覆盖。

### 供应商配置（llm）

- 已完成首屏布局与真实配置读取：`provider::effective_provider_config(config_path,secret_path)`；显示当前生效明细（名称/协议/基础URL/密钥仅已保存与否/模型/模型数/配置来源）；`llm_instruction.txt` 真实内容只读展示+行数+路径。
- 可编辑：供应商名称/基础URL/模型列表URL/手动模型名（固定宽 TextInput）；API Key masked；自定义请求头为 `header_lines` 逐行可见 TextInput（每行删除图标+「加一条请求头」）；整理要求同为逐行编辑；均非单个连续自动折行文本域。TextInput 根节点 overflow_hidden（PrintWindow 截图实测发现长文本曾溢出覆盖删除图标，已修复并重拍）。TextInput scroll_x + compute_scroll_x：按光标 x 与视口宽自动水平滚动，4px margin，左移回收、右端夹取、缩短/重置归零；行 origin/光标/选区 bounds 与鼠标/IME 坐标同步偏移。**实机验证**：向真实原生窗口 PostMessage 点击整理要求第二行并发送 End，PrintWindow 重拍确认该行滚动到尾部（显示「名、final、final2）…无意义分隔符堆叠与括号空壳。」与闪烁光标），其他未聚焦行仍从开头显示；截图 dist/gpui/llm-longline-horizontal-scroll.png 与 -zoom.png。单测覆盖右端跟随、保持、左移回收、开头归零、封顶、缩回。
- 协议下拉轮换 core `PROTOCOLS`；预设下拉轮换 `PROVIDER_PRESETS` + core `apply_preset` 回填输入框；模型下拉轮换 `cfg.models`；「添加」手动模型去重入列表并选中。改动会点亮「有未保存的修改」。
- 「保存配置」：core `provider::save_config` 写 `llm_provider.json`，密钥输入非空时经 core `secrets`(DPAPI) 单独保存，留空 None 不动；成功后清输入/标脏/回状态。**实机消息驱动验证（独立临时数据根、本机回环 http://127.0.0.1:18088/v1 的 mock、kind=ollama 免密钥）**：点击获取模型列表后状态栏「已获取 2 个模型（点【保存配置】落盘）」、标题变「有未保存的修改」（llm-ui-fetch-models.png）；点击保存后状态栏「已保存供应商配置：<临时根>\llm_provider.json」，回读 name=本地 Mock 供应商/kind=ollama/base_url/model=mock-vision/models=[mock-vision,mock-fast]/timeout5/batch20（llm-ui-config-saved.png）。实机发现保存后标题仍红「有未保存的修改」：清空 api_key_input 的程序性 set_text 触发 observe 把 dirty 又置 true；新增 suppress_dirty_once，保存清空时置 true、输入观察者首个回调消费并返回，不改 last_test/忙态；重拍确认保存后标题灰色「与磁盘一致」。未在真实用户配置上点击保存。**离屏新二进制 DPAPI 密钥输入保存实测（仅临时隔离目录+本地mock配置）**：真实点击 API Key 输入框，以 PostMessage WM_CHAR 逐字符输入测试用助记串（不写入任何真实配置/日志），点击保存配置后状态栏「已保存供应商配置：<临时根>\llm_provider.json」，标题灰「与磁盘一致」，右卡 API Key「已保存（不回显）」，输入框清空且只显示占位符（dist/gpui/bg-llm-dpapi-saved.png）；临时目录新增 llm_credential.dat 267字节，前缀 DPAPI1:，llm_provider.json仍342字节且不含测试明文字符串；新进程重启加载同临时根，右卡仍「已保存（不回显）」、模型列表2个、标题与磁盘一致（dist/gpui/bg-llm-dpapi-reloaded.png），证明 DPAPI 密文可加载。真实外部供应商网络仍另项未验证。
- 「打开配置目录」资源管理器打开数据根；整理要求现在应用内可见多行编辑：文件内容按 `\n` 拆成 `instruction_lines` 多条 TextInput（含空行/尾换行），每行有删除图标、下方「加一行」；编辑 observe 标脏/清测连结论；「保存要求」用 `join_instruction_lines` 拼回后 core write_instruction 写盘；重新加载/恢复默认/记事本编辑后重新加载均重建行输入。「在记事本中编辑…」仍保留为外部通道。限制：逐行单行输入不是单个连续文本域、长行不自动折行。**离屏新二进制真实编辑实测**：隔离复制配置根启动，点「加一行」后行数4→5、底栏「已添加整理要求一行（未保存）」、标题橙字有未保存修改；真实点击第一行文本并 WM_CHAR 输入 ASCII `K` 后界面显示「去掉K」；点「保存要求」后状态栏「已保存整理要求」，磁盘 llm_instruction.txt 生成965字节、首内容行含「去掉K」、保留新增空行导致的尾换行。**实机发现并修复**：旧二进制保存要求后标题仍橙字「有未保存的修改」（bg-llm-instruction-saved.png，底栏已保存）；根因供应商配置与 llm_instruction.txt 共用 dirty，线编辑器/加删行误标配置脏且保存要求未清。新增独立 instruction_dirty（配置仍用 dirty），渲染由 has_unsaved_changes(dirty,instruction_dirty) 决定；保存要求/重新加载/恢复默认清 instruction_dirty，保存配置只清 dirty，互不掩盖另一份文件未保存改动；新单测覆盖四组合。修复后离屏重拍同为单行编辑+加行+保存：标题灰「与磁盘一致」、底栏「已保存整理要求」、磁盘965字节含K（dist/gpui/bg-llm-instruction-saved-fixed.png），前景窗口未变。
- 「测试连接」调 core `provider::test_connection` + `backend::llm_transport::UreqTransport`（ureq3 纯 Rust），在 `cx.spawn` + `background_executor().spawn` 后台线程执行；运行中防重复点击，徽章与左下气泡显示测试中…/已连接(绿点)/连接失败(红点)/未就绪，完成回主线程写状态栏与 last_test；「获取模型列表」同样后台调用 core `provider::list_models`，完成后替换 cfg.models、空模型选首个、标脏并提示保存。两行各有「取消」按钮，取消或任意配置输入编辑会递增 probe_generation/fetch_generation 并清忙态，迟到结果被丢弃；底层 ureq 请求仍运行至超时，非真实网络中断。**实机消息驱动验证（本机回环 mock）**：真实点击测试连接，后台异步完成后右卡徽章绿「已连接」、左下达气泡绿点 mock-vision「连接成功·拉到2个模型」、状态栏同名提示，mock stderr 记录真实 GET /v1/models 200（llm-ui-test-connected.png）；真实点击获取模型列表也收到 GET 200 并进入未保存状态（llm-ui-fetch-models.png）。**同一回环地址停止 mock 后真实点击测试连接**：先见徽章蓝「测试中…」/气泡蓝「正在测试连接…」、取消变为可用；等待结束（约>2s，实际拒绝后重试/超时约十余秒内）最终右徽章红「连接失败」、左气泡红点 mock-vision「网络请求失败：io: No conne…」、状态栏完整 `网络请求失败：io: No connection could be made because the target machine actively refused it. (os error 10061)`（llm-ui-test-failed.png）。**真实点击取消等待已验证（测试连接）**：启动测连后在测试中/取消可用时点取消→立即回未就绪徽章、气泡橙点「mock-vision 已配置，尚未测试」、取消按钮禁用、状态栏「已取消等待测试结果（后台请求会在超时后自行结束）」（llm-ui-test-canceled.png）；继续等待12秒后重拍与取消后截图字节哈希相同（同 f048201a…），后台随后失败未污染 UI/未写红点（llm-ui-test-canceled-late.png）。**获取模型列表取消也已实机验证（8秒慢回环 mock）**：点获取模型列表后取消按钮可用，真实点击取消即时回未就绪/状态栏「已取消等待模型列表（后台请求会在超时后自行结束）」，等待8秒后台回包后重拍字节哈希同取消时（7f5f0b8f…，llm-ui-fetch-canceled.png、-late.png）；mock 日志记录 GET 收到并交付200、客户端连接随后中止。仍未测外部供应商 TLS/鉴权；**后续协作取消改进（headless 单测 + 离屏后台 GUI 实测）**：新增 `CancellableTransport<T>`，发请求前检查 Arc<AtomicBool>；LlmPage 持 probe_cancel/fetch_cancel，每次新任务换新标记，取消按钮/配置编辑置 true。测试连接在模型列表请求失败后原本会再发对话兜底，取消后兜底被阻止；mock Transport 在首个 GET 进行时置取消并失败，测试确认仅 1 次内部请求且错误含已取消；预先取消的真实 UreqTransport 包装未发起任何 TCP 连接。已发出的单个 ureq 请求仍不可中断，旧截图/日志记录的是改进前二进制。**新二进制离屏 GUI 复测**：对延迟2秒回503的 mock，(1) 点获取模型列表→取消：仅收到一次 GET /v1/models 503；取消图与等待4秒迟到图 SHA-256 同为 9D1ABF25…F71F。(2) 点测试连接→取消：仅收到一次 GET /v1/models 503，**没有兜底 POST**；取消图与迟到图同为 D43C0DCF…1FE91（dist/gpui/bg-llm-fetch-cancel-new*.png、bg-llm-test-cancel-new*.png）。
- 工作台 LLM 精简在左下气泡中也可见：`workspace.llm_running` 时优先显示蓝点「LLM 精简中…」与可取消提示；工作台精简错误（排除用户已取消）红点显示原因；供应商页自身测连/拉取状态在其后。

## 5. 当前未完成清单（按优先级）

1. 重命名：24 种规则（含 LLM 原生后台批量精简/逐条目注入/取消等待）、属性与数值覆盖已接；属性 A 的占位提示按规则类型同步（如 LLM「留空使用默认整理要求」）。F5 已用后台 PostMessage 真键验证（无前台激活，夹具新增文件后扫描 5→6）。F5/Ctrl+1..4/Ctrl+Enter 现均已离屏无激活真实按键验证（见快捷键条）；余量：连续多行文本域与 Python 外观细节、执行确认像素级对拍。真实系统拖放/IME 也未自动化验证。
2. 提取：真实 UI 后台执行、进度/耗时/速率、协作停止（1200 文件停后完成198/剩余1002）、overwrite 危险确认/备份/撤销、撤销上次均已在隔离夹具实机验证。余量：CSV 导出 rfd 保存框未真实点击（core CSV/路径导出有测试）；「指定某条提取日志撤销」由历史页逐条撤销覆盖。
3. 历史：两类日志真实读取、行展开、重命名/提取逐条撤销、已撤销提取空明细文案已实机验证。余量：结果列宽是字体度量近似而非像素级对拍、长明细滚动/完整虚拟滚动未做真实自动化验证。
4. LLM：后台精简/逐条目注入、style 编辑、整理要求/请求头逐行可见编辑、取消等待 generation 丢弃迟到结果已接。本机回环 mock 真实网络点击已验证测试连接成功/失败、获取模型列表、保存配置、工作台精简成功/全失败、三项取消等待。余量：真实外部供应商 TLS/鉴权未实连（本地临时 DPAPI 输入保存/重启加载已离屏实测）；正在进行的单个 ureq 阻塞请求不可真正中断；协作取消已能在当前请求返回后停止工作台重试/续批，并在供应商测连取消后阻止列表失败→对话兜底或新请求（headless 单测 + 后者离屏新二进制 GUI 实测，旧版实机截图仍保留说明）；连续多行文本域只是逐行输入；外部协议/完整文案未全量对拍。
5. 外壳：预设管理已接独立列表弹层/来源规则数/编辑名称说明/另存/删除隐藏确认/坏文件行/汇总/隐藏恢复/导入导出/保存当前；底部气泡已接真实状态。余量：与 Python 独立大窗/表头列完全一致的像素布局；rfd 自定义导出/导入/打开目录/打开配置目录的真实点击因会弹可见系统窗口或抢前台，在用户观看直播约束下不执行，仅保留代码路径/既有验证；更多全局快捷键。
6. 最终交付：纯 Rust 优化 exe/图标版本资源/打包脚本/本地 zip 已就绪，包内只有 exe 与 README，不链接 namecat-py、不加载 Python/PySide6。余量：全量验收、GitHub Release、旧 Python/PySide6/PyO3 资产清理或隔离归档；外部真实供应商与若干系统对话框/输入链路仍是差距，故不得宣称与 Python 完全一致。

### 后台验证钩子

- **已恢复离屏后台 GUI 验证（2026-12-20 晚间，用户同意后）**：`tools/gpui_background.ps1` 封装辅助。实测 HIDDEN 但从未显示的窗口 PrintWindow 得到纯黑图（8839字节）；安全可行方法是：进程 `Start-Process -WindowStyle Hidden -RedirectStandardError`（否则调试 exe 的控制台/WindowsTerminal 会抢前台），GPUI 侧 `NO_ACTIVATE=1`+`HIDDEN=1`（focus=false/show=false）；按 PID EnumWindows 取最大宽度主窗口（约1875x1055，排除控制台1239宽），Win32 设置 WS_EX_NOACTIVATE(0x08000000)，`SetWindowPos(12000,12000, SWP_NOZORDER|SWP_NOACTIVATE|SWP_NOSIZE=0x15)`，`ShowWindow(SW_SHOWNOACTIVATE=4)`，再用 PrintWindow；实测窗矩形(12000,12000)完全离屏、前景窗口 HWND 前后均为用户当前窗口不变、PrintWindow 得到完整正常 UI。只用 PostMessage 向离屏窗口发鼠标，不调用 SetForegroundWindow/SendInput/keybd_event；验证后停止所有临时进程/mock。**新占位提示离屏实测**：加载 LLM 预设后规则属性「整理要求」空值显示「留空使用默认整理要求」（dist/gpui/bg-llm-placeholder-rule.png）。
- `FILECAT_GPUI_NO_ACTIVATE=1`：创建根窗口时 `focus:false` 并跳过 `cx.activate(true)`；再加 `FILECAT_GPUI_HIDDEN=1` 则 `show:false`，不显示窗口（仅后台模式组合有效）。GPUI `WindowOptions::default` 为 focus/show=true，早期钩子只跳过 activate 仍会请求焦点，已补全为创建时不抢焦点。隐藏窗口自身不绘制（黑图），因此后台截图由上述外部辅助将隐藏窗口设为 WS_EX_NOACTIVATE、移屏后用 SW_SHOWNOACTIVATE 显示并 PrintWindow；正常启动未设变量行为不变。
## 6. 硬约束与工程约定

- 交流中文、结论先行；只写真实完成与验证过的内容，未验证项明确标注。
- 改动尽量小且可逆；不要把真实用户目录/真实日志当测试夹具：测试用 `std::env::temp_dir()` 下带 pid+时间戳的隔离目录并清理；不要覆盖/删除 `%APPDATA%\FileCat` 真实配置与日志。
- 密钥只在内存与 core DPAPI secrets 中；界面用 masked 输入，不回显明文，不写日志/预设。
- 数据位置：`%APPDATA%\FileCat\gui.json`、`llm_provider.json`、`llm_instruction.txt`、`Name_backup\rename_*.json`、`Extract\Rollback_Log\rollback_*.json`；环境变量 `NAMECAT_LOG_DIR` 可覆盖数据根（验证时常用，避免污染真实日志）。
- 原生视觉令牌尽量从 `theme.rs`/`widgets.rs` 取，不要页面内自造近似色；对照 Python `ui/base.py` 与实机截图。
- Git：在 `R_GPUI` 分支提交并推送 `origin R_GPUI`，不动 `main`、不合并、不发 Release，除非用户明确要求。提交信息中文说明改动/根因/验证。生成物不入库。
