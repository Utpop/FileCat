# FileCat 4.0.0（Rust + GPUI）代码审查报告

> **归档说明**：这是对 `0de02ed`（4.0.0 基线）的审查快照。4.1.0 已修复其中大部分 P1/P2/P3：整批回滚、动态空目录清理、严格文件选择范围、后台 UI 任务、计划快照、密钥错误/DPAPI fail-open、日志可靠性、数值与 UTF-16 边界、传输复用等。后续补丁已为工作台、提取记录与执行记录接入 GPUI `ListState` 虚拟滚动；本报告保留为基线发现记录。

> 审查对象：`C:\Users\LocalAcc\Documents\FileCat`，提交 `0de02ed`（审查并重写全部24种规则的属性文案与提示）。  
> 审查日期：2026-12-21。  
> 审查约束：只读审查，未修改任何项目源代码，未提交、推送或重构。下面的修复代码均为报告内建议，不是已落盘修改。  
> 审查方式：全仓结构盘点 → 核心文件系统/规则/异步调用链阅读 → 隔离环境下运行测试、Clippy/rustfmt → 在仓库外建立临时探针 crate 验证 6 个可疑行为。未使用子代理。

---

## 1. 总体评价与最终结论

FileCat 的总体架构是合理的：**`namecat-core`（重命名与规则）、`namecat-extract-core`（提取引擎）、`filecat-gpui`（界面）三 crate 分层清楚，两个核心库不依赖 GPUI 或 Python 运行期**。提取引擎采用备份、逐条检查点、撤销前二次校验；重命名拒绝覆盖已有目标；规则、模板、路径语义和二进制格式识别有大量针对性测试与注释。Rust 工程中没有发现明显的内存安全漏洞、`unsafe impl Send/Sync`、跨 `.await` 持锁或典型死锁。

但本项目**目前不适合把“已有 209 个测试全通过”当成发布质量结论**。本次确认了 5 项 P1 问题：批量重命名的“整批回滚”承诺在目录中转路径上实际只回滚当前目录组；提取默认会删除扫描时本来就已经存在、且与搬移无关的空目录；一次拖入多个路径且含另一盘的普通文件时，扫描范围会扩大到该文件的兄弟文件；重命名/扫描/撤销等重 I/O 在主 UI 线程同步执行；执行确认框没有绑定被确认的计划快照，后台 LLM 回调或 F5 可使确认后执行另一份计划。

**结论：项目适合继续迭代，基础架构和大部分数据保护意识值得保留；但在继续扩展功能前，应优先解决 P1-01 至 P1-05，并把已确认失败的 6 个探针场景回归为自动化测试。** 本次未确认 P0 级（例如已经实证的静默覆盖导致原数据不可恢复、任意内存破坏或不可启动）问题。

| 级别 | 数量 | 含义 |
|---|---:|---|
| P0 | 0 | 未发现可证实的严重数据不可恢复损坏、无法运行或严重安全漏洞 |
| P1 | 5 | 已确认的核心语义错误、意外文件系统副作用、确认竞态或明显 UI 阻塞 |
| P2 | 11 | 可靠性、错误处理、边界输入、异步状态和性能风险 |
| P3 | 5 | 轻微状态不一致、资源效率、可维护性和工程卫生 |

---

## 2. 审查范围、执行结果与证据等级

### 2.1 已检查范围

- **`namecat-core`**：`rename.rs`、`logs.rs`、`pathops.rs`、`plan.rs`、`validate.rs`、`rules.rs`（规则分派、模板/正则/编号/扩展名/FS 规则）、`template.rs`、`context.rs`、`names.rs`、`text.rs`、`timefmt.rs`、`scan.rs`、`filetype.rs`（识别与 OLE/ZIP 分支）、`provider.rs`、`llm.rs`、`secrets.rs`、`http.rs`、`presets.rs`、`ops.rs`、`ctx.rs` 及主要测试。
- **`namecat-extract-core`**：`scan.rs`、`plan.rs`、`execute.rs`、`rollback.rs`、`fs.rs`、`model.rs`，以及引擎集成测试覆盖范围。
- **`filecat-gpui`**：`main.rs`、`app.rs`、`input.rs`、`backend/{rename,history,llm_client,llm_transport,prefs,mod}.rs`，`pages/{workspace,extract,history,llm}.rs` 的核心事件流与调用链，`build.rs`、发布脚本 `tools/build_gpui_release.ps1`，以及嵌入资源；大型 UI 文件中的样式/布局细节采用定向检查，不是每一个渲染闭包逐行审计。
- **工程配置**：根 `Cargo.toml`、三个成员 `Cargo.toml`、`rust-toolchain.toml`、`Cargo.lock`（依赖树检查）。

### 2.2 未完成或不能给出结论的部分

- **未启动真实 GUI 做交互/截图/DPI 验收**，因此多显示器、125%/150% 缩放的实际像素效果、真实 IME 组字、系统文件拖放体验仍属于“需要运行验证”，本报告不把上游说明中的截图/OCR 结果当作本次独立复现。
- 未做 Release 性能剖析、GPU/D3D11 抓帧、长时间内存泄漏监测、断网/磁盘满故障注入、真实供应商联网测试、供应链漏洞审计。
- 未逐项对拍 `zhconv_data.rs` 的 189 行转换表、ZIP/OLE 解析器的全部格式分支、全部 24 种规则文案的视觉布局。
- 未修改或安装工具链组件。nightly 缺少 `clippy`、`rustfmt`，因此未得到 GPUI 本体的 Clippy 结果。

### 2.3 实际执行的命令与结果

| 命令 | 结果 |
|---|---|
| `cargo test --workspace --all-targets --no-fail-fast --locked`（nightly 1.103.0） | **通过，209 个测试全部成功**：filecat-gpui 35、namecat-core 单元 125、filetype 集成 9、path 集成 1、extract 单元 12、extract 集成 27；0 failed / 0 ignored |
| `cargo +stable fmt --all -- --check`（rustfmt 1.10.0-stable） | 退出码 1，报告 **231 个 `Diff in` 位置**；仅检查，没有格式化源码 |
| `cargo +stable clippy -p namecat-core -p namecat-extract-core --all-targets --locked --message-format=short` | 退出码 0；`namecat-core` 库 24 条、`namecat-extract-core` 库 6 条警告，测试目标有重复及额外少量警告；多为风格/API 建议，不直接等同于 Bug |
| `cargo clippy --version` / `cargo fmt --version`（nightly） | 组件未安装；未运行 nightly Clippy/rustfmt |
| `cargo tree --workspace --duplicates --locked` | 有 `getrandom`、`hashbrown`、`miniz_oxide`、`serde_core` 等传递依赖多版本，主要来自 GPUI/ureq/rustls/image；未发现由此直接导致的冲突，不能据此断言存在漏洞 |
| 仓库外临时 crate，offline debug 运行 | 编译当前三个核心库路径依赖，运行 6 组探针；**全部复现预期问题**，结果见附录 A；临时 crate 与夹具已清理 |

### 2.4 证据等级说明

- **已确认（运行时探针）**：P1-01、P1-02、P1-03（core `scan` 层）、P2-03、P2-05、P2-06。
- **已确认（完整静态调用链）**：P1-04、P1-05、P2-01、P2-02、P2-04、P2-07、P2-08、P2-09、P2-10、P2-11 及 P3。静态确认表示控制流与状态变化可唯一推导；涉及故障注入、UI 卡顿时长或真实网络表现的部分会明确标注“未运行量化”。

