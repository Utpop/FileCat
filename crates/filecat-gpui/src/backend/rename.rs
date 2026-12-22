//! 重命名的纯 Rust 服务层：直接调用 `namecat_core::scan`，不经过 PyO3。

use std::cell::RefCell;
use std::collections::HashMap;
use std::sync::Arc;

use namecat_core::context::{NameCtx, NumArg};
use namecat_core::ctx::VarSource;
use namecat_core::logs::{self, LogMeta};
use namecat_core::plan::{self, NumberInput, PlanOptions};
use namecat_core::rename::{self, ExecItem};
use namecat_core::rules::{self, Rule};
use namecat_core::scan::{self, ScanItem, ScanOptions, ScanResult};
use namecat_core::validate::{self, RealFs, ValidateItem};
use namecat_core::{ops as core_ops, pathops};
use serde_json::{Value, json};

/// 与 Python `ONLY_ORDER` 一一对应的 kinds 映射。
pub fn kinds_for(only_idx: usize) -> Vec<String> {
    let kinds: &[&str] = match only_idx {
        1 => &["dir"],
        2 => &["image"],
        3 => &["video"],
        4 => &["image", "video"],
        _ => &["file"],
    };
    kinds.iter().map(|s| s.to_string()).collect()
}

#[allow(
    dead_code,
    reason = "原生扫描的简化入口，供单测与后续调用；UI 走 scan_root_selected"
)]
pub fn scan_root(
    root: &str,
    only_idx: usize,
    recursive: bool,
    include_hidden: bool,
    sort_idx: usize,
) -> ScanResult {
    scan_root_selected(
        root,
        only_idx,
        recursive,
        include_hidden,
        sort_idx,
        None,
        false,
    )
}

/// 同 scan_root，但可带拖放/勾选的「只要这些路径」集合（core ScanOptions.selected/strict_selected）。
pub fn scan_root_selected(
    root: &str,
    only_idx: usize,
    recursive: bool,
    include_hidden: bool,
    sort_idx: usize,
    selected: Option<Vec<String>>,
    strict_selected: bool,
) -> ScanResult {
    scan_root_selected_filtered(
        root,
        only_idx,
        recursive,
        include_hidden,
        sort_idx,
        selected,
        strict_selected,
        &AdvancedScanFilter::default(),
    )
}

/// 工作台「高级筛选」：只暴露核心扫描真正支持的过滤条件。
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct AdvancedScanFilter {
    pub only_match: String,
    pub exclude_match: String,
    pub include_exts: Vec<String>,
    pub exclude_exts: Vec<String>,
    pub verify_content: bool,
    pub max_depth: Option<i64>,
}

impl AdvancedScanFilter {
    /// 从界面草稿构造；扩展名可用逗号/分号/空格分隔，自动转小写并统一补上前导点。
    /// 最大深度留空使用核心默认值；填写时必须是 1 到 64 的整数。
    pub fn from_inputs(
        only_match: &str,
        exclude_match: &str,
        include_exts: &str,
        exclude_exts: &str,
        verify_content: bool,
        max_depth: &str,
    ) -> Result<Self, String> {
        let depth_text = max_depth.trim();
        let depth = if depth_text.is_empty() {
            None
        } else {
            let value = depth_text
                .parse::<i64>()
                .map_err(|_| "最大深度必须是 1 到 64 的整数".to_string())?;
            if !(1..=64).contains(&value) {
                return Err("最大深度必须是 1 到 64 的整数".to_string());
            }
            Some(value)
        };
        Ok(Self {
            only_match: only_match.trim().to_string(),
            exclude_match: exclude_match.trim().to_string(),
            include_exts: parse_ext_filter(include_exts),
            exclude_exts: parse_ext_filter(exclude_exts),
            verify_content,
            max_depth: depth,
        })
    }

    pub fn active_count(&self) -> usize {
        usize::from(!self.only_match.is_empty())
            + usize::from(!self.exclude_match.is_empty())
            + usize::from(!self.include_exts.is_empty())
            + usize::from(!self.exclude_exts.is_empty())
            + usize::from(self.verify_content)
            + usize::from(self.max_depth.is_some())
    }
}

fn parse_ext_filter(raw: &str) -> Vec<String> {
    let mut out = Vec::new();
    for part in
        raw.split(|c: char| c == ',' || c == '，' || c == ';' || c == '；' || c.is_whitespace())
    {
        let raw_ext = part.trim().trim_start_matches('.').to_lowercase();
        let ext = if raw_ext.is_empty() {
            String::new()
        } else {
            format!(".{raw_ext}")
        };
        if !ext.is_empty() && !out.contains(&ext) {
            out.push(ext);
        }
    }
    out
}

/// 与 [`scan_root_selected`] 相同，并附加高级筛选；类型/递归/隐藏项仍由主工具栏提供。
pub fn scan_root_selected_filtered(
    root: &str,
    only_idx: usize,
    recursive: bool,
    include_hidden: bool,
    sort_idx: usize,
    selected: Option<Vec<String>>,
    strict_selected: bool,
    filters: &AdvancedScanFilter,
) -> ScanResult {
    let modes = scan::sort_modes();
    let sort_mode = modes.get(sort_idx).map(|m| m.0).unwrap_or("path_asc");
    let opts = ScanOptions {
        root: root.trim().to_string(),
        kinds: kinds_for(only_idx),
        recursive,
        include_hidden,
        only_match: filters.only_match.clone(),
        exclude_match: filters.exclude_match.clone(),
        include_exts: (!filters.include_exts.is_empty()).then(|| filters.include_exts.clone()),
        exclude_exts: (!filters.exclude_exts.is_empty()).then(|| filters.exclude_exts.clone()),
        verify_content: filters.verify_content,
        max_depth: filters.max_depth.unwrap_or(scan::MAX_DEPTH),
        sort_mode: sort_mode.to_string(),
        selected,
        strict_selected,
        ..ScanOptions::default()
    };
    let mut progress = |_: &str| {};
    scan::scan(&opts, &mut progress)
}

