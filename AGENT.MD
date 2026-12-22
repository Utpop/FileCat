# AGENT.MD — FileCat 维护指南

> 分支 `R_GPUI` 是 GitHub 默认分支；当前版本 **4.1.0**。本文件只记录维护所需的当前事实。

## 1. 项目与工具链

- Windows 10/11 x64 文件重命名、提取、执行记录与 LLM 配置桌面工具，纯 **Rust + 官方 GPUI 0.3** 原生实现。
- 唯一可执行入口：`crates/filecat-gpui`，binary 名 `FileCat`。原生 GUI 子系统，无控制台窗口，不依赖外部前端资源。
- 根 `rust-toolchain.toml` 固定 nightly（GPUI 0.3 宏需要）；产物是普通原生 exe。
- 版本只在根 `Cargo.toml` 的 `[workspace.package].version` 维护；`namecat_core::APP_VER`、窗口标题、版本资源同源。
- 工作区成员：`filecat-gpui`、`namecat-core`、`namecat-extract-core`。不要重新引入 Python/PySide6/PyO3 运行期资产。

## 2. 仓库地图

```text
crates/filecat-gpui/
  src/main.rs          入口、嵌入资源、快捷键、window subsystem、后台回归环境标志
  src/app.rs           四页切换、状态栏、气泡、确认层、全局下拉状态与选择处理
  src/dropdown.rs      通用下拉菜单状态：thread_local 边界探测 + 选项/选中值
  src/scrollbar.rs     可见滚动条：track_scroll + canvas + paint_quad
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

产品文档只有根 `README.md` 与 `crates/filecat-gpui/README.md`；历史设计/测试文档和截图已清理。

## 3. 构建、测试、发布

```powershell
cargo +nightly fmt --all                    # nightly rustfmt 已安装
cargo +nightly clippy --workspace --all-targets --locked   # nightly clippy 已安装；已有风格警告待逐项清理
cargo +nightly test --workspace            # 227 个测试：app 36、core 139+9+1、extract 12+30，无 warning
cargo +nightly build -p filecat-gpui
cargo +nightly build --release -p filecat-gpui
powershell -File tools/build_gpui_release.ps1 [-SkipTests]
```

- 4.1.0 重新发布产物（三页 GPUI 虚拟滚动 + 提取中即时反馈）：`target/release/FileCat.exe` 20,589,568B，SHA-256 `32A244D95EACEC922A2A0137A8FAFDFF917462821AE482770961265C8A2C32F9`，FileVersion 4.1.0.0。
- 4.1.0 重新发布 zip：`dist/gpui/FileCat-4.1.0-gpui-win64.zip`，8,282,172B，SHA-256 `DAF9BD2F1F4FE5CFE81E0D9372C3BD4531F25016A175814C919CE214B6F08FA3`，只含 exe 与 README.md。
- GitHub Release `v4.1.0` 上传 zip 与独立 exe；标签指向 4.1.0 代码提交。发布后以 GitHub Release 页面 digest 与资产大小为准。
- 只提交源码/文档；`target/`、`dist/`、临时截图不入库。中文提交，推送 `origin R_GPUI`，不强制推送、不改写历史。

## 4. 当前功能与关键设计

### 重命名工作台

- 扫描目录/拖入路径、类型/递归/隐藏项、排序；**高级筛选**字段：文件名包含/不含、只扫描/排除扩展名、最大深度1–64、按内容校验格式。扩展名支持中/英文逗号、分号、空格，规范为小写带点。
- 高级筛选「保存要求」**只保存条件/徽标/状态，不扫描**；之后「开始扫描」或 F5 才应用。取消丢弃草稿、清空仅清草稿；非法深度中文报错。
- 24 规则与核心注册表一致；点「添加规则」打开按 6 组排列的24种选择器；属性标题右侧灰色元信息 `第N条/共M条·更改类型↓` 点击仍打开替换选择器，清除原类型会重置该条参数。
- **所有下拉为真弹出菜单**：`dropdown.rs` 用于 ws-only/ws-sort、ex-mode/ex-depth/ex-conflict、llm-protocol/llm-preset/llm-model；`workspace.rs` 的 OpenRuleChoice 用于规则属性中文选项。透明 canvas 探针记录控件边界，thread_local 存坐标，deferred(anchored) 在控件下方绘制；当前项浅蓝+check，点选直接写值并关闭，点外部取消；无选项的模型控件不弹空菜单。`cycle_rule_choice` 仅测试辅助，不接 UI。
- **规则属性排版**：`prop_row` 标签11px/T2固定列右对齐、控件左对齐铺满；控件/标签间距 `RULE_PROP_GAP=14`（高级筛选固定90px列、gap8）。`rule_label_width(kind)=最长标签字数×11+7`：4字51、5字62、6字73、7字84，使标签左留白一致。规则属性文本/数字输入用 width0+flexible_framed，下拉用 select_box(width0) flex1；菜单宽度取实际控件宽；属性行距10。
- 编号/序列化首行：起始值/步长/补零宽度紧凑56px输入；**起始值放同一 `rule_label_width(kind)` 标签列右对齐并留gap14**，与下方编号范围标签右缘及控件左缘对齐；其余紧凑字段内联；倒序与 flags 复选框起点 `label_width+14` 与控件列对齐，flag之间24px；只有非text高级范围才显示第几次出现。
- 属性卡高252px、右侧 `pr10` 为滚动条留独立槽；常规5行内容184px完整显示，不出现几像素假滚动条；真正超出才滚动。
- 规则链白色背景；未启用规则容器中性灰 `#ECEEF2`（hover `#E4E7EC`）、淡字+空复选框+「未启用」徽标，选中也不误呈蓝色；启用未选中 `#F7F7F7`，启用选中浅蓝 `BRAND_SOFT`；规则行右内边距16px，操作按钮组保持在右侧。
- 预览/校验状态：ok/same/conflict/invalid/skipped；勾选排除真实执行；确认落盘、写撤销日志、原生撤销。
- 预设：内置/自定义加载、保存、编辑、内置另存、删除/隐藏恢复、导入/导出、目录；另有工作台/提取 CSV 导出。