---

## 3. 问题清单

### 3.1 P1 — 高优先级

| ID | 文件与行号 | 具体问题 | 证据 |
|---|---|---|---|
| **P1-01** | `crates/namecat-core/src/rename.rs:227-333`（尤其 `267-329`）；调用 `crates/filecat-gpui/src/backend/rename.rs:657-668`；承诺文案 `crates/filecat-gpui/src/app.rs:1061` | 目录中转分支失败时只回滚**当前目录组**，先前已落位的更深层组不回滚；与“任一步失败整批回滚”不符 | 探针：子文件已改名且 `ok=true`，后续目录 `WinError 183` 失败，另一个目录显示“已回滚” |
| **P1-02** | `crates/namecat-extract-core/src/scan.rs:134-136`、`src/plan.rs:248`、`src/execute.rs:195-205,305-329`；UI 默认 `crates/filecat-gpui/src/pages/extract.rs:105` | `clean_empty_dirs` 删除的是**扫描时遍历到的所有空目录**，不是本次搬移产生的空目录；即使成功搬移数为 0 也会删 | 探针：根目录已有文件全部 Skip、搬移成功 0，但既有空目录 `preexisting_empty` 被删，`cleaned_dirs=1` |
| **P1-03** | `crates/namecat-core/src/scan.rs:801-817,978-1040`；触发入口 `crates/filecat-gpui/src/pages/workspace.rs:4512-4553` | 严格选中模式下，root 外被选中的是**文件**时，扫描起点却取其父目录并标为 `deep=true`，选中过滤被跳过，整个父目录的兄弟文件/子树被纳入 | 探针：`strict_selected=true`, 选中 root 外 `picked.txt`，实际扫描结果为 `["picked.txt","sibling.txt"]` |
| **P1-04** | `workspace.rs:2341-2362,2449-2480,2621-2676`；`app.rs:323-470`（回调 `465`）、`542-599`；`pages/extract.rs:203-228,448-449`；`backend/rename.rs:657` 调用核心 `rename.rs:92-109` | 扫描、规则链全量计算/哈希、真实重命名、提取扫描/模拟/撤销、历史日志重载均在 GPUI 主线程同步执行；后台 LLM 完成后又把重算搬回 UI 线程 | 已确认阻塞调用路径；未做真实毫秒级 profile，大目录/大文件哈希时长需实测 |
| **P1-05** | `app.rs:133-143,575-599,1394-1433`；`workspace.rs:2317-2323,2454-2474`；`app.rs:439-467` | 执行确认只存 `count/skipped`，不保存计划快照/版本；确认层打开时 F5 仍在后台重扫重算，后台 LLM 回调也能重算，随后确认执行的是**新的当前计划** | 静态状态路径确认；未用真实 GUI 自动化复现，但不存在失效确认的取消或版本校验 |

### 3.2 P2 — 中优先级

| ID | 文件与行号 | 具体问题 | 证据/性质 |
|---|---|---|---|
| **P2-01** | `crates/namecat-core/src/logs.rs:148,171-229,322-343,404-410` | `save_log` 每次立即 `trim_logs`，只按目录指纹与时间保留最新 20 份，不检查日志是否 `Partial`/仍有待重试 pairs；部分撤销日志会被后续重命名操作淘汰，剩余文件失去自动恢复入口 | 静态确认 |
| **P2-02** | `crates/namecat-core/src/logs.rs:117-149,322-343` | 重命名撤销日志不是原子写入：`save_log` 直接 `std::fs::write` 截断目标，`rewrite_log` 临时文件替换失败被吞；崩溃/磁盘满可能丢失或损坏唯一恢复记录 | 静态确认；与提取引擎的临时文件+替换形成反差 |
| **P2-03** | `crates/namecat-core/src/provider.rs:369-395`；`crates/namecat-core/src/secrets.rs:28-44`；`pages/llm.rs:730-746` | `save_secret` 的失败布尔值被忽略；配置写成功后 `save_config` 总返回路径，UI 还以 `cfg.api_key` 非空设置 `secret_saved=true`，用户被告知已保存但密钥实际未落盘 | 运行时探针：返回非空路径、配置存在、`load_secret` 为空 |
| **P2-04** | `crates/namecat-core/src/secrets.rs:1-10,34-37,151-157` | Windows DPAPI 加密失败时静默降级写 `BASE64:`（可逆明文），调用仍返回成功；与 README“DPAPI 加密文件”承诺不一致，是失败开放（fail-open） | 静态确认；DPAPI 失败属异常条件，用注入模拟验证 |
| **P2-05** | `plan.rs:151-160`；`template.rs:472-484`；`rules.rs:1166-1182` | 编号、`$Counter`、移动字符等对用户可控 `i64` 使用未检查乘法/加法/减一；Debug/测试溢出 panic，Release 静默回绕产生负数或错误名称 | 探针：`start=i64::MAX, step=1` 的第二项在 `plan.rs:158` “attempt to add with overflow” panic |
| **P2-06** | `names.rs:68-71`；`rules.rs:304,1162` | 文件名长度按 Unicode 标量数（`.chars().count()`）限制 255；Windows 组件上限是 UTF-16 码元。非 BMP 字符/emoji 被少算，合法预览会在落盘失败；清理/截断也按标量数而非 UTF-16 | 探针：128 个 😀 =256 UTF-16 码元，`name_problem` 返回空（合法），`fs::write` 失败 `os_error=123` |
| **P2-07** | `rename.rs:163-165` | 临时名只取 UUID 前 8 个十六进制字符（32 位）；同目录批量很大时存在生日碰撞概率（约 0.1%@3000、1.2%@10000），碰撞会触发失败，并放大 P1-01 | 数学概率静态确认；未大规模实测碰撞 |
| **P2-08** | `namecat-extract-core/src/plan.rs:39-85`；`execute.rs:99-126` | 执行前校验只核对 root/conflict/路径/覆盖标记，不核对 `plan.mode == opts.mode`，也不核对深度、类型、排除项。当前 UI 多数路径会主动失效计划，但公开引擎入口仍可拿旧布局计划执行 | 静态确认；属纵深防御缺口，未发现正常 UI 路径可绕过全部失效逻辑 |
| **P2-09** | `namecat-extract-core/src/rollback.rs:299-316`；`execute.rs:401-429` | 覆盖撤销在备份复制/恢复失败后的二次搬运忽略返回值，却提示“已回滚，可重试”；若二次搬运也失败，磁盘状态与提示不一致，重入可能因目标缺失而永久跳过。覆盖执行失败后留下的备份副本亦无日志引用 | 静态确认，需故障注入（权限/磁盘满/并发占位）；影响恢复可靠性，不是普通成功路径的数据覆盖 |
| **P2-10** | `app.rs:272-305,1249-1289`；`pages/llm.rs:44-75,953-962,1144-1166`；`pages/workspace.rs:232-283` | 测连/拉模型只通过 `generation` 丢弃过期结果，但编辑/增删请求头、切换协议/预设/模型不会递增 generation 或设置取消标记；旧配置结果可回写到新配置状态，显示“已连接/已获取” | 静态确认；UI 状态错误风险，不直接导致错误文件操作 |
| **P2-11** | `pages/workspace.rs:2041-2167`；`pages/extract.rs:683-702,720-821`；`pages/history.rs:672-676`；`backend/llm_transport.rs:47-66` | 列表没有虚拟化：每次重绘创建全部行元素并大量克隆 String/格式化路径；提取筛选每键对所有条目拼接小写字符串。传输层每请求新建 `ureq::Agent` 并 `data.to_vec()`，批量 LLM 无法复用连接 | 静态性能问题；规模敏感，未做吞吐/内存 profile |

