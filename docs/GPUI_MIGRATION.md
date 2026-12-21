# FileCat · Python GUI → 纯 Rust GPUI 迁移

> 分支：`R_GPUI`。桌面程序现由纯 Rust 编写，使用 GPUI 0.3.0 原生渲染，
> 运行期不加载 Python / PySide6 / PyO3。旧 Python/PySide6/PyO3 源码、脚本、本地构建物已从工作树删除。
>
> 本文是迁移过程与具体验证证据的记录；文中出现的 Python 文件名/界面术语仅用于说明历史对照与设计口径，对应源码已不在当前工作树。当前维护事实与已知限制以仓库根 `AGENT.MD` 为准。

## 1. 为什么是 GPUI 0.3.0

2026-12-19 核对 crates.io API（`/api/v1/crates/gpui`）与 zed-industries/gpui Tags：
官方 `gpui` 最新版本是 **0.3.0**（2026-12-09 发布），没有 1.0.0；`gpui-component`
才是 1.0.0（社区组件库，不是 GPUI 本体）。0.3.0 的 `gpui-macros` 使用未稳定的
`trim_prefix_suffix`，所以仓库根 `rust-toolchain.toml` 固定 nightly 工具链；这只影响
编译，不改变产物形态（一个普通原生 exe）。

## 2. 新 crate 与边界

```
crates/filecat-gpui/
  Cargo.toml            package filecat-gpui，bin 名 FileCat；只依赖 gpui/gpui_platform + 两个纯 Rust core
  assets/icons/*.svg   从 Python ui/base.py ICONS 导出的 33 个线性图标（矢量源保持一致，编译期 include_bytes 内嵌）
assets/app_icon.png  应用图标（与 Python 版同一张图）
build.rs              winresource：把仓库 assets/app_icon.ico 与版本信息嵌入 Windows exe
  src/main.rs           gpui_platform::application().with_assets(Assets).run(...)
  src/assets.rs         AssetSource：内嵌图标/Png，不读运行目录外部文件
  src/theme.rs          ui/base.py 的 C 色板 / 圆角 / 窗格尺寸 / 语气色枚举
  src/widgets.rs        原生基础控件：文本、按钮 7 种 kind、Badge、Chip、Check、Select、Input 外观、PageHead、EmptyState
  src/input.rs          通用可编辑单行 TextInput（GPUI 官方 input 示例的 IME/选区/剪贴板实现 + FileCat 皮肤）
  src/app.rs            根视图：顶栏 + 侧栏 + 四页 + 状态栏 + LLM 气泡 + 撤销确认弹层
  src/backend/          纯 Rust 桥：直接调 namecat-core / namecat-extract-core，不依赖 namecat-py
    mod.rs              NAMECAT_LOG_DIR / %APPDATA%\\FileCat / Name_backup 路径口径
    prefs.rs            gui.json 读写与敏感键过滤
    history.rs          两类日志归并、结果口径/颜色、可撤销判定
    llm_transport.rs    UreqTransport：ureq 3 实现 core http::Transport
    llm_client.rs       原生 LLM 批量精简服务（core prompt/payload/extract/parse_suggestions + UreqTransport）
  src/pages/
    workspace.rs        文件重命名工作台
    extract.rs          文件提取
    history.rs          执行记录
    llm.rs              供应商配置
```

`namecat-core` / `namecat-extract-core` 是当前唯一的重命名/提取核心；`namecat-py`、旧
Python 引擎/界面/适配器/workers/验证脚本及 Python 打包脚本均已移除。工作区只含三个 Rust crate。

## 3. 运行与验证

```powershell
cargo +nightly run -p filecat-gpui                 # 开发运行原生 GPUI 窗口
cargo +nightly test -p filecat-gpui                # 新 crate 的单元/后端集成测试
cargo +nightly build --release -p filecat-gpui     # target/release/FileCat.exe
powershell -File tools/build_gpui_release.ps1      # 跑测试+release构建+zip（可 -SkipTests）
```

排障/截图回归钩子（只读环境变量，正常启动不设置即全部默认；`FILECAT_GPUI_NO_ACTIVATE=1` 创建窗口 `focus:false` 并跳过 `cx.activate(true)`；再加 `FILECAT_GPUI_HIDDEN=1` 则 `show:false`（两者仅后台模式有效）。未验证隐藏窗口截图/输入，离屏无激活验证辅助见 tools/gpui_background.ps1（HIDDEN 窗口自身 PrintWindow 为黑图，需外部设 WS_EX_NOACTIVATE、移到12000×12000 后 SW_SHOWNOACTIVATE，并隐藏调试 exe 控制台）；用户在看直播/共享屏幕期间不得启动任何 GUI 或截图自动化）：

- `FILECAT_GPUI_START_PAGE=workspace|extract|history|llm`：启动直接进入指定页。
- `FILECAT_GPUI_START_ROOT=<目录>`：预填工作台与提取页根目录；`extract` 启动时立即生成计划。
- `FILECAT_GPUI_AUTOSCAN=1`：配合 `START_PAGE=workspace` 与 `START_ROOT`，启动后立即执行一次真实扫描（仅验证/截图用）。

## 4. 进度矩阵

### 4.1 外壳

| 项目 | 状态 | 说明 |
|---|---|---|
| 顶栏（图标 / FileCat / 版本胶囊 / 帮助按钮） | 已完成 | 原生 `img` 内嵌 icon；版本取 `namecat_core::APP_VER` |
| 侧栏四项导航 + 选中/悬停色 | 已完成 | 点击切换页面；History 进入时读真实日志，Llm 进入时重读配置 |
| 状态栏（左消息 / 右工作台路径） | 已有基础，待补全 | 布局完成；各页操作需逐步回写全局状态文案 |
| 左下 LLM 气泡 | 已完成（状态接线） | 最高优先显示工作台 LLM 后台精简：运行中蓝点「LLM 精简中…」+ 可在摘要条取消；工作台精简错误（非取消）红点显示原因；其次供应商页测试中/拉取模型→已连接绿点/失败红点并显示 core 返回消息；未测过显示本机配置态；配置/规则变化清除过期结论 |
| 帮助 / 预设 / 保存预设 / 自定义确认弹层 | 已有基础 | 720 弹层列来源/规则数/名称/说明+操作，**实机消息驱动验证（独立临时数据根）**：加载列表4内置/汇总4·4·0·0；删除确认前不写盘、确认后隐藏3条/gui.json deleted_builtin=["照片序号（四位）"]；恢复内置后[]恢复4条；加载内置后规则链模板{n}/类型筛选图片+视频。点内置铅笔弹编辑名称+说明预填；直接保存生成照片序号（四位）.json 617字节自定义副本；再真实输入名尾`-copy`与说明插入` test`，弹层显示编辑结果（preset-edit-typed.png），保存后新增照片序号（四位）-copy.json 627字节，name/note均为编辑后内容、rules=1（preset-ui-saved-copy/edited-saved.png等）。自定义真实删除已实测：点击-copy自定义行删除图标弹「删除自定义预设」确认，说明JSON移除不可恢复内置；确认前两文件仍在，确认后状态栏已删除-copy、列表仅剩原自定义副本、磁盘仅-copy.json移除、原617字节副本保留（preset-delete-custom-confirm、preset-ui-custom-deleted.png）。顶部「保存为预设」真实点击打开640宽弹层（原440宽 nowrap 说明溢出重叠，已加宽并 PrintWindow 重拍确认说明完整、名称框预填「我的预设」、取消/保存按钮正常，preset-save-current-modal.png，已真实点击保存：弹层关闭，状态栏显示已保存预设及临时 presets\我的预设.json 路径，磁盘新增177字节JSON（name=我的预设、note空、rules=0；preset-save-current-saved.png））。自定义导出已真实点击并走原生 rfd Save As：输出临时 fc_ui_preset_export.json 488B，name=快捷键确认测试/note=模板编号/rules=1/kind=template，底栏已导出预设路径（fg-preset-exported.png）；空临时根真实点导入→原生 Open，填该文件并打开后 presets 新增同内容488B JSON、弹层出现自定义1条规则行、汇总自定义1、底栏已导入预设（fg-preset-imported.png）。打开目录/Explorer外链未真点。用户2026-12-21明确接受预设及其他弹层当前模态样式，只要求功能完整 |
| Ctrl+1…4 / F5 / Ctrl+Enter 快捷键 | 已有基础 | 根视图持 FocusHandle 并 on_key_down：Ctrl+1..4 切四页（走 goto 含历史/LLM 重载）；工作台 F5 读路径框重扫并按规则重算；Ctrl+Enter 有待执行 ok 时弹重命名确认层。保留 TextInput 自身按键绑定；F5 已后台真键验证夹具新增文件后扫描 5→6（shortcut-f5-rescan.png；新二进制离屏 WS_EX_NOACTIVATE 复测 bg-shortcut-f5-offscreen.png）。**Ctrl 真键离屏验证**：仅线程本地 AttachThreadInput+SetKeyboardState 置 Ctrl 高字节后 PostMessage，不调用全局 SendInput/keybd_event；Ctrl+2/3/4/1 实际依次进入提取/执行记录/供应商/工作台（bg-shortcut-ctrl2/3/4/1.png）；模板{n}预览5项后 Ctrl+Enter 弹出执行确认「将按当前预览名称真正重命名5项」，背后 cover.jpg→1.jpg 等5项待重命名（bg-shortcut-ctrl-enter.png，未确认不落盘）；每步前景窗口不变并恢复线程键状态。其它页专属快捷键/更多动作待补 |
| 窗口图标 / DPI / 最小尺寸 | 已完成 | 最小 1240×720；Windows 125% 实机渲染通过；build.rs 嵌入仓库 app_icon.ico，优化/调试 exe 版本资源 FileVersion=3.0.14.0 / ProductVersion=3.0.14 / ProductName=FileCat / FileDescription=FileCat 纯 Rust GPUI 桌面端，ExtractAssociatedIcon 可读出 32x32 图标 |