/// 原生算名计划的一行（未落盘）。
#[derive(Clone, Debug)]
#[allow(dead_code, reason = "rule-chain UI 接线在下一阶段；服务已由单测钉住")]
pub struct PlannedItem {
    pub new_name: String,
    pub status: String,
    pub note: String,
}

/// 把纯 Rust `NameCtx` 适配成规则引擎的 `VarSource`（&self + RefCell，单线程计划计算）。
struct NativeVarSource {
    ctx: RefCell<NameCtx>,
    llm: Option<Arc<HashMap<String, String>>>,
    llm_by_rule: Option<Arc<HashMap<String, HashMap<String, String>>>>,
    llm_item_by_rule: Option<Arc<HashMap<usize, HashMap<String, String>>>>,
    item_index: usize,
}

impl VarSource for NativeVarSource {
    fn var(&self, key: &str) -> Option<String> {
        self.ctx.borrow_mut().var(key)
    }
    fn seed_key(&self) -> String {
        let ctx = self.ctx.borrow();
        if !ctx.path.is_empty() {
            ctx.path.clone()
        } else {
            ctx.name.clone()
        }
    }
    fn path(&self) -> Option<String> {
        Some(self.ctx.borrow().path.clone())
    }
    fn is_dir(&self) -> Option<bool> {
        Some(self.ctx.borrow().is_dir)
    }
    fn num(&self) -> Option<i64> {
        Some(match &self.ctx.borrow().num {
            Some(NumArg::Int(n)) => *n,
            _ => 1,
        })
    }
    fn width(&self) -> Option<i64> {
        Some(self.ctx.borrow().width)
    }
    fn extra(&self, key: &str) -> Option<String> {
        if key != "llm" {
            return None;
        }
        let map = self.llm.as_ref()?;
        let ctx = self.ctx.borrow();
        let stem = if ctx.is_dir {
            ctx.name.clone()
        } else {
            namecat_core::text::split_ext(&ctx.name).0
        };
        map.get(&stem).cloned()
    }
    fn extra_dict_get(&self, dict_key: &str, key: &str) -> Option<String> {
        if dict_key != "llm_by_rule" {
            return None;
        }
        if let Some(table) = self.llm_item_by_rule.as_ref() {
            if let Some(value) = table.get(&self.item_index).and_then(|m| m.get(key)) {
                return Some(value.clone());
            }
        }
        let table = self.llm_by_rule.as_ref()?;
        let ctx = self.ctx.borrow();
        let stem = if ctx.is_dir {
            ctx.name.clone()
        } else {
            namecat_core::text::split_ext(&ctx.name).0
        };
        table.get(key)?.get(&stem).cloned()
    }
}

#[allow(dead_code, reason = "仅由 compute_plan 构造的校验适配器")]
struct ValidateRow {
    name: String,
    new_name: RefCell<String>,
    path: String,
    dirname: String,
    is_dir: bool,
    status: RefCell<String>,
    note: RefCell<String>,
}

impl ValidateItem for ValidateRow {
    fn name(&self) -> String {
        self.name.clone()
    }
    fn new_name(&self) -> String {
        self.new_name.borrow().clone()
    }
    fn set_new_name(&self, value: String) {
        *self.new_name.borrow_mut() = value;
    }
    fn path(&self) -> String {
        self.path.clone()
    }
    fn dirname(&self) -> String {
        self.dirname.clone()
    }
    fn is_dir(&self) -> bool {
        self.is_dir
    }
    fn status(&self) -> String {
        self.status.borrow().clone()
    }
    fn set_status(&self, value: String) {
        *self.status.borrow_mut() = value;
    }
    fn note(&self) -> String {
        self.note.borrow().clone()
    }
    fn set_note(&self, value: String) {
        *self.note.borrow_mut() = value;
    }
}

/// 在已扫描清单上应用规则链并走 `namecat-core` 的两遍校验；只读磁盘、不落盘。
///
/// 说明：当前迁移阶段只支持文本类规则（apply_chain 走无上下文路径，编号/模板变量
/// 与 LLM 批量规则待后续接入 NameCtx 适配器后开放）。返回新名称、状态与说明。
#[allow(dead_code, reason = "rule-chain UI 接线在下一阶段；服务已由单测钉住")]
pub fn compute_plan(items: &[ScanItem], chain: &[Rule]) -> Vec<PlannedItem> {
    compute_plan_with_options(items, chain, &serde_json::Map::new())
}

/// 同 compute_plan，但允许调用方传入 preset.plan 覆盖（start/step/width/scope/reverse）。
pub fn compute_plan_with_options(
    items: &[ScanItem],
    chain: &[Rule],
    plan_overrides: &serde_json::Map<String, Value>,
) -> Vec<PlannedItem> {
    compute_plan_with_llm(items, chain, plan_overrides, None)
}

/// 带原生 LLM 批量建议的算名：mapping 为「原主干→新主干」，通过 VarSource.extra("llm")
/// 注入 core LLM 规则；未提供时 LLM 规则按 core 语义原样保留名称。
pub fn compute_plan_with_llm(
    items: &[ScanItem],
    chain: &[Rule],
    plan_overrides: &serde_json::Map<String, Value>,
    llm: Option<&HashMap<String, String>>,
) -> Vec<PlannedItem> {
    let llm = llm.map(|m| Arc::new(m.clone()));
    compute_plan_core(items, chain, plan_overrides, llm, None, None)
}

