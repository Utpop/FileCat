# AGENT.MD — FileCat 维护指南

> 分支 `R_GPUI` 是 GitHub 默认分支；当前版本 **4.2.0**。本文件只记录维护所需的当前事实。

## 1. 项目与工具链

- Windows 10/11 x64 文件重命名、提取、执行记录与 LLM 配置桌面工具，纯 **Rust + 官方 GPUI 0.3** 原生实现。
- 唯一可执行入口：`crates/filecat-gpui`，binary 名 `FileCat`。原生 GUI 子系统，无控制台窗口，不依赖外部前端资源。
- 根 `rust-toolchain.toml` 使用 nightly channel（GPUI 0.3 宏需要，**未锁日期**；当前验证版本 rustc 1.103.0-nightly f80689d74 / clippy 0.1.102，产物是普通原生 exe，workspace edition 2024）。
- 版本只在根 `Cargo.toml` 的 `[workspace.package].version` 维护；`namecat_core::APP_VER`、窗口标题、版本资源同源。
- 工作区成员：`filecat-gpui`、`namecat-core`、`namecat-extract-core`。不要重新引入 Python/PySide6/PyO3 运行期资产。

## 2. 仓库地图

```text
crates/filecat-gpui/
  src/main.rs          入口、嵌入资源、快捷键、window subsystem、后台回归环境标志
  src/app.rs           四页切换、状态栏、气泡、确认层、全局下拉状态与选择处理
  src/dropdown.rs      通用下拉菜单状态：thread_local 边界探测 + 选项/选中值
  src/scrollbar.rs     可见滚动条：普通 track_scroll 与虚拟 ListState 共用 canvas + paint_quad
  src/theme.rs         色板/圆角/字体令牌
  src/widgets.rs       按钮、Badge、Chip、Select、输入外观等原生控件
  src/input.rs         单行 TextInput：选区/IME/剪贴板/水平滚动/masked/flexible_framed
  src/pages/
    workspace.rs       重命名工作台：扫描/筛选/24规则/属性/预设/预览/执行/CSV/LLM
    extract.rs         提取：计划/分组/筛选/执行/停止/撤销/CSV
    history.rs         两类日志/筛选/展开明细/逐条撤销
    llm.rs             供应商/模型/DPAPI密钥/整理要求/测连/拉取模型/取消
  src/backend/
    mod.rs             data_root：NAMECAT_LOG_DIR 优先，否则 %APPDATA%\FileCat
    prefs.rs           gui.json
    history.rs         日志归并/明细/可撤销判定
    rename.rs          原生扫描/高级筛选/算名/校验/落盘/CSV
    llm_transport.rs   UreqTransport、CancellableTransport<T>
    llm_client.rs      LLM 批量/重试/协作取消
crates/namecat-core/          扫描/规则/模板/校验/落盘/日志/预设/LLM/DPAPI/HTTP
crates/namecat-extract-core/  提取计划/执行/覆盖备份/停止/rollback/CSV
tools/build_gpui_release.ps1  测试 + release + zip + SHA-256（zip 含 crate README）
tools/gpui_background.ps1     离屏无激活回归辅助
```

产品文档只有根 `README.md` 与 `crates/filecat-gpui/README.md`，维护事实集中在 `AGENT.MD`；历史审查报告/设计稿/测试截图不留在仓库，避免把已修复的基线问题当现状。

## 3. 构建、测试、发布

```powershell
cargo +nightly fmt --all                    # nightly rustfmt 已安装
cargo +nightly clippy --workspace --all-targets --locked   # nightly clippy/rustfmt 已安装；可完整运行但尚有既有风格警告，未达到 -D warnings
cargo +nightly test --workspace            # 229 个测试：app 38、core 139+9+1、extract 12+30，无 warning
cargo +nightly build -p filecat-gpui
cargo +nightly build --release -p filecat-gpui
powershell -File tools/build_gpui_release.ps1 [-SkipTests]
```

- 4.2.0 产物（工作台放大预览按钮 + 提取完整分组/折叠状态修正）：`target/release/FileCat.exe` 20,593,664B，SHA-256 `C6E85070A39D66FE1B0A73657074020444C4E965DA978FFAF2B07AD5DFAD2F3E`，FileVersion 4.2.0.0。
- 4.2.0 zip：`dist/gpui/FileCat-4.2.0-gpui-win64.zip`，8,283,388B，SHA-256 `AC3610F8770A76E0FFE391F7622C72D388D0DBA1E90FC0CF480CC2C7EC8545E8`，只含 exe 与 README.md。
- GitHub Release `v4.2.0` 上传 zip 与独立 exe（`FileCat-4.2.0-win64-gpui.exe`）；标签指向 4.2.0 发布提交。发布后以 GitHub Release 页面 digest 与资产大小为准。
- 只提交源码/文档；`target/`、`dist/`、临时截图不入库。中文提交，推送 `origin R_GPUI`，不强制推送、不改写历史。