### 4.2 文件重命名（workspace）

| 项目 | 状态 | 说明 |
|---|---|---|
| 空状态像素布局 | 已完成 | 页头/工具栏/双规则卡(240)/预览/摘要条与 Python 截图对齐 |
| 目录选择与路径编辑 | 已完成 | `rfd::FileDialog` 写入 gui.json last_root；路径框已接弹性宽度 TextInput，可手动编辑，改动清空旧清单并更新状态栏路径 |
| 扫描对象循环 / 子文件夹 / 隐藏项开关 | 已完成 | 驱动 `namecat_core::scan::ScanOptions` 的 kinds/recursive/include_hidden；变更后清空旧清单待重扫 |
| 纯 Rust 扫描服务 `backend/rename.rs::scan_root` | 已完成 | 直接调用 `namecat_core::scan::scan`；5 文件嵌套夹具实机扫出 5 项（图片/文件/视频类型、相对文件夹、排序按路径） |
| 扫描后预览表 + 行勾选 + 摘要总数 | 已完成 | 8 列自绘行；勾选框可点击切换 checked（unchecked HashSet），「全选」清空排除集，「全不选」选中全部；重新扫描清空选择；摘要与执行确认按勾选修正：待重命名只计已勾选 ok，未勾选的 ok 项计入已跳过且真实执行时克隆计划改标 skip/「未勾选，已跳过」不落盘；Ctrl+Enter 同样排除未勾选项。**离屏新二进制真实点击验证**：模板{n}预设预览5项后点取消第1行 cover 勾选，摘要变待重命名4/已跳过1（bg-workspace-checkbox-unchecked-first.png，磁盘未改）；Ctrl+Enter 确认层显示真正重命名4项/1项不会执行（bg-workspace-ctrl-enter-excluded.png）；真实点击确认后状态栏成功4项已写入撤销日志，磁盘 cover.jpg 保留、其余4变 album\2.jpg/album\3.txt/album\raw\4.jpg/video\5.mp4，日志1504B（bg-workspace-executed-excluding-first.png），全程前景不变 |
| 规则应用 → 计划算名 → 校验结果 → 摘要 | 已有基础（文本规则） | 「预览变更」/带规则扫描调用原生 `compute_plan`；预览表显示真实新名称、状态色、说明，摘要显示待重命名/名称未变等真实计数。编号/模板上下文/LLM 批量与执行/CSV 待补 |
| 执行落盘 + 撤销日志 + 确认弹层 + CSV | 已有基础 | `apply_plan` 只取 ok 项 → core `rename::execute` → `logs::save_log`；端到端单测真实改两项/写日志/undo 还原。**实机窗口消息驱动验证**：在隔离临时夹具+临时日志目录，真实点击输入 a→z、预览得 `a.jpg→z.jpg` 待重命名（其余4项未变），点击执行弹确认层，确认后状态栏「重命名完成：成功 1 项，已写入撤销日志」，重扫显示 `album\z.jpg` 且原 a.jpg 消失，临时日志目录生成 rename_*.json（workspace-real-compute/execute-confirm/ui-executed.png）。「导出 CSV」rfd 保存框/导出点击已前台真点：加载预设得5项计划→点击导出CSV→原生Save As→Win32填临时绝对路径并点Save，底栏显示已导出CSV路径（fg-workspace-csv-exported.png）；磁盘678B，EF BB BF UTF-8 BOM+8列表头+5行（cover/a/notes/b/clip大小3、名称未变规则未改变名称说明），夹具仍5文件。失败回滚由 core 逻辑/单测保证 |
| 纯 Rust 算名/校验服务 `backend/rename.rs::compute_plan` | 已有基础 | `apply_chain` + `validate_items(RealFs)`；`NativeVarSource` + `plan::assign_numbers` 支持编号/模板变量；单测覆盖 number 基础/步长倒序、before 锚点 charset `_` 输出 IMG01_0001/IMG02_0002 均 ok 零落盘。LLM 批量仍待补 |
| 规则链基础（添加 / 选择 / 启停 / 上移下移 / 复制 / 删除 / 规则类型切换 / 属性 / 加载预设 / LLM 精简） | 已有基础 | 原生 `Rule` A/B/C 开放全部 24 种；LLM 额外显示 `rule_style_input` 读写 extras.style（默认 natural），default_rule(llm) 写 instruction/lang/max_len/style。LLM 解析对齐 Python `llm_resolve`：`build_llm_call` 前缀规则 + split_ext + selector/charset/occurrence 逐条目片段，instruction/lang/style/max_len 后台顺序请求，`llm_item_by_rule[item][rule_id]` 注入 `compute_plan_with_item_llm` 原生校验。`llm_context_signature` 覆盖 LLM 参数 + 完整规则链 to_dict + plan_overrides + 扫描条目；任一变化清建议/作废旧代。`llm_has_result` 区分「请求成功但建议为空」与未解析，成功空结果不反复重试；缺 Key/取消/签名变化重置为 false。限制：请求顺序；正在进行的单个 ureq 请求不可中断，但协作取消可阻止后续重试/批次（headless 单测+离屏后台新二进制 GUI 实测）；**本机回环 mock UI 联调已验证**：加载自定义 LLM 预设后真实点预览，mock 收到 POST /v1/chat/completions 200，5 项依次细化为封面/甲图/笔记/乙图/片段，状态待重命名且摘要5，状态栏「LLM 精简完成：采用 5 项建议，已重新校验预览」（llm-ui-refined.png）；工作台「取消 LLM…」真点也已验证：慢 POST 时蓝点运行/取消启用，点取消即时清忙态回未就绪、状态已取消等待LLM精简，mock 记录后台仍继续 POST/重试，9秒后画面与取消时哈希一致且预览不改（llm-ui-refine-canceled*.png；这是改进前二进制）。后续新增 WorkspacePage.llm_cancel(Arc<AtomicBool>) + suggest_names_with_options_cancel：当前请求返回后不再重试/续批，单测 mock 500 同时取消仅 1 次请求、cancelled=true、errors 空。**新二进制离屏后台 GUI 复测**：对延迟2秒回503的 mock 点预览后约0.5s点取消，等待4秒重拍与取消时文件 SHA-256 同为 C4FDFF42…5FFC，mock 只新增一次 POST /v1/chat/completions 503、无重试（bg-workspace-llm-cancel-new*.png）；前景窗口保持不变。外部真实供应商仍未验。**失败路径实机验证**：停止本机回环服务后测试连接显示红徽章「连接失败」、气泡红点带 os error 10061（llm-ui-test-failed.png）；工作台 LLM 后台失败降级，预览保持原名且执行禁用，气泡红点显示5项请求失败，状态栏由 llm_refine_status 明确为「LLM 精简失败：采用 0 项，1 批失败」（llm-ui-refine-failed.png） |
| 执行落盘 / 撤销 / 导出 CSV / 拖放 | 已有基础 | 落盘/撤销日志/CSV/确认层已接；工作台与提取页注册 GPUI `on_drop(ExternalPaths)`。工作台对齐 Python add_paths：normcase 口径去重；≤64 逐项验存在并过滤、>64 首尾各8样本验存在但保留全部；单个目录作根全扫；多路径或单文件取父目录与目录本身的公共祖先作根，原始路径交 core `scan_root_selected` 的 `ScanOptions.selected`（跨盘/无公共祖先 strict_selected=true，根取首项父目录）；拖入后立即原生扫描并按规则重算、写 last_root/状态栏。提取页运行中拒绝换目录，空闲清旧计划/结果并提示扫描。单测覆盖 selected 只扫指定文件与去重/小集合存在性过滤；真实系统拖放 UI 未自动化实测 |
| 预设管理删除/重命名/导入导出、LLM 智能精简 | 未开始 | 加载内置/自定义预设、保存当前为预设已可用；core presets/llm 其余能力已在 |