/// 多条 LLM 规则各自建议表：`rule_id → (原主干 → 新主干)`。
pub fn compute_plan_with_llm_rules(
    items: &[ScanItem],
    chain: &[Rule],
    plan_overrides: &serde_json::Map<String, Value>,
    llm_by_rule: Option<&HashMap<String, HashMap<String, String>>>,
) -> Vec<PlannedItem> {
    compute_plan_core(
        items,
        chain,
        plan_overrides,
        None,
        llm_by_rule.map(|m| Arc::new(m.clone())),
        None,
    )
}

/// 每条规则按「该条目在规则执行位置的文本片段」查模型建议，对齐 Python llm_resolve。
pub fn compute_plan_with_item_llm(
    items: &[ScanItem],
    chain: &[Rule],
    plan_overrides: &serde_json::Map<String, Value>,
    llm_item_by_rule: Option<&HashMap<usize, HashMap<String, String>>>,
) -> Vec<PlannedItem> {
    compute_plan_core(
        items,
        chain,
        plan_overrides,
        None,
        None,
        llm_item_by_rule.map(|m| Arc::new(m.clone())),
    )
}

fn compute_plan_core(
    items: &[ScanItem],
    chain: &[Rule],
    plan_overrides: &serde_json::Map<String, Value>,
    llm: Option<Arc<HashMap<String, String>>>,
    llm_by_rule: Option<Arc<HashMap<String, HashMap<String, String>>>>,
    llm_item_by_rule: Option<Arc<HashMap<usize, HashMap<String, String>>>>,
) -> Vec<PlannedItem> {
    let mut popts = plan::with_number_rule(&PlanOptions::default(), chain);
    if let Some(v) = plan_overrides.get("start").and_then(Value::as_i64) {
        popts.start = v;
    }
    if let Some(v) = plan_overrides.get("step").and_then(Value::as_i64) {
        popts.step = v;
    }
    if let Some(v) = plan_overrides.get("width").and_then(Value::as_i64) {
        popts.width = v;
    }
    if let Some(v) = plan_overrides.get("scope").and_then(Value::as_str) {
        popts.scope = v.to_string();
    }
    if let Some(v) = plan_overrides.get("reverse").and_then(Value::as_bool) {
        popts.reverse = v;
    }
    if popts.step == 0 {
        popts.step = 1;
    }
    let number_inputs: Vec<NumberInput> = items
        .iter()
        .map(|it| NumberInput {
            path: it.path.clone(),
            kind: it.kind.clone(),
            is_dir: it.is_dir,
        })
        .collect();
    let assigned = match plan::assign_numbers(&number_inputs, &popts) {
        Ok(assigned) => assigned,
        Err(err) => {
            // 极值编号是参数错误，不是可执行计划；逐项标成 invalid 并原样保留名字，
            // 不能退回 index 发号或让算术回绕后生成负数文件名。
            let note = err.to_string();
            return items
                .iter()
                .map(|it| PlannedItem {
                    new_name: it.name.clone(),
                    status: "error".to_string(),
                    note: note.clone(),
                })
                .collect();
        }
    };
    let total = items.len() as i64;
    let rows: Vec<ValidateRow> = items
        .iter()
        .enumerate()
        .map(|(i, it)| {
            let index = i as i64 + 1;
            let (num, width) = match assigned.get(i).and_then(|n| *n) {
                Some(n) => (n.num, n.width),
                None => (index, 0),
            };
            let ctx = NameCtx::new(
                &it.path,
                &it.name,
                it.is_dir,
                index,
                total,
                Some(NumArg::Int(num)),
                width,
            )
            .with_meta(it.meta.clone());
            let source = NativeVarSource {
                ctx: RefCell::new(ctx),
                llm: llm.clone(),
                llm_by_rule: llm_by_rule.clone(),
                llm_item_by_rule: llm_item_by_rule.clone(),
                item_index: i,
            };
            let new_name = if chain.is_empty() {
                it.name.clone()
            } else {
                rules::apply_chain(
                    chain,
                    &it.name,
                    num,
                    width,
                    Some(&source as &dyn VarSource),
                    popts.split_ext,
                )
            };
            let dirname = std::path::Path::new(&it.path)
                .parent()
                .map(|p| p.to_string_lossy().into_owned())
                .unwrap_or_default();
            ValidateRow {
                name: it.name.clone(),
                new_name: RefCell::new(new_name),
                path: it.path.clone(),
                dirname,
                is_dir: it.is_dir,
                status: RefCell::new("ok".to_string()),
                note: RefCell::new(String::new()),
            }
        })
        .collect();
    let mut progress = |_: usize, _: usize, _: &str| {};
    let _report = validate::validate_items(&rows, None, &RealFs, &mut progress);
    items
        .iter()
        .zip(rows)
        .map(|(_it, row)| PlannedItem {
            new_name: row.new_name.borrow().clone(),
            status: row.status.borrow().clone(),
            note: row.note.borrow().clone(),
        })
        .collect()
}

#[derive(Clone, Debug)]
pub struct LlmCallSpec {
    pub rule_id: String,
    pub instruction: String,
    pub lang: String,
    pub style: String,
    pub max_len: i64,
    pub segments: Vec<String>,
    pub item_segments: Vec<(usize, String)>,
}