## 4. 当前功能与关键设计

### 重命名工作台

- 扫描目录/拖入路径、类型/递归/隐藏项、排序；**高级筛选**字段：文件名包含/不含、只扫描/排除扩展名、最大深度1–64、按内容校验格式。扩展名支持中/英文逗号、分号、空格，规范为小写带点。
- 高级筛选「保存要求」**只保存条件/徽标/状态，不扫描**；之后「开始扫描」或 F5 才应用。取消丢弃草稿、清空仅清草稿；非法深度中文报错。
- 24 规则与核心注册表一致；点「添加规则」打开按 6 组排列的24种选择器；属性标题右侧灰色元信息 `第N条/共M条·更改类型↓` 点击仍打开替换选择器，清除原类型会重置该条参数。
- **所有下拉为真弹出菜单**：`dropdown.rs` 用于 ws-only/ws-sort、ex-mode/ex-depth/ex-conflict、llm-protocol/llm-preset/llm-model；`workspace.rs` 的 OpenRuleChoice 用于规则属性中文选项。透明 canvas 探针记录控件边界，thread_local 存坐标，deferred(anchored) 在控件下方绘制；当前项浅蓝+check，点选直接写值并关闭，点外部取消；无选项的模型控件不弹空菜单。`cycle_rule_choice` 仅测试辅助，不接 UI。
- **规则属性排版**：`prop_row` 标签12px/T2固定列右对齐、控件左对齐铺满；控件/标签间距 `RULE_PROP_GAP=14`（高级筛选固定90px列、gap8）。`rule_label_width(kind)=最长标签字数×12+7`：4字55、5字67、6字79、7字91，使标签左留白一致。规则属性文本/数字输入用 width0+flexible_framed，下拉用 select_box(width0) flex1；菜单宽度取实际控件宽；属性行距10。
- 编号/序列化首行：起始值/步长/补零宽度紧凑56px输入；**起始值放同一 `rule_label_width(kind)` 标签列右对齐并留gap14**，与下方编号范围标签右缘及控件左缘对齐；其余紧凑字段内联；倒序与 flags 复选框起点 `label_width+14` 与控件列对齐，flag之间24px；只有非text高级范围才显示第几次出现。
- 属性卡高252px、右侧 `pr10` 为滚动条留独立槽；常规5行内容184px完整显示，不出现几像素假滚动条；真正超出才滚动。
- 规则链白色背景；未启用规则容器中性灰 `#ECEEF2`（hover `#E4E7EC`）、淡字+空复选框+「未启用」徽标，选中也不误呈蓝色；启用未选中 `#F7F7F7`，启用选中浅蓝 `BRAND_SOFT`；规则行右内边距16px，操作按钮组保持在右侧。
- 预览/校验状态：ok/same/conflict/invalid/skipped；勾选排除真实执行；确认落盘、写撤销日志、原生撤销。
- 预设：内置/自定义加载、保存、编辑、内置另存、删除/隐藏恢复、导入/导出、目录；另有工作台/提取 CSV 导出。
- **放大预览**：预览卡右上角 `ws-expand` 按钮切换 `WorkspacePage.preview_focus`：隐藏页头、工具栏与规则区，让预览卡占满整页并保留底部汇总栏；图标 `expand`↔`shrink`，状态栏提示“已放大预览；点右上角箭头或按 Esc 还原”；再点一次或在工作台按 `Esc` 还原（`root_shortcut` 的 `RestoreWorkspacePreview`，仅工作台且处于放大状态时生效）。进入放大时关闭 `advanced_open`/`open_choice`/`presets_open` 与全局下拉，避免浮层失去锚点。

### 文件提取 / 执行记录

- **按目标文件夹完整分组**：使用 `PlanItem.target_dir` 作为组键（组间按首次出现顺序、组内保持原顺序），同一目标目录不会因条目中间夹着其它目录而被拆成多个重复组标题；筛选只显示有命中条目的组，组标题计数为当前可见命中数。单组折叠、全部折叠/全部展开只作用于当前筛选视图可见的组；没有可折叠/可展开的组时按钮置灰且点击处理器直接返回。新计划/执行结果会 `prune_collapsed_groups` 清掉已不存在的折叠组，`invalidate_plan`/换目录/撤销清空折叠状态。
- 筛选、模拟/后台真实执行、进度/耗时/速率、StopFlag 停止；覆盖危险确认、旧目标备份、撤销恢复；CSV。真实提取启动即显示醒目的“正在提取”横幅、实时已处理/待处理计数、进度条和“正在提取… N%”按钮文案；列表行最终状态在后台任务结束时刷新。
- 重命名与提取日志归并、目录筛选、行展开明细、逐条撤销；区分已撤销/损坏/缺失。