### 3.3 P3 — 低优先级

| ID | 文件与行号 | 具体问题 |
|---|---|---|
| **P3-01** | `namecat-extract-core/rollback.rs:142-149`；`filecat-gpui/backend/history.rs:181-202` | 崩溃遗留 `result=="running"` 的提取日志被历史页永久显示为“执行中”；列表虽读回 pending 条目，却没有“异常中断/可恢复”状态，也无法仅凭时间判断是不是当前仍在执行的任务 |
| **P3-02** | `backend/prefs.rs:48-61`；`pages/workspace.rs:1354-1391,1401-1415` | `save_last_root` 只在目录对话框和拖放时调用；用户手动输入/粘贴路径、点击扫描或 F5 不持久化，下一次启动仍回到旧目录；偏好文件写入也非原子 |
| **P3-03** | `backend/llm_transport.rs:47-66`；`pages/llm.rs:938-952,1129-1142`；`app.rs:380-438` | `ureq` 阻塞网络调用被放进 GPUI 异步后台任务；目前有超时和协作取消，UI 不直接卡死，但大批量/并发任务会占用 executor 工作线程。每个请求新建 Agent 增加 TLS/连接开销 |
| **P3-04** | `rust-toolchain.toml:2-4`；各 `Cargo.toml`；本次工具结果 | `channel="nightly"` 未固定日期，构建可随 nightly 漂移；nightly 无 fmt/clippy 组件；stable rustfmt 检查有 231 处差异，Clippy 对两个核心库报告多条警告，工作区未设 `[lints]`。属于工程卫生，不是运行时缺陷 |
| **P3-05** | `namecat-core/provider.rs:142-159`；`namecat-core/llm.rs:201-233` | 两类带 `api_key: String` 的 Config 均 `derive(Debug)`，当前 `as_dict`/保存正确排除密钥，但一旦未来有人对 Config 使用 `{:?}` 日志或错误上下文，明文密钥会泄漏；应自定义 Debug 脱敏或封装 SecretString |

---

## 4. 重点逻辑错误分析

### 4.1 P1-01：声称“整批回滚”，实际只回滚最后一组

**相关代码**

- `rename::execute` 在 `rename.rs:179-188` 选择方案：只要有目录条目，`needs_chain=true`，整个批次进入临时名中转分支。
- `order` 按所在目录深度降序分组（`231-265`），深层文件组先落位，再处理较浅的目录组。
- `moved` 与 `final_steps` 都在 `for (_key, group) in groups` **循环内部创建**（`267-290`），失败处理 `298-316` 只遍历这两个局部集合；此前迭代已经执行完并把 `steps[idx].ok=true`（`321-329`），没有任何跨组的回滚清单。
- `rollback_temps`（`345-360`）也只接收当前组的 `moved`。

**触发与执行过程（探针已复现）**

初始夹具（相当于预览后、执行前外部在本批目标处新建了 `taken`）：

```text
root\
  a_sub\
    child.txt          → 改名为 renamed.txt
  b_block\             → 期望改名为 taken（但 taken 已存在，模拟竞态出现）
  taken\existing.txt
```

`a_sub → z_new` 为目录，所以走中转。实际步骤：

1. 最深目录组 `root\a_sub`：`child.txt` 临时改名，再落位为 `renamed.txt`，`steps[1].ok=true`。
2. 父目录组：`a_sub`、`b_block` 先临时挪走；`a_sub` 成功落位 `z_new`。
3. `b_block` 落位 `taken` 返回 WinError 183。
4. 代码只撤销本组：把 `z_new` 等已落位项退回临时名，再退回原名。`a_sub` 回到 `a_sub`，`b_block` 回到 `b_block`。**第一步的 `renamed.txt` 不在本组任何列表中，留在磁盘上，步骤仍为成功。**
5. `backend::rename::apply_plan` 按 `step.ok` 汇总，`pairs` 只有成功的子项（以及任何其它成功项）；返回 `done/failed` 部分结果。

探针实际输出：

```text
[rename partial rollback]
  step index=0 ok=false error="已回滚"
  step index=1 ok=true error=""
  step index=2 ok=false error="[WinError 183] ... __nk_tmp_... -> ...\taken"
  child_old_exists=false child_new_exists=true a_sub_exists=true z_new_exists=false
```

**影响与根因**

- 用户确认框 `app.rs:1061` 明确写“任一步失败会整批回滚”，实际发生部分提交；如果回滚/日志写入也失败，用户面对的是半改名目录树及可能缺失的恢复记录。
- 根因是事务边界错位：注释把 `execute` 当整体事务，实现却把回滚状态放在“组”作用域。直接改名分支（无目录）才有真正的批次级 `done` 回滚（`190-225`），中转分支没有。
- 确凿程度：**已确认，探针复现**。触发 `taken` 已存在这一步依赖执行前竞态，因为正常验证本应标冲突；同类的后续组 I/O 失败、占用、权限错误同样能触发，不需要目标是目录竞争。

**修复建议**

1. 首选保持对外承诺：维护**全批次**统一的 `Vec<Committed>`/事务日志。任何失败时逆序撤销所有之前组已落位的文件与目录，再恢复所有临时名；回滚动作本身要检查结果并保留失败位置。
2. 目录映射在反向回滚时必须同步逆变换，否则把子项搬回后父目录仍停在最终名。可先把目录与文件的原始→临时→最终链持久化在内存事务结构中，按逆拓扑顺序恢复。
3. 回滚成功的步骤统一设 `ok=false`、说明“已回滚”；回滚失败的步骤保留真实所在临时路径/最终路径，返回给可人工恢复的结果并尽量纳入日志。
4. 如果产品改为“允许部分成功”，则必须修改确认文案，并确保每个实际已落位项（包括仅部分成功/回滚失败项）都可撤销。不要把一种语义写成另一种。

**回归测试**：目录+子文件+同层另一目录，在第二个目录落位前注入失败，断言全部原路径恢复、无 `__nk_tmp_` 残留、无 `ok=true`；再测父目录反转失败、回滚移动失败和日志记录一致性；顺序/逆序/同目录多级嵌套/大小写仅变更各一组。

---

### 4.2 P1-02：清理的是“本来就空”的目录，而非“本次搬空”的目录

**相关代码**

- `namecat-extract-core/src/scan.rs:118-136`：对每个遍历到的普通目录，不管是否符合提取类型、是否有候选文件，都 `dirs_deepest_first.push(dir)`。
- `plan.rs:242-250`：整个列表原样成为 `empty_dir_candidates`。
- `execute.rs:192-205`：`actionable` 只看待搬文件；只要存在非 root 的候选目录，`may_clean=true`，即使没有任何文件要搬也继续准备日志并进入清理。
- `execute.rs:305-329`：逐个检查“此刻是否空”，是就 `remove_empty_dir`。
- UI 初始化 `pages/extract.rs:105` 默认 `clean_empty_dirs: true`，确认框只描述覆盖风险，不列将被删除的空目录。

**触发、结果与影响**