/// 为链中第 `rule_index` 条启用 LLM 规则准备请求片段：先应用前缀规则，
/// 再按 split_ext 与 selector/charset/occurrence 取片段（对齐 Python llm_resolve）。
/// `suggestions` 包含此前已解析规则按条目的结果，供前缀里的 LLM 规则使用。
pub fn build_llm_call(
    items: &[ScanItem],
    chain: &[Rule],
    rule_index: usize,
    plan_overrides: &serde_json::Map<String, Value>,
    suggestions: Option<&HashMap<usize, HashMap<String, String>>>,
) -> Option<LlmCallSpec> {
    let rule = chain.get(rule_index)?;
    if rule.kind != "llm" || !rule.enabled {
        return None;
    }
    let mut popts = plan::with_number_rule(&PlanOptions::default(), chain);
    if let Some(v) = plan_overrides.get("start").and_then(Value::as_i64) {
        popts.start = v;
    }
    if let Some(v) = plan_overrides.get("step").and_then(Value::as_i64) {
        popts.step = v;
    }
    if let Some(v) = plan_overrides.get("width").and_then(Value::as_i64) {
        popts.width = v;
    }
    if let Some(v) = plan_overrides.get("scope").and_then(Value::as_str) {
        popts.scope = v.to_string();
    }
    if let Some(v) = plan_overrides.get("reverse").and_then(Value::as_bool) {
        popts.reverse = v;
    }
    if popts.step == 0 {
        popts.step = 1;
    }
    let number_inputs: Vec<NumberInput> = items
        .iter()
        .map(|it| NumberInput {
            path: it.path.clone(),
            kind: it.kind.clone(),
            is_dir: it.is_dir,
        })
        .collect();
    let assigned = match plan::assign_numbers(&number_inputs, &popts) {
        Ok(assigned) => assigned,
        Err(_) => return None,
    };
    let item_table = suggestions.map(|m| Arc::new(m.clone()));
    let total = items.len() as i64;
    let prefix = &chain[..rule_index];
    let mut segments = Vec::new();
    let mut item_segments = Vec::new();
    for (i, it) in items.iter().enumerate() {
        let index = i as i64 + 1;
        let (num, width) = match assigned.get(i).and_then(|n| *n) {
            Some(n) => (n.num, n.width),
            None => (index, 0),
        };
        let ctx = NameCtx::new(
            &it.path,
            &it.name,
            it.is_dir,
            index,
            total,
            Some(NumArg::Int(num)),
            width,
        )
        .with_meta(it.meta.clone());
        let source = NativeVarSource {
            ctx: RefCell::new(ctx),
            llm: None,
            llm_by_rule: None,
            llm_item_by_rule: item_table.clone(),
            item_index: i,
        };
        let mut name = if prefix.is_empty() {
            it.name.clone()
        } else {
            rules::apply_chain(
                prefix,
                &it.name,
                num,
                width,
                Some(&source as &dyn VarSource),
                popts.split_ext,
            )
        };
        if !it.is_dir && popts.split_ext {
            name = namecat_core::text::split_ext(&name).0;
        }
        let seg =
            namecat_core::template::select(&name, &rule.selector, &rule.charset, rule.occurrence);
        if !seg.is_empty() {
            if !segments.iter().any(|s| s == &seg) {
                segments.push(seg.clone());
            }
            item_segments.push((i, seg));
        }
    }
    let extra = |key: &str, default: &str| {
        rule.extras
            .get(key)
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|v| !v.is_empty())
            .unwrap_or(default)
            .to_string()
    };
    Some(LlmCallSpec {
        rule_id: rule.id.clone(),
        instruction: extra("instruction", ""),
        lang: extra("lang", namecat_core::llm::DEFAULT_LANG),
        style: extra("style", namecat_core::llm::DEFAULT_STYLE),
        max_len: rule
            .extras
            .get("max_len")
            .and_then(Value::as_str)
            .and_then(|v| v.parse::<i64>().ok())
            .filter(|v| *v > 0)
            .unwrap_or(namecat_core::llm::DEFAULT_MAX_LEN),
        segments,
        item_segments,
    })
}

/// 一次原生执行的结果摘要。
#[derive(Clone, Debug, Default)]
#[allow(
    dead_code,
    reason = "原生执行按钮与确认弹层接线在下一阶段；服务已由端到端单测钉住"
)]
pub struct ApplyResult {
    pub done: usize,
    pub failed: usize,
    pub log_path: String,
    pub errors: Vec<String>,
    pub warning: String,
}

/// 把通过校验的 ok 项真正落盘：core rename::execute（非覆盖、失败整批回滚）→
/// core logs::save_log 写撤销日志（与 Python 版同一 schema/目录）。
#[allow(
    dead_code,
    reason = "原生执行按钮与确认弹层接线在下一阶段；服务已由端到端单测钉住"
)]
pub fn apply_plan(
    root: &str,
    items: &[ScanItem],
    planned: &[PlannedItem],
    chain: &[Rule],
    log_dir: &str,
) -> ApplyResult {
    let mut out = ApplyResult::default();
    let dirs: Vec<String> = items.iter().map(|it| pathops::dirname(&it.path)).collect();
    let todo: Vec<&PlannedItem> = items
        .iter()
        .zip(planned.iter())
        .filter(|(_it, p)| p.status == "ok")
        .map(|(_it, p)| p)
        .collect();
    if todo.is_empty() {
        out.warning = "没有可执行的重命名项".into();
        return out;
    }
    // 只为 ok 项构造 ExecItem；下标保持扫描清单里的真实位置，结果可回填。
    let picked: Vec<(usize, &ScanItem, &PlannedItem)> = items
        .iter()
        .zip(planned.iter())
        .enumerate()
        .filter(|(_i, (_it, p))| p.status == "ok")
        .map(|(i, (it, p))| (i, it, p))
        .collect();
    let exec_items: Vec<ExecItem> = picked
        .iter()
        .map(|(i, it, p)| ExecItem {
            index: *i,
            path: &it.path,
            dirname: &dirs[*i],
            new_name: &p.new_name,
            is_dir: it.is_dir,
        })
        .collect();
    let mut progress = |_: usize, _: usize, _: &str| {};
    let steps = rename::execute(&exec_items, &mut progress);
    let mut pairs: Vec<(String, String)> = Vec::new();
    for step in &steps {
        if step.ok {
            out.done += 1;
            pairs.push((step.old.clone(), step.new.clone()));
        } else {
            out.failed += 1;
            if !step.error.is_empty() {
                out.errors.push(step.error.clone());
            }
        }
    }
    if pairs.is_empty() {
        out.warning = "没有文件被重命名".into();
        return out;
    }
    let count = |st: &str| planned.iter().filter(|p| p.status == st).count() as i64;
    let summary = json!({
        "ok": count("ok"), "same": count("same"), "conflict": count("conflict"),
        "error": count("error"), "skip": count("skip"), "total": planned.len(),
    });
    let executed = json!({"done": out.done, "failed": out.failed});
    let meta = LogMeta {
        kind: "rename".into(),
        summary,
        executed,
        options: json!({"dry_run": false}),
        rules: Value::Array(rules::rules_to_json(chain)),
        note: String::new(),
    };
    let log_path = logs::save_log(log_dir, root, &pairs, &meta);
    if log_path.is_empty() {
        out.warning = "本次改名无法撤销：撤销日志写不进去".into();
    } else {
        out.log_path = log_path;
    }
    out
}