### LLM / 密钥

- 协议 OpenAI Chat Completions / Responses / Anthropic Messages；预设/模型下拉、手动添加模型、自定义请求头、整理要求逐行编辑/保存/重载/恢复默认；`dirty` 与 `instruction_dirty` 独立。
- API Key 内存 + Windows DPAPI `llm_credential.dat`（`DPAPI1:`）；配置/预设/日志不含密钥，掩码不回显。Windows DPAPI 失败必须报错并保留旧密钥，不再写 `BASE64:`；旧 `BASE64:` 文件只读兼容，非 Windows 测试构建仍可写 Base64。供应商/引擎 Config 的 Debug 手写脱敏，隐藏 api_key 与全部自定义请求头值。
- 测试连接、拉取模型、工作台批量精简支持协作取消；任何联网配置改动（含动态请求头、增删模型、切协议/预设/模型）走 `mark_config_changed` 立即置脏、清旧测连结论、取消在途并递增 generation。`UreqTransport` 纯 Rust HTTPS，按超时秒数缓存复用 `ureq::Agent`；已发出的单个阻塞请求不能中断，但取消后不重试、不续批、不回写迟到结果。
- 已验：本机兼容 mock（成功/失败/取消/Bearer DPAPI）、真实 DeepSeek Chat 测连与一次低token单文件精简；其它真实供应商/Responses/Anthropic 外部端点未实测。

### 全局与视觉

- Ctrl+1…4 切页、工作台 F5、Ctrl+Enter 执行确认；历史预设/确认/帮助等用模态层。模态层打开时根快捷键直接返回，禁止后台重扫/切页破坏确认上下文。
- `workspace.render` 拆为独立 `page` flex列与绝对 overlay 层；高级筛选/下拉/选择器在叠层绘制，不参与页面高度。曾发现并修复高级筛选使预览增高15px：修后同窗口开关逐像素列差为0。
- `scrollbar::vertical` 用于普通 `ScrollHandle` 区域；三张长列表用 `scrollbar::vertical_virtual(&ListState)` 读取已测量内容高度/视口/滚动偏移，绘制同款轨道/滑块。两者都是可见指示，不含拖动滑块交互。
- 所有枚举控件/按钮等中文文案；未启用状态见上。

## 5. 已知边界

1. 整理要求/自定义请求头为逐行 TextInput，不是连续自动折行文本域。
2. 工作台预览、提取计划、执行记录三个长列表已接入 GPUI `list` 变高虚拟滚动（`ListState`，只实例化可视窗口附近的行）；工作台/提取/历史分别保留原 34px、30/28px、52px 基准高度并共用 `scrollbar::vertical_virtual`。滚动条仍仅指示位置，不可拖动；每次 render 仍为全部条目准备轻量展示模型/筛选（O(n)，会克隆字符串，提取筛选为每项拼串小写），数万行场景需 profile 后考虑缓存搜索索引/展示行。
3. 真实 IME 组字、系统多文件拖放、Explorer 外链按钮未完整人工验收。
4. 单个在途 ureq 请求不可真实中断；外部 LLM 只实测 DeepSeek Chat 的测连与单次精简。
5. 重命名核心持久化路径/临时名仍是 Rust UTF-8 `String` + `to_string_lossy` 边界；提取引擎使用 Win32 wide/`OsStr::encode_wide` 保留未配对代理项。未对含孤立代理项的重命名路径做运行验证。
6. nightly 未锁日期且不是所有机器默认装有 Clippy/rustfmt；新机器需 `rustup component add clippy rustfmt --toolchain nightly`。Clippy 当前仅作检查信号，未纳入 CI 阻断。

## 6. 工程约定与隔离

- 回复用简体中文；如实区分已实测/未实测。
- 用独立临时 `NAMECAT_LOG_DIR`、临时夹具/配置，不碰真实 `%APPDATA%\FileCat`、用户文件、预设/日志。
- 真实密钥只在用户明确授权下少量调用；不写入跟踪文件/日志/预设/截图，测试后清临时密文与夹具。
- 测试进程/临时目录必须清理；不要强杀用户正在运行的 FileCat；交付到未占用路径并说明，待其关闭后可覆盖常用路径。