### 4.3 文件提取（extract）

| 项目 | 状态 | 说明 |
|---|---|---|
| 空状态像素布局 | 已完成 | 与 Python 实机对照：工具栏/类型分段/选项/清单/底部进度+胶囊+按钮 |
| 选项交互（类型/搬运/深度/同名/清空文件夹/排除输入框） | 已完成（交互态） | 点击循环/切换；排除目录、排除扩展名已接可编辑 TextInput，扫描时读回并驱动引擎；修改已生成计划后自动标脏并清空待重扫 |
| 原生生成计划 `namecat_extract_core::plan::build_plan` | 已完成 | `ExtractPage::scan` 直接调纯 Rust core，不再经 PyO3 |
| 计划清单渲染 | 已完成 | 5 文件嵌套夹具实机扫描：4 可执行 + 1 跳过（已在目标位置），底部共5/待处理4/跳过1；按目标父目录分组的灰底组头显示折叠箭头/文件夹/目标目录/项数，点击单组折叠或展开、行保留原 plan 下标；「全部折叠」「全部展开」按钮按当前折叠状态启用并批量操作。**离屏后台GUI实测**：点组头后仅保留折叠组头、全部展开启用，点全部展开恢复后与初始截图SHA-256相同（bg-extract-groups.png / collapsed / expanded）；筛选框真实WM_CHAR输入 clip 仅显示clip.mp4一行且底部统计保持5/4/1（bg-extract-filter-clip.png），前景窗口未变 |
| 模拟运行 `execute(dry_run=true)` | 已完成（后端） | 单元测试确认零改动；按钮已接线 |
| 真实执行 / 停止 / 覆盖备份 / 撤销上次 / 撤销指定 | 已有基础 | 「开始提取」仅 overwrite 弹确认，rename/skip 直接后台执行。**实机窗口消息驱动验证（隔离临时夹具+临时日志根）**：5 文件默认 flatten/自动改名计划4可执行+1跳过；真实点击开始提取后完成，进度条绿色满并显示成功4/跳过1/失败0/清空目录3/耗时0.1s/平均61.8项/s，文件实际扁平化到根且3空目录清除，生成2539字节 rollback JSON；重开点撤销上次弹确认，确认后「文件提取撤销完成：成功4·跳过0·失败0·恢复目录3」，原目录结构及文件恢复、日志缩为747字节状态已撤销（extract-ui-loaded/executed/undo-confirm/undone.png）。CSV保存框未真点。**运行中 Stop 实机验证**：1200文件夹具开始提取后约35ms真点停止，「提取已停止：成功198·跳过0·失败0·清理空目录0·耗时0.7s·平均293.5项/s」，共1200/完成198/失败0，磁盘根198文件、12目录内1002未动、rollback日志91230B（extract-stop-result.png）；真点撤销上次后成功撤销198/失败0，根0文件、1200嵌套原文件全恢复、日志455B已撤销（extract-stop-undone.png）。**overwrite 危险确认实机验证**：临时夹具根预置冲突 a.jpg(10B OLD-ROOT-A)/notes.txt(14B OLD-ROOT-NOTES)，真实点击同名处理轮换到「覆盖（危险）」再扫描，7项中4可执行3跳过且冲突项标危险（extract-overwrite-plan.png）；点开始提取仅弹危险确认，确认前文件未变（extract-overwrite-confirm.png）；确认后成功4/跳过3/清理目录3，根两冲突文件被替换3字节「x」，备份保留原10B/14B两文件、rollback 2826B（extract-overwrite-done.png）；点撤销上次确认后成功4/跳过0/失败0/恢复目录3，根旧目标与 album/raw/video 4源文件全部恢复、备份仍在、日志758B已撤销（extract-overwrite-undone.png）。StopFlag core协作取消已接/历史页可逐条撤销提取日志。**CSV导出前台真点**：正常可见新二进制提取页5项计划，点导出CSV→原生Save As用子控件填临时路径并保存，底栏显示已导出提取CSV；磁盘1264B，EF BB BF+10列表头与5行（a/notes/b/clip可执行，cover跳过已在目标位置；自动改名为否/覆盖否/备份空；fg-extract-csv-exported.png）；分组折叠/展开/输入clip筛选另已离屏实测（bg-extract-group-collapsed/expanded/filter-clip.png） |
| 筛选 / 折叠展开 / CSV / 进度条 / 可编辑文本框 | 已有基础 | 「导出 CSV」接 core；文本筛选为弹性有框 TextInput 实时内存过滤；分组折叠/展开与全部折叠/展开已接；进度条接 core Progress：执行中蓝色填充+百分比+已耗时+实时速率（项/s），完成/停止显示统计、总耗时与平均速率。实机重拍含组头清单确认布局，执行中动态画面未自动实测 |

### 4.4 执行记录（history）