夹具只有 `root\already_here.txt`（Flatten 下目标即本源，状态 Skip）和一个既有 `root\preexisting_empty\`。默认清理开启，用户点击扫描→开始提取：

```text
[extract cleanup of pre-existing empty directory]
  candidates=[...\root\preexisting_empty, ...\root]
  item=already_here.txt status=Skip
  succeeded=0 skipped=1 failed=0 cleaned_dirs=1 preexisting_still_exists=false
```

这不是“本次生成的空目录”，而是预先存在的目录被删除。进一步说，在真实搬移场景中也会删除与搬移无关的既有空目录，包括与当前提取类型无关的目录占位。虽然清理成功后会写入 `cleaned_dirs`，完整撤销可重建目录，但：

- 这是一次用户没有逐项预览、且可能在“零文件成功”时仍发生的删除；
- 日志丢失/最终写入失败/用户不理解撤销入口时，空目录承载的目录结构会丢失；
- README 第 39 行称“清理本次生成的空目录”，与实现不一致。

**根因**：把“当前为空”当成“本次搬空”。扫描期候选集合无法知道哪些目录将被搬空，必须在执行期根据**实际成功的 Moved 条目**计算其祖先，并与原始快照结合。

**修复建议**

1. 删除 `dirs_deepest_first` 直接灌入清理候选的做法；改为保存扫描时存在的普通目录快照，执行期收集每个 `RollbackEntry.source` 的父目录链。
2. 仅对这些“曾包含本次被成功搬走文件的祖先目录”自深向浅尝试 `is_dir_empty`+`remove_empty_dir`；原本没有搬出文件的既有空目录不动。
3. 如果确实要提供“清理整个目录树所有空目录”的独立功能，应使用独立、非默认开启的选项，弹窗列出数量/路径，且不要和“提取后清理产生的空目录”共用一个布尔值。
4. 停止/失败项不得触发其目录清理；root 与重解析点继续禁止删除。

**回归测试**：仅既有空目录且零搬移→不删除；搬出文件后留下的空链→全删；仍有排除文件/隐藏文件→不删；空目录是排除项/重解析点→不删；停止或中途失败→只保留已成功搬出项的清理语义且可撤销；撤销完整重建目录树。

---

### 4.3 P1-03：混合跨盘拖入普通文件时，额外扫描兄弟文件

**调用链**

1. `workspace.rs:4500-4539` 一次拖入多个路径：对每个路径的父目录和目录自身放入 `parts`。若 `common_ancestor` 返回 `None`（典型为不同盘符、不同 UNC 根），`root` 回退到第一个项的父目录，`strict=true`，`selected=所有拖入路径`。只拖入单独一个普通文件时走的是 `items.len()==1 && first.is_dir()` 的另一个分支，不会触发本问题。
2. `namecat-core/src/scan.rs:801-817`：遍历 selected，只要在 root 之外，就计算 `base = dirname(path)` **或**目录自身，统一推入 `roots`。
3. `scan.rs:1038-1040`：从 root 外起点开始时 `deep = true`，注释假设“那是用户明确拖进来的完整子树”。但对一个普通**文件**，`base` 是它的父目录，并不是用户拖入的完整子树。
4. `walk_dir -> take_selected`（`978-1011`）：`deep` 为真时跳过整个 selected 判断，直接 `take()` 所有符合类型/扩展名的兄弟项。

**探针结果**

root=`...\root`，root 外 selected=`...\other\picked.txt`，`strict_selected=true`，`recursive=false`：

```text
[strict selected outside root, file selection]
  scanned=["picked.txt", "sibling.txt"]