- **真实GUI回归发现并修复（提取设置陈旧计划）**：预览后把同名处理从自动改名改成覆盖（危险），旧实现只更新下拉索引，未清空已生成计划；危险确认写明会覆盖并备份，但执行仍用旧计划的目标名，实际落到 1 (2).txt、p1 (2).jpg，根目录旧文件未替换。修复：ExtractPage::invalidate_plan 清空 plan/options/items/统计/进度并提示「选项已改动，请重新扫描预览」；搬运方式/深度/冲突策略变更、类型切换、清理空文件夹切换、排除目录/扩展名编辑均走该失效逻辑；运行中不打断。真实可见GUI复测：选覆盖后立即显示已扫描0/清单空/开始提取禁用；重扫显示冲突项可执行、说明危险将覆盖；确认后实际替换根目录文件并备份旧目标；撤销恢复旧目标与原文件。不要退回只改下拉索引而不使计划失效的实现。

- **字体显示优化（整数倍率字号）**：全应用字号统一到 12 / 16 / 24px 整数阶梯（原 10/11/13/14/15/22px 等），在 Windows 125% 缩放（如 1920×1080）下对应 15/20/30 物理像素，避免 11/13/15px 等产生 13.75/16.25/18.75 非整数物理像素导致发虚。文本辅助行高 ceil(size*1.35) 仍为整数；同步调整显式行高（弹窗正文 24px、按钮/输入外壳 20px、标签/徽标/状态栏 16px）和普通/主/行动按钮字号 16px。规则标签列宽公式改为 字数×12+7（4字55、5字67、6字79、7字91），编号首行与复选项仍对齐；按钮字体表：Normal/Primary/Cta=16px，Sm/Mid=12px。全仓 font_size/text_size/text() 扫描无小数、无 .5 字号。真实 release 窗口离屏/可见截图 + Windows OCR 核对工作台/规则属性/提取/执行记录/供应商四页标题与正文完整显示，规则预览正常。

- **真实GUI回归发现并修复（按分隔符切取把分隔符当字符集合）**：用户填 `.The`、选从分隔符之后切取时，`tpl::cut_index` 用 `charset.contains(c)` 逐字符判断，命中名字开头 `Twin...` 的 `T`，结果变成 `win.Peaks...`。修复：`template::cut_span` 用 `str::match_indices` 按完整子串匹配（区分大小写、非重叠计数、返回码点起点与码点长度）；cut 四种旧组合、`keep_sep`、多字节分隔符、高级作用范围 select/splice 均按完整分隔符定位/保留。`normalize` 将旧 keep/remove×before/after 折叠成 a=keep、c=before/after 两种等价结果（旧预设/CLI 兼容，旧 c=1 搬进 keep_sep）；`slug` 首尾连接符也改为按完整文字裁剪，避免 `ab` 误删 `apple` 开头。`describe` 重写为「保留「.The」后面的内容」等直白中文。
- **按分隔符切取属性重写（简化易懂）**：移除「切到后怎么办/保留或删除切到的一侧/切取方向」两个抽象下拉；现在属性只有「分隔符」输入 + 「保留哪部分」下拉（只保留分隔符后面的内容 / 只保留分隔符前面的内容）+「作用范围」+ 复选「保留扩展名不变，只处理文件名主干」「保留分隔符本身」。分隔符留空时隐藏下拉并显示「留空时：只保留前一半文字（按字符数对半）」。规则链说明同步为「按分隔符切取（保留「.The」后面的内容）」「…及其前面的内容」；切取标签列宽为 5 字=67px。离屏实测：输入 `.The` 后选「只保留分隔符后面的内容」→ 预览 `.Return.Part.1…`（`.The` 后紧跟的点保留，若要干净 `Return…` 可把分隔符写成 `.The.`），选「只保留分隔符前面的内容」→ `Twin.Peaks.S03E01.mkv`；勾选「保留分隔符本身」后说明变「及其前面的内容」且预览含完整 `.The`；清空分隔符显示留空提示与对半截断说明。
- **全部规则属性文案审查与简化（24种）**：逐项审查所有规则在属性面板的标签、下拉选项、占位提示、复选项与规则链摘要，去掉「锚点/步长/字符集/校验值位置/命名风格/整理要求/作用范围」等生硬术语，改为直接说明填什么或选后会怎样。
  - 通用：作用范围→改哪部分；选项写明含不含定位文字、起止边界；保留扩展名说明改为「扩展名保持不变，只改前面的名字」；切取「结果里保留分隔符」。规则选择器卡片说明支持两行折行不再省略截断，每张卡片说明≤30字。
  - 插入/删除/替换：插入位置用「加到名字开头/末尾」「插到指定文字前/后面」，锚点→定位文字；要删除/插入的文字、查找文字、换成什么均配白话占位。删除/替换/正则/字符删除补齐行为说明（区分大小写、留空删除、\\d+ / \\1 含义）。
  - 切取/大小写/去首尾/合并：切取延续保留前/后；大小写移除与capitalize结果完全相同的sentence重复选项，normalize把旧值折叠为capitalize，旧预设/CLI兼容；trim标签改「去掉首尾字符」并说明只删两端；collapse改「合并重复内容」并说明只合并连续重复。
  - 转写/简繁/URL安全名：无需填写项改为「处理方式：不用填写，自动转换」+白话说明；URL安全名标「单词间连接符」，提示只留英文字母/数字/连接符、中文会被去掉。
  - 编号/序列化：首行改「从几开始 / 每次加几 / 补到几位」，下方「编号范围 / 编号放哪 / 定位文字」；选项为「放在名字最前面/最后面/指定文字前/后面」「全部一起连续编号/每个文件夹单独编号…」；倒序保留明确「从大到小」；摘要改「从1开始、每次加2、数字补到4位、倒序编号（从大到小）」，renumber摘要标明「整个名字换成序号」。
  - 模板/随机/日期：模板标签「名字怎么写」，下方三行提示 {name}/{n}/{n:03}/{ext}/{parent}/{year}/{month}/{day}/{date} 含义；随机改「随机串长度 / 用哪些字符 / 放在哪里」；日期改「日期怎么写 / 放在哪里」，说明日期取自文件最后修改时间，并给 yyyy/mm/dd/hh/nn/ss 含义。
  - 校验值/清理/移动/补零/扩展名/LLM：校验值改「计算方式（MD5最常用等）/取前几位/放在哪里」，提示空或0取完整值、8位示例；文件名清理改「非法字符换成」且说明只取第一个；移动改「从第几位开始 / 取几个字 / 移到第几位」；补零改「补到几位 / 前面补什么」并说明每段连续数字；扩展名改「扩展名怎么改」选项「换成新的/删掉/只改大小写」+新扩展名；按真实类型改扩展名说明读取实际内容纠正错误后缀；LLM改「改名要求 / 输出语言 / 名字风格 / 最多几个字」，提示留空沿用全局要求并可写一句要求。
  - 规则链 `describe` 补齐其余规则为直白中文摘要；`rule_label_width`随最长标签更新（slug/move/extension=6字、llm=5字、template=5字等），标签列对齐规则不变。
  - 历史验证：规则选择器全部卡片说明折成两行不截断；编号、正则属性标签/提示/摘要完整显示。当前测试数量与 release 摘要统一见第 3 节，不在历史条目中维护旧产物哈希。