| 项目 | 状态 | 说明 |
|---|---|---|
| 真实读取两类日志（22 重命名 + 12 提取 = 34 条） | 已完成 | 实机读取 `%APPDATA%\\FileCat` 验证，按时间倒序 |
| 8 列布局 / 日志列 200px / 结果列按内容定宽 / 撤销右对齐 | 已完成 | 修过的「撤销压日志名」在原生版同样不重叠 |
| 结果口径与颜色（成功/失败/已撤销/部分撤销） | 已完成 | 单测覆盖 exec 优先与 summary 回落 |
| 全部目录 / 选择目录 / 用工作台目录 / 刷新 | 已完成 | 过滤两类日志；Llm 页签不参与过滤 |
| 撤销（确认弹层 + 原生 `logs::undo` / `rollback::undo_path` + 刷新） | 已完成（后端与弹层） | 待真实样例目录回归验证撤销写盘 |
| 行展开查看日志详情 / 缺省禁用按钮态 / 尾省略号微调 | 已有基础 | 行展开与撤销已实机验证（隔离临时日志）：重命名记录展开 `album\a.jpg→album\z.jpg`「已重命名」→撤销确认→「重命名撤销完成」，夹具恢复且日志被消费（history-ui-*.png）。提取记录展开4项 source→target/完成·已完成（history-extract-expanded.png）→撤销确认可还原4项（history-extract-undo-confirm.png）→确认后「文件提取撤销完成：成功4·跳过0·失败0·恢复目录3」，夹具原始3目录/4文件恢复，日志 entries 清空/state=undone、行显示0项/已撤销/操作—（history-extract-undone.png）；空明细文案区分已撤销与坏日志并单测。结果列宽仍是估算；长明细滚动、虚拟滚动与像素对拍待补 |

### 4.5 供应商配置（llm）

| 项目 | 状态 | 说明 |
|---|---|---|
| 首屏布局：页头/提示条/左表单滚动区/右生效明细+整理要求 | 已完成 | 实机对照 Python 截图；文字/配色/间距一致 |
| 读取真实 `llm_provider.json` / 环境变量兜底 / 不显示密钥 | 已完成 | 直接调 `provider::effective_provider_config` |
| 整理要求读取/重新加载/恢复默认/保存 / 可见多行编辑 | 已有基础 | `llm_instruction.txt` 按 `\n` 拆成多条可见可编辑 TextInput（保留空行/尾换行），每行带删除图标、下方「加一行」；编辑标脏并清过期测连结论；「保存要求」用 `join_instruction_lines` 拼回 `\n` 经 core write_instruction 写盘；「重新加载/恢复默认/外部记事本编辑后重新加载」都重建行输入；新单测验证空行/尾换行往返。仍非单个连续滚动文本域（逐行输入，长行不自动折行）。**离屏真实编辑/保存**：点加一行4→5行并标未保存，点第一行WM_CHAR输入K界面显「去掉K」，点保存要求写入临时根 llm_instruction.txt 965字节含K并保留尾换行。实机发现保存要求后标题仍有未保存修改；修复为独立 dirty/instruction_dirty，渲染 has_unsaved_changes，保存要求/重新加载/恢复默认清 instruction_dirty、保存配置只清 dirty；单测四组合。修复后重拍标题灰「与磁盘一致」、底栏已保存（bg-llm-instruction-saved-fixed.png），前景未变。**独立脏态再验证**：加一行（整理要求脏）并把供应商名输入成含X（配置脏）；先保存配置后磁盘name已含X、底栏已保存配置，但标题仍橙未保存（引导要求未保存，bg-llm-save-config-keep-instruction-dirty.png）；再保存要求后标题灰一致、临时llm_instruction.txt964B落盘（bg-llm-both-saved-clean.png） |
| 可编辑输入框（名称 / 基础 URL / 模型列表 URL / 手动模型名） | 已完成（输入与生效预览） | 通用 TextInput 支持焦点、光标、选区、Ctrl+A/C/V/X、退格/删除/Home/End 与 IME 标记；改动点亮「有未保存的修改」，右侧生效明细实时跟随名称/URL |
| 表单交互 / 保存配置 / 测连 / 拉模型 / 取消等待 | 已有基础 | API Key masked 输入；保存配置 core save_config + DPAPI，留空沿用。协议/预设/模型选择与手动添加已接 core。自定义请求头 `header_lines` 逐行编辑，值内分号/冒号保留，parse_header_lines 单测覆盖多行/注释/坏行。UreqTransport 后台测连/拉模型/取消等待已接，ureq 仍运行到超时。整理要求/请求头为逐行编辑器，非单个自动折行文本域；通用 TextInput overflow_hidden + scroll_x 光标跟随水平滚动已接。实机 PostMessage 点击第二行+End 后 PrintWindow 重拍确认该行滚到尾部并显示光标、删除图标不被覆盖，其余未聚焦行从开头显示（截图 dist/gpui/llm-longline-horizontal-scroll*.png）。**本机回环 mock 真实网络 UI 验证**：配置页保存的临时配置 kind=ollama/openai_chat 指向 http://127.0.0.1:18088/v1；真实点击测试连接→徽章绿已连接、气泡绿点「mock-vision 连接成功·拉到2个模型」、状态栏同名，mock 收到 GET /v1/models 200（llm-ui-test-connected.png）；点击获取模型列表→GET 200、状态栏已获取2个模型/标脏（llm-ui-fetch-models.png）；点保存→临时 llm_provider.json 回读字段一致（llm-ui-config-saved.png），并修复清空密钥框触发观察者导致保存后又显红「有未保存的修改」：suppress_dirty_notifications（计数式） 消费程序性通知，重拍为灰色「与磁盘一致」。真实外部供应商/TLS/鉴权未验；本地回环停服后的失败红点/错误原文已实机验证（llm-ui-test-failed.png）。**测试连接真实取消点击已验证**：测试中点取消即时回未就绪/橙点已配置尚未测试/状态已取消等待；等待12秒后截图与取消时字节一致，迟到后台失败被 generation 丢弃（llm-ui-test-canceled.png、-late.png）。获取模型列表取消也已真点：8秒慢回环 GET 时取消即时回未就绪/状态已取消等待模型列表，等待后台回包后画面与取消时哈希一致（llm-ui-fetch-canceled*.png）；mock 记录后台仍收到并交付200、客户端随后中止；ureq 请求不会被真正中断。**reload 刷新修复（离屏实测）**：未保存把供应商名改为…X 后切到工作台再回配置；旧版 reload 未刷新 name/base_url/models_url/手动模型/APIKey 输入，仍显示X/未保存。现 reload 作废旧 probe/fetch generation并置取消标记，读盘重算 cfg 后回填五输入（程序性通知不标脏）、清两份 dirty/last_test。复测同操作恢复「本地 Mock 供应商」无X、右卡同步、标题灰与磁盘一致（bg-llm-reload-unsaved-edit.png / bg-llm-reload-reset-fixed.png）。在途测连离开再返回：reload 返回取消标志，底栏更新「已取消后台测试/拉取等待并重新加载供应商配置」，不残留正在测试文案；右卡未就绪、气泡橙点已配置尚未测试；继续等待迟到回包重拍哈希同 E10506CC…48CA，未写绿徽章（bg-llm-reload-cancels-inflight-fixed.png）。**后续协作取消（headless 单测 + 离屏后台新二进制 GUI 实测）**：CancellableTransport<T> 每次 inner.request 前查 Arc<AtomicBool>；LlmPage probe_cancel/fetch_cancel 由取消点击或配置编辑置 true，新任务换新标记；测连的模型列表 GET 进行中取消并失败后不会再发兜底 POST（内部请求计数1），预取消不建立 TCP。旧截图是改进前二进制。离屏新二进制在延迟2秒回503的 mock 上：获取模型列表→取消只收到1次 GET503，取消图与等待4秒迟到图同为9D1ABF25…F71F；测试连接→取消只收到1次 GET503、没有兜底 POST，两图同为D43C0DCF…1FE91（bg-llm-fetch-cancel-new*.png、bg-llm-test-cancel-new*.png）；前景 HWND 前后不变。**DPAPI 密钥输入保存/重启离屏实测（隔离临时根）**：点击真实 API Key 输入框逐字符输入测试串后点保存→状态栏已保存临时配置、标题灰与磁盘一致、API Key显示已保存不回显且输入框清空；llm_credential.dat 267B前缀DPAPI1:，llm_provider.json 342B不含明文；重启加载同一临时根仍显示已保存不回显、模型列表2、与磁盘一致（bg-llm-dpapi-saved.png / bg-llm-dpapi-reloaded.png）。不回显/不输出真实密钥。进一步仅将临时配置kind改openai后重启：供应商测试连接/获取模型列表绿已连接，mock GET /v1/models 200 带 Authorization Bearer（仅记录present/bearer/length=35，不打印密钥，bg-llm-dpapi-auth-test.png）；工作台加载LLM预设真实预览，mock POST /v1/chat/completions 200 带同样Bearer，界面「LLM精简完成：采用5项建议」，预览封面/甲图/笔记/乙图/片段（bg-workspace-dpapi-refined.png）；证明持久化DPAPI密钥确实用于真实原生请求头。**真实外部 DeepSeek API 少量授权实测（2026-12-21）**：临时隔离根仅存DPAPI密文，输入密钥全遮蔽，测试后临时根/夹具删除；配置 https://api.deepseek.com / OpenAI Chat Completions / deepseek-chat / batch=1 / max_tokens=48。一次测试连接成功：绿徽章已连接、绿点气泡「deepseek-chat 连接成功·拉到2个模型」（real-deepseek-test.png）；一次真实单文件精简成功：IMG_20240607_123456.jpg→图片.jpg待重命名待确认，状态栏LLM精简完成采用1项建议，磁盘未改（real-deepseek-refine.png）。其他真实供应商/协议未全量验证。 |
| 打开配置目录 | 已完成 | 页头按钮在资源管理器打开 `%APPDATA%\\FileCat` 并写状态栏 |