```

即便关闭“包含子文件夹”，`sibling.txt` 仍被收进扫描结果。真实跨盘拖入时，同一批中其它盘上被拖入的文件其同目录兄弟也会被纳入；如果用户给“文件”类型加了规则并执行，就可能改动未选择的文件。预览表能展示条目，但这不改变扫描范围错误的性质。

**修复建议**

把扫描起点改为带语义的结构，而不是 `Vec<String>` 目录：

```rust
struct ScanRoot {
    dir: String,
    deep_subtree: bool,      // 只有用户拖入的是目录时才可整棵子树
    allowed_files: Option<HashSet<String>>, // 文件拖入时严格白名单
}
```

对 root 外 selected 文件只收该文件，不把父目录当子树起点；对 selected 目录保留整棵子树；`strict_selected=true` 时禁止 `mixed_scope` 放宽。为 UI 拖放的不同组合（单文件、单目录、同盘多文件、跨盘多文件、混合、UNC）增加端到端扫描测试。

---

### 4.4 P1-04：重 I/O 在 UI 线程同步执行

这不是微优化，而是会影响基本可用性的线程模型问题。已确认的同步路径：

| 用户行为/回调 | 同步工作 | 证据 |
|---|---|---|
| 工作台“开始扫描”/F5/拖放 | 递归 `read_dir`、元数据、隐藏属性、内容魔数读取、排序 | `workspace.rs:2341-2362`；`app.rs:1401-1408`；`workspace.rs:4553` |
| 工作台“预览变更”/规则链计算 | 对全部条目同步执行规则链；`hash` 逐文件完整读取（1MiB 缓冲），`ext_fix` 读头部/ZIP/OLE；`fancy-regex` 回溯匹配；最终 `validate_items` 每项做路径归一化与存在性探测 | `workspace.rs:2449-2450,2621-2676`；`rules.rs:1220-1289,1791-1812,1870-1893` |
| 后台 LLM 请求完成 | 网络请求在后台，但 `this.update` 回调内直接 `workspace.recompute(cx)`，大规则链重算仍阻塞 UI | `app.rs:439-467` |
| 确认执行重命名 | 整批 `rename::execute` 同步落盘，每次共享/占用冲突重试 `150/300/450ms` 睡眠 | `app.rs:575-599`；`workspace.rs:2454-2474`；`rename.rs:92-109` |
| 提取扫描/模拟 | `plan::build_plan` 扫描；模拟克隆整 plan 并逐项构造消息 | `pages/extract.rs:203-228,231-257` |
| 提取/历史撤销 | `undo_latest`/`undo_path`/`rename_logs::undo` 同步移动大量文件并写日志 | `pages/extract.rs:448-449`；`app.rs:541-572` |
| 历史刷新/切页 | 同步读/解析所有日志，展开明细再同步读磁盘 | `app.rs:473-489`；`pages/history.rs:107-139` |

**重要澄清**：规则文本观察器不是“每个字都全量重算”。`app.rs:266-270` 观察输入触发 `on_rule_edited`，实际改动会执行 `workspace.rs:2441` 的 `self.plan=None`，因此随后 `2444` 不会重算，这是正确的失效行为。问题在预览/F5/LLM 完成/执行/撤销等确实调用重工作的路径。

**影响**

- 扫描或哈希大文件期间窗口无响应，WP 会停止重绘、进度条不更新，Windows 可能显示“未响应”；
- 重命名的三次指数退避 sleep 完全占用 UI 线程；
- 虽然提取真实执行已经用后台线程 (`extract.rs:298-307`) + 80ms轮询，但其他路径没有一致地采用此模式；
- 没有取消入口能在同步调用期间生效，用户体验上无法区分“慢”和“崩溃”。

**修复建议**

1. 建立统一后台任务层：扫描、计算计划、执行重命名、撤销、历史日志读取都交给专用线程/`background_executor`，UI 只接收不可变进度/结果消息。
2. 工作台计算加 debounce/显式取消与 generation；结果回写前同时核对 `scan/rule/option` 版本，避免旧任务覆盖新状态。
3. 重命名执行开始前禁用冲突入口；后台成功后通过主线程消息更新进度并重新扫描。
4. 哈希等 CPU/磁盘计算可分批并发，但不要在 UI 线程做；对 fancy-regex 可设置回溯上限/超时，避免一个病态正则长时间占住工作线程。
5. 网络请求用真正的阻塞工作线程，不能在 async executor 任务内阻塞若干秒；可缓存 Agent 或连接池并保留每请求超时。

---

### 4.5 P1-05：确认框不是对“被确认对象”的确认

**状态流**

- 点击执行按钮 `workspace.rs:2317-2323` 只写 `PendingApply { count, skipped }`。
- 模态层 `app.rs:1059-1133` 只读这份计数文案，没有 plan hash/generation/不可变快照。
- 根容器快捷键监听 `app.rs:1394-1435` 没有“模态层打开时禁用”的分支。因此确认框显示时按 F5，仍会执行 `workspace.scan()` + `recompute(cx)`（`1401-1408`），清空 unchecked，生成新计划；`pending_apply` 仍在。
- 若后台 LLM 尚未完成，回调 `app.rs:439-467` 同样 `recompute(cx)`，将建议名并入新计划；没有检查 `pending_apply`。
- 点击“执行重命名”时 `confirm_apply`（`575-599`）仅取出旧计数字段，然后调用 `workspace.execute_plan(cx)`；后者从**当前** `self.scan_result/self.plan/self.rules/unchecked` 克隆并执行（`workspace.rs:2458-2474`）。

**后果**

用户看到 A 组待改名项/数量按了执行，后台结果或快捷键改变了规则/扫描结果后，实际落盘的是 B 组名字。确认框的“不会覆盖”仍由 core 保证，但“我确认的是这些变更”不再成立。这不是纯显示问题，因为随后的写盘目标确实变了。

**修复建议**

- 为工作区维护单调递增的 `plan_revision`；每次扫描、规则/选项/勾选变更、LLM 回填、重扫都递增并使 `pending_apply=None`。
- 点击执行时把 `Arc<PlanSnapshot { scan_items, planned, rules, unchecked, revision }>` 放进确认状态；确认时核对 revision 和未勾选集合，直接用快照计算/执行，而不是重新读取当前状态。如果为节省内存不存快照，至少同时比对规则/扫描/计划的完整签名，不一致就关闭确认提示重新预览。
- 模态层打开时根快捷键除关闭/确认外不得操作背景；优先拦截 Esc/Enter/Ctrl+Enter/F5/Ctrl+1..4。
- LLM 完成更新模型结果后如计划发生变化，也撤销任何未确认的执行意图。

---

## 5. P2/P3 重点问题说明与修复

### 5.1 撤销日志的保留与持久性（P2-01/P2-02/P3-01）

- `logs::undo` 部分失败时把剩余 pairs 通过 `rewrite_log` 写回，保留旧 `.json` 供重试（`logs.rs:404-410`）。但 `save_log` 每次成功都调用 `trim_logs`，`trim_logs` 从文件名挑每个指纹最旧 20 份删除（`logs.rs:198-205`），完全没有读取 `pairs` 是否为空、`note` 是否“仍有未还原”。修复：清理前 `load_log`，跳过任何仍有 pairs 的日志；更稳妥的是把活动/阻塞恢复记录与已归档历史分开，只有可删除的已完成记录进入容量轮转。对 `MAX_LOGS_TOTAL` 同样优先保留未还原记录。
- `logs::save_log` 的 `std::fs::write(&path,...)` 对已存在路径会先截断；写入中断可得到半截 JSON。`rewrite_log` 写 `.tmp` 后 `rename`，但失败不报告给调用者，`undo` 仍返回原来的 `(false, errors)`。建议统一 `create_new` 新日志 ID + 写入同目录临时文件 + `sync_all` + `ReplaceFile/MoveFileEx` 原子替换；错误通过 `Result` 返回给 UI，不可吞掉。
- 提取的 pending 恢复是一个亮点：正式日志记为 `running`，undo 时才用 `.pending` 合成并写回。但历史页只按 `result=="running"` 显示“执行中”（`backend/history.rs:202`）。建议至少展示“异常中断（有 N 条可恢复）”或保存进程/心跳，避免把崩溃日志当成持续运行；对不存在的当前任务不要永远转圈。

### 5.2 密钥保存错误与 DPAPI 降级（P2-03/P2-04/P3-05）

- `save_secret` 返回 `bool`，`save_config` `Some(key)` 分支未检查；UI `llm.rs:740` 用 `!cfg.api_key.is_empty()` 推断已保存。运行时探针把 `secret_path` 指向一个真实目录，配置写成功，返回非空，读取密钥为空。应改成 `Result<SaveOutcome, ProviderError>`：配置与密钥各自明确成功/失败；先验证加密和密钥写入，再写普通配置（或失败回滚配置），UI 只有收到 `SecretSaved` 才显示“已保存（不回显）”。清空密钥 `Some("")` 也要检查 `clear_secret` 结果并反馈。
- Windows `protect()` 返回 `None` 时 `save_secret` 改走 Base64；对比 `README.md:52` “仅保存在内存与 Windows DPAPI 加密文件”。建议 Windows 保存永不自动降级：加密失败返回错误，保留旧密钥文件不覆盖；`BASE64:` 仅保留读取旧兼容/显式测试/非 Windows。并清除旧 `.tmp`/部分文件，密钥文件 ACL尽量限制当前用户。
- `Config` 的 `Debug` 包含明文 `api_key`。建议字段类型改为自定义 `SecretString`（`Debug` 输出 `Secret([REDACTED])`，不实现 `Serialize`/`Display`；仅在构造 HTTP 头时 `expose_secret`），或至少手写 `Debug` 脱敏并加测试 `format!("{:?}")` 不含 key。当前未发现实际日志路径打印 Config，故列为风险，不虚报既成泄漏。

### 5.3 数值与 Windows 文件名边界（P2-05/P2-06）

```rust
// 当前（调试 panic、发布回绕）
num: opts.start + i * opts.step,
// 建议：验证阶段拒绝溢出，计算用更宽类型并转回
let num = opts.start as i128 + (i as i128) * (opts.step as i128);
if !(i64::MIN as i128..=i64::MAX as i128).contains(&num) {
    // 返回校验错误/标记该条规则参数无效，不让 UI 线程 panic
}
```

对 `render_dollar` 的 `start + (num-1)*step`、`move_chars` 的 `start -1 + count`/`dest -1` 同理。仅用 `wrapping_*` 会继续产生静默错误名称，不推荐作为最终语义。UI 可给合理业务范围（如编号绝对值和步长在可表示且生成名称合法的区间），但 core 必须自行防御外部 JSON/CLI 极值。

文件名长度：

```rust
// Windows 组件上限 255 UTF-16 code units，不是 Unicode scalar count
let units = name.encode_utf16().count();
if units > 255 { /* invalid */ }
```

清理和截断 helper 也要以 UTF-16 预算截取，不能切在代理对中间；保留至少一个 UTF-16 码元给扩展名/拼接。补充含 emoji、非 BMP 汉字、组合字符与扩展名总预算的测试。注意 `MAX_NAME_LEN` 多处共用，提取扫描的长名字丢失是另一个非 UTF-16 代理项风险；本次未对孤立代理项路径做运行时验证，建议同期用 wide/`OsString` 审阅重命名核心路径。

### 5.4 临时名碰撞（P2-07）

`rename.rs:163-165` 取 `Uuid::simple()` 字符串前 8 位，熵从128位降到32位。大目录同组上万个条目时生日碰撞不是可忽略到零；一旦 `MoveFileExW` 报已存在，就会走失败/回滚分支。改为完整 simple UUID（32 hex）或至少16 hex，并在同目录候选已存在时重新生成；不要用可预测短序号（保留下划线前缀用于崩溃残留扫描）。若要保持名称短，可 `Uuid::new_v4().simple()` 16 hex，碰撞概率降到可忽略，并允许追加重试。测试可注入临时名生成器验证冲突重试，不必靠真实随机直到碰撞。

### 5.5 提取校验与恢复一致性（P2-08/P2-09）

- `validate_for_execute` 应核对所有影响 plan 形状的选项：`opts.mode == plan.mode`、`opts.max_depth`、kind、excludes、clean flag 若影响行为；至少 mode 必须匹配，即使当前 UI 已失效旧计划也不能只靠前端。`clean_empty_dirs` 若改成只清本次产生的目录，仍建议记录在 plan/执行选项签名中。
- 覆盖恢复路径的二次 move 必须检查结果。如果恢复到备份失败且回退新文件也失败，要在报告中明确“未回滚，新文件在 source，目标空/被占”，并保留可操作的两个位置，不能固定文案“已回滚”。可把已创建但未使用的备份在成功/恢复后清理，或登记为孤儿备份。
- `execute_one` 在移动成功后的 `file_exists(target)` 返回 false 时当前只返回 Err 不入 RollbackEntry（`execute.rs:419-423`）；若只是瞬时元数据失败，文件已实际搬走却没有条目。建议对移动成功后的异常做一次独立重查/保留待恢复记录，至少用已知 source/target 生成可追踪 entry，而不是让日志完全不知道这次移动。
- 这些都是故障路径可靠性；正常成功路径的备份非覆盖行为已有集成测试，应保留。

### 5.6 LLM 异步状态与传输（P2-10/P3-03）

给 LLM 配置引入 `config_revision: u64` 与 `request_snapshot_hash`：测连/拉模型启动时保存 revision+配置指纹（不包含明文密钥本身可哈希但不要日志输出）；任何输入观察器（含动态 header lines）、下拉选择、增删模型、协议/预设变化都调用同一个 `mark_config_changed()`，同时置取消、增 generation、清 last_test。结果回写前核对指纹与 generation。当前只有部分输入做此处理，header line 只置 dirty/last_test（`llm.rs:44-75`）关键遗漏是没取消在途请求。

网络：每次调用 `Agent::new_with_config` 再 `send`，批量请求都会新建连接/TLS。可缓存按 timeout 划分的 Agent；`send(data.to_vec())` 可直接传借用/共享负载避免整份复制。请求是阻塞 API，用专用 blocking 线程/池，不要长期占 GPUI async executor；取消语义继续保证“取消后不续批、不重试、不迟到回写”。

### 5.7 渲染和资源性能（P2-11）

- 工作台 `table` 的 `.children(result.items.iter().enumerate().map(...))` 每次重绘为全部 N 项建元素；路径 `parent/strip_prefix/replace` 和多个 `String` clone 在每行每帧发生。提取 `table` 还在每帧重新拼 `group_of`、统计 `group_counts`，并按查询为每项格式化七字段一次再小写；`filter_input` 每输入一个字符均 `cx.notify()` 重绘。历史页同样一次创建全部日志行。
- 建议：GPUI 虚拟列表（固定行高可用 windowed/uniform list 思路）只渲染可视区+缓冲；提前在后台或状态变化时缓存 `display_folder/group_id/search_blob/status_label`；按 generation 更新缓存；筛选用 borrowed/Cow 和简单 `contains` 多字段匹配，避免为每个条目拼接再分配。折叠组先按组汇总，不要在每帧重建哈希表。
- 不做无测量的微调：先以 5k/20k 条目测量 scan→preview、filter keypress、notify/paint 时间、峰值内存；只需优化 profile 指出的部分。
- GPU/D3D11 层未发现自定义纹理/缓冲泄漏或 GPU 上传循环；当前瓶颈更可能在 CPU 布局/分配和磁盘/正则同步执行。

### 5.8 P3 问题

- **P3-01**：见 5.1；崩溃日志语义应区分 active-running 与 interrupted。
- **P3-02**：在成功扫描或 root 提交时统一 `save_last_root`，包括输入框/F5；prefs 用临时文件原子替换，避免仅 dialog/drop 持久化。
- **P3-03**：见 5.6，属吞吐/线程效率，不是立即正确性缺陷。
- **P3-04**：固定 `nightly-YYYY-MM-DD`（或为了 reproducible build 使用已知可用版本）并在 CI 明确安装 rustfmt/clippy；建立 `[workspace.lints]`，不要为了清零而盲目自动修全部 Clippy 风格警告。建议把机械规则交给 BeautifulRust 的 `lints/lints.toml`、`lints/clippy.toml` 作为可选统一配置，本次它可能捕获过宽 `&PathBuf`、可 `sort_by_key`、手写范围判断、冗余 return 等；这些不是本报告的主要 Bug。nightly 当前漂移是事实，未固定日期。
- **P3-05**：Config Debug 脱敏；见 5.2。

---

## 6. 架构分析

### 6.1 做得好的地方

1. **核心/引擎/界面分层清楚**：`namecat-core` 和 `namecat-extract-core` 独立于 GPUI，核心逻辑可单元测试；提取引擎独立 crate 没有反向依赖重命名。
2. **安全文件原语集中**：`rename::do_rename` 与 `extract::fs::move_no_replace` 明确不用会自动覆盖的 `std::fs::rename`；覆盖前备份；提取撤销检查 target mtime、source 是否存在；`fs::is_within` 消解组件而非字符串前缀。
3. **规则/路径兼容性有明确的“不要误改”测试与注释**：多字节、码点、Windows `normcase`、自然排序大整数、ZIP/OLE 白名单、错误密码/Base64 兼容等；已标为历史怪癖的 `{date:yyyy}`、`sentence` 折叠等本次没有当作新 Bug 上报。
4. **提取引擎的检查点设计优于普通批处理**：`.pending` 逐条追加、正式日志原子替换、覆盖备份独立、停止只在文件间，取消当前文件保持完整。
5. **UI 已有部分正确的后台模式**：提取真实执行在后台线程并轮询进度；供应商测连/拉模型/工作台 LLM 有 generation 丢弃迟到结果；已发出的阻塞 HTTP 请求不能真正中断，但取消后不续批、不回写迟到结果的思路正确。

### 6.2 模块耦合与设计缺陷

- **WorkspacePage 是明显的大状态机**：`pages/workspace.rs` 4,499 行，混合目录选择、扫描、规则属性、24规则UI、预览、执行、预设、LLM签名/后台状态、弹层布局。它与 `FileCatApp` 通过大量 `pub` 字段直接互相写状态，导致“计划属于谁/何时失效”没有单一不变量。P1-05 是无类型化的 `pending_apply` 与可变 `workspace.plan` 脱节的直接结果。建议拆为 `WorkspaceModel { scan_snapshot, rule_chain, plan, revision }` 与纯状态转换（apply rule/scan completed/llm completed/confirm），渲染读取不可变 view model；执行只能消费带 revision 的 PlanSnapshot。
- **错误模型在边界处退化**：core 有 `thiserror` Error/Result；到 `rename::apply_plan`、`presets::save`、`provider::save_config` 又退化成 `usize/String/bool`。P2-03 是 `save_config -> String` 无法表达半成功的典型。建议应用层统一一个 `AppError`/具体 enums，后台任务返回 `Result<DomainResult, DomainError>`，UI 映射成用户可操作状态。保留 UI 文案与 core `Error` 的区分即可。
- **事务作用域没有建模**：重命名中转代码用局部 Vec 做已提交状态；提取覆盖用删除+移动两阶段再手工补偿。建议为重命名引入明确 `RenameTransaction { steps, committed, temp_moves, dir_map }`，对回滚可测试；提取继续以 durable log 为 first-class 状态。P1-01/P2-09 均来自隐式补偿协议。
- **异步任务协议不统一**：LLM 用 `generation`，提取用 `shared Mutex + take`，工作台扫描是同步，主线程回调又直接重算。建议统一 `TaskToken { generation, cancel }` 和结果信封，所有长任务共享。P2-10 是因为 generation 未覆盖所有配置修改入口，说明失效条件应封装而非散落。
- **计划是弱类型字段集合**：`PlannedItem { status:String, note:String, new_name }` 通过字符串 `"ok"` 等判定，和 core `ST_*` 常量重复；`plan.status`/unchecked 多处重建计数。可以把状态做 enum，把“已确认待执行”作为独立类型封装，减少错配。
- **日志存储分散但历史归并**：重命名在 data_root/Name_backup、提取在 data_root/Extract/Rollback_Log，历史页合并两套读取器，路径和 kind 各自处理。当前数据目录约定清楚、环境变量隔离也一致；但撤销日志清理策略、schema 校验、状态语义不统一（重命名删除旧日志，提取保留历史）值得统一成日志仓储接口。重命名日志没有 mtime/hash 校验，target 被后来其他文件替代时 undo 会把这个新文件移回旧名；这是已知保守策略之外的风险，可考虑在 schema 新版本记录文件身份/大小/mtime。

---

## 7. 性能与资源分析

### 7.1 CPU

- 规则链每条规则每个文件都执行；`apply_chain` 中非 text 作用域反复 `select/splice`，`cut_span` 为命中位置构造 `Vec` 并每次数前缀 `chars().count()`，复杂度可退化到 O(n·m)。普通长度文件名影响小。不要先优化；用真实长文件名/大目录 profile。
- `fancy-regex` 用户输入可回溯，当前 compile cache 只缓存成功正则（`rules.rs:1404-1420`），非法模式每个文件重编译；病态合法回溯正则可能长时间占一个线程。Rust 线程不能像异步 Future 一样强制取消；后台化 + 回溯限制/超时保护是必要配套。
- `hash` 1MiB buffer 每文件合理；但每次 plan 重算都对全部条目重复完整读取，无计划结果缓存（`context.rs:275-287` 只同一 NameCtx 内缓存一次）。如果修改规则文案/编号导致预览重算，未受影响文件也可能重读。可按文件路径+mtime+size+algo缓存哈希，失效规则变更不要使无关哈希缓存失效。
- `validate_items` 对目录键缓存、`owner` 哈希等有优化；排序 keys 预计算；提取唯一名有计数器避免 O(n²)。这些值得保留。

### 7.2 内存与分配

- 同步重命名 `scan.items`, `scan_result`, `plan`, `rules` 被多次整表 clone（`execute_plan`、`refresh_plan`、`start_real`、LLM后台请求），几万条目时临时内存翻倍；部分 clone 是为绕借用/线程 `'static`。后台化时可移交 `Arc<[T]>`/`Arc<Plan>`，UI 只保存共享只读快照，完成后替换，避免每轮整表 string 拷贝。
- `ExtractResult.items` 完整复制 plan + rollback entries + log entries；log finalize 再读 pending 与内存两份。属于有界 O(n)，但大文件数量时内存与写盘开销需测量；备份复制是 O(总大小) 必要成本。
- `Vec<char>` 规则常驻分配临时，是次要；重点先解决 UI 线程和整表渲染。