/// 导出当前预览计划为 UTF-8 BOM + CRLF 的 CSV（列与 Python `py_ops::export_csv` 一致）。
pub fn export_csv(path: &str, items: &[ScanItem], planned: &[PlannedItem]) -> std::io::Result<()> {
    let mut rows: Vec<Vec<String>> = vec![vec![
        "序号".into(),
        "类型".into(),
        "所在文件夹".into(),
        "原名称".into(),
        "新名称".into(),
        "状态".into(),
        "说明".into(),
        "大小(字节)".into(),
    ]];
    for (i, it) in items.iter().enumerate() {
        let p = planned.get(i);
        let kind_label = match it.kind.as_str() {
            "dir" => "文件夹",
            "image" => "图片",
            "video" => "视频",
            _ => "文件",
        };
        let status = p.map(|x| x.status.as_str()).unwrap_or("");
        let status_label = match status {
            "ok" => "待重命名",
            "same" => "名称未变",
            "conflict" => "冲突",
            "error" => "无效",
            "skip" => "已跳过",
            "" => "",
            other => other,
        };
        let size = if it.is_dir {
            String::new()
        } else {
            it.meta
                .as_ref()
                .map(|m| m.size.max(0).to_string())
                .unwrap_or_default()
        };
        rows.push(vec![
            (i + 1).to_string(),
            kind_label.into(),
            pathops::dirname(&it.path),
            it.name.clone(),
            p.map(|x| x.new_name.clone()).unwrap_or_default(),
            status_label.into(),
            p.map(|x| x.note.clone()).unwrap_or_default(),
            size,
        ]);
    }
    std::fs::write(path, core_ops::csv_text(&rows).as_bytes())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;
    use std::time::{SystemTime, UNIX_EPOCH};

    #[test]
    fn kinds_match_python_only_order() {
        assert_eq!(kinds_for(0), vec!["file"]);
        assert_eq!(kinds_for(1), vec!["dir"]);
        assert_eq!(kinds_for(2), vec!["image"]);
        assert_eq!(kinds_for(3), vec!["video"]);
        assert_eq!(kinds_for(4), vec!["image", "video"]);
    }

    #[test]
    fn scan_only_reads_real_tree_without_renaming() {
        let stamp = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0);
        let base = std::env::temp_dir().join(format!(
            "filecat_gpui_scan_{}_{}",
            std::process::id(),
            stamp
        ));
        fs::create_dir_all(base.join("sub")).expect("create temp tree");
        let files = [
            base.join("a.jpg"),
            base.join("sub").join("b.txt"),
            base.join("sub").join("c.mp4"),
        ];
        for f in &files {
            fs::write(f, b"x").expect("write fixture");
        }
        let root = base.to_string_lossy().into_owned();
        let all = scan_root(&root, 0, true, false, 8);
        assert_eq!(
            all.total(),
            3,
            "recursive file kind includes images/videos/ordinary files"
        );
        let images = scan_root(&root, 2, true, false, 8);
        assert_eq!(images.total(), 1);
        let non_recursive = scan_root(&root, 0, false, false, 8);
        assert_eq!(non_recursive.total(), 1);
        let only_b = scan_root_selected(
            &root,
            0,
            true,
            false,
            8,
            Some(vec![files[1].to_string_lossy().into_owned()]),
            false,
        );
        assert_eq!(only_b.total(), 1, "selected path only");
        assert_eq!(only_b.items[0].name, "b.txt");
        assert!(
            files.iter().all(|f| f.exists()),
            "scan must never rename or delete"
        );
        let _ = fs::remove_dir_all(&base);
    }

    #[test]
    fn compute_plan_applies_text_rule_and_validates() {
        let stamp = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0);
        let base = std::env::temp_dir().join(format!(
            "filecat_gpui_plan_{}_{}",
            std::process::id(),
            stamp
        ));
        fs::create_dir_all(&base).expect("create temp tree");
        let names = ["IMG_0001.jpg", "IMG_0002.jpg"];
        for n in &names {
            fs::write(base.join(n), b"x").expect("write fixture");
        }
        let root = base.to_string_lossy().into_owned();
        let scan = scan_root(&root, 0, false, false, 8);
        assert_eq!(scan.total(), 2);
        let rule = rules::make_rule("replace", "IMG_", "P_", "");
        let plan = compute_plan(&scan.items, &[rule]);
        let mut got: Vec<String> = plan.iter().map(|p| p.new_name.clone()).collect();
        got.sort();
        assert_eq!(
            got,
            vec!["P_0001.jpg".to_string(), "P_0002.jpg".to_string()]
        );
        assert!(
            plan.iter().all(|p| p.status == "ok"),
            "both renamed names should validate: {:?}",
            plan.iter()
                .map(|p| (&p.status, &p.note))
                .collect::<Vec<_>>()
        );
        let num_rule = rules::make_rule("number", "1", "2", "prefix");
        let numbered = compute_plan(&scan.items, &[num_rule]);
        let mut nums: Vec<String> = numbered.iter().map(|p| p.new_name.clone()).collect();
        nums.sort();
        assert_eq!(
            nums,
            vec!["01IMG_0001.jpg".to_string(), "02IMG_0002.jpg".to_string()]
        );
        assert!(
            numbered.iter().all(|p| p.status == "ok"),
            "numbered names should validate"
        );
        let mut extra_num = rules::make_rule("number", "1", "2", "prefix");
        extra_num.extras.insert("step".into(), json!("2"));
        extra_num.extras.insert("scope".into(), json!("global"));
        extra_num.extras.insert("reverse".into(), json!("1"));
        let stepped = compute_plan(&scan.items, &[extra_num]);
        let mut stepped_names: Vec<String> = stepped.iter().map(|p| p.new_name.clone()).collect();
        stepped_names.sort();
        assert_eq!(
            stepped_names,
            vec!["01IMG_0002.jpg".to_string(), "03IMG_0001.jpg".to_string()],
            "number extras step=2, global scope, reverse=1 must take effect"
        );
        assert!(stepped.iter().all(|p| p.status == "ok"));
        let mut anchored = rules::make_rule("number", "1", "2", "before");
        anchored.charset = "_".into();
        let anchored_plan = compute_plan(&scan.items, &[anchored]);
        let mut anchored_names: Vec<String> =
            anchored_plan.iter().map(|p| p.new_name.clone()).collect();
        anchored_names.sort();
        assert_eq!(
            anchored_names,
            vec!["IMG01_0001.jpg".to_string(), "IMG02_0002.jpg".to_string()],
            "number before-anchor charset must control insertion point"
        );
        assert!(anchored_plan.iter().all(|p| p.status == "ok"));
        let mut ext_replace = crate::pages::workspace::default_rule("replace");
        ext_replace.a = "jpg".into();
        ext_replace.b = "png".into();
        let protected = compute_plan(&scan.items, &[ext_replace.clone()]);
        let mut protected_names: Vec<String> =
            protected.iter().map(|p| p.new_name.clone()).collect();
        protected_names.sort();
        assert_eq!(
            protected_names,
            vec!["IMG_0001.jpg".to_string(), "IMG_0002.jpg".to_string()],
            "skip_ext=true must protect the extension"
        );
        ext_replace.skip_ext = false;
        let touched = compute_plan(&scan.items, &[ext_replace]);
        let mut touched_names: Vec<String> = touched.iter().map(|p| p.new_name.clone()).collect();
        touched_names.sort();
        assert_eq!(
            touched_names,
            vec!["IMG_0001.png".to_string(), "IMG_0002.png".to_string()]
        );
        let mut cut = crate::pages::workspace::default_rule("cut");
        cut.b = "_".into();
        let dropped_sep = compute_plan(&scan.items, &[cut.clone()]);
        let mut dropped_names: Vec<String> =
            dropped_sep.iter().map(|p| p.new_name.clone()).collect();
        dropped_names.sort();
        assert_eq!(
            dropped_names,
            vec!["0001.jpg".to_string(), "0002.jpg".to_string()]
        );
        cut.keep_sep = true;
        let kept_sep = compute_plan(&scan.items, &[cut]);
        let mut kept_names: Vec<String> = kept_sep.iter().map(|p| p.new_name.clone()).collect();
        kept_names.sort();
        assert_eq!(
            kept_names,
            vec!["_0001.jpg".to_string(), "_0002.jpg".to_string()]
        );
        let extension_plan = compute_plan(
            &scan.items,
            &[crate::pages::workspace::default_rule("extension")],
        );
        let mut ext_names: Vec<String> =
            extension_plan.iter().map(|p| p.new_name.clone()).collect();
        ext_names.sort();
        assert_eq!(
            ext_names,
            vec!["IMG_0001.txt".to_string(), "IMG_0002.txt".to_string()]
        );
        assert!(extension_plan.iter().all(|p| p.status == "ok"));
        let renumber_plan = compute_plan(
            &scan.items,
            &[crate::pages::workspace::default_rule("renumber")],
        );
        let mut renumbered: Vec<String> =
            renumber_plan.iter().map(|p| p.new_name.clone()).collect();
        renumbered.sort();
        assert_eq!(
            renumbered,
            vec!["0001.jpg".to_string(), "0002.jpg".to_string()]
        );
        assert!(renumber_plan.iter().all(|p| p.status == "ok"));
        let random_rule = crate::pages::workspace::default_rule("randomize");
        let random_plan = compute_plan(&scan.items, &[random_rule.clone()]);
        assert!(
            random_plan
                .iter()
                .zip(names.iter())
                .all(|(p, old)| p.new_name != *old && p.status == "ok")
        );
        let random_again = compute_plan(&scan.items, &[random_rule]);
        assert_eq!(
            random_plan
                .iter()
                .map(|p| p.new_name.clone())
                .collect::<Vec<_>>(),
            random_again
                .iter()
                .map(|p| p.new_name.clone())
                .collect::<Vec<_>>(),
            "same path and default rule should generate deterministic random chunk"
        );
        let date_plan = compute_plan(
            &scan.items,
            &[crate::pages::workspace::default_rule("date_insert")],
        );
        assert!(date_plan.iter().zip(names.iter()).all(|(p, old)| {
            p.status == "ok"
                && p.new_name.len() > old.len()
                && p.new_name.contains('-')
                && p.new_name.ends_with(".jpg")
        }));
        let llm_rule = rules::make_rule("llm", "只留语义", "zh", "16");
        let llm_map: HashMap<String, String> = HashMap::from([
            ("IMG_0001".to_string(), "海边日落".to_string()),
            ("IMG_0002".to_string(), "会议纪要".to_string()),
        ]);
        let llm_plan = compute_plan_with_llm(
            &scan.items,
            &[llm_rule.clone()],
            &serde_json::Map::new(),
            Some(&llm_map),
        );
        let mut llm_names: Vec<String> = llm_plan.iter().map(|p| p.new_name.clone()).collect();
        llm_names.sort();
        assert_eq!(
            llm_names,
            vec!["会议纪要.jpg".to_string(), "海边日落.jpg".to_string()]
        );
        assert!(llm_plan.iter().all(|p| p.status == "ok"));
        let no_llm = compute_plan(&scan.items, &[llm_rule.clone()]);
        assert_eq!(
            no_llm
                .iter()
                .map(|p| p.new_name.clone())
                .collect::<Vec<_>>(),
            names.iter().map(|s| s.to_string()).collect::<Vec<_>>(),
            "llm rule without injected suggestions keeps original text"
        );
        let second_rule = rules::make_rule("llm", "更短的名字", "zh", "8");
        let per_rule: HashMap<String, HashMap<String, String>> = HashMap::from([
            (llm_rule.id.clone(), llm_map),
            (
                second_rule.id.clone(),
                HashMap::from([
                    ("IMG_0001".to_string(), "甲".to_string()),
                    ("IMG_0002".to_string(), "乙".to_string()),
                ]),
            ),
        ]);
        let per_rule_plan = compute_plan_with_llm_rules(
            &scan.items,
            &[second_rule.clone()],
            &serde_json::Map::new(),
            Some(&per_rule),
        );
        let mut per_rule_names: Vec<String> =
            per_rule_plan.iter().map(|p| p.new_name.clone()).collect();
        per_rule_names.sort();
        assert_eq!(
            per_rule_names,
            vec!["乙.jpg".to_string(), "甲.jpg".to_string()]
        );
        let first_rule_again = compute_plan_with_llm_rules(
            &scan.items,
            &[llm_rule],
            &serde_json::Map::new(),
            Some(&per_rule),
        );
        let mut first_again_names: Vec<String> = first_rule_again
            .iter()
            .map(|p| p.new_name.clone())
            .collect();
        first_again_names.sort();
        assert_eq!(
            first_again_names,
            vec!["会议纪要.jpg".to_string(), "海边日落.jpg".to_string()]
        );
        let prefix_rule = rules::make_rule("replace", "IMG_", "X_", "");
        let item_rule = rules::make_rule("llm", "精简", "zh", "16");
        let chain_for_call = [prefix_rule, item_rule.clone()];
        let spec = build_llm_call(
            &scan.items,
            &chain_for_call,
            1,
            &serde_json::Map::new(),
            None,
        )
        .expect("llm call spec");
        assert_eq!(
            spec.segments,
            vec!["X_0001".to_string(), "X_0002".to_string()]
        );
        assert_eq!(spec.style, namecat_core::llm::DEFAULT_STYLE);
        let item_suggestions: HashMap<usize, HashMap<String, String>> = HashMap::from([
            (
                0,
                HashMap::from([(spec.rule_id.clone(), "新的甲".to_string())]),
            ),
            (
                1,
                HashMap::from([(spec.rule_id.clone(), "新的乙".to_string())]),
            ),
        ]);
        let item_plan = compute_plan_with_item_llm(
            &scan.items,
            &chain_for_call,
            &serde_json::Map::new(),
            Some(&item_suggestions),
        );
        let mut item_names: Vec<String> = item_plan.iter().map(|p| p.new_name.clone()).collect();
        item_names.sort();
        assert_eq!(
            item_names,
            vec!["新的乙.jpg".to_string(), "新的甲.jpg".to_string()]
        );
        let mut overrides = serde_json::Map::new();
        overrides.insert("width".into(), json!(4));
        overrides.insert("start".into(), json!(1));
        let template_chain = vec![rules::make_rule("template", "{n}", "", "")];
        let preset_plan = compute_plan_with_options(&scan.items, &template_chain, &overrides);
        let mut formatted: Vec<String> = preset_plan.iter().map(|p| p.new_name.clone()).collect();
        formatted.sort();
        assert_eq!(
            formatted,
            vec!["0001.jpg".to_string(), "0002.jpg".to_string()]
        );
        assert!(
            names.iter().all(|n| base.join(n).exists()),
            "plan computation must not rename files"
        );
        let _ = fs::remove_dir_all(&base);
    }

    #[test]
    fn apply_plan_renames_writes_log_and_native_undo_restores() {
        let stamp = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0);
        let base = std::env::temp_dir().join(format!(
            "filecat_gpui_apply_{}_{}",
            std::process::id(),
            stamp
        ));
        let root_dir = base.join("data");
        let log_dir = base.join("logs");
        fs::create_dir_all(&root_dir).expect("create data dir");
        for n in ["IMG_0001.jpg", "IMG_0002.jpg"] {
            fs::write(root_dir.join(n), b"x").expect("write fixture");
        }
        let root = root_dir.to_string_lossy().into_owned();
        let logs = log_dir.to_string_lossy().into_owned();
        let scan = scan_root(&root, 0, false, false, 8);
        let chain = vec![rules::make_rule("replace", "IMG_", "P_", "")];
        let planned = compute_plan(&scan.items, &chain);
        let result = apply_plan(&root, &scan.items, &planned, &chain, &logs);
        assert_eq!(result.done, 2, "errors: {:?}", result.errors);
        assert_eq!(result.failed, 0);
        assert!(root_dir.join("P_0001.jpg").exists() && root_dir.join("P_0002.jpg").exists());
        assert!(!root_dir.join("IMG_0001.jpg").exists());
        assert!(result.warning.is_empty(), "warning: {}", result.warning);
        assert!(
            std::path::Path::new(&result.log_path).is_file(),
            "undo log should exist: {}",
            result.log_path
        );
        let mut progress = |_: usize, _: usize, _: &str| {};
        let undone = logs::undo(&result.log_path, &mut progress);
        assert_eq!(
            undone,
            Ok((true, Vec::new())),
            "native core undo should restore batch"
        );
        assert!(root_dir.join("IMG_0001.jpg").exists() && root_dir.join("IMG_0002.jpg").exists());
        assert!(!root_dir.join("P_0001.jpg").exists());
        let _ = fs::remove_dir_all(&base);
    }

    #[test]
    fn export_csv_has_bom_crlf_headers_and_real_plan_rows() {
        let stamp = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0);
        let base =
            std::env::temp_dir().join(format!("filecat_gpui_csv_{}_{}", std::process::id(), stamp));
        fs::create_dir_all(&base).expect("create temp dir");
        let root_dir = base.join("data");
        fs::create_dir_all(&root_dir).expect("create data dir");
        fs::write(root_dir.join("IMG_a,b.jpg"), b"1234").expect("write fixture");
        let root = root_dir.to_string_lossy().into_owned();
        let scan = scan_root(&root, 0, false, false, 8);
        let chain = vec![rules::make_rule("replace", "IMG_", "P_", "")];
        let planned = compute_plan(&scan.items, &chain);
        let out = base.join("清单.csv");
        export_csv(&out.to_string_lossy(), &scan.items, &planned).expect("export csv");
        let bytes = fs::read(&out).expect("read csv");
        assert!(
            bytes.starts_with(&[0xEF, 0xBB, 0xBF]),
            "must start with UTF-8 BOM"
        );
        let text = String::from_utf8(bytes[3..].to_vec()).expect("utf8");
        assert!(text.contains("\r\n"), "must use CRLF");
        assert!(
            text.lines()
                .next()
                .unwrap_or("")
                .contains("序号,类型,所在文件夹,原名称,新名称,状态,说明,大小(字节)")
        );
        assert!(text.contains("P_a,b.jpg") || text.contains("\"P_a,b.jpg\""));
        assert!(text.contains("待重命名"));
        let _ = fs::remove_dir_all(&base);
    }

    #[test]
    fn advanced_filter_parses_chinese_inputs_validates_depth_and_filters_real_scan() {
        let parsed = AdvancedScanFilter::from_inputs(
            "  IMG_ ",
            " 副本 ",
            "JPG，png .jpg; WEBP",
            " .tmp, log；TMP ",
            true,
            " 3 ",
        )
        .expect("valid advanced filter");
        assert_eq!(parsed.only_match, "IMG_");
        assert_eq!(parsed.exclude_match, "副本");
        assert_eq!(parsed.include_exts, vec![".jpg", ".png", ".webp"]);
        assert_eq!(parsed.exclude_exts, vec![".tmp", ".log"]);
        assert!(parsed.verify_content);
        assert_eq!(parsed.max_depth, Some(3));
        assert_eq!(parsed.active_count(), 6);
        for bad in ["0", "65", "-1", "abc"] {
            assert!(AdvancedScanFilter::from_inputs("", "", "", "", false, bad).is_err());
        }
        let empty =
            AdvancedScanFilter::from_inputs(" ", "", ",.", " ; ", false, "").expect("empty valid");
        assert_eq!(empty.active_count(), 0);
        assert_eq!(empty.max_depth, None);

        let stamp = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0);
        let base = std::env::temp_dir().join(format!(
            "filecat_gpui_advfilter_{}_{}",
            std::process::id(),
            stamp
        ));
        fs::create_dir_all(&base).expect("create temp dir");
        fs::write(base.join("IMG_keep.jpg"), b"fake-jpeg").expect("fixture");
        fs::write(base.join("IMG_skip.tmp"), b"tmp").expect("fixture");
        fs::write(base.join("IMG_copy.jpg"), b"fake-jpeg").expect("fixture");
        fs::write(base.join("other.png"), b"png").expect("fixture");
        let root = base.to_string_lossy().into_owned();
        let all = scan_root(&root, 0, false, false, 8);
        assert_eq!(all.total(), 4);
        let filter = AdvancedScanFilter::from_inputs("IMG_", "copy", "jpg;png", "tmp", false, "")
            .expect("filter");
        let hits = scan_root_selected_filtered(&root, 0, false, false, 8, None, false, &filter);
        assert_eq!(hits.total(), 1);
        assert_eq!(hits.items[0].name, "IMG_keep.jpg");
        for n in 1..=30 {
            fs::write(base.join(format!("IMG_{n:03}.jpg")), b"fake-jpeg").expect("fixture");
        }
        let digits = AdvancedScanFilter::from_inputs("IMG_00", "", "jpg", "", false, "").unwrap();
        assert_eq!(digits.only_match, "IMG_00");
        assert_eq!(digits.include_exts, vec![".jpg"]);
        let first_nine =
            scan_root_selected_filtered(&root, 0, true, false, 8, None, false, &digits);
        assert_eq!(first_nine.total(), 9, "IMG_001..IMG_009 共 9 个");
        let all_prefix =
            AdvancedScanFilter::from_inputs("IMG_0", "", "jpg", "", false, "").unwrap();
        assert_eq!(
            scan_root_selected_filtered(&root, 0, true, false, 8, None, false, &all_prefix).total(),
            30,
            "IMG_001..IMG_030 都含有子串 IMG_0"
        );
        // 名为 jpg 的文本夹具不是合法图片：内容校验必须跳过它。
        let bad_filter =
            AdvancedScanFilter::from_inputs("IMG_keep", "", "jpg", "", true, "").unwrap();
        let checked =
            scan_root_selected_filtered(&root, 0, true, false, 8, None, false, &bad_filter);
        assert_eq!(checked.total(), 0, "伪装扩展名的非图片文件应被内容校验跳过");
        let _ = fs::remove_dir_all(&base);
    }
}