## 5. 实机验证记录（2026-12-19）

- 工具链：Rust `1.103.0-nightly (f80689d74 2026-12-18)`，`cargo +nightly build -p filecat-gpui` 成功；0 warning。
- `target/debug/FileCat.exe` 启动正常，窗口标题 `FileCat 3.0.14`；Windows DPI 120（125%）下实机 GPUI 渲染。
- 四个页面逐页截图与 Python 版对照：工作台/提取空态/供应商配置首屏视觉一致；执行记录页读取本机真实日志 **34 条（重命名 22 · 提取 12）**，列位置/色彩/文案与 Python 对照一致；工作台能读取真实 `gui.json` 的 `last_root` 并显示在路径框与状态栏。
- 纯 Rust 提取引擎经 GPUI 页面实机调用：临时夹具 `album/a.jpg`、`album/raw/b.jpg`、`album/notes.txt`、`cover.jpg`、`video/clip.mp4` 一次到底计划 5 项，根目录 `cover.jpg` 标「跳过（已在目标位置）」，其余 4 项「可执行」；全程未改动夹具。
- 重命名工作台实机扫描同一夹具：`namecat_core::scan::scan` 扫出 5 项并按路径排序，预览表显示 `cover.jpg`（根）/`album\a.jpg`/`album\notes.txt`/`album\raw\b.jpg`/`video\clip.mp4`，底部「已扫描 5 项」「对象总数 5」，文件零改动；截图 `dist/gpui/workspace-scan.png`。
- GPUI 实机规则链：`replace a→A` 作用于 5 文件扫描快照，`a.jpg → A.jpg` 标「待重命名」，其余 4 项标「名称未变（规则未改变名字）」；摘要「待重命名 1 / 名称未变 4」，截图 `dist/gpui/workspace-plan.png`；验证钩子 `FILECAT_GPUI_DEMO_RULE=1` 仅用于截图回归。
- `cargo +nightly test -p filecat-gpui`：6 passed / 0 failed（Python 默认表单值一致、原生提取扫描+模拟运行零改动、重命名结果口径优先 exec、重命名 kinds 映射、重命名原生扫描零改动、重命名文本规则算名+真校验）。
- `cargo +nightly test -p filecat-gpui` 追加 apply/undo 与 CSV 后为 **8 passed / 0 failed**。
- 追加提取真实执行→日志→undo_path 后端测试后为 **9 passed / 0 failed**。
- 实机截图存于忽略目录 `dist/gpui/`（workspace.png / extract-scan.png / history.png / llm.png），不入库。

## 6. 早期后续顺序建议（历史，均已被后续实现取代）

1. 重命名后端服务层：把 `py_scan/py_plan/py_ops` 的纯编排提炼进新的 Rust crate 或模块，GPUI 异步任务调用。
2. 重命名工作台完整交互：规则链 + 24 类属性面板 + 预览表（路径框复用 TextInput）。
3. 提取页清单树/筛选/执行确认/撤销/进度；LLM 配置保存/测连/拉模型与要求写盘。
4. 独立预设大窗/表头列最终对齐；更多全局快捷键；连续多行文本域体验细节；补重命名等点击链路自动化。
5. 纯 Rust GitHub Release 发布（标签/说明/上传）与最终验收，移除 Python 运行期依赖（图标/版本资源、优化 exe、`tools/build_gpui_release.ps1`、本地 zip 已完成：dist/gpui/FileCat-3.0.14-gpui-win64.zip 含 FileCat.exe+README.md，解压后实机启动存活）。

## 7. 交付后用户反馈修复（2026-12-21）

- **添加规则只有文本替换**：根因是旧按钮直接 `push(default_rule("replace"))`，类型下拉也只在子集里循环。现 `RulePickerMode::{Add,Replace}` + `RULE_PICKER_GROUPS` 展示核心 `RULE_KINDS` 全 24 种；`apply_rule_pick` 统一处理追加/替换/越界与未知类型。真实离屏验证：添加正则替换、改类型为 LLM 成功且规则条数不变；截图 `dist/gpui/rule-picker-modal-release.png`、`rule-picker-added-regex.png`、`rule-picker-replace-modal.png`、`rule-picker-replaced-llm.png`。单测 `rule_picker_lists_every_registered_kind_once_including_all_24_labels` 与 `rule_picker_adds_any_kind_and_replaces_selected_without_touching_others` 通过。
- **启动弹出 CMD 窗口**：根因是入口未声明 Windows GUI 子系统。现 release 构建由 `#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]` 生成 PE Subsystem=2。重新运行 `tools/build_gpui_release.ps1 -SkipTests`，最终 `dist/FileCat.exe` 19,851,776字节，SHA-256 `E5103612E54F6E83EA6DEA628A15F729983FD862812F5F4CE7E4596F1392EAFA`；zip 8,346,672字节，SHA-256 `784C83C7ABFDCA8D8D58F770ED63C69874222275F99385056A900E6A5EC9C186`。最终 release 离屏启动并点开选择器成功。`cargo +nightly test --workspace` 192 passed / 0 failed（filecat-gpui 31）。

## 8. v4.0.0 规则属性重排与全规则验证（2026-12-21）