### 7.3 GPU/UI

- 未见 GPUI 纹理/图片缓存显式泄漏；Assets 嵌入、图标小型。主要 UI 成本是每帧全量行布局与文本 shaping；GPUI 不使用虚拟化时，几万节点/文本 run 会明显占 CPU/GPU 批次并增加帧时间。引入虚拟化后保持列宽/滚动条逻辑和现有像素回归。
- 同步磁盘操作造成的是事件循环完全停顿，比偶发掉帧严重；不要以改进滚动条拖动替代线程模型修复。

### 7.4 资源释放/取消

- 提取后台线程即使窗口关闭仍会按 OS 线程自然完成当前文件/余下任务，除非 stop flag 被 UI 设置；detached async task 仅停止轮询，不取消 OS 文件操作。这是合理解释但应在关闭窗口时询问或协作停止（如果未来支持窗口生命周期关闭）。
- LLM 已发出请求不可中断属 ureq 阻塞现实，代码至少保证不重试/不续批/不回写；但旧任务与新任务可并存（刷新/新启动），有额外网络占用，见 5.6。
- `STOPS` 注册表需由调用方 `clear_stop`，当前提取 native UI 直接用局部 StopFlag 未使用 STOPS；这些函数主要测试/旧 API，未见泄漏。若未来广泛使用 register_stop，应确保每个任务 RAII 清理，避免 HashMap 无限增长。