## 7. 核心不变量与已修复回归

以下是 4.0.0 代码审查基线之后固定下来的正确性边界。改重命名、提取、异步状态或密钥时必须保留对应回归测试。

### 重命名事务与边界

- **绝不覆盖**：`namecat-core::rename` 的 `do_rename` 是 `MoveFileExW(flags=0)`，不使用会替换目标的 `std::fs::rename`。有目录或目标被本批次其它源占用时走“同目录临时名→落位→父目录前缀映射”的中转链；无目录且无链式冲突时按目录深度降序直接改。
- **整批回滚**：`rename::execute` 的中转分支用全批次 `committed_ops` 按时间记录每次成功的真实 `(步骤, from, to)`；任一步失败按逆序重放撤销此前**所有组**（包括先落位的深层子文件），再令受影响步骤 `ok=false`。不能退回“每组一个局部 moved/final 列表”的旧实现，否则后续组失败会把前面已改名的文件留在半成品状态。回滚自身的 I/O 失败会在错误中写明当前停在哪、应回原位，并且该步骤不算成功；界面仍需提示可能需要人工处理。
- **临时名**：`__nk_tmp_` + 完整 UUID simple，并循环检查候选不存在；不再截 UUID 前 8 位。`find_temp_leftovers` 只负责列出崩溃残留，不自动猜原名。
- **日志配对**：`backend::rename::apply_plan` 只为 `step.ok` 的实际落点生成 `(old,new)`，日志是按真实执行而非预测成功计数；重命名 `undo` 深度升序先父后子，目标被修改/原位置被占/缺失的保守限制仍需注意：它不记录内容哈希/mtime 身份，只按路径存在性改名，撤销前应确认该路径仍是本次产物。
- **撤销日志原子性**：`logs::save_log` / `rewrite_log` 用同目录临时文件写完 `sync_all` 后 `MoveFileExW(REPLACE_EXISTING|WRITE_THROUGH)`，失败保留旧日志并清理临时文件。`rewrite_log` 返回错误，`undo` 把写回失败附进 errors，不能静默吞掉。
- **部分撤销保护**：`rewrite_log` 写 `"partial":true`，旧日志以 note 前缀「仍有 」识别；`trim_logs` 跳过 partial/损坏/读不了的日志。普通成功日志每目录保留 `MAX_LOGS=20`、总量 `MAX_LOGS_TOTAL=200`；仍有未还原项的记录可超上限但绝不被轮转删除，成功撤销后 `undo` 删除日志。提取撤销日志与备份则从不自动删除。
- **数值安全**：`plan::assign_numbers` 返回 `Result`，用 i128 中间值检查 i64 溢出；溢出生成无效计划错误而不是 panic/回绕。`template::render_dollar` 的 `$Counter(start,step)` 饱和到 i64 边界；`rules::move_chars` 对极大 count/dest 做饱和/钳制。不要恢复未检查的 `start + i*(step)`。
- **Windows 文件名**：`names::name_problem` 和 `rules::clean_filename` 用 UTF-16 码元计数，255 上限针对 BMP+非 BMP 的代理对总码元；截断禁止拆开代理对，清理截断后再次去尾随空格/点。Python 历史怪癖（如 `{date:yyyy}`、sentence 折叠、cut 旧轴归一）是兼容契约，不应当当新 Bug 改掉。