### 文件提取 / 执行记录

- 分组折叠/全部展开折叠、筛选、模拟/后台真实执行、进度/耗时/速率、StopFlag 停止；覆盖危险确认、旧目标备份、撤销恢复；CSV。真实提取启动即显示醒目的“正在提取”横幅、实时已处理/待处理计数、进度条和“正在提取… N%”按钮文案；列表行最终状态在后台任务结束时刷新。
- 重命名与提取日志归并、目录筛选、行展开明细、逐条撤销；区分已撤销/损坏/缺失。

### LLM / 密钥

- 协议 OpenAI Chat Completions / Responses / Anthropic Messages；预设/模型下拉、手动添加模型、自定义请求头、整理要求逐行编辑/保存/重载/恢复默认；`dirty` 与 `instruction_dirty` 独立。
- API Key 内存 + Windows DPAPI `llm_credential.dat`（`DPAPI1:`）；配置/预设/日志不含密钥，掩码不回显。
- 测试连接、拉取模型、工作台批量精简支持协作取消；`UreqTransport` 纯 Rust HTTPS；已发出的单个阻塞请求不能中断，但取消后不重试、不续批、不回写迟到结果。
- 已验：本机兼容 mock（成功/失败/取消/Bearer DPAPI）、真实 DeepSeek Chat 测连与一次低token单文件精简；其它真实供应商/Responses/Anthropic 外部端点未实测。

### 全局与视觉

- Ctrl+1…4 切页、工作台 F5、Ctrl+Enter 执行确认；历史预设/确认/帮助等用模态层。
- `workspace.render` 拆为独立 `page` flex列与绝对 overlay 层；高级筛选/下拉/选择器在叠层绘制，不参与页面高度。曾发现并修复高级筛选使预览增高15px：修后同窗口开关逐像素列差为0。
- `scrollbar::vertical` 显示真实轨道/滑块（仅 max_offset>0），接全部10个纵向滚动区；当前是可见指示，不含拖动滑块交互。
- 所有枚举控件/按钮等中文文案；未启用状态见上。

## 5. 已知边界

1. 整理要求/自定义请求头为逐行 TextInput，不是连续自动折行文本域。
2. 工作台预览、提取计划、执行记录三个长列表已接入 GPUI `list` 变高虚拟滚动（`ListState`，只实例化可视窗口附近的行）；工作台/提取/历史分别保留原 34px、30/28px、52px 基准高度并共用 `scrollbar::vertical_virtual`。滚动条仍仅指示位置，不可拖动；筛选/折叠模型准备仍为 O(n)，数万行场景需后续 profile 判断是否缓存搜索索引。
3. 真实 IME 组字、系统多文件拖放、Explorer 外链按钮未完整人工验收。
4. 单个在途 ureq 请求不可真实中断；外部 LLM 只实测 DeepSeek Chat 的测连与单次精简。