---

## 8. 修复优先级路线图

### 立即（发布阻断项）

1. **P1-01**：修全批次重命名事务回滚，并同步修 P2-07 临时名碰撞与回滚 `ok` 状态一致性。
2. **P1-02**：停止默认删除既有空目录，改为按成功搬移路径动态推导或独立显式功能。
3. **P1-03**：修严格拖入文件的范围；先加 core 测试再改 UI 起点结构。
4. **P1-05**：确认框绑定不可变 PlanSnapshot + revision，模态时屏蔽背景快捷键，任何重算使确认失效。
5. **P1-04**：至少先后台化重命名执行和预览/扫描（hash/大目录），保持 UI 可响应并可取消；提取扫描/撤销同批改造。

### 随后（稳定性迭代）

6. P2-03/P2-04：密钥保存返回可判定结果，Windows 不静默 Base64，UI 不虚报。
7. P2-01/P2-02：撤销日志保留未完成项并原子落盘。
8. P2-05/P2-06：数值溢出与 UTF-16 长度边界统一在 core 校验。
9. P2-08/P2-09：提取计划选项一致性校验、恢复失败路径真实报告与伪成功清理。
10. P2-10/P2-11：LLM 配置 revision、虚拟列表、缓存与连接复用，在 profile 基础上优化。

### 最后（工程卫生）

11. P3：历史中断状态、last_root持久化、Config Debug脱敏、nightly固定/CI工具链/clippy与fmt基线。

---

## 9. 测试建议

现有 209 测试全绿，说明正常/常见路径和不少历史兼容边界已被覆盖；但这 6 个探针均不在现有测试断言内。建议优先补以下**行为级**回归，而不是增加只复述常量的测试。