### 扫描与文件提取

- **严格拖入范围**：`namecat_core::scan` 扫描起点保留 `(path,is_dir)`。root 外被选中的普通文件只评估自身，不把父目录当 `deep=true` 子树；选中的目录仍扫完整子树。`strict_selected=true` 时 `mixed_scope=false`，不得把 root 内全部或兄弟项加入。回归：`strict_selection_outside_root_includes_only_the_selected_file_not_siblings`、`selected_directory_outside_root_still_includes_its_whole_subtree`。
- **提取计划是快照**：`ExtractPlan` 记录 mode/conflict/kind/max_depth/规范化 excludes/clean_empty_dirs；`validate_for_execute` 核对冲突、全部形状选项、canonical root、每项 source/target 在 root 内且无 `..` 越界、终态/覆盖标记/同目标唯一。旧计划重跑由终态与 `plan_looks_executed` 拒绝。UI 改选项必须 `ExtractPage::invalidate_plan`。
- **覆盖与恢复**：仅 Overwrite 策略允许 overwritten；执行前确认；覆盖前 `backup_file` 成功才允许替换旧目标。`replace_with_backup` 移动失败先从备份恢复原目标，成功恢复后删掉多余备份；恢复失败则错误保留备份绝对路径与源位置。撤销时新文件回退失败、备份复制失败后的回退失败都必须如实进入 `UndoResult.errors`，不能谎报“已回滚”；目标被后续修改（非零 mtime 不等）或原位置有文件时跳过并保留 remaining。**这些故障分支目前主要靠代码审查/静态确认，未做磁盘满、权限拒绝、并发占位的系统故障注入自动化。**
- **动态空目录清理**：`clean_empty_dirs=true` 不再删扫描时见到的所有空目录。执行后仅从 `log.entries` 中本次成功搬走文件的 `source` 向上取祖先，与 `plan.empty_dir_candidates`（扫描范围内普通目录快照）求交，按深度降序去重、再 `is_dir_empty` 验证后删除；root、重解析点、非空/被排除目录不动。零可执行项直接返回不写日志、不清理；停止（含检查点失败置 stop）后不再清理。回归：`cleanup_never_deletes_preexisting_empty_dirs_when_nothing_moves`、`cleanup_only_removes_ancestors_vacated_by_successful_moves`、`clean_empty_dirs_deepest_first_and_undo_restores`。
- **崩溃恢复**：执行前 `prepare_log` 预写正式 running 日志并创建 `.pending`；每项成功后 checkpoint 追加一行 flush。撤销时才将 pending 合成 entries；`rollback::ACTIVE_OPS`/`ActiveGuard` 只在当前进程真实执行期间登记 operation_id，历史页据此把活跃显示“执行中”，旧进程遗留 running 显示“异常中断（可恢复）”。正式日志/检查点写失败时停止后续搬移并把已完成项补入日志。
- **路径与回滚原语**：提取 `fs.rs` 统一 `long_path`/`encode_wide` 不跟随重解析点；移动用 `MoveFileExW(flags=MOVEFILE_COPY_ALLOWED)`（支持跨卷、不覆盖）；禁止改回 `std::fs::rename` 自动替换。撤销恢复旧目录按浅→深，文件先确认备份存在；覆盖备份在 `Extract/Rollback_Log/backups`。