## 6. 工程约定与隔离

- 回复用简体中文；如实区分已实测/未实测。
- 用独立临时 `NAMECAT_LOG_DIR`、临时夹具/配置，不碰真实 `%APPDATA%\FileCat`、用户文件、预设/日志。
- 真实密钥只在用户明确授权下少量调用；不写入跟踪文件/日志/预设/截图，测试后清临时密文与夹具。
- 测试进程/临时目录必须清理；不要强杀用户正在运行的 FileCat；交付到未占用路径并说明，待其关闭后可覆盖常用路径。

- **真实GUI回归发现并修复（提取设置陈旧计划）**：预览后把同名处理从自动改名改成覆盖（危险），旧实现只更新下拉索引，未清空已生成计划；危险确认写明会覆盖并备份，但执行仍用旧计划的目标名，实际落到 
1 (2).txt、p1 (2).jpg，根目录旧文件未替换。修复：ExtractPage::invalidate_plan 清空 plan/options/items/统计/进度并提示「选项已改动，请重新扫描预览」；搬运方式/深度/冲突策略变更、类型切换、清理空文件夹切换、排除目录/扩展名编辑均走该失效逻辑；运行中不打断。真实可见GUI复测新release：选覆盖后立即显示已扫描0/清单空/开始提取禁用；重扫显示冲突项可执行、说明危险将覆盖；确认后实际替换根目录 n1.txt=SOURCE-N1、p1.jpg=JPEGDATA，备份旧11B/12B目标；撤销恢复旧目标与原 docs/photos 文件。35应用测试通过，新exe CB5E…015F、zip 6DAE…A33E。

- **字体显示优化（整数倍率字号）**：全应用字号统一到 12 / 16 / 24px 整数阶梯（原 10/11/13/14/15/22px 等），在 Windows 125% 缩放（如 1920×1080）下对应 15/20/30 物理像素，避免 11/13/15px 等产生 13.75/16.25/18.75 非整数物理像素导致发虚。文本辅助行高 ceil(size*1.35) 仍为整数；同步调整显式行高（弹窗正文 24px、按钮/输入外壳 20px、标签/徽标/状态栏 16px）和普通/主/行动按钮字号 16px。规则标签列宽公式改为 字数×12+7（4字55、5字67、6字79、7字91），编号首行与复选项仍对齐；按钮字体表：Normal/Primary/Cta=16px，Sm/Mid=12px。全仓 font_size/text_size/text() 扫描无小数、无 .5 字号。真实 release 窗口离屏/可见截图 + Windows OCR 核对工作台/规则属性/提取/执行记录/供应商四页标题与正文完整显示，规则预览正常。