### 9.1 重命名事务（必须）

- 父目录、子目录、孙文件同时改名并全部成功的路径矩阵；检查最终落盘位置、日志实际 old/new、undo 后全部恢复。
- 目录+深层组已成功、后续组因目标占用/权限失败：断言整批回滚或产品选择的部分提交，与界面/返回/日志三处一致；回滚失败的步骤不得 `ok=true` 或记录错实际路径。
- 失败注入放在临时移动、落位、回滚、日志保存各阶段；模拟目标被竞态建立、只读目录、共享冲突。
- 大小写仅修改、A↔B文件交换、目录交换、同名多序号、中文/空格路径、嵌套同目标链。
- 临时名生成器强制碰撞，断言重试不复用已存在路径；高数量性能不影响正确性。

### 9.2 提取引擎

- 仅既有空目录+只有根已就位文件：默认清理不得删除它；搬出唯一文件后留空→删除并可撤销恢复；多级仅删到未搬出文件所在目录为止。
- 排除目录、类型筛选、隐藏/系统文件存在、根目录是junction/子目录是junction、停止后清理、根目录永不删除。
- 在预览后创建目标、源消失、目标变化并且策略 Rename/Skip/Overwrite 的各种组合；Rename 重新唯一命名后再次运行旧计划必须拒绝。
- 改变 `opts.mode/depth/kind/excludes` 后拿旧 `ExtractPlan` 直调 `execute`，要求明确拒绝而不只是依赖 UI 清空。
- 覆盖备份失败/删除后移动失败/恢复失败/恢复时目标被占/备份缺失/目标mtime变化；验证每个错误分支后 source/target/backup 的实际位置与结果文案一致。可在 `fs` 层抽象故障注入，不必真的填满磁盘。

### 9.3 扫描选择与边界

- core `scan(strict_selected=true)`：root 外文件只选自身、root 外目录含子树、同盘/跨盘混合、重叠选择去重、recursive=false、隐藏项、符号链接文件/目录。
- Windows 文件名：128/127 个 emoji+ASCII 混合，UTF-16 总长 255/256；清理与哈希截断不切开代理对；孤立代理项路径至少不产生错误路径或明确不支持。
- 编号/模板/移动：`i64::MAX/MIN`、step=±1/大数、count、dest 负值/极大值；Debug 与 Release 均不 panic、不回绕；非法输入变成可读校验状态。
- 哈希算法大小写/空/非法、不可读文件保持原名；编号单个/多个规则、倒序与 scope 组合。

### 9.4 状态与异步

- 为计划状态机做 headless 单测：打开确认→F5/规则变/扫描结果变/LLM回填→pending_apply 必须清空；确认时执行的是快照 IDs/名称，不是新计划。
- LLM测连/拉取：开始请求→改header值/增删header/切协议/切模型→旧结果不得写 last_test/status/model列表；取消/重开页面同测。
- UI 性能基准：10k/50k条目真实扫描、预览、筛选每键，记录耗时峰值；验收为 UI tick 不被同步长任务独占（需要实际 GUI/自动化或分包后的 worker 指标）。
- 密钥：配置路径可写但secret路径不可写、DPAPI protect 注入失败、清密钥失败、旧 BASE64 读取兼容；UI状态必须与实际 load_secret 一致。

### 9.5 现有测试清理与隔离

- `presets.rs` 单测把临时目录写到仓库内 `_verify_tmp/core_tmp/...`（`namecat-core/src/presets.rs:285-292`），本次 cargo test 实际运行了这些测试；虽然 `_verify_tmp` 不在 git 状态中，建议统一改到 `std::env::temp_dir()` 或测试专用 tempdir 并 RAII 清理，避免污染工作区和并行冲突。
- 发布前把上述探针迁为正式集成测试；不要保留依赖真实时间/UUID碰撞偶然性的 flaky测试，用可控注入。

---

## 10. 最终结论

- **质量判断**：基础 Rust 工程能力与 Windows 文件安全知识较强，正常路径测试与兼容性注释扎实；主要短板在**事务/状态边界的实现与承诺不一致、重 I/O 线程模型、失败路径可观测性**，不是 Rust 内存安全。
- **当前是否适合继续迭代**：适合。模块划分与独立 core 为修复提供良好基础。
- **是否存在必须优先解决的重大问题**：是。先处理 P1-01～P1-05，尤其是 P1-01 的部分提交和 P1-02 的默认目录删除；在这些修复及对应回归通过前，不建议仅以现有测试全绿继续发布新文件操作功能。
- **建议验收门槛**：所有 P1 修复有自动化回归；P2 密钥与日志可靠性的故障分支有测试；真实 GUI 大目录在线程后台化后复测响应与取消；最终由维护者在完整 Release 构建与真实目录夹具上验收。本报告没有替代运行时验收或虚构已修复结果。

---

## 附录 A：隔离探针实际输出

探针位于仓库外临时目录，独立 `Cargo.toml` 以 path 依赖当前 `namecat-core`、`namecat-extract-core`，debug 模式运行；主仓库源码未改动。夹具与临时探针运行后已清理。

```text
[strict selected outside root, file selection]
  scanned=["picked.txt", "sibling.txt"]

[rename partial rollback]
  step index=0 ok=false error="已回滚"
  step index=1 ok=true error=""
  step index=2 ok=false error="[WinError 183] Cannot create a file when that file already exists: ...\\__nk_tmp_... -> ...\\taken"
  child_old_exists=false child_new_exists=true a_sub_exists=true z_new_exists=false

[extract cleanup of pre-existing empty directory]
  candidates=["...\\root\\preexisting_empty", "...\\root"]
  item=already_here.txt status=Skip target=...\\root\\already_here.txt
  succeeded=0 skipped=1 failed=0 cleaned_dirs=1 preexisting_still_exists=false

[provider save_config ignoring a failed secret write]
  save_config_returned_nonempty=true config_exists=true load_secret_is_empty=true

[number assignment overflow at second item]
  panicked=Some(true)
  thread 'main' panicked at ...\namecat-core\src\plan.rs:158:22:
  attempt to add with overflow

[UTF-16 filename length check]
  chars=128 utf16_units=256 validation=""
  create_ok=false os_error=Some(123)

ALL_PROBES_COMPLETED
```

说明：重命名探针中的目标 `taken` 预先建立，用来模拟“预览校验通过后、执行前目标被外部占用”的竞态；不是正常验证阶段应放行的场景。overflow 的 panic 是 debug 溢出检查结果，与项目发布 Release 默认关闭检查不同，因此报告同时说明 Release 的回绕风险，不把 probe 退出码 0（捕获 unwind 后完成其它探针）误写成正式测试通过。

## 附录 B：已有自动化工具结果摘要

```text
cargo test --workspace --all-targets --no-fail-fast --locked
running 35 tests  -> ok 35 passed
running 125 tests -> ok 125 passed
running 9 tests   -> ok 9 passed
running 1 test    -> ok 1 passed
running 12 tests  -> ok 12 passed
running 27 tests  -> ok 27 passed

cargo +stable fmt --all -- --check
231 个 Diff in；退出码 1（未执行 fmt 修改）

cargo +stable clippy -p namecat-core -p namecat-extract-core --all-targets --locked
完成，退出码 0；namecat-core lib 24 warnings；extract lib 6 warnings；测试目标额外警告/重复

nightly clippy/rustfmt：component 未安装，未运行
```