### GPUI 状态、异步与虚拟列表

- **工作台任务版本**：`WorkspacePage` 有 `scanning/planning/executing`、`scan_generation/plan_generation/plan_revision`。扫描/哈希和规则链计算在 GPUI background executor；扫描回调 generation 不符丢弃，计划任务同样按 generation 丢弃旧结果。开始新扫描/规则改动/预设切换/选项改动调用 `invalidate_plan` 递增 revision 并清计划；忙碌时 `apply_snapshot()` 返回 None。
- **确认即快照**：`app::PendingApply.snapshot: pages::workspace::ApplySnapshot` 冻结 root、scan items、planned（未勾选 ok 已改 skip）、rules、revision。点击执行/ Ctrl+Enter 只是 `request_workspace_apply`；`confirm_apply` 先校验 revision 与 scanning/planning/executing，任何不一致令确认失效；通过后后台线程只消费快照写盘，不读取之后可变的 UI 状态，成功后自动重扫。`modal_open()` 为真时根快捷键不执行 F5/切页/确认。不能退回只保存 count/skipped 的旧实现。
- **提取后台执行**：真实执行在 `std::thread::spawn`（`catch_unwind`），80ms 轮询进度；`start_real` 接受 running/scanning/dry_running 守卫；运行中 `task_generation` 作废旧异步结果，配置选项变更不打断当前任务。扫描/模拟/历史读取/撤销也在后台；`reload_history` generation 防乱序。提取运行反馈：顶部蓝色横幅、实时待处理/已处理计数、底部进度条、“正在提取… N%”按钮，列表行最终状态在结束时刷新；`live_footer_counts` 单测锁住钳制。
- **历史并发展开**：`HistoryPage::apply_rows` 只保留仍存在展开行的明细并从最新日志重读；渲染快照行/展开集合/明细与只读 `ListState`，点击通过 `Entity<FileCatApp>::update` 改状态。`HistoryPage::reload` 同步入口主要保留给构造/测试，交互走 `FileCatApp::reload_history` 后台任务。
- **虚拟滚动**：三页均用 `gpui::list` + `ListState`，不是 `uniform_list`（提取有 28/30px 混排，历史展开明细高度可变）。工作台固定 34px、历史基础 52px 用 `reset_with_uniform_height` 先给滚动条尺寸提示；提取用结构键（查询+每项 Group/Row 类型序列）变化才 reset，普通进度重绘不能重置位置。`ListState::reset*` 只在行数/结构/影响高度的输入变化时调用；每帧仍准备全部轻量模型，虚拟化只解决元素创建/布局，不等于 O(1) 筛选。
- **工作台放大预览与提取分组不变量**：`preview_focus` 为真时工作台 `render` 不挂载 `head`/`toolbar`/`rules`，只保留 `preview` 与 `summary`（空预览也适用）；`WorkspacePage::toggle_preview_focus` 返回切换后状态。提取表格先 `grouped_visible_items(items, query)` 归组再 `build_extract_entries(groups, collapsed_groups)`；`can_collapse_all`/`can_expand_all` 只看当前可见组；列表结构键 hash(query + 每项 Group/Row 类型) 改变才 reset `ListState`，收起/展开任一非空组都会改变类型序列。

### 密钥、配置与 LLM

- **密钥 API**：`secrets::save_secret -> Result<bool, SecretError>`（空串 `Ok(false)` 不写）、`clear_secret -> Result<(), SecretError>`；Windows `CryptProtectData` 加密失败返回 `DpapiProtect`，不得 fallback Base64。写盘走原子替换，不把密钥放进错误；`load_secret` 读不到/解不开仍返回空串，旧 `BASE64:`/`DPAPI1:` 兼容。非 Windows 测试允许 `BASE64:` fallback，是测试兼容不是 Windows 生产路径。
- **供应商保存**：`provider::save_config -> Result<String, SaveConfigError>`：先处理 secret（Some("") 清、Some(key) 保存、None 沿用），成功后才原子写 `llm_provider.json`；密钥失败时不写新普通配置。UI `LlmPage.secret_saved` 初始/重载/保存后均以 `secrets::has_secret(secret_path)` 实际解密可用为准，不能用内存 cfg.api_key 或环境变量兜底值虚报已保存。保存失败保留输入/dirty 并显示分类错误。回归：`failed_write_is_reported_and_never_returns_success`、`save_config_reports_secret_failure_and_leaves_new_config_unwritten`。
- **Debug 脱敏**：`namecat_core::provider::Config` 与 `llm::Config` 手写 Debug：api_key 非空只显示 `<REDACTED>`，自定义 headers 只显示条数，不输出值（自定义头常含 Authorization）；`as_dict` 本来就不含 api_key。`SecretString` 类型封装尚未做，未来新增日志上下文不得直接打印字段。
- **LLM 请求**：`LlmPage::mark_config_changed` 用于所有影响请求的修改，包含动态 header observers、增删 header、手动添加模型、协议/预设/模型下拉；只清 last_test 而不取消生成新 generation 是旧缺陷。Agent 缓存按 timeout 秒数复用，`req.send(data)` 不再先复制 `to_vec`。阻塞式 ureq 仍放在 GPUI background executor 任务里，并发大时可能占 executor 线程；改用专用 blocking 线程池是待做优化，不是已实现事实。