- **真实GUI回归发现并修复（按分隔符切取把分隔符当字符集合）**：用户填 `.The`、选从分隔符之后切取时，`tpl::cut_index` 用 `charset.contains(c)` 逐字符判断，命中名字开头 `Twin...` 的 `T`，结果变成 `win.Peaks...`。修复：`template::cut_span` 用 `str::match_indices` 按完整子串匹配（区分大小写、非重叠计数、返回码点起点与码点长度）；cut 四种旧组合、`keep_sep`、多字节分隔符、高级作用范围 select/splice 均按完整分隔符定位/保留。`normalize` 将旧 keep/remove×before/after 折叠成 a=keep、c=before/after 两种等价结果（旧预设/CLI 兼容，旧 c=1 搬进 keep_sep）；`slug` 首尾连接符也改为按完整文字裁剪，避免 `ab` 误删 `apple` 开头。`describe` 重写为「保留「.The」后面的内容」等直白中文。
- **按分隔符切取属性重写（简化易懂）**：移除「切到后怎么办/保留或删除切到的一侧/切取方向」两个抽象下拉；现在属性只有「分隔符」输入 + 「保留哪部分」下拉（只保留分隔符后面的内容 / 只保留分隔符前面的内容）+「作用范围」+ 复选「保留扩展名不变，只处理文件名主干」「保留分隔符本身」。分隔符留空时隐藏下拉并显示「留空时：只保留前一半文字（按字符数对半）」。规则链说明同步为「按分隔符切取（保留「.The」后面的内容）」「…及其前面的内容」；切取标签列宽改为 5 字=67px。真实 release 隐藏离屏实例（独立 NAMECAT_LOG_DIR）实测：输入 `.The` 后选「只保留分隔符后面的内容」→ 预览 `.Return.Part.1…`（`.The` 后紧跟的点保留，若要干净 `Return…` 可把分隔符写成 `.The.`），选「只保留分隔符前面的内容」→ `Twin.Peaks.S03E01.mkv`；勾选「保留分隔符本身」后说明变「及其前面的内容」且预览含完整 `.The`；清空分隔符显示留空提示与对半截断说明。`cargo +nightly test --workspace` 全通过（app 35、core 123、总 207），无 warning；最新 exe 20,156,416B SHA256 `32123B09…13867`，zip 8,441,704B SHA256 `86E38416…9509C`。
- **全部规则属性文案审查与简化（24种）**：逐项审查所有规则在属性面板的标签、下拉选项、占位提示、复选项与规则链摘要，去掉「锚点/步长/字符集/校验值位置/命名风格/整理要求/作用范围」等生硬术语，改为直接说明填什么或选后会怎样。
  - 通用：作用范围→改哪部分；选项写明含不含定位文字、起止边界；保留扩展名说明改为「扩展名保持不变，只改前面的名字」；切取「结果里保留分隔符」。规则选择器卡片说明支持两行折行不再省略截断，每张卡片说明≤30字。
  - 插入/删除/替换：插入位置用「加到名字开头/末尾」「插到指定文字前/后面」，锚点→定位文字；要删除/插入的文字、查找文字、换成什么均配白话占位。删除/替换/正则/字符删除补齐行为说明（区分大小写、留空删除、\\d+ / \\1 含义）。
  - 切取/大小写/去首尾/合并：切取延续保留前/后；大小写移除与capitalize结果完全相同的sentence重复选项，normalize把旧值折叠为capitalize，旧预设/CLI兼容；trim标签改「去掉首尾字符」并说明只删两端；collapse改「合并重复内容」并说明只合并连续重复。
  - 转写/简繁/URL安全名：无需填写项改为「处理方式：不用填写，自动转换」+白话说明；URL安全名标「单词间连接符」，提示只留英文字母/数字/连接符、中文会被去掉。
  - 编号/序列化：首行改「从几开始 / 每次加几 / 补到几位」，下方「编号范围 / 编号放哪 / 定位文字」；选项为「放在名字最前面/最后面/指定文字前/后面」「全部一起连续编号/每个文件夹单独编号…」；倒序保留明确「从大到小」；摘要改「从1开始、每次加2、数字补到4位、倒序编号（从大到小）」，renumber摘要标明「整个名字换成序号」。
  - 模板/随机/日期：模板标签「名字怎么写」，下方三行提示 {name}/{n}/{n:03}/{ext}/{parent}/{year}/{month}/{day}/{date} 含义；随机改「随机串长度 / 用哪些字符 / 放在哪里」；日期改「日期怎么写 / 放在哪里」，说明日期取自文件最后修改时间，并给 yyyy/mm/dd/hh/nn/ss 含义。
  - 校验值/清理/移动/补零/扩展名/LLM：校验值改「计算方式（MD5最常用等）/取前几位/放在哪里」，提示空或0取完整值、8位示例；文件名清理改「非法字符换成」且说明只取第一个；移动改「从第几位开始 / 取几个字 / 移到第几位」；补零改「补到几位 / 前面补什么」并说明每段连续数字；扩展名改「扩展名怎么改」选项「换成新的/删掉/只改大小写」+新扩展名；按真实类型改扩展名说明读取实际内容纠正错误后缀；LLM改「改名要求 / 输出语言 / 名字风格 / 最多几个字」，提示留空沿用全局要求并可写一句要求。
  - 规则链 `describe` 补齐其余规则为直白中文摘要；`rule_label_width`随最长标签更新（slug/move/extension=6字、llm=5字、template=5字等），标签列对齐规则不变。
  - 验证：`cargo +nightly test --workspace` 全通过（35 应用 + 125 core 单元 + 12 extract 单元 + 37 集成/文档项 = 209 项，全部通过，无 warning）。最终release隐藏隔离实例实际OCR抽查：规则选择器全部卡片说明折成两行不截断；编号、正则属性标签/提示/摘要完整显示。临时夹具/截图/OCR辅助脚本已删，测试实例已停止。
  - 最新 exe 20,156,416B SHA256 `2D8E6A9CB1DF10BC332890155CD6724FDA46C5B2CA237D97484E7154A291DFEA`，zip 8,441,704B SHA256 `801ECF5004CB708D786884C7D7E62F8C78BB1AAF0432E37CF11DFE0952BB0EC0`。