- 用户反馈旧属性面板显示大量不属于当前规则的参数（如 LLM 的用途范围/定位字符/第几次/原始英文样式代号），底部还有一段灰色英文代号说明。现 `WorkspacePage::rule_properties` 按 24 种 kind 分支渲染，仅展示该规则实际使用的字段；标签列加宽到 112px、行距9px，枚举值用中文选项控件显示并直写核心参数（原始代码仅作为引擎值）。删除底部整段灰色说明与无用的通用行。
- 中文选择器：位置（追加末尾/添加到开头/插入锚点前后）、切取（保留/删除、之前/之后）、大小写（6种中文描述）、编号范围（全局/按文件夹/按类型/按文件夹内类型）、校验算法、简转繁/繁转简、扩展名操作（替换/删除/小写/大写）、无法识别时（保持/改 .bin）、LLM 输出语言与命名风格、作用范围（整个名字/某文字前后/从起到止/字符区间）；`cut` 仅在有分隔符时显示切取方向、保留分隔符与出现次数；通用范围仅显示给实际支持 selector 的规则，定位文字/字符区间与第几次出现按需显示。
- `namecat-core::rules::describe` 同步中文化：插入/切取/大小写/校验/随机/日期/扩展名/LLM 等摘要不再暴露原始 prefix/suffix/keep/remove/natural 等代号；工作台规则链摘要去掉重复的类型名与 `@` 符号。新单测 `all_24_ui_default_and_localized_options_produce_real_transformations` 用夹具逐一验证24种规则的默认或最小必要输入产生预期变换，并检查摘要无原始代号；`chinese_choice_controls...` 校验中文选项到核心值映射。
- 版本升为 **4.0.0**：Cargo workspace/lock 三个 crate、窗口标题、版本资源与 README 同步。`cargo +nightly test --workspace` 全部通过：filecat-gpui 34 passed，总195 passed，无 warning。优化包 `dist/gpui/FileCat-4.0.0-gpui-win64.zip` 8,359,722字节 SHA-256 `7A9A2591D497AE0D7DA0586A6CAACDF051C24E54841950AC9E8A7B71BF26700E`；`dist/FileCat.exe` 19,854,848字节 SHA-256 `89B7FB026489FD118927C0F5EBDE9703D945A5549B57CB294DD611CD3C266D7E`，PE GUI子系统=2，版本资源4.0.0.0。最终release离屏实测编号预览与LLM中文选项（dist/gpui/v4-release-number.png 等）。
## 9. 交付后界面细节修复（2026-12-21，4.0.0 同版）

- 规则链：仅空状态使用浅灰底；存在规则时 `ws-rule-list` 背景为白色，仍保留边框/圆角/勾选高亮。
- 整理要求：旧逐行 TextInput 固定300px导致右侧留下空白；改 `width=0 + flexible_framed`，行内弹性占满至删除按钮，文本超出在输入框内水平滚动，编辑区出现显式竖向滚动条。
- 高级筛选：新增 `AdvancedScanFilter::from_inputs` 与 `scan_root_selected_filtered`，核心支持的关键词包含/排除、扩展名包含/排除、最大深度、内容魔数校验全部接线；非法深度给出中文错误，取消回滚草稿，清空只清草稿，应用后真实重扫。后台单测覆盖解析/边界/真实扫描（含伪装jpg被内容校验跳过，及 IMG_001..030 中 IMG_00 命中9个、IMG_0命中30个的子串语义）。release离屏实际键入 IMG_00+jpg 后摘要对象总数9、已扫描9项、徽标已设2项（ui-fix-release-advanced-applied.png）。
- 滚动条：新增 `src/scrollbar.rs`，用 GPUI `track_scroll(ScrollHandle)` 记录视口与最大偏移，`canvas` 绘制浅色轨道与深色滑块；仅当 `max_offset.y>0` 时显示，不占滚动内容布局。覆盖全部10处 `overflow_y_scroll`：workspace 规则链/预览/属性/选择器/预设，extract 明细，history 列表，llm 左栏/请求头/整理要求。截图 ui-fix-rule-white-scrollbar.png、ui-fix-advanced-popup.png、ui-fix-llm-instruction.png。
- 验证：`cargo +nightly test --workspace`：filecat-gpui 35 passed，总196 passed/0 failed，无 warning；release重建后 `dist/FileCat.exe` 19,987,456B SHA-256 `5233E8213456255FB01F808D55447DD4742E7AD4CA12523DE47908575E03CB21`，zip 8,388,402B SHA-256 `7FFB2B77D30A662E2B7B2B392F926E809FA35D854F09429A7DC8D5A425026333`；PE GUI子系统仍为2。
## 10. 真下拉菜单、属性区迁移、统一宽度与规则浅灰容器（2026-12-21）

- `Select`类规则属性全部改成真下拉浮层：`OpenRuleChoice`记录字段/选项/控件边界，透明`canvas` prepaint探针采控件矩形并经`deferred(anchored().position(...))`在窗口叠层绘制，避免被属性滚动区裁剪或被下方行覆盖。菜单当前项浅蓝+check，hover高亮；选择调用`set_rule_choice`一次写回，不再经过点击轮换；取消点外部。截图 dropdown-number-scope-open-aligned.png、dropdown-number-scope-selected.png、dropdown-release-selected.png。旧轮换函数仅保留测试辅助，新增set_rule_choice断言。
- `ws-rule-kind`从属性内容首行移到「规则属性」标题右侧红框位置；离屏点它打开24种规则选择器并显示当前类型/高亮，见 rule-kind-selector-in-header.png。
- 统一 `RULE_CONTROL_WIDTH=300`：属性面板所有 TextInput（A/B/C/步长/锚点/第几次等）及所有中文下拉同宽，标签列112、间距统一，见 dropdown-number-closed.png。
- 规则链列表仍白底；每条未选中规则容器 F7F7F7 浅灰，选中行仍为 BRAND_SOFT 浅蓝，悬停浅蓝；两规则截图 rules-gray-unselected-blue-selected.png 可见未选中灰、第二条选中蓝。
- `cargo +nightly test --workspace`：filecat-gpui 35、总196 passed/0 failed，无warning。最终release dist/FileCat.exe 20,028,928B SHA-256 `78931F63D1DEB0DC1828F6ABEB2F4B7A786AE89A13CF9588E84628896F900E6D`；zip 8,407,860B SHA-256 `12C430FFFD91E1F0C41821E29D1E6C604C2C097FC4496569DEBDE31CEF182F75`，GUI子系统2。最终release离屏选下拉第三项成功。
## 11. 表单标签紧凑对齐与类型胶囊（2026-12-21）

- `prop_row` 标签列 112→90px，右对齐，label-control gap 10→8px；全部规则属性与高级筛选同用。全部控件宽度仍300px，最长规则标签（非法字符替换为7字）仍完整容纳；截图 tight-props-pill.png、tight-advanced.png。
- 规则属性标题区类型控件改品牌胶囊样式（BRAND_SOFT底、BRAND_OFF边框、BRAND文字、铅笔+arrdown图标），文案「更改类型 + 当前类型」，点击逻辑不变打开24种选择器。
- 高级筛选popup padding16→14、gap10→8更紧凑；渲染改用deferred(priority15)确保位于叠层。固定窗口关/开逐像素比对x=350列仅底部内容区域变化，卡片/预览几何位置一致，截图 layout-closed.png/layout-open-before-fix.png及tight-advanced.png。
- 复测 `cargo +nightly test --workspace`：filecat-gpui35、总196 passed/0 failed无warning。最终release：dist/FileCat.exe 20,042,240B SHA-256 `0ED75B3D257CDB9D8A0AF0AE36B2D366EC023BB617806B4F9EED5B0BF98B2FFF`；zip 8,408,307B SHA-256 `56DA8C6C6393B36EEF17356F0358B17EAF6CD9E1E2DB3A118A5F343FB5337D70`。
## 12. 更正：高级筛选影响布局的真正根因与最终验证（2026-12-21）