## 8. 验证资产、覆盖盲区与工程债

- **当前自动化**：`cargo test --workspace --all-targets --locked` 229 项全过（38+139+9+1+12+30）；`cargo fmt --all -- --check` 通过；`cargo clippy --workspace --all-targets --locked` 可运行但非零警告（既有库/测试/二进制风格问题如多余 return、field_reassign_with_default、too_many_arguments、items_after_test_module、manual checked ops、identical blocks 等，不能声称 `-D warnings` 干净）。
- **真实GUI回归（4.2.0 放大预览与提取折叠）**：`ws-expand` 原先只画图标未挂 `on_click`；修复后离线调试实例（Windows 125%）实测：空预览与有 8 项预览下点放大按钮均隐藏页头/工具栏/规则区并占满整页、图标变 `shrink`、状态栏提示；再点 shrink 按钮与 PostMessage 发送 `Esc` 均恢复布局并显示“已还原预览布局”。提取「全部折叠/全部展开」在有数据时原本可用（单组与多组均验证）；本次同时修复按连续条目分组导致同一目标目录出现重复组标题的问题，实测 `逐级上移` 两组折叠后仅剩 root 5 项与 sub2 1 项两个标题、全部展开后截图哈希与初始完全一致（`DA9C01AC…`）；单元测试锁定无命中筛选时两按钮禁用、只操作可见组与组内计数。
- **从 4.0 审查探针转成回归的核心场景**：目录中转后续失败整批回滚且无临时残留；零搬移/无关既有空目录不删、只删搬空祖先且可恢复目录；root 外严格选文件不带兄弟、选目录含子树；计划形状选项改变拒绝；i64 极值编号报错、模板/移动极值不溢出；UTF-16 emoji 超长拒绝/截断不拆代理对；部分撤销日志轮转保留且重写可读；密钥写入失败/配置失败不虚报及 Debug 脱敏；提取运行计数实时/钳制。外部临时探针夹具已清理，不再保留审查报告作为测试清单。
- **仍需运行验证/未自动化**：真实大规模目录性能 profile、GPU/D3D11 帧耗时、内存泄漏；系统多文件拖放、真实 IME、Explorer 外链按钮；真实 GUI 滚轮/拖动滑块交互（虚拟列表结构已截图 smoke，滚动条仍仅指示）；重命名/撤销在共享冲突、只读、磁盘满、回滚失败再失败等系统故障注入；真实多供应商 Responses/Anthropic/LLM 兼容矩阵；cargo-audit/deny、fuzz、Miri。不要把静态确认或 debug smoke 写成已完成这些验证。
- **测试隔离残留**：`namecat-core::secrets` 已改到系统临时目录；`presets` 部分单测仍写仓库下 `_verify_tmp/core_tmp`（通常被忽略）。测试后检查并清理 `_verify_tmp`/临时 profile；不要碰真实 `%APPDATA%\FileCat`、用户文件或密钥。隔离 CLI 可用 `NAMECAT_LOG_DIR=<临时目录>`、`FILECAT_GPUI_START_ROOT=<夹具>`、`FILECAT_GPUI_START_PAGE=workspace|extract|history|llm`。`tools/gpui_background.ps1` 可隐藏移屏、`PrintWindow` 截图和 PostMessage 点击隔离实例做真实 UI 回归；仅测试工具，不打包，用完停自启进程并删临时截图/夹具。
- **架构判断**：`namecat-core`/`namecat-extract-core` 不依赖 GPUI，核心逻辑可单测，提取日志/备份独立是优点。主要维护债：`WorkspacePage` 文件约 4.6k 行且多 `pub` 状态字段直接互写；工作台 `PlannedItem.status/note` 仍是字符串而非枚举，纯状态转换尚未独立 reducer；部分边界仍返回 String/bool/空串而非类型化错误；三套日志持久化策略不完全统一。做功能改动优先加纯函数/状态转换测试，不要把更多 I/O 或规则计算塞回 render/click 主线程。