- 复核像素发现第11节“位置未变化”的判断有误（只在x=350检查且把底部差异当内容）。实际workspace根同时是flex列与overlay父节点，overlay即使absolute/deferred仍会进入该flex布局计算，开高级筛选使预览内区高度增加15px。改为独立`page` flex列，外层relative仅放普通page与absolute全尺寸overlay层；高级面板不再absolute定位，而是在deferred(anchored.position(点击坐标下方))中作为浮层内容绘制，完全不参与page布局。
- 最终验证：同一次启动、同窗口1875×1055、同一规则，开前/开后截图isolated-closed.png / isolated-open.png。逐像素扫描x=300、350、400、500、700，所有行差异均为0；x=1100差异只在浮层覆盖范围。预览、规则、摘要位置完全一致。高级筛选位置跟随点击控件下方窗口坐标，不影响任何页面布局。
- 标签保持固定列宽90px右对齐靠近控件，控件仍从同一列起点左对齐、统一300px，全部规则与高级筛选同用；规则类型品牌胶囊继续保留。最终 `cargo +nightly test --workspace`：filecat-gpui35、总196 passed/0 failed无warning。包：dist/FileCat.exe 20,141,056B SHA-256 `BF59B285BF5A5F5FECA72D978CAB5BB1D97922BF61AA1B661D9B0E1CA7E6BEAB`；zip 8,437,595B SHA-256 `A15DFD71F9DDC12D3B11EBB27067630FA29933820A7EF2990321B5159280019E`。
## 12. 更正：高级筛选影响布局的真正根因与最终验证（2026-12-21）

- 复核像素发现第11节“位置未变化”的判断有误（只在x=350检查且把底部差异当内容）。实际workspace根同时是flex列与overlay父节点，overlay即使absolute/deferred仍会进入该flex布局计算，开高级筛选使预览内区高度增加15px。改为独立`page` flex列，外层relative仅放普通page与absolute全尺寸overlay层；高级面板不再absolute定位，而是在deferred(anchored.position(点击坐标下方))中作为浮层内容绘制，完全不参与page布局。
- 最终验证：同一次启动、同窗口1875×1055、同一规则，开前/开后截图isolated-closed.png / isolated-open.png。逐像素扫描x=300、350、400、500、700，所有行差异均为0；x=1100差异只在浮层覆盖范围。预览、规则、摘要位置完全一致。高级筛选位置跟随点击控件下方窗口坐标，不影响任何页面布局。
- 标签保持固定列宽90px右对齐靠近控件，控件仍从同一列起点左对齐、统一300px，全部规则与高级筛选同用；规则类型品牌胶囊继续保留。最终 `cargo +nightly test --workspace`：filecat-gpui35、总196 passed/0 failed无warning。包：dist/FileCat.exe 20,141,056B SHA-256 `BF59B285BF5A5F5FECA72D978CAB5BB1D97922BF61AA1B661D9B0E1CA7E6BEAB`；zip 8,437,595B SHA-256 `A15DFD71F9DDC12D3B11EBB27067630FA29933820A7EF2990321B5159280019E`。
## 13. 参考历史 Python 版本规则属性，降低类型切换存在感（2026-12-21）

- 只读查阅 Git 历史提交7fae8ba的`ui/pages/workspace.py`：`_refresh_props` 明确“不再放规则类型一行，它和左侧选中行的名称是同一句话，纯属重复”；标题栏是左「规则属性」+ spacer + 右「第 N 条 / 共 M 条」灰色11px元信息；`_field_row` 标签为11px T2、控件同行向上增长且grow=True左对齐。历史源码仅用于设计对照，未恢复任何Python资产。
- Rust版移除醒目的蓝色铅笔胶囊，不新增规则类型重复行；标题右侧以低对比灰色T3 11px展示「第 N 条 / 共 M 条 · 更改类型 ↓」，无填充、无描边、无图标，悬停仅降低透明度，点击仍打开完整24种类型选择器。标签12→11px，保留用户要求的右对齐、输入框左对齐、90px标签列、300px控件；overlay隔离保持。
- 离屏真实添加插入文字规则并点击灰色元信息：subtle-props-header.png显示无胶囊的低调标题，subtle-props-click.png仍正常弹出24种规则选择器并高亮插入文字。`cargo +nightly test --workspace` 196 passed/0 failed（app35）无warning；release重建 dist/FileCat.exe 20,141,056B SHA-256 `BF59B285BF5A5F5FECA72D978CAB5BB1D97922BF61AA1B661D9B0E1CA7E6BEAB`；zip 8,437,595B SHA-256 `A15DFD71F9DDC12D3B11EBB27067630FA29933820A7EF2990321B5159280019E`。
## 14. 动态标签列宽与全部下拉菜单清查（2026-12-21）

- 继续研读历史Python：`_refresh_props` 按当前规则最长标签测宽 `max(62, max(textWidth+4))`，控件grow左对齐。Rust新增 `rule_label_width(kind)`：6字规则(insert/delete/remove_chars/trim/collapse/cut/llm)=72px、filename_clean 7字=83px、其余=Python下限62px；标签11px T2右对齐，控件左对齐同起点300px。哈希规则截图 dynamic-label-hash.png 中左空白明显收缩，所有规则仍覆盖。高级筛选保留90px列以容纳其最长标签。
- 全仓检查 `select_box(`：规则属性已用dropdown，其余8个仍取模轮换的控件全部迁移到 `src/dropdown.rs` + `FileCatApp.dropdown` 通用下拉：ws-only、ws-sort、ex-mode、ex-depth、ex-conflict、llm-protocol、llm-preset、llm-model。旧点击循环代码清零（cycle_rule_choice仅做测试辅助，不再接入UI）。
- 通用下拉：`probe(id)`透明canvas记录窗口矩形到UI线程边界表；`open_at`在控件下方锚定；app根层用独立相对包裹，菜单deferred(anchored) priority25绘制，当前项BRAND_SOFT+check，点击选项调用`choose_dropdown`一步写值并关闭，外部点击关闭；goto切页自动关闭。预设应用仍回填名称/URL/模型URL并标脏，协议/模型/提取索引/工作台过滤排序保持原业务语义。
- 离屏实测截图：alldrop-extract-mode-open.png / selected.png（一次到底→逐级上移）；alldrop-llm-protocol-open.png / selected.png（Chat Completions→Responses，生效卡同步、标题有未保存）；alldrop-ws-only-open.png / selected.png（所有文件类型→仅视频）。llm-model空列表不打开空菜单；其它两个提取下拉（深度/冲突）与预设、排序共用已实测的同一路径。
- `cargo +nightly test --workspace`：filecat-gpui35、总196 passed/0 failed无warning。最终发布exe 20,141,056B SHA-256 `BF59B285BF5A5F5FECA72D978CAB5BB1D97922BF61AA1B661D9B0E1CA7E6BEAB`；zip 8,437,595B SHA-256 `A15DFD71F9DDC12D3B11EBB27067630FA29933820A7EF2990321B5159280019E`。
## 15. 规则属性按历史 Python 排版生长填充；高级筛选只保存要求（2026-12-21）

- 对照旧 `_field_row` grow=True：标签列动态宽度且11px T2右对齐（用户指定），控件从统一列起点左对齐但取消固定300px，而是占满本行剩余宽度到卡片右内边距。`TextInput`统一0宽+flexible_framed，`select_box`新增width<=0时flex_1.min_w0，下拉菜单宽度也取探针记录的控件实际宽度，仍然等宽铺满整行。
- 纵向属性间距按Python PROP_GAP=10，行内label-control gap=10；`_flag_props`对应改为单行左起横排、两flag间距24；occurrence只随非text selector显示，不再cut独占。
- `_number_props`：起始值/步长/补零宽度 三个紧凑输入（30高、56宽，Python目标28高56宽；标签按字数*11+4，min32）放同一行，其后编号范围、倒序、位置按顺序排列；renumber同样。数字补零占位改“自动”避免窄框裁切。截得 python-style-trim-try.png / python-style-number.png。
- 用户追加要求：高级筛选「应用并扫描」改名「保存要求」，保存仅更新advanced_filter、关闭面板、写状态“已保存高级筛选要求（N项条件），点击「开始扫描」或按 F5 后生效”，不触发扫描、不清现有预览。离屏30文件已扫描状态下保存 IMG_00+jpg 筛选：仍显示已扫描30/对象30/原预览；随后手动点工具栏「开始扫描」才变9项（save-filter-generated screenshots）。
- 35应用测试全通过无warning；最终release重建：exe 20,141,056B SHA-256 `BF59B285BF5A5F5FECA72D978CAB5BB1D97922BF61AA1B661D9B0E1CA7E6BEAB`；zip 8,437,595B SHA-256 `A15DFD71F9DDC12D3B11EBB27067630FA29933820A7EF2990321B5159280019E`。
## 16. 微调：标签间距、复选框列对齐、操作按钮左移、禁用态、供应商灰字与按钮尺寸（2026-12-21）

- 标签文字与控件间距 `RULE_PROP_GAP=14px`（原10），高级筛选单独保持8px。倒序勾选与 flags 行前置 `rule_label_width(kind)+14px` 空白，使复选框与输入控件左起点对齐，覆盖全部规则属性（trim86px、number76px等）；红框内不再靠近卡片边框。总间距规则rows仍10px。
- 规则行右内边距8→16px，↑↓复制删除整组左移8px且彼此间距不变。
- 未启用规则：背景中性灰#ECEEF2，禁用在hover时#E4E7EC，正文/摘要更淡，空复选框，增加「未启用」灰色徽标；启用未选中#F7F7F7、启用选中浅蓝BRAND_SOFT，禁用选中也不会被hover误显示成蓝色。截图 rules-disabled-visible.png。
- 供应商配置：预设subtitle由空改「套用常用协议、地址与模型，仍可手动修改」。测试连接、测试取消、获取模型列表、获取取消四按钮统一 ButtonKind::Mid + 固定宽124px（height30、font12、radius5、padding10），成对等宽等高。截图 llm-preset-subtitle-buttons.png。
- 验证：filecat-gpui35 passed，无warning；最终release exe 20,141,056B SHA-256 `BF59B285BF5A5F5FECA72D978CAB5BB1D97922BF61AA1B661D9B0E1CA7E6BEAB`；zip 8,437,595B SHA-256 `A15DFD71F9DDC12D3B11EBB27067630FA29933820A7EF2990321B5159280019E`。旧运行进程关闭后dist/FileCat.exe已更新为最终版。
## 17. 审查并对齐编号紧凑行标签（2026-12-21）

- 用户指出「起始值」和「编号范围」没有上下对齐。根因是 number_head_row 为三个紧凑字段各自按自然标签宽度排列，起始值右缘只到37px；普通 prop_row 的标签列宽为 rule_label_width(number)=62px。
- 修复：number_head_row(label_width) 取同规则的 rule_label_width(kind)；起始值占62px标签列并justify_end右对齐，与下方「编号范围」右缘同线；首个输入框左侧加 RULE_PROP_GAP14，与下方下拉控件左缘同线；步长、补零宽度作为同一行后续内联标签+56px输入，间距16。number与renumber共用。其余属性全部经prop_row/rule_text_row/choice_row同一动态标签宽，审核无其他旁路。实测 `number-labels-aligned.png`。
- 最终 `cargo +nightly test --workspace`全通过（app35，总196），无warning。重建release：dist/FileCat.exe 20,141,056B SHA-256 `BF59B285BF5A5F5FECA72D978CAB5BB1D97922BF61AA1B661D9B0E1CA7E6BEAB`；zip 8,437,595B SHA-256 `A15DFD71F9DDC12D3B11EBB27067630FA29933820A7EF2990321B5159280019E`；dist已更新。
## 18. 统一标签左留白、消除极小滚动条、预留滚动条槽位（2026-12-21 最终）

- 用户指出蓝框左侧空白随规则变化：根因 `max(62, chars*11+6)` 的最小62下限，短标签规则右对齐后左边被推远。改 `chars*11+7`：4字→51、5字→62（随机化等与原图二完全相同）、6→73、7→84。最长标签不同但右侧对齐固定，所有规则左侧空白约7px一致。
- 规则属性总高240→252px。最大常规内容：5行=4×30+24 flags+4×10 gap=184px；新增视口约187px，随机化/哈希/切取/插入/移动等全部完整显示，不留仅几像素的假滚动条；真正超过（编号位置锚点前后会多一行）才显示真实滚动条。
- 属性滚动内容加 `pr(10px)` 独立滚动条槽；可见轨道位于8px overlay右缘，输入/下拉右缘统一左缩10px，不与滚动条重叠。
- 离屏实测 rules-uniform-randomize.png（随机化5行全显、无滚动条、右侧留槽）与 rules-uniform-replace.png（文本替换左侧空白与随机化一致）。35应用测试通过无warning。最终exe 20,141,056B SHA-256 `BF59B285BF5A5F5FECA72D978CAB5BB1D97922BF61AA1B661D9B0E1CA7E6BEAB`；zip 8,437,595B SHA-256 `A15DFD71F9DDC12D3B11EBB27067630FA29933820A7EF2990321B5159280019E`。因用户正运行旧exe，新版交付于dist/FileCat-4.0.0.exe与versioned副本/zip。
## 19. 正式发布 4.0.0 与默认分支切换（2026-12-21）

- 用户授权后通过 `gh api -X PATCH repos/Utpop/FileCat -f default_branch=R_GPUI` 切换，复核 API `default_branch=R_GPUI`、`permissions.admin=true`。`main` 分支内容未改写；GitHub 仓库主页 README 来自 R_GPUI。
- 根 `README.md` 与 `crates/filecat-gpui/README.md` 重写：项目定位、下载运行、四页功能、24规则、下拉/滚动条/属性布局、数据与DPAPI、构建、验证范围；重跑打包让 zip 内嵌新版 crate README（1959B）。提交 `84869b6` 已推送，本地与origin/R_GPUI一致。
- `gh release create v4.0.0 ... --target R_GPUI --latest` 成功。GitHub API 复核：tag `v4.0.0` release name `FileCat 4.0.0 —— 纯 Rust GPUI 原生版`，published_at `2026-12-21T06:02:35Z`，draft=false，prerelease=false；tag object commit `84869b6ec2eaadaeb9b84d73a6d5ed29b9da4d77`。
- 资产：`FileCat-4.0.0-gpui-win64.zip` 8,437,595B digest sha256:dbc2ea97094545885032d565e40e57a94be7f17109b0f1759b61744eb107690d；`FileCat.exe` 20,141,056B digest sha256:bf59b285bf5a5f5feca72d978cab5bb1d97922bf61aa1b661d9b0e1ca7e6beab；均与本地最终文件及Release notes一致。
## 20. README 仅保留最新事实

- 用户要求README只保留当前事实。重写根README和crate README，仅保留当前版本、下载、功能、快捷键、数据位置、隐私、构建与结构；移除迁移前史、旧版行为对比、历史验证叙事和版本演进说明。重新打包让zip内README更新为1681B，zip 8,437,595B SHA-256 `A15DFD71F9DDC12D3B11EBB27067630FA29933820A7EF2990321B5159280019E`。已通过gh release upload --clobber替换v4.0.0现有zip资产并更新Release notes校验值，单文件exe不变（BF59B285…E6BEAB）。
