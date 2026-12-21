//! 文件重命名工作台（纯 Rust GPUI）：布局、令牌、文案与 Python `ui/pages/workspace.py` 对照。

use gpui::prelude::*;
use gpui::{AnyElement, Context, Entity, ExternalPaths, SharedString, Window, div, px, rgb, rgba};

use crate::app::FileCatApp;
use crate::backend::rename::{
    PlannedItem, compute_plan_with_item_llm, compute_plan_with_llm_rules, scan_root_selected,
};
use crate::input::TextInput;
use crate::theme::*;
use crate::widgets::*;
use gpui::App;
use namecat_core::presets::{self, Preset};
use namecat_core::rules::{self, Rule};
use namecat_core::scan::{self, ScanResult};
use serde_json::{Map, Value};

pub const ONLY_LABELS: [&str; 5] = [
    "所有文件类型",
    "仅文件夹",
    "仅图片",
    "仅视频",
    "图片 + 视频",
];

/// 参数 A 输入框的空值提示；仅影响展示，不参与算名。
pub fn rule_a_placeholder(kind: &str) -> &'static str {
    match kind {
        "llm" => "留空使用默认整理要求",
        "regex" => "正则表达式，如 \\d+",
        "remove_chars" => "要删除的字符集合，如 -_. ",
        "trim" => "要剥掉的字符，留空为空白",
        "template" => "{n} {name} {date:yyyy} …",
        "delete" => "要删除的文字",
        "replace" => "要查找的文字",
        "insert" => "prefix/suffix/before/after",
        "cut" => "keep / remove",
        "case" => "upper/lower/title/…",
        "hash" => "md5/sha256/md5_8…",
        "move" => "起始位置（1 起）",
        "slug" => "替换字符，默认 _",
        "randomize" => "随机串长度",
        "date_insert" => "yyyy-mm-dd",
        "zhconv" => "s2t 或 t2s",
        "extension" => "如 .txt",
        "collapse" => "要合并的字符，如空格",
        "translit" => "（无需参数）",
        "pad_numbers" => "补零宽度",
        _ => "输入参数…",
    }
}

#[derive(Clone, Debug)]
pub struct PendingPresetDelete {
    pub name: String,
    pub builtin: bool,
    pub path: String,
}

/// 多个绝对路径的公共祖先目录；跨盘符/无公共父级返回 None。
fn common_ancestor(parts: &[std::path::PathBuf]) -> Option<std::path::PathBuf> {
    let mut iter = parts.iter();
    let mut prefix = iter.next()?.clone();
    for path in iter {
        while !path.starts_with(&prefix) {
            if !prefix.pop() {
                return None;
            }
        }
    }
    if prefix.as_os_str().is_empty() {
        None
    } else {
        Some(prefix)
    }
}

/// 与 Python `engine_adapter.new_rule` 对齐的默认参数：含各 kind 的 a/b/c 默认、
/// 编号 extras 以及「默认不作用于扩展名」开关。
pub fn default_rule(kind: &str) -> Rule {
    let (a, b, c) = match kind {
        "cut" => ("keep", "-", "after"),
        "ext_fix" => ("keep", "", ""),
        "insert" => ("suffix", "", "补充"),
        "number" => ("1", "", "prefix"),
        "renumber" => ("1", "4", ""),
        "template" => ("{n}", "", ""),
        "case" => ("lower", "", ""),
        "zhconv" => ("s2t", "", ""),
        "pad_numbers" => ("3", "", ""),
        "hash" => ("md5", "8", "suffix"),
        "move" => ("1", "2", "1"),
        "randomize" => ("8", "", "prefix"),
        "date_insert" => ("yyyy-mm-dd", "", "suffix"),
        "slug" => ("_", "", ""),
        "extension" => (".txt", "", ""),
        "collapse" => (" ", "", ""),
        _ => ("", "", ""),
    };
    let mut rule = rules::make_rule(kind, a, b, c);
    if matches!(kind, "number" | "renumber") {
        rule.extras.insert("step".into(), Value::String("1".into()));
        rule.extras.insert(
            "scope".into(),
            Value::String(
                if kind == "renumber" {
                    "folder"
                } else {
                    "global"
                }
                .into(),
            ),
        );
        rule.extras
            .insert("reverse".into(), Value::String(String::new()));
    }
    // KIND_FLAGS 中不支持 skip_ext 的 kind：template/llm/extension/renumber/ext_fix。
    rule.skip_ext = !matches!(
        kind,
        "template" | "llm" | "extension" | "renumber" | "ext_fix"
    );
    if kind == "llm" {
        rule.extras
            .insert("instruction".into(), Value::String(String::new()));
        rule.extras
            .insert("lang".into(), Value::String("zh".into()));
        rule.extras
            .insert("max_len".into(), Value::String("24".into()));
        rule.extras
            .insert("style".into(), Value::String("natural".into()));
    }
    rule
}

/// 启用的 LLM 规则参数签名；变化后旧建议必须作废。
pub fn llm_chain_signature(chain: &[Rule]) -> Option<String> {
    let mut parts = Vec::new();
    for rule in chain.iter().filter(|r| r.kind == "llm" && r.enabled) {
        let pick = |key: &str, default: &str| {
            rule.extras
                .get(key)
                .and_then(Value::as_str)
                .filter(|v| !v.is_empty())
                .unwrap_or(default)
                .to_string()
        };
        parts.push(format!(
            "{}|{}|{}|{}|{}",
            rule.id,
            pick("instruction", ""),
            pick("lang", "zh"),
            pick("max_len", "24"),
            pick("style", "natural")
        ));
    }
    if parts.is_empty() {
        None
    } else {
        Some(parts.join(";;"))
    }
}

/// 完整解析上下文指纹：除 LLM 参数外，还包含整条规则链（前缀/selector/charset/
/// occurrence/extras）、计划覆盖与扫描条目。任一变化旧建议都必须重新解析。
pub fn llm_context_signature(
    chain: &[Rule],
    plan_overrides: &Map<String, Value>,
    items: &[namecat_core::scan::ScanItem],
) -> Option<String> {
    use std::hash::{Hash, Hasher};
    let base = llm_chain_signature(chain)?;
    let mut hasher = std::collections::hash_map::DefaultHasher::new();
    for rule in chain {
        serde_json::to_string(&rules::to_dict(rule))
            .unwrap_or_default()
            .hash(&mut hasher);
    }
    serde_json::to_string(plan_overrides)
        .unwrap_or_default()
        .hash(&mut hasher);
    for it in items {
        it.path.hash(&mut hasher);
        it.name.hash(&mut hasher);
        it.kind.hash(&mut hasher);
        it.is_dir.hash(&mut hasher);
    }
    Some(format!("{}#{:016x}", base, hasher.finish()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dropped_paths_deduplicate_and_filter_invalid_small_sets() {
        let base = std::env::temp_dir().join(format!("filecat_gpui_drop_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&base);
        std::fs::create_dir_all(&base).expect("temp");
        let file = base.join("sample.txt");
        std::fs::write(&file, b"x").expect("write");
        let dup = dedup_drop_paths(&[file.clone(), file.clone()]);
        assert_eq!(dup, vec![file.clone()]);
        assert!(drop_items_exist(&dup));
        let missing = base.join("missing.txt");
        let mut mixed = dup.clone();
        mixed.push(missing);
        assert!(drop_items_exist(&mixed));
        mixed.retain(|p| p.exists());
        assert_eq!(mixed, vec![file]);
        let _ = std::fs::remove_dir_all(&base);
    }

    #[test]
    fn default_rules_match_python_parameters_and_skip_ext() {
        let number = default_rule("number");
        assert_eq!(
            (number.a.as_str(), number.b.as_str(), number.c.as_str()),
            ("1", "", "prefix")
        );
        assert_eq!(number.extras.get("step").and_then(Value::as_str), Some("1"));
        assert_eq!(
            number.extras.get("scope").and_then(Value::as_str),
            Some("global")
        );
        assert!(number.skip_ext);
        let renumber = default_rule("renumber");
        assert_eq!((renumber.a.as_str(), renumber.b.as_str()), ("1", "4"));
        assert_eq!(
            renumber.extras.get("scope").and_then(Value::as_str),
            Some("folder")
        );
        assert!(!renumber.skip_ext);
        let template = default_rule("template");
        assert_eq!(template.a, "{n}");
        assert!(!template.skip_ext);
        assert!(default_rule("replace").skip_ext);
        assert!(!default_rule("extension").skip_ext);
        assert_eq!(default_rule("extension").a, ".txt");
        assert_eq!(default_rule("randomize").a, "8");
        assert_eq!(default_rule("date_insert").c, "suffix");
        assert_eq!(TEXT_RULE_KINDS.len(), 24);
        assert!(TEXT_RULE_KINDS.contains(&"llm"));
        let mut llm = default_rule("llm");
        assert!(!llm.skip_ext);
        assert_eq!(llm.extras.get("lang").and_then(Value::as_str), Some("zh"));
        assert_eq!(
            llm.extras.get("max_len").and_then(Value::as_str),
            Some("24")
        );
        assert_eq!(
            llm.extras.get("style").and_then(Value::as_str),
            Some("natural")
        );
        let first = llm_chain_signature(&[llm.clone()]).expect("enabled llm signature");
        llm.extras
            .insert("style".into(), Value::String("concise".into()));
        assert_ne!(
            first,
            llm_chain_signature(&[llm.clone()]).expect("style signature"),
            "style change must invalidate cached suggestions"
        );
        llm.extras
            .insert("instruction".into(), Value::String("只留地名".into()));
        let second = llm_chain_signature(&[llm.clone()]).expect("changed signature");
        assert_ne!(
            first, second,
            "instruction change must invalidate cached suggestions"
        );
        let ctx_a = llm_context_signature(&[llm.clone()], &Map::new(), &[]).expect("context");
        let mut selector_changed = llm.clone();
        selector_changed.selector = "after".into();
        assert_ne!(
            Some(ctx_a.clone()),
            llm_context_signature(&[selector_changed], &Map::new(), &[]),
            "selector/prefix context change must invalidate cached suggestions"
        );
        let mut overrides = Map::new();
        overrides.insert("width".into(), serde_json::json!(4));
        assert_ne!(
            Some(ctx_a.clone()),
            llm_context_signature(&[llm.clone()], &overrides, &[]),
            "plan overrides change must invalidate cached suggestions"
        );
        llm.enabled = false;
        assert!(llm_chain_signature(&[llm]).is_none());
    }

    #[test]
    fn placeholders_follow_rule_kind_and_llm_does_not_say_find_text() {
        assert_eq!(rule_a_placeholder("llm"), "留空使用默认整理要求");
        assert_eq!(rule_a_placeholder("replace"), "要查找的文字");
        assert_eq!(rule_a_placeholder("regex"), "正则表达式，如 \\d+");
        assert_ne!(rule_a_placeholder("llm"), rule_a_placeholder("replace"));
        assert_eq!(rule_a_placeholder("unknown"), "输入参数…");
        for kind in rules::RULE_KINDS {
            assert!(
                !rule_a_placeholder(kind.id).is_empty(),
                "kind {} should have a hint",
                kind.id
            );
        }
    }

    #[test]
    fn rule_picker_lists_every_registered_kind_once_including_all_24_labels() {
        let mut listed: Vec<&str> = RULE_PICKER_GROUPS
            .iter()
            .flat_map(|(_, kinds)| kinds.iter().copied())
            .collect();
        assert_eq!(listed.len(), 24, "选择器必须列出全部 24 种规则");
        listed.sort_unstable();
        listed.dedup();
        assert_eq!(listed.len(), 24, "选择器不能重复或漏列规则");
        let mut expected: Vec<&str> = rules::RULE_KINDS.iter().map(|k| k.id).collect();
        expected.sort_unstable();
        assert_eq!(listed, expected, "选择器分组必须与核心规则注册表一致");
        for kind in &listed {
            assert!(
                rules::rule_kind_text(kind).is_some(),
                "{kind} 应有中文显示名"
            );
        }
    }

    #[test]
    fn rule_picker_adds_any_kind_and_replaces_selected_without_touching_others() {
        let mut chain: Vec<Rule> = Vec::new();
        let mut selected = None;
        assert!(apply_rule_pick(
            &mut chain,
            &mut selected,
            RulePickerMode::Add,
            "regex"
        ));
        assert_eq!(selected, Some(0));
        assert_eq!(chain.len(), 1);
        assert_eq!(chain[0].kind, "regex");

        assert!(apply_rule_pick(
            &mut chain,
            &mut selected,
            RulePickerMode::Add,
            "number"
        ));
        assert_eq!(selected, Some(1));
        assert_eq!(chain.len(), 2);
        assert_eq!(chain[1].kind, "number");
        let untouched_id = chain[0].id.clone();

        assert!(apply_rule_pick(
            &mut chain,
            &mut selected,
            RulePickerMode::Replace(0),
            "llm"
        ));
        assert_eq!(selected, Some(0));
        assert_eq!(chain.len(), 2, "替换类型不能增删规则数量");
        assert_eq!(chain[0].kind, "llm");
        assert_ne!(chain[0].id, untouched_id);
        assert_eq!(chain[1].kind, "number", "未选中的规则必须保持原样");

        assert!(!apply_rule_pick(
            &mut chain,
            &mut selected,
            RulePickerMode::Replace(99),
            "trim"
        ));
        assert!(!apply_rule_pick(
            &mut chain,
            &mut selected,
            RulePickerMode::Add,
            "not_a_rule"
        ));
        assert_eq!(chain.len(), 2);
        assert_eq!(selected, Some(0));
    }
}

/// 拖入路径按 Python `os.path.normcase` 口径去重（Windows 下大小写与分隔符归一）。
fn dedup_drop_paths(raw: &[std::path::PathBuf]) -> Vec<std::path::PathBuf> {
    let mut seen = std::collections::HashSet::new();
    let mut out = Vec::new();
    for path in raw {
        let key = if cfg!(windows) {
            path.to_string_lossy().replace('/', "\\").to_lowercase()
        } else {
            path.to_string_lossy().into_owned()
        };
        if seen.insert(key) {
            out.push(path.clone());
        }
    }
    out
}

/// 与 Python add_paths 一致的桶采样：≤64 逐项验存在；更多时只看前后各 8 个样本。
fn drop_items_exist(items: &[std::path::PathBuf]) -> bool {
    if items.len() <= 64 {
        return items.iter().any(|p| p.exists());
    }
    items
        .iter()
        .take(8)
        .chain(items.iter().rev().take(8))
        .any(|p| p.exists())
}

/// 原生属性面板已开放的规则（a/b/c 三个字段即可配置；编号/模板已接纯 Rust NameCtx）。
pub const TEXT_RULE_KINDS: [&str; 24] = [
    "replace",
    "delete",
    "remove_chars",
    "regex",
    "case",
    "trim",
    "collapse",
    "zhconv",
    "filename_clean",
    "number",
    "template",
    "insert",
    "cut",
    "hash",
    "move",
    "slug",
    "translit",
    "ext_fix",
    "pad_numbers",
    "renumber",
    "randomize",
    "date_insert",
    "extension",
    "llm",
];

/// 「添加规则」选择器的分组；覆盖核心注册表的全部 24 种规则，每组内顺序即展示顺序。
pub const RULE_PICKER_GROUPS: [(&str, &[&str]); 6] = [
    (
        "增删与替换",
        &["insert", "delete", "remove_chars", "replace", "regex"],
    ),
    ("切取", &["cut"]),
    (
        "修饰与规范化",
        &[
            "case",
            "trim",
            "collapse",
            "slug",
            "translit",
            "zhconv",
            "filename_clean",
            "move",
            "pad_numbers",
        ],
    ),
    (
        "编号、随机与日期",
        &["number", "renumber", "randomize", "date_insert"],
    ),
    (
        "模板、哈希与扩展名",
        &["template", "hash", "ext_fix", "extension"],
    ),
    ("智能", &["llm"]),
];

/// 规则选择器的用途：新增一条规则，或替换当前选中规则的类型（参数重置为该类型默认值）。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RulePickerMode {
    Add,
    Replace(usize),
}

/// 应用一次规则类型选择；未知类型或失效的替换索引不修改规则链。
pub fn apply_rule_pick(
    rules: &mut Vec<Rule>,
    selected: &mut Option<usize>,
    mode: RulePickerMode,
    kind: &str,
) -> bool {
    if rules::rule_kind_text(kind).is_none() {
        return false;
    }
    match mode {
        RulePickerMode::Add => {
            let idx = rules.len();
            rules.push(default_rule(kind));
            *selected = Some(idx);
        }
        RulePickerMode::Replace(idx) => {
            let Some(slot) = rules.get_mut(idx) else {
                return false;
            };
            *slot = default_rule(kind);
            *selected = Some(idx);
        }
    }
    true
}

pub struct WorkspacePage {
    pub root: String,
    pub path_input: Entity<TextInput>,
    pub only_idx: usize,
    pub recursive: bool,
    pub include_hidden: bool,
    pub scanned: usize,
    pub sort_idx: usize,
    pub scan_result: Option<ScanResult>,
    pub rules: Vec<Rule>,
    pub selected_rule: Option<usize>,
    pub rule_picker: Option<RulePickerMode>,
    pub plan: Option<Vec<PlannedItem>>,
    pub unchecked: std::collections::HashSet<usize>,
    pub drop_selected: Option<Vec<String>>,
    pub drop_strict: bool,
    pub rule_a_input: Entity<TextInput>,
    pub rule_b_input: Entity<TextInput>,
    pub rule_c_input: Entity<TextInput>,
    pub rule_step_input: Entity<TextInput>,
    pub rule_scope_input: Entity<TextInput>,
    pub rule_reverse_input: Entity<TextInput>,
    pub rule_selector_input: Entity<TextInput>,
    pub rule_charset_input: Entity<TextInput>,
    pub rule_occurrence_input: Entity<TextInput>,
    pub rule_style_input: Entity<TextInput>,
    pub presets_open: bool,
    pub plan_overrides: Map<String, Value>,
    pub preset_note: String,
    pub llm_mapping: Option<std::collections::HashMap<String, String>>,
    pub llm_by_rule: std::collections::HashMap<String, std::collections::HashMap<String, String>>,
    pub llm_item_by_rule:
        std::collections::HashMap<usize, std::collections::HashMap<String, String>>,
    pub llm_signature: Option<String>,
    pub llm_error: Option<String>,
    pub llm_running: bool,
    pub llm_has_result: bool,
    pub llm_generation: u64,
    /// 与后台精简线程共享的协作取消标记；新请求换新标记，旧线程只看自己的旧标记。
    pub llm_cancel: std::sync::Arc<std::sync::atomic::AtomicBool>,
    pub save_preset_open: bool,
    pub preset_name_input: Entity<TextInput>,
    pub rename_preset_path: Option<String>,
    pub rename_preset_input: Entity<TextInput>,
    pub rename_preset_note_input: Entity<TextInput>,
    pub rename_preset_builtin: bool,
    pub pending_preset_delete: Option<PendingPresetDelete>,
}

impl WorkspacePage {
    pub fn new(cx: &mut Context<FileCatApp>, root: String) -> Self {
        Self {
            path_input: cx
                .new(|cx| TextInput::new(cx, root.clone(), "选择要处理的文件夹…", 0.0, 36.0, 13.0)),
            root,
            only_idx: 0,
            recursive: true,
            include_hidden: false,
            scanned: 0,
            sort_idx: 8,
            scan_result: None,
            rules: Vec::new(),
            selected_rule: None,
            rule_picker: None,
            plan: None,
            unchecked: std::collections::HashSet::new(),
            drop_selected: None,
            drop_strict: false,
            rule_a_input: cx.new(|cx| TextInput::new(cx, "", "要查找的文字", 220.0, 30.0, 12.0)),
            rule_b_input: cx
                .new(|cx| TextInput::new(cx, "", "替换为（可留空）", 220.0, 30.0, 12.0)),
            rule_c_input: cx
                .new(|cx| TextInput::new(cx, "", "参数 C（部分规则使用）", 220.0, 30.0, 12.0)),
            rule_step_input: cx
                .new(|cx| TextInput::new(cx, "1", "步长，默认 1", 140.0, 30.0, 12.0)),
            rule_scope_input: cx.new(|cx| {
                TextInput::new(
                    cx,
                    "global",
                    "global/folder/kind/folder_kind",
                    200.0,
                    30.0,
                    12.0,
                )
            }),
            rule_reverse_input: cx
                .new(|cx| TextInput::new(cx, "0", "倒序 1，否 0", 120.0, 30.0, 12.0)),
            rule_selector_input: cx.new(|cx| {
                TextInput::new(
                    cx,
                    "text",
                    "text/after/before/from/until/range",
                    220.0,
                    30.0,
                    12.0,
                )
            }),
            rule_charset_input: cx
                .new(|cx| TextInput::new(cx, "", "选择器字符 / 编号锚点", 180.0, 30.0, 12.0)),
            rule_occurrence_input: cx
                .new(|cx| TextInput::new(cx, "1", "第几次出现，默认 1", 120.0, 30.0, 12.0)),
            rule_style_input: cx.new(|cx| {
                TextInput::new(cx, "natural", "natural / concise / …", 160.0, 30.0, 12.0)
            }),
            presets_open: false,
            plan_overrides: Map::new(),
            preset_note: String::new(),
            llm_mapping: None,
            llm_by_rule: std::collections::HashMap::new(),
            llm_item_by_rule: std::collections::HashMap::new(),
            llm_signature: None,
            llm_error: None,
            llm_running: false,
            llm_has_result: false,
            llm_generation: 0,
            llm_cancel: std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false)),
            save_preset_open: false,
            preset_name_input: cx
                .new(|cx| TextInput::new(cx, "我的预设", "预设名称", 320.0, 32.0, 13.0)),
            rename_preset_path: None,
            rename_preset_input: cx
                .new(|cx| TextInput::new(cx, "", "新的预设名称", 320.0, 32.0, 13.0)),
            rename_preset_note_input: cx
                .new(|cx| TextInput::new(cx, "", "预设说明（可留空）", 320.0, 32.0, 13.0)),
            rename_preset_builtin: false,
            pending_preset_delete: None,
        }
    }

    fn toolbar(&self, cx: &mut Context<FileCatApp>) -> AnyElement {
        let row1 = div()
            .flex()
            .items_center()
            .gap(px(8.0))
            .child(
                div()
                    .flex_1()
                    .min_w(px(0.0))
                    .h(px(36.0))
                    .flex()
                    .items_center()
                    .gap(px(8.0))
                    .px(px(10.0))
                    .rounded(px(5.0))
                    .border(px(1.0))
                    .border_color(rgb(LINE2))
                    .bg(rgb(WHITE))
                    .child(icon("folder", T3, 15.0))
                    .child(self.path_input.clone()),
            )
            .child(
                button("ws-pick", "选择目录…", ButtonKind::Normal, None, false).on_click(
                    cx.listener(
                        |this: &mut FileCatApp, _: &gpui::ClickEvent, _window: &mut Window, cx| {
                            if let Some(dir) = rfd::FileDialog::new().pick_folder() {
                                let root = dir.to_string_lossy().into_owned();
                                this.workspace.root = root.clone();
                                this.workspace.scan_result = None;
                                this.workspace.scanned = 0;
                                this.status_path = root.clone().into();
                                this.status = "已选择目录，等待扫描".into();
                                crate::backend::prefs::save_last_root(&root);
                                this.workspace.path_input.update(cx, |input, cx| {
                                    input.set_text(root.clone(), cx);
                                });
                                cx.notify();
                            }
                        },
                    ),
                ),
            )
            .child(
                button("ws-scan", "开始扫描", ButtonKind::Cta, Some("scan"), false).on_click(
                    cx.listener(
                        |this: &mut FileCatApp, _: &gpui::ClickEvent, _window: &mut Window, cx| {
                            this.workspace.root =
                                this.workspace.path_input.read(cx).text().trim().to_string();
                            this.workspace.scan();
                            if !this.workspace.rules.is_empty() {
                                this.workspace.recompute(cx);
                            }
                            this.status = if this.workspace.root.trim().is_empty() {
                                "请先选择要处理的文件夹".into()
                            } else {
                                format!("已扫描 {} 项", this.workspace.scanned).into()
                            };
                            this.start_workspace_llm(cx);
                            cx.notify();
                        },
                    ),
                ),
            );

        let only =
            select_box("ws-only", ONLY_LABELS[self.only_idx], 148.0, 32.0).on_click(cx.listener(
                |this: &mut FileCatApp, _: &gpui::ClickEvent, _window: &mut Window, cx| {
                    this.workspace.only_idx = (this.workspace.only_idx + 1) % ONLY_LABELS.len();
                    this.workspace.scan_result = None;
                    this.workspace.scanned = 0;
                    cx.notify();
                },
            ));
        let recursive = div()
            .id("ws-recursive")
            .flex()
            .flex_none()
            .items_center()
            .gap(px(6.0))
            .cursor_pointer()
            .on_click(cx.listener(
                |this: &mut FileCatApp, _: &gpui::ClickEvent, _window: &mut Window, cx| {
                    this.workspace.recursive = !this.workspace.recursive;
                    this.workspace.scan_result = None;
                    this.workspace.scanned = 0;
                    cx.notify();
                },
            ))
            .child(checkbox(self.recursive))
            .child(text("包含子文件夹", 12.0, T1, false));
        let hidden = div()
            .id("ws-hidden")
            .flex()
            .flex_none()
            .items_center()
            .gap(px(6.0))
            .cursor_pointer()
            .on_click(cx.listener(
                |this: &mut FileCatApp, _: &gpui::ClickEvent, _window: &mut Window, cx| {
                    this.workspace.include_hidden = !this.workspace.include_hidden;
                    this.workspace.scan_result = None;
                    this.workspace.scanned = 0;
                    cx.notify();
                },
            ))
            .child(checkbox(self.include_hidden))
            .child(text("包含隐藏项", 12.0, T1, false));
        let advanced = div()
            .id("ws-advanced")
            .flex()
            .flex_none()
            .items_center()
            .gap(px(4.0))
            .cursor_pointer()
            .hover(|s| s.opacity(0.75))
            .child(text("高级筛选", 12.0, T2, false))
            .child(icon("right", T2, 12.0));

        let row2 = div()
            .flex()
            .items_center()
            .gap(px(16.0))
            .child(only)
            .child(recursive)
            .child(hidden)
            .child(advanced)
            .child(div().flex_1())
            .child(text(format!("已扫描 {} 项", self.scanned), 11.0, T3, false));

        div()
            .flex_none()
            .flex()
            .flex_col()
            .gap(px(12.0))
            .p(px(14.0))
            .pb(px(12.0))
            .bg(rgb(WHITE))
            .border(px(1.0))
            .border_color(rgb(LINE))
            .rounded(px(R_CARD))
            .child(row1)
            .child(row2)
            .into_any_element()
    }

    fn rules(&self, cx: &mut Context<FileCatApp>) -> AnyElement {
        let rules_card = div()
            .flex_1()
            .min_w(px(0.0))
            .flex()
            .flex_col()
            .p(px(12.0))
            .gap(px(8.0))
            .bg(rgb(WHITE))
            .border(px(1.0))
            .border_color(rgb(LINE))
            .rounded(px(R_CARD))
            .child(
                div()
                    .h(px(26.0))
                    .flex_none()
                    .flex()
                    .items_center()
                    .gap(px(8.0))
                    .child(text("规则链", 13.0, T1, false))
                    .child(badge(format!("{} 条", self.rules.len()), Tone::Muted))
                    .child(div().flex_1())
                    .child(
                        button(
                            "ws-add-rule",
                            "添加规则",
                            ButtonKind::SmBrand,
                            Some("plus"),
                            false,
                        )
                        .on_click(cx.listener(
                            |this: &mut FileCatApp,
                             _: &gpui::ClickEvent,
                             _window: &mut Window,
                             cx| {
                                this.workspace.rule_picker = Some(RulePickerMode::Add);
                                cx.notify();
                            },
                        )),
                    ),
            )
            .child(if self.rules.is_empty() {
                div()
                    .flex_1()
                    .min_h(px(0.0))
                    .flex()
                    .flex_col()
                    .bg(rgb(0xF7F7F7))
                    .border(px(1.0))
                    .border_color(rgb(LINE))
                    .rounded(px(8.0))
                    .child(empty_state(
                        "doc",
                        "还没有规则",
                        "点右上角「添加规则」，或从预设加载一组规则。",
                    ))
                    .into_any_element()
            } else {
                div()
                    .id("ws-rule-list")
                    .flex_1()
                    .min_h(px(0.0))
                    .overflow_y_scroll()
                    .flex()
                    .flex_col()
                    .gap(px(4.0))
                    .p(px(6.0))
                    .bg(rgb(0xF7F7F7))
                    .border(px(1.0))
                    .border_color(rgb(LINE))
                    .rounded(px(8.0))
                    .children(self.rules.iter().enumerate().map(|(i, rule)| {
                        let selected = self.selected_rule == Some(i);
                        let title = rules::rule_kind_text(&rule.kind).unwrap_or("规则");
                        let desc = rules::describe(rule);
                        div()
                            .id(SharedString::from(format!("ws-rule-{i}")))
                            .h(px(36.0))
                            .flex_none()
                            .flex()
                            .items_center()
                            .gap(px(8.0))
                            .px(px(8.0))
                            .rounded(px(R_SM))
                            .bg(rgb(if selected { BRAND_SOFT } else { WHITE }))
                            .cursor_pointer()
                            .hover(|s| s.bg(rgb(BRAND_SOFT_HI)))
                            .on_click(cx.listener(
                                move |this: &mut FileCatApp,
                                      _: &gpui::ClickEvent,
                                      _window: &mut Window,
                                      cx| {
                                    this.workspace.selected_rule = Some(i);
                                    this.workspace.sync_rule_fields(cx);
                                    cx.notify();
                                },
                            ))
                            .child(
                                div()
                                    .id(SharedString::from(format!("ws-rule-en-{i}")))
                                    .cursor_pointer()
                                    .on_click(cx.listener(
                                        move |this: &mut FileCatApp,
                                              _: &gpui::ClickEvent,
                                              _window: &mut Window,
                                              cx| {
                                            if let Some(r) = this.workspace.rules.get_mut(i) {
                                                r.enabled = !r.enabled;
                                                this.workspace.plan = None;
                                            }
                                            cx.notify();
                                        },
                                    ))
                                    .child(checkbox(rule.enabled)),
                            )
                            .child(text(format!("{}", i + 1), 11.0, T3, false))
                            .child(text(title, 12.0, if rule.enabled { T1 } else { T3 }, false))
                            .child(
                                div()
                                    .flex_1()
                                    .min_w(px(0.0))
                                    .overflow_hidden()
                                    .whitespace_nowrap()
                                    .text_ellipsis()
                                    .font_family(FONT)
                                    .text_size(px(11.0))
                                    .text_color(rgb(T2))
                                    .child(desc),
                            )
                            .child(
                                div()
                                    .id(SharedString::from(format!("ws-rule-up-{i}")))
                                    .cursor_pointer()
                                    .hover(|s| s.opacity(0.65))
                                    .on_click(cx.listener(
                                        move |this: &mut FileCatApp,
                                              _: &gpui::ClickEvent,
                                              _window: &mut Window,
                                              cx| {
                                            cx.stop_propagation();
                                            this.workspace.move_rule(i, -1, cx);
                                            cx.notify();
                                        },
                                    ))
                                    .child(icon("up", T3, 13.0)),
                            )
                            .child(
                                div()
                                    .id(SharedString::from(format!("ws-rule-down-{i}")))
                                    .cursor_pointer()
                                    .hover(|s| s.opacity(0.65))
                                    .on_click(cx.listener(
                                        move |this: &mut FileCatApp,
                                              _: &gpui::ClickEvent,
                                              _window: &mut Window,
                                              cx| {
                                            cx.stop_propagation();
                                            this.workspace.move_rule(i, 1, cx);
                                            cx.notify();
                                        },
                                    ))
                                    .child(icon("arrdown", T3, 13.0)),
                            )
                            .child(
                                div()
                                    .id(SharedString::from(format!("ws-rule-copy-{i}")))
                                    .cursor_pointer()
                                    .hover(|s| s.opacity(0.65))
                                    .on_click(cx.listener(
                                        move |this: &mut FileCatApp,
                                              _: &gpui::ClickEvent,
                                              _window: &mut Window,
                                              cx| {
                                            cx.stop_propagation();
                                            this.workspace.clone_rule(i, cx);
                                            cx.notify();
                                        },
                                    ))
                                    .child(icon("copy", T3, 13.0)),
                            )
                            .child(
                                div()
                                    .id(SharedString::from(format!("ws-rule-del-{i}")))
                                    .cursor_pointer()
                                    .hover(|s| s.opacity(0.65))
                                    .on_click(cx.listener(
                                        move |this: &mut FileCatApp,
                                              _: &gpui::ClickEvent,
                                              _window: &mut Window,
                                              cx| {
                                            cx.stop_propagation();
                                            this.workspace.remove_rule(i, cx);
                                            cx.notify();
                                        },
                                    ))
                                    .child(icon("trash", T3, 13.0)),
                            )
                    }))
                    .into_any_element()
            });

        let props_card = div()
            .flex_1()
            .min_w(px(0.0))
            .flex()
            .flex_col()
            .p(px(12.0))
            .gap(px(10.0))
            .bg(rgb(WHITE))
            .border(px(1.0))
            .border_color(rgb(LINE))
            .rounded(px(R_CARD))
            .child(
                div()
                    .h(px(26.0))
                    .flex_none()
                    .flex()
                    .items_center()
                    .child(text("规则属性", 13.0, T1, false)),
            )
            .child(
                if let Some(rule) = self.selected_rule.and_then(|i| self.rules.get(i)) {
                    div()
                        .id("ws-rule-props")
                        .flex_1()
                        .min_h(px(0.0))
                        .overflow_y_scroll()
                        .flex()
                        .flex_col()
                        .gap(px(10.0))
                        .child(
                            select_box(
                                "ws-rule-kind",
                                rules::rule_kind_text(&rule.kind).unwrap_or("规则"),
                                180.0,
                                30.0,
                            )
                            .on_click(cx.listener(
                                |this: &mut FileCatApp, _: &gpui::ClickEvent, _window: &mut Window, cx| {
                                    let Some(i) = this.workspace.selected_rule else { return; };
                                    this.workspace.rule_picker =
                                        Some(RulePickerMode::Replace(i));
                                    cx.notify();
                                },
                            )),
                        )
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .gap(px(12.0))
                                .child(div().w(px(84.0)).flex_none().child(text(
                                    match rule.kind.as_str() {
                                        "replace" => "查找文字",
                                        "regex" => "正则表达式",
                                        "remove_chars" => "要删除的字符",
                                        "delete" => "要删除的文字",
                                        "case" => "upper/lower/…",
                                        "trim" => "要剥掉的字符",
                                        "collapse" => "要合并的字符",
                                        "zhconv" => "s2t / t2s",
                                        "number" => "起始值",
                                        "renumber" => "起始值",
                                        "randomize" => "随机串长度",
                                        "date_insert" => "日期风格",
                                        "extension" => "新扩展名",
                                        "llm" => "整理要求",
                                        "template" => "模板原文",
                                        "insert" => "位置 prefix/…",
                                        "cut" => "keep / remove",
                                        "hash" => "md5/sha256/…",
                                        "move" => "起始位置",
                                        "slug" => "替换成什么",
                                        _ => "参数 A",
                                    },
                                    12.0,
                                    T2,
                                    false,
                                )))
                                .child(self.rule_a_input.clone()),
                        )
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .gap(px(12.0))
                                .child(div().w(px(84.0)).flex_none().child(text(
                                    match rule.kind.as_str() {
                                        "filename_clean" | "template" | "date_insert" => "（不使用）",
                                        "number" => "补零宽度",
                                        "renumber" => "补零宽度",
                                        "randomize" => "字符集（默认0-9a-z）",
                                        "extension" => "remove/lower/upper",
                                        "llm" => "输出语言 zh/en…",
                                        "insert" => "锚点字符",
                                        "cut" => "分隔符",
                                        "hash" => "取前 N 位",
                                        "move" => "取几个字符",
                                        "pad_numbers" => "补零宽度",
                                        _ => "替换为 / 选项",
                                    },
                                    12.0,
                                    T2,
                                    false,
                                )))
                                .child(self.rule_b_input.clone()),
                        )
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .gap(px(12.0))
                                .child(div().w(px(84.0)).flex_none().child(text(
                                    match rule.kind.as_str() {
                                        "insert" => "要插入的文字",
                                        "cut" => "after / before",
                                        "hash" => "prefix / suffix",
                                        "move" => "插到第几位",
                                        "randomize" | "date_insert" => "位置 prefix/suffix",
                                        "extension" | "renumber" => "（不使用）",
                                        "llm" => "名字最大长度",
                                        _ => "参数 C（不使用）",
                                    },
                                    12.0,
                                    T2,
                                    false,
                                )))
                                .child(self.rule_c_input.clone()),
                        )
                        .when(matches!(rule.kind.as_str(), "number" | "renumber"), |d| {
                            d.child(
                                div()
                                    .flex()
                                    .items_center()
                                    .gap(px(12.0))
                                    .child(div().w(px(84.0)).flex_none().child(text("步长", 12.0, T2, false)))
                                    .child(self.rule_step_input.clone()),
                            )
                            .child(
                                div()
                                    .flex()
                                    .items_center()
                                    .gap(px(12.0))
                                    .child(div().w(px(84.0)).flex_none().child(text("编号范围", 12.0, T2, false)))
                                    .child(self.rule_scope_input.clone()),
                            )
                            .child(
                                div()
                                    .flex()
                                    .items_center()
                                    .gap(px(12.0))
                                    .child(div().w(px(84.0)).flex_none().child(text("倒序", 12.0, T2, false)))
                                    .child(self.rule_reverse_input.clone()),
                            )
                        })
                        .when(
                            !matches!(rule.kind.as_str(), "extension" | "ext_fix" | "number" | "renumber"),
                            |d| {
                                d.child(
                                    div()
                                        .flex()
                                        .items_center()
                                        .gap(px(12.0))
                                        .child(div().w(px(84.0)).flex_none().child(text("作用范围", 12.0, T2, false)))
                                        .child(self.rule_selector_input.clone()),
                                )
                            },
                        )
                        .when(!matches!(rule.kind.as_str(), "extension" | "ext_fix" | "renumber"), |d| {
                            d.child(
                                div()
                                    .flex()
                                    .items_center()
                                    .gap(px(12.0))
                                    .child(div().w(px(84.0)).flex_none().child(text(
                                        if rule.kind == "number" { "锚点字符" } else { "选择器字符" },
                                        12.0,
                                        T2,
                                        false,
                                    )))
                                    .child(self.rule_charset_input.clone()),
                            )
                        })
                        .when(!matches!(rule.kind.as_str(), "extension" | "ext_fix"), |d| {
                            d.child(
                                div()
                                    .flex()
                                    .items_center()
                                    .gap(px(12.0))
                                    .child(div().w(px(84.0)).flex_none().child(text("第几次", 12.0, T2, false)))
                                    .child(self.rule_occurrence_input.clone()),
                            )
                        })
                        .when(
                            !matches!(
                                rule.kind.as_str(),
                                "template" | "llm" | "extension" | "renumber" | "ext_fix"
                            ),
                            |d| {
                                d.child(
                                    div()
                                        .id("ws-rule-skip-ext")
                                        .flex()
                                        .items_center()
                                        .gap(px(8.0))
                                        .cursor_pointer()
                                        .on_click(cx.listener(
                                            |this: &mut FileCatApp, _: &gpui::ClickEvent, _window: &mut Window, cx| {
                                                let Some(i) = this.workspace.selected_rule else { return; };
                                                if let Some(r) = this.workspace.rules.get_mut(i) {
                                                    r.skip_ext = !r.skip_ext;
                                                    this.workspace.plan = None;
                                                }
                                                cx.notify();
                                            },
                                        ))
                                        .child(checkbox(rule.skip_ext))
                                        .child(text("不作用于扩展名（skip_ext）", 12.0, T1, false)),
                                )
                            },
                        )
                        .when(rule.kind == "cut", |d| {
                            d.child(
                                div()
                                    .id("ws-rule-keep-sep")
                                    .flex()
                                    .items_center()
                                    .gap(px(8.0))
                                    .cursor_pointer()
                                    .on_click(cx.listener(
                                        |this: &mut FileCatApp, _: &gpui::ClickEvent, _window: &mut Window, cx| {
                                            let Some(i) = this.workspace.selected_rule else { return; };
                                            if let Some(r) = this.workspace.rules.get_mut(i) {
                                                r.keep_sep = !r.keep_sep;
                                                this.workspace.plan = None;
                                            }
                                            cx.notify();
                                        },
                                    ))
                                    .child(checkbox(rule.keep_sep))
                                    .child(text("连同分隔符保留（keep_sep，仅 cut）", 12.0, T1, false)),
                            )
                        })
                        .when(rule.kind == "llm", |d| {
                            d.child(
                                div()
                                    .flex()
                                    .items_center()
                                    .gap(px(12.0))
                                    .child(div().w(px(84.0)).flex_none().child(text("名字风格", 12.0, T2, false)))
                                    .child(self.rule_style_input.clone()),
                            )
                        })
                        .child(text(
                            "已开放全部 24 种规则；LLM 精简的 A/B/C 为要求原文（留空用要求文件）/输出语言/最大长度，点「预览变更」后台请求；作用范围与选择器/锚点/第几次同步生效。",
                            11.0,
                            T3,
                            false,
                        ))
                        .into_any_element()
                } else {
                    empty_state(
                        "pencil",
                        "还没有选中规则",
                        "在左边点一条规则，这里就会展示它的参数。",
                    )
                    .into_any_element()
                },
            );

        div()
            .h(px(240.0))
            .flex_none()
            .flex()
            .gap(px(12.0))
            .child(rules_card)
            .child(props_card)
            .into_any_element()
    }

    fn preview(&self, cx: &mut Context<FileCatApp>) -> AnyElement {
        let modes = scan::sort_modes();
        let sort_label = modes
            .get(self.sort_idx)
            .map(|m| m.1)
            .unwrap_or("路径（先目录后名称）");
        let sort = select_box("ws-sort", sort_label, 200.0, 26.0).on_click(cx.listener(
            |this: &mut FileCatApp, _: &gpui::ClickEvent, _window: &mut Window, cx| {
                this.workspace.sort_idx = (this.workspace.sort_idx + 1) % scan::sort_modes().len();
                if this.workspace.scan_result.is_some() {
                    this.workspace.scan();
                }
                cx.notify();
            },
        ));
        let has_rows = self
            .scan_result
            .as_ref()
            .is_some_and(|r| !r.items.is_empty());
        let expand_btn = div()
            .id("ws-expand")
            .size(px(26.0))
            .flex_none()
            .flex()
            .items_center()
            .justify_center()
            .rounded(px(R_SM))
            .border(px(1.0))
            .border_color(rgb(LINE))
            .bg(rgb(WHITE))
            .cursor_pointer()
            .hover(|s| s.bg(rgb(S1)))
            .child(icon("expand", T1, 14.0));
        let head = div()
            .flex_none()
            .flex()
            .items_center()
            .gap(px(8.0))
            .py(px(7.0))
            .child(text("预览", 13.0, T1, false))
            .child(div().flex_1())
            .child(text("排序方式", 11.0, T2, false))
            .child(sort)
            .child(div().w(px(8.0)))
            .child(
                button(
                    "ws-all",
                    "全选",
                    ButtonKind::SmSoft,
                    Some("check_square"),
                    !has_rows,
                )
                .on_click(cx.listener(
                    |this: &mut FileCatApp, _: &gpui::ClickEvent, _window: &mut Window, cx| {
                        this.workspace.unchecked.clear();
                        cx.notify();
                    },
                )),
            )
            .child(
                button(
                    "ws-none",
                    "全不选",
                    ButtonKind::SmSoft,
                    Some("square"),
                    !has_rows,
                )
                .on_click(cx.listener(
                    |this: &mut FileCatApp, _: &gpui::ClickEvent, _window: &mut Window, cx| {
                        let n = this
                            .workspace
                            .scan_result
                            .as_ref()
                            .map(|r| r.items.len())
                            .unwrap_or(0);
                        this.workspace.unchecked = (0..n).collect();
                        cx.notify();
                    },
                )),
            )
            .child(expand_btn);

        let zone: AnyElement = if has_rows {
            self.table(cx)
        } else {
            div()
            .id("ws-dropzone")
            .flex_1()
            .min_h(px(0.0))
            .flex()
            .flex_col()
            .bg(rgb(0xF7F7F7))
            .border(px(1.0))
            .border_color(rgb(LINE))
            .rounded(px(8.0))
            .on_click(cx.listener(
                |this: &mut FileCatApp, _: &gpui::ClickEvent, _window: &mut Window, cx| {
                    this.workspace.scan_placeholder(cx);
                },
            ))
            .child(empty_state(
                "inbox",
                "拖入文件或文件夹开始",
                "把文件/文件夹拖到这里，或点工具栏的「选择目录…」。然后 F5 先扫描清单，再回来加规则。",
            ))
            .into_any_element()
        };

        div()
            .flex_1()
            .min_h(px(0.0))
            .flex()
            .flex_col()
            .px(px(12.0))
            .pb(px(12.0))
            .bg(rgb(WHITE))
            .border(px(1.0))
            .border_color(rgb(LINE))
            .rounded(px(R_CARD))
            .child(head)
            .child(zone)
            .into_any_element()
    }

    fn table(&self, cx: &mut Context<FileCatApp>) -> AnyElement {
        let Some(result) = self.scan_result.as_ref() else {
            return div().into_any_element();
        };
        let kind_text = |kind: &str| -> &'static str {
            match kind {
                "dir" => "文件夹",
                "image" => "图片",
                "video" => "视频",
                "file" => "文件",
                _ => "文件",
            }
        };
        let headers = [
            "",
            "序号",
            "类型",
            "原名称",
            "新名称",
            "所在文件夹",
            "状态",
            "说明",
        ];
        let mut head = div()
            .h(px(30.0))
            .flex_none()
            .flex()
            .items_center()
            .rounded(px(R_XS))
            .bg(rgb(S1));
        for (i, title) in headers.iter().enumerate() {
            let cell = match i {
                0 => div().w(px(34.0)).flex_none(),
                1 => div().w(px(56.0)).flex_none(),
                2 => div().w(px(74.0)).flex_none(),
                5 => div().w(px(200.0)).flex_none(),
                6 => div().w(px(104.0)).flex_none(),
                _ => div().flex_1().min_w(px(0.0)),
            };
            head = head.child(
                cell.h_full()
                    .flex()
                    .items_center()
                    .px(px(8.0))
                    .overflow_hidden()
                    .whitespace_nowrap()
                    .font_family(FONT)
                    .text_size(px(12.0))
                    .text_color(rgb(T2))
                    .child(*title),
            );
        }
        let root = self.root.trim().trim_end_matches(['\\', '/']).to_string();
        let rows = div()
            .id("ws-rows")
            .flex_1()
            .min_h(px(0.0))
            .w_full()
            .overflow_y_scroll()
            .children(result.items.iter().enumerate().map(|(i, it)| {
                let folder = std::path::Path::new(&it.path)
                    .parent()
                    .and_then(|p| p.strip_prefix(std::path::Path::new(&root)).ok())
                    .map(|rel| {
                        let s = rel.to_string_lossy().replace('/', "\\");
                        if s.is_empty() { ".".to_string() } else { s }
                    })
                    .unwrap_or_else(|| {
                        std::path::Path::new(&it.path)
                            .parent()
                            .map(|p| p.to_string_lossy().replace('/', "\\"))
                            .unwrap_or_default()
                    });
                let cell = |txt: String, color: u32, width: Option<f32>, flex: bool| {
                    let mut c = div()
                        .h_full()
                        .flex()
                        .items_center()
                        .px(px(8.0))
                        .flex_none()
                        .overflow_hidden()
                        .whitespace_nowrap()
                        .text_ellipsis()
                        .font_family(FONT)
                        .text_size(px(12.0))
                        .text_color(rgb(color))
                        .child(txt);
                    if flex {
                        c = c.flex_1().min_w(px(0.0));
                    }
                    if let Some(w) = width {
                        c = c.w(px(w)).flex_none();
                    }
                    c
                };
                div()
                    .id(SharedString::from(format!("ws-row-{i}")))
                    .h(px(34.0))
                    .w_full()
                    .flex()
                    .items_center()
                    .border_b(px(1.0))
                    .border_color(rgb(0xF0F0F0))
                    .hover(|s| s.bg(rgb(S1)))
                    .child(
                        div()
                            .id(SharedString::from(format!("ws-check-{i}")))
                            .w(px(34.0))
                            .flex_none()
                            .h_full()
                            .flex()
                            .items_center()
                            .justify_center()
                            .cursor_pointer()
                            .on_click(cx.listener(
                                move |this: &mut FileCatApp,
                                      _: &gpui::ClickEvent,
                                      _window: &mut Window,
                                      cx| {
                                    if !this.workspace.unchecked.remove(&i) {
                                        this.workspace.unchecked.insert(i);
                                    }
                                    cx.notify();
                                },
                            ))
                            .child(checkbox(!self.unchecked.contains(&i))),
                    )
                    .child(cell(format!("{:02}", i + 1), T2, Some(56.0), false))
                    .child(cell(kind_text(&it.kind).to_string(), T1, Some(74.0), false))
                    .child(cell(it.name.clone(), T1, None, true))
                    .child({
                        let planned = self.plan.as_ref().and_then(|p| p.get(i));
                        match planned {
                            Some(p) => cell(
                                p.new_name.clone(),
                                if p.status == "same" {
                                    T3
                                } else if p.status == "ok" {
                                    T1
                                } else {
                                    ERR
                                },
                                None,
                                true,
                            ),
                            None => cell("—".into(), T2, None, true),
                        }
                    })
                    .child(cell(folder, T2, Some(200.0), false))
                    .child({
                        let planned = self.plan.as_ref().and_then(|p| p.get(i));
                        let (label, color) = match planned.map(|p| p.status.as_str()) {
                            Some("ok") => ("待重命名", OK),
                            Some("same") => ("名称未变", T2),
                            Some("conflict") => ("冲突", WARN),
                            Some("error") => ("无效", ERR),
                            Some("skip") => ("已跳过", T3),
                            _ => ("已扫描", T2),
                        };
                        cell(label.into(), color, Some(104.0), false)
                    })
                    .child({
                        let planned = self.plan.as_ref().and_then(|p| p.get(i));
                        let note = planned
                            .map(|p| {
                                if p.note.is_empty() {
                                    if p.status == "ok" {
                                        "将按预览名落盘".to_string()
                                    } else {
                                        p.new_name.clone()
                                    }
                                } else {
                                    p.note.clone()
                                }
                            })
                            .unwrap_or_else(|| "尚未应用规则".into());
                        cell(note, T3, None, true)
                    })
            }));
        div()
            .flex_1()
            .min_h(px(0.0))
            .flex()
            .flex_col()
            .gap(px(0.0))
            .child(head)
            .child(hline(LINE))
            .child(rows)
            .into_any_element()
    }

    fn summary(&self, cx: &mut Context<FileCatApp>) -> AnyElement {
        let total = self.scan_result.as_ref().map(|r| r.total()).unwrap_or(0);
        let count = |st: &str| {
            self.plan
                .as_ref()
                .map(|p| p.iter().filter(|x| x.status == st).count())
                .unwrap_or(0)
        };
        let unchecked_ok = self
            .plan
            .as_ref()
            .map(|p| {
                p.iter()
                    .enumerate()
                    .filter(|(i, x)| x.status == "ok" && self.unchecked.contains(i))
                    .count()
            })
            .unwrap_or(0);
        let chips = div()
            .flex()
            .items_center()
            .gap(px(6.0))
            .child(chip("对象总数", total, Tone::Info))
            .child(chip(
                "待重命名",
                count("ok").saturating_sub(unchecked_ok),
                Tone::Ok,
            ))
            .child(chip("名称未变", count("same"), Tone::Muted))
            .child(chip("冲突", count("conflict"), Tone::Warn))
            .child(chip("无效", count("error"), Tone::Err))
            .child(chip("已跳过", count("skip") + unchecked_ok, Tone::Info));
        let preview = button("ws-preview", "预览变更", ButtonKind::Normal, None, false).on_click(
            cx.listener(
                |this: &mut FileCatApp, _: &gpui::ClickEvent, _window: &mut Window, cx| {
                    this.workspace.recompute(cx);
                    this.status = if this.workspace.plan.is_some() {
                        format!("预览已更新：{} 项", this.workspace.scanned).into()
                    } else {
                        "请先扫描，并至少添加一条规则".into()
                    };
                    this.start_workspace_llm(cx);
                    cx.notify();
                },
            ),
        );
        let cancel_llm = button(
            "ws-llm-cancel",
            if self.llm_running {
                "取消 LLM…"
            } else {
                "取消 LLM"
            },
            ButtonKind::Normal,
            None,
            !self.llm_running,
        )
        .on_click(cx.listener(
            |this: &mut FileCatApp, _: &gpui::ClickEvent, _window: &mut Window, cx| {
                if this.workspace.llm_running {
                    this.workspace
                        .llm_cancel
                        .store(true, std::sync::atomic::Ordering::Relaxed);
                    this.workspace.llm_generation = this.workspace.llm_generation.wrapping_add(1);
                    this.workspace.llm_running = false;
                    this.workspace.llm_has_result = false;
                    this.workspace.llm_error = Some("已取消等待 LLM 精简结果".into());
                    this.status = "已取消等待 LLM 精简（后台请求将在超时后结束）".into();
                    cx.notify();
                }
            },
        ));
        let ok_count = count("ok").saturating_sub(unchecked_ok);
        let skipped = count("conflict") + count("error") + count("skip") + unchecked_ok;
        let can_csv = self.plan.as_ref().is_some_and(|p| !p.is_empty());
        div()
            .h(px(50.0))
            .flex_none()
            .flex()
            .items_center()
            .gap(px(12.0))
            .px(px(12.0))
            .bg(rgb(WHITE))
            .border(px(1.0))
            .border_color(rgb(LINE))
            .rounded(px(R_CARD))
            .child(chips)
            .child(div().flex_1())
            .child(preview)
            .child(cancel_llm)
            .child(
                button("ws-csv", "导出 CSV", ButtonKind::Normal, None, !can_csv).on_click(
                    cx.listener(
                        |this: &mut FileCatApp, _: &gpui::ClickEvent, _window: &mut Window, cx| {
                            let Some(scan) = this.workspace.scan_result.as_ref() else {
                                return;
                            };
                            let Some(plan) = this.workspace.plan.as_ref() else {
                                return;
                            };
                            let picked = rfd::FileDialog::new()
                                .set_directory(&this.workspace.root)
                                .set_file_name("FileCat-重命名清单.csv")
                                .save_file();
                            if let Some(path) = picked {
                                let shown = path.to_string_lossy().into_owned();
                                this.status = match crate::backend::rename::export_csv(
                                    &shown,
                                    &scan.items,
                                    plan,
                                ) {
                                    Ok(()) => format!("已导出 CSV：{shown}").into(),
                                    Err(err) => format!("导出 CSV 失败：{err}").into(),
                                };
                                cx.notify();
                            }
                        },
                    ),
                ),
            )
            .child(
                button(
                    "ws-apply",
                    "执行重命名",
                    ButtonKind::Cta,
                    Some("play"),
                    ok_count == 0,
                )
                .on_click(cx.listener(
                    move |this: &mut FileCatApp, _: &gpui::ClickEvent, _window: &mut Window, cx| {
                        this.pending_apply = Some(crate::app::PendingApply {
                            count: ok_count,
                            skipped,
                        });
                        cx.notify();
                    },
                )),
            )
            .into_any_element()
    }

    pub fn scan_placeholder(&mut self, cx: &mut Context<FileCatApp>) {
        let _ = cx;
    }

    pub fn scan(&mut self) {
        self.drop_selected = None;
        self.drop_strict = false;
        self.scan_current();
    }

    /// 使用当前 root 与已设置的拖放路径集合扫描（不清空 drop_selected）。
    pub fn scan_current(&mut self) {
        let root = self.root.trim().to_string();
        if root.is_empty() {
            self.scan_result = None;
            self.scanned = 0;
            self.unchecked.clear();
            return;
        }
        let result = scan_root_selected(
            &root,
            self.only_idx,
            self.recursive,
            self.include_hidden,
            self.sort_idx,
            self.drop_selected.clone(),
            self.drop_strict,
        );
        self.scanned = result.total();
        self.scan_result = Some(result);
        self.plan = None;
        self.unchecked.clear();
    }

    /// 从属性面板读回选中规则的 a/b/c 字段，并在已有扫描清单上重新算名校验。
    pub fn on_rule_edited(&mut self, cx: &App) {
        let Some(idx) = self.selected_rule else {
            return;
        };
        let a = self.rule_a_input.read(cx).text();
        let b = self.rule_b_input.read(cx).text();
        let c = self.rule_c_input.read(cx).text();
        let step = self.rule_step_input.read(cx).text();
        let scope = self.rule_scope_input.read(cx).text();
        let reverse = self.rule_reverse_input.read(cx).text();
        let selector = self.rule_selector_input.read(cx).text();
        let charset = self.rule_charset_input.read(cx).text();
        let occurrence = self.rule_occurrence_input.read(cx).text();
        let style = self.rule_style_input.read(cx).text();
        if let Some(rule) = self.rules.get_mut(idx) {
            let mut changed = rule.a != a || rule.b != b || rule.c != c;
            if matches!(rule.kind.as_str(), "number" | "renumber") {
                for (key, value) in [("step", &step), ("scope", &scope), ("reverse", &reverse)] {
                    let old = rule
                        .extras
                        .get(key)
                        .and_then(Value::as_str)
                        .unwrap_or("")
                        .to_string();
                    if old != value.as_str() {
                        if value.is_empty() {
                            rule.extras.remove(key);
                        } else {
                            rule.extras
                                .insert(key.to_string(), Value::String(value.to_string()));
                        }
                        changed = true;
                    }
                }
            }
            let kind = rule.kind.as_str();
            if !matches!(kind, "extension" | "ext_fix" | "number" | "renumber") {
                let wanted = selector.trim().to_lowercase();
                if namecat_core::template::SELECTOR_KINDS.contains(&wanted.as_str())
                    && rule.selector != wanted
                {
                    rule.selector = wanted;
                    changed = true;
                }
            }
            if !matches!(kind, "extension" | "ext_fix" | "renumber") && rule.charset != charset {
                rule.charset = charset;
                changed = true;
            }
            if !matches!(kind, "extension" | "ext_fix") {
                let wanted = occurrence
                    .trim()
                    .parse::<i64>()
                    .map(|v| if v <= 0 { 1 } else { v })
                    .unwrap_or(rule.occurrence);
                if rule.occurrence != wanted {
                    rule.occurrence = wanted;
                    changed = true;
                }
            }
            if changed && TEXT_RULE_KINDS.contains(&rule.kind.as_str()) {
                if rule.kind == "llm" {
                    for (key, value) in [
                        ("instruction", &a),
                        ("lang", &b),
                        ("max_len", &c),
                        ("style", &style),
                    ] {
                        rule.extras
                            .insert(key.to_string(), Value::String(value.clone()));
                    }
                }
                rule.a = a;
                rule.b = b;
                rule.c = c;
                self.plan = None;
            }
        }
        if self.plan.is_some() {
            self.refresh_plan(cx);
        }
    }

    pub fn recompute(&mut self, _cx: &App) {
        self.refresh_plan(_cx);
    }

    /// 确认后真正执行重命名：原生 core 落盘 + 写撤销日志；成功后重扫磁盘刷新清单。
    pub fn execute_plan(
        &mut self,
        cx: &mut Context<FileCatApp>,
    ) -> Option<crate::backend::rename::ApplyResult> {
        let scan = self.scan_result.clone()?;
        let mut plan = self.plan.clone()?;
        for i in &self.unchecked {
            if let Some(p) = plan.get_mut(*i) {
                if p.status == "ok" {
                    p.status = "skip".into();
                    p.note = "未勾选，已跳过".into();
                }
            }
        }
        let result = crate::backend::rename::apply_plan(
            &self.root,
            &scan.items,
            &plan,
            &self.rules,
            &crate::backend::rename_log_dir().to_string_lossy(),
        );
        if result.done > 0 {
            self.scan();
            self.plan = None;
            cx.notify();
        }
        Some(result)
    }

    fn sync_rule_fields(&mut self, cx: &mut Context<FileCatApp>) {
        let (a, b, c, step, scope, reverse, selector, charset, occurrence, style) = self
            .selected_rule
            .and_then(|i| self.rules.get(i))
            .map(|r| {
                let extra = |key: &str, default: &str| {
                    r.extras
                        .get(key)
                        .and_then(Value::as_str)
                        .filter(|v| !v.is_empty())
                        .unwrap_or(default)
                        .to_string()
                };
                let (a, b, c) = if r.kind == "llm" {
                    (
                        extra("instruction", ""),
                        extra("lang", "zh"),
                        extra("max_len", "24"),
                    )
                } else {
                    (r.a.clone(), r.b.clone(), r.c.clone())
                };
                (
                    a,
                    b,
                    c,
                    extra("step", "1"),
                    extra("scope", "global"),
                    extra("reverse", "0"),
                    r.selector.clone(),
                    r.charset.clone(),
                    r.occurrence.max(1).to_string(),
                    extra("style", "natural"),
                )
            })
            .unwrap_or_default();
        self.rule_a_input
            .update(cx, |input, cx| input.set_text(a, cx));
        let a_hint = rule_a_placeholder(
            self.selected_rule
                .and_then(|i| self.rules.get(i))
                .map(|rule| rule.kind.as_str())
                .unwrap_or_default(),
        );
        self.rule_a_input
            .update(cx, |input, cx| input.set_placeholder(a_hint, cx));
        self.rule_b_input
            .update(cx, |input, cx| input.set_text(b, cx));
        self.rule_c_input
            .update(cx, |input, cx| input.set_text(c, cx));
        self.rule_step_input
            .update(cx, |input, cx| input.set_text(step, cx));
        self.rule_scope_input
            .update(cx, |input, cx| input.set_text(scope, cx));
        self.rule_reverse_input
            .update(cx, |input, cx| input.set_text(reverse, cx));
        self.rule_selector_input
            .update(cx, |input, cx| input.set_text(selector, cx));
        self.rule_charset_input
            .update(cx, |input, cx| input.set_text(charset, cx));
        self.rule_occurrence_input
            .update(cx, |input, cx| input.set_text(occurrence, cx));
        self.rule_style_input
            .update(cx, |input, cx| input.set_text(style, cx));
    }

    pub fn remove_rule(&mut self, i: usize, cx: &mut Context<FileCatApp>) {
        if i >= self.rules.len() {
            return;
        }
        self.rules.remove(i);
        self.plan = None;
        self.selected_rule = match self.selected_rule {
            Some(s) if s == i => None,
            Some(s) if s > i => Some(s - 1),
            other => other,
        };
        self.sync_rule_fields(cx);
    }

    pub fn clone_rule(&mut self, i: usize, cx: &mut Context<FileCatApp>) {
        let Some(r) = self.rules.get(i) else {
            return;
        };
        let mut copy = rules::make_rule(&r.kind, &r.a, &r.b, &r.c);
        copy.extras = r.extras.clone();
        copy.selector = r.selector.clone();
        copy.occurrence = r.occurrence;
        copy.charset = r.charset.clone();
        copy.skip_ext = r.skip_ext;
        self.rules.insert(i + 1, copy);
        self.selected_rule = Some(i + 1);
        self.plan = None;
        self.sync_rule_fields(cx);
    }

    pub fn move_rule(&mut self, i: usize, delta: isize, cx: &mut Context<FileCatApp>) {
        let Some(j) = i.checked_add_signed(delta) else {
            return;
        };
        if j >= self.rules.len() {
            return;
        }
        self.rules.swap(i, j);
        self.selected_rule = match self.selected_rule {
            Some(s) if s == i => Some(j),
            Some(s) if s == j => Some(i),
            other => other,
        };
        self.plan = None;
        self.sync_rule_fields(cx);
    }

    fn refresh_plan(&mut self, _cx: &App) {
        let Some(scan_items) = self.scan_result.as_ref().map(|s| s.items.clone()) else {
            return;
        };
        if self.rules.is_empty() {
            self.plan = None;
            return;
        }
        let sig = llm_context_signature(&self.rules, &self.plan_overrides, &scan_items);
        if sig.is_none() {
            self.llm_mapping = None;
            self.llm_by_rule.clear();
            self.llm_item_by_rule.clear();
            self.llm_has_result = false;
            self.llm_signature = None;
            self.llm_error = None;
            if self.llm_running {
                self.llm_cancel
                    .store(true, std::sync::atomic::Ordering::Relaxed);
                self.llm_generation = self.llm_generation.wrapping_add(1);
                self.llm_running = false;
            }
        } else if self.llm_signature != sig {
            self.llm_mapping = None;
            self.llm_by_rule.clear();
            self.llm_item_by_rule.clear();
            self.llm_has_result = false;
            self.llm_signature = sig;
            self.llm_error = None;
            if self.llm_running {
                self.llm_cancel
                    .store(true, std::sync::atomic::Ordering::Relaxed);
                self.llm_generation = self.llm_generation.wrapping_add(1);
                self.llm_running = false;
            }
        }
        self.plan = if !self.llm_item_by_rule.is_empty() {
            Some(compute_plan_with_item_llm(
                &scan_items,
                &self.rules,
                &self.plan_overrides,
                Some(&self.llm_item_by_rule),
            ))
        } else {
            let llm_by_rule = if self.llm_by_rule.is_empty() {
                None
            } else {
                Some(&self.llm_by_rule)
            };
            Some(compute_plan_with_llm_rules(
                &scan_items,
                &self.rules,
                &self.plan_overrides,
                llm_by_rule,
            ))
        };
    }

    pub fn apply_preset(&mut self, preset: Preset, cx: &mut Context<FileCatApp>) {
        self.rules = preset.rules;
        self.selected_rule = if self.rules.is_empty() { None } else { Some(0) };
        self.plan = None;
        self.plan_overrides = preset.plan;
        self.preset_note = preset.note;
        // 预设 scan.kinds = ["image","video"] 映射到「图片 + 视频」档；其余保持当前扫描范围。
        let kinds: Vec<String> = preset
            .scan
            .get("kinds")
            .and_then(Value::as_array)
            .map(|a| {
                a.iter()
                    .filter_map(|v| v.as_str().map(|s| s.to_string()))
                    .collect()
            })
            .unwrap_or_default();
        self.only_idx = match kinds.join(",").as_str() {
            "dir" => 1,
            "image" => 2,
            "video" => 3,
            "image,video" => 4,
            "file" => 0,
            _ => self.only_idx,
        };
        self.presets_open = false;
        self.rule_picker = None;
        self.sync_rule_fields(cx);
        if !self.rules.is_empty() {
            self.refresh_plan(cx);
        }
    }

    pub fn render(&self, cx: &mut Context<FileCatApp>) -> AnyElement {
        let load = button(
            "ws-load",
            "加载预设",
            ButtonKind::Normal,
            Some("arrdown"),
            false,
        )
        .on_click(cx.listener(
            |this: &mut FileCatApp, _: &gpui::ClickEvent, _window: &mut Window, cx| {
                this.workspace.presets_open = true;
                cx.notify();
            },
        ));
        let save = button(
            "ws-save",
            "保存为预设",
            ButtonKind::Normal,
            Some("save"),
            false,
        )
        .on_click(cx.listener(
            |this: &mut FileCatApp, _: &gpui::ClickEvent, _window: &mut Window, cx| {
                this.workspace.save_preset_open = true;
                cx.notify();
            },
        ));
        let head = page_head(
            "文件重命名",
            "扫描 → 编排规则链 → 预览校验 → 执行落盘，全程可撤销",
            [load.into_any_element(), save.into_any_element()],
        );
        let overlay: AnyElement = if let Some(picker_mode) = self.rule_picker {
            let title = match picker_mode {
                RulePickerMode::Add => "添加规则",
                RulePickerMode::Replace(_) => "更改规则类型",
            };
            let subtitle = match picker_mode {
                RulePickerMode::Add => "选择要加入规则链的类型；新规则会追加到末尾并自动选中。",
                RulePickerMode::Replace(_) => "选择新类型会重置该条规则的参数，其他规则保持不变。",
            };
            let current_kind = match picker_mode {
                RulePickerMode::Replace(idx) => self.rules.get(idx).map(|r| r.kind.as_str()),
                RulePickerMode::Add => None,
            };
            div()
                .id("ws-rule-picker-overlay")
                .absolute()
                .top(px(0.0))
                .left(px(0.0))
                .size_full()
                .flex()
                .items_center()
                .justify_center()
                .bg(rgba(0x00000055))
                .occlude()
                .px(px(12.0))
                .child(
                    div()
                        .w_full()
                        .max_w(px(1120.0))
                        .max_h(px(650.0))
                        .flex()
                        .flex_col()
                        .gap(px(10.0))
                        .p(px(18.0))
                        .rounded(px(8.0))
                        .bg(rgb(WHITE))
                        .border(px(1.0))
                        .border_color(rgb(LINE))
                        .shadow_lg()
                        .child(
                            div()
                                .flex_none()
                                .flex()
                                .items_center()
                                .gap(px(8.0))
                                .child(text(title, 16.0, T1, true))
                                .child(badge("24 种规则", Tone::Muted))
                                .when_some(current_kind, |d, kind| {
                                    d.child(text(
                                        format!(
                                            "当前：{}",
                                            rules::rule_kind_text(kind).unwrap_or(kind)
                                        ),
                                        11.0,
                                        T3,
                                        false,
                                    ))
                                }),
                        )
                        .child(
                            div()
                                .flex_none()
                                .child(text(subtitle, 12.0, T2, false)),
                        )
                        .child(
                            div()
                                .id("ws-rule-picker-list")
                                .flex_1()
                                .min_h(px(0.0))
                                .overflow_y_scroll()
                                .flex()
                                .flex_col()
                                .gap(px(8.0))
                                .pr(px(4.0))
                                .children(RULE_PICKER_GROUPS.iter().map(
                                    |(group_name, kinds)| {
                                        div()
                                            .flex_none()
                                            .flex()
                                            .flex_col()
                                            .gap(px(5.0))
                                            .child(text(*group_name, 11.0, T3, true))
                                            .child(
                                                div()
                                                    .flex()
                                                    .flex_wrap()
                                                    .gap(px(6.0))
                                                    .children(kinds.iter().map(|kind| {
                                                        let label = rules::rule_kind_text(kind)
                                                            .unwrap_or(kind);
                                                        let hint = rules::rule_note(kind)
                                                            .filter(|note| !note.is_empty())
                                                            .unwrap_or("按规则属性配置参数");
                                                        let active = current_kind
                                                            .is_some_and(|current| current == *kind);
                                                        div()
                                                            .id(SharedString::from(format!(
                                                                "ws-rule-pick-{kind}"
                                                            )))
                                                            .w(px(204.0))
                                                            .h(px(48.0))
                                                            .flex_none()
                                                            .flex()
                                                            .flex_col()
                                                            .justify_center()
                                                            .gap(px(2.0))
                                                            .px(px(10.0))
                                                            .rounded(px(R_SM))
                                                            .border(px(1.0))
                                                            .border_color(rgb(if active {
                                                                BRAND
                                                            } else {
                                                                LINE
                                                            }))
                                                            .bg(rgb(if active {
                                                                BRAND_SOFT
                                                            } else {
                                                                WHITE
                                                            }))
                                                            .cursor_pointer()
                                                            .hover(|s| {
                                                                s.bg(rgb(BRAND_SOFT_HI))
                                                                    .border_color(rgb(BRAND))
                                                            })
                                                            .on_click(cx.listener(
                                                                move |this: &mut FileCatApp,
                                                                      _: &gpui::ClickEvent,
                                                                      _window: &mut Window,
                                                                      cx| {
                                                                    let Some(mode) = this
                                                                        .workspace
                                                                        .rule_picker
                                                                        .take()
                                                                    else {
                                                                        return;
                                                                    };
                                                                    let picked = apply_rule_pick(
                                                                        &mut this.workspace.rules,
                                                                        &mut this.workspace.selected_rule,
                                                                        mode,
                                                                        kind,
                                                                    );
                                                                    if picked {
                                                                        this.workspace.plan = None;
                                                                        this.workspace
                                                                            .sync_rule_fields(cx);
                                                                        let label =
                                                                            rules::rule_kind_text(
                                                                                kind,
                                                                            )
                                                                            .unwrap_or(kind);
                                                                        this.status = match mode {
                                                                            RulePickerMode::Add => format!(
                                                                                "已添加规则：{label}"
                                                                            ),
                                                                            RulePickerMode::Replace(_) => format!(
                                                                                "已切换规则类型：{label}（参数已重置）"
                                                                            ),
                                                                        }
                                                                        .into();
                                                                    }
                                                                    cx.notify();
                                                                },
                                                            ))
                                                            .child(text(
                                                                label,
                                                                12.0,
                                                                if active { BRAND } else { T1 },
                                                                active,
                                                            ))
                                                            .child(
                                                                div()
                                                                    .w_full()
                                                                    .min_w(px(0.0))
                                                                    .overflow_hidden()
                                                                    .whitespace_nowrap()
                                                                    .text_ellipsis()
                                                                    .font_family(FONT)
                                                                    .text_size(px(10.0))
                                                                    .text_color(rgb(T3))
                                                                    .child(hint),
                                                            )
                                                    }))
                                            )
                                    },
                                )),
                        )
                        .child(
                            div()
                                .flex_none()
                                .flex()
                                .items_center()
                                .gap(px(8.0))
                                .child(text(
                                    "参数在选中规则的右侧「规则属性」中填写；预览后才会落盘。",
                                    11.0,
                                    T3,
                                    false,
                                ))
                                .child(div().flex_1())
                                .child(
                                    button(
                                        "ws-rule-picker-cancel",
                                        "取消",
                                        ButtonKind::Normal,
                                        None,
                                        false,
                                    )
                                    .on_click(cx.listener(
                                        |this: &mut FileCatApp,
                                         _: &gpui::ClickEvent,
                                         _window: &mut Window,
                                         cx| {
                                            this.workspace.rule_picker = None;
                                            cx.notify();
                                        },
                                    )),
                                ),
                        ),
                )
                .into_any_element()
        } else if self.save_preset_open {
            let name_input = self.preset_name_input.clone();
            div()
                .id("ws-save-preset-overlay")
                .absolute()
                .top(px(0.0))
                .left(px(0.0))
                .size_full()
                .flex()
                .items_center()
                .justify_center()
                .bg(rgba(0x00000055))
                .occlude()
                .child(
                    div()
                        .w(px(640.0))
                        .flex()
                        .flex_col()
                        .gap(px(12.0))
                        .p(px(20.0))
                        .rounded(px(8.0))
                        .bg(rgb(WHITE))
                        .border(px(1.0))
                        .border_color(rgb(LINE))
                        .shadow_lg()
                        .child(text("保存为预设", 16.0, T1, true))
                        .child(text(
                            format!("把当前 {} 条规则与编号/格式选项保存到本机预设目录；不包含密钥，也不会自动执行。", self.rules.len()),
                            12.0,
                            T2,
                            false,
                        ))
                        .child(name_input)
                        .child(
                            div()
                                .flex()
                                .justify_end()
                                .gap(px(8.0))
                                .child(button("ws-save-preset-cancel", "取消", ButtonKind::Normal, None, false).on_click(
                                    cx.listener(|this: &mut FileCatApp, _: &gpui::ClickEvent, _window: &mut Window, cx| {
                                        this.workspace.save_preset_open = false;
                                        cx.notify();
                                    }),
                                ))
                                .child(button("ws-save-preset-confirm", "保存", ButtonKind::Primary, None, false).on_click(
                                    cx.listener(|this: &mut FileCatApp, _: &gpui::ClickEvent, _window: &mut Window, cx| {
                                        let name = this.workspace.preset_name_input.read(cx).text().trim().to_string();
                                        if name.is_empty() {
                                            this.status = "预设名称不能为空".into();
                                            cx.notify();
                                            return;
                                        }
                                        let kinds: Vec<&str> = match this.workspace.only_idx {
                                            1 => vec!["dir"],
                                            2 => vec!["image"],
                                            3 => vec!["video"],
                                            4 => vec!["image", "video"],
                                            _ => vec!["file"],
                                        };
                                        let mut scan = serde_json::Map::new();
                                        scan.insert("kinds".into(), serde_json::json!(kinds));
                                        let preset = Preset {
                                            name: name.clone(),
                                            rules: this.workspace.rules.clone(),
                                            scan,
                                            plan: this.workspace.plan_overrides.clone(),
                                            note: this.workspace.preset_note.clone(),
                                        };
                                        let dir = crate::backend::data_root().join("presets");
                                        let dir_text = dir.to_string_lossy().into_owned();
                                        match presets::save(&preset, "", &dir_text) {
                                            Ok(path) => {
                                                this.workspace.save_preset_open = false;
                                                this.status = format!("已保存预设「{name}」：{path}").into();
                                            }
                                            Err(err) => this.status = format!("保存预设失败：{err}").into(),
                                        }
                                        cx.notify();
                                    }),
                                )),
                        ),
                )
                .into_any_element()
        } else if let Some(old_path) = self.rename_preset_path.clone() {
            let name_input = self.rename_preset_input.clone();
            let note_input = self.rename_preset_note_input.clone();
            let old_for_confirm = old_path.clone();
            let is_builtin = self.rename_preset_builtin;
            let dir_text = crate::backend::data_root()
                .join("presets")
                .to_string_lossy()
                .into_owned();
            div()
                .id("ws-rename-preset-overlay")
                .absolute()
                .top(px(0.0))
                .left(px(0.0))
                .size_full()
                .flex()
                .items_center()
                .justify_center()
                .bg(rgba(0x00000055))
                .occlude()
                .child(
                    div()
                        .w(px(480.0))
                        .flex()
                        .flex_col()
                        .gap(px(12.0))
                        .p(px(20.0))
                        .rounded(px(8.0))
                        .bg(rgb(WHITE))
                        .border(px(1.0))
                        .border_color(rgb(LINE))
                        .shadow_lg()
                        .child(text("编辑预设", 16.0, T1, true))
                        .child(text(
                            if is_builtin {
                                "内置预设会另存为自定义预设，内置数据不改动；规则链仍在工作台编辑。"
                            } else {
                                "修改预设名称与说明并保存到原预设文件；规则链仍在工作台编辑。"
                            },
                            12.0,
                            T2,
                            false,
                        ))
                        .child(name_input)
                        .child(note_input)
                        .child(
                            div()
                                .flex()
                                .justify_end()
                                .gap(px(8.0))
                                .child(
                                    button(
                                        "ws-rename-preset-cancel",
                                        "取消",
                                        ButtonKind::Normal,
                                        None,
                                        false,
                                    )
                                    .on_click(cx.listener(
                                        |this: &mut FileCatApp,
                                         _: &gpui::ClickEvent,
                                         _window: &mut Window,
                                         cx| {
                                            this.workspace.rename_preset_path = None;
                                            this.workspace.rename_preset_builtin = false;
                                            cx.notify();
                                        },
                                    )),
                                )
                                .child(
                                    button(
                                        "ws-rename-preset-confirm",
                                        "保存",
                                        ButtonKind::Primary,
                                        None,
                                        false,
                                    )
                                    .on_click(cx.listener(
                                        move |this: &mut FileCatApp,
                                              _: &gpui::ClickEvent,
                                              _window: &mut Window,
                                              cx| {
                                            let name = this
                                                .workspace
                                                .rename_preset_input
                                                .read(cx)
                                                .text()
                                                .trim()
                                                .to_string();
                                            let note = this
                                                .workspace
                                                .rename_preset_note_input
                                                .read(cx)
                                                .text()
                                                .trim()
                                                .to_string();
                                            if name.is_empty() {
                                                this.status = "预设名称不能为空".into();
                                                cx.notify();
                                                return;
                                            }
                                            let loaded = if is_builtin {
                                                presets::builtin()
                                                    .into_iter()
                                                    .find(|(key, _)| *key == old_for_confirm)
                                                    .map(|(_, preset)| preset)
                                                    .ok_or_else(|| {
                                                        "找不到对应的内置预设".to_string()
                                                    })
                                            } else {
                                                presets::load(&old_for_confirm)
                                                    .map_err(|err| err.to_string())
                                            };
                                            match loaded {
                                                Ok(mut preset) => {
                                                    preset.name = name.clone();
                                                    preset.note = note.clone();
                                                    let dst = if is_builtin {
                                                        String::new()
                                                    } else {
                                                        old_for_confirm.clone()
                                                    };
                                                    match presets::save(&preset, &dst, &dir_text) {
                                                        Ok(saved) => {
                                                            this.workspace.rename_preset_path =
                                                                None;
                                                            this.workspace.rename_preset_builtin =
                                                                false;
                                                            this.workspace.preset_note =
                                                                preset.note.clone();
                                                            this.status = format!(
                                                                "已保存预设「{name}」：{saved}"
                                                            )
                                                            .into();
                                                        }
                                                        Err(err) => {
                                                            this.status =
                                                                format!("保存预设失败：{err}")
                                                                    .into()
                                                        }
                                                    }
                                                }
                                                Err(err) => {
                                                    this.status =
                                                        format!("读取预设失败：{err}").into()
                                                }
                                            }
                                            cx.notify();
                                        },
                                    )),
                                ),
                        ),
                )
                .into_any_element()
        } else if self.presets_open {
            let hidden_builtin = crate::backend::prefs::hidden_builtin_presets();
            let mut entries: Vec<(Preset, Option<String>)> = presets::builtin()
                .into_iter()
                .filter(|(name, _)| !hidden_builtin.iter().any(|h| h == name))
                .map(|(_, p)| (p, None))
                .collect();
            let dir = crate::backend::data_root().join("presets");
            let dir_text = dir.to_string_lossy().into_owned();
            let mut bad_paths: Vec<String> = Vec::new();
            for path in presets::list_presets(&dir_text) {
                match presets::load(&path) {
                    Ok(p) => entries.push((p, Some(path))),
                    Err(_) => bad_paths.push(path),
                }
            }
            let custom_count = entries.iter().filter(|(_, p)| p.is_some()).count();
            let builtin_count = entries.len().saturating_sub(custom_count);
            let bad_count = bad_paths.len();
            let summary = text(
                format!(
                    "共 {} 个预设 · 内置 {} · 自定义 {} · 读取失败 {}",
                    entries.len() + bad_count,
                    builtin_count,
                    custom_count,
                    bad_count
                ),
                11.0,
                T3,
                false,
            );
            div()
                .id("ws-preset-overlay")
                .absolute()
                .top(px(0.0))
                .left(px(0.0))
                .size_full()
                .flex()
                .items_center()
                .justify_center()
                .bg(rgba(0x00000055))
                .occlude()
                .child(
                    div()
                        .w(px(720.0))
                        .flex()
                        .flex_col()
                        .gap(px(12.0))
                        .p(px(20.0))
                        .rounded(px(8.0))
                        .bg(rgb(WHITE))
                        .border(px(1.0))
                        .border_color(rgb(LINE))
                        .shadow_lg()
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .child(div().flex_1().child(text("加载预设", 16.0, T1, true)))
                                .child(
                                    button(
                                        "ws-preset-restore-builtin",
                                        "恢复内置",
                                        ButtonKind::Sm,
                                        None,
                                        hidden_builtin.is_empty(),
                                    )
                                    .on_click(cx.listener(
                                        |this: &mut FileCatApp, _: &gpui::ClickEvent, _window: &mut Window, cx| {
                                            crate::backend::prefs::restore_builtin_presets();
                                            this.status = "已恢复全部内置预设".into();
                                            cx.notify();
                                        },
                                    )),
                                )
                                .child(div().w(px(6.0)))
                                .child(
                                    button("ws-preset-open-dir", "打开目录", ButtonKind::Sm, Some("open"), false)
                                        .on_click(cx.listener(
                                            |this: &mut FileCatApp, _: &gpui::ClickEvent, _window: &mut Window, _cx| {
                                                let dir = crate::backend::data_root().join("presets");
                                                let _ = std::fs::create_dir_all(&dir);
                                                let _ = std::process::Command::new("explorer").arg(&dir).spawn();
                                                this.status = "已打开预设目录".into();
                                            },
                                        )),
                                )
                                .child(div().w(px(6.0)))
                                .child({
                                    let dir_for_import = dir_text.clone();
                                    button("ws-preset-import", "导入…", ButtonKind::Sm, Some("plus"), false).on_click(
                                        cx.listener(move |this: &mut FileCatApp, _: &gpui::ClickEvent, _window: &mut Window, cx| {
                                            if let Some(src) = rfd::FileDialog::new()
                                                .add_filter("FileCat 预设", &["json"])
                                                .pick_file()
                                            {
                                                let shown = src.to_string_lossy().into_owned();
                                                match presets::load_value(&shown) {
                                                    Ok(val) => {
                                                        let preset = Preset::from_dict(&val);
                                                        let name = preset.name.clone();
                                                        match presets::save(&preset, "", &dir_for_import) {
                                                            Ok(path) => {
                                                                this.workspace.preset_note = preset.note.clone();
                                                                this.status = format!("已导入预设「{name}」：{path}").into();
                                                            }
                                                            Err(err) => this.status = format!("写入导入预设失败：{err}").into(),
                                                        }
                                                    }
                                                    Err(err) => this.status = format!("导入预设失败：不是有效的预设 JSON（{err}）").into(),
                                                }
                                                cx.notify();
                                            }
                                        }),
                                    )
                                })
                                .child(div().w(px(8.0)))
                                .child(
                                    div()
                                        .id("ws-preset-close")
                                        .cursor_pointer()
                                        .hover(|s| s.opacity(0.6))
                                        .on_click(cx.listener(
                                            |this: &mut FileCatApp,
                                             _: &gpui::ClickEvent,
                                             _window: &mut Window,
                                             cx| {
                                                this.workspace.presets_open = false;
                                                cx.notify();
                                            },
                                        ))
                                        .child(icon("x", T2, 15.0)),
                                ),
                        )
                        .child(
                            div()
                                .id("ws-preset-list")
                                .max_h(px(360.0))
                                .overflow_y_scroll()
                                .flex()
                                .flex_col()
                                .gap(px(6.0))
                                .children(entries.into_iter().enumerate().map(|(i, (p, custom_path))| {
                                    let rule_count = p.rules.len();
                                    let name = p.name.clone();
                                    let name_for_click = name.clone();
                                    let name_for_rename = name.clone();
                                    let name_for_delete = name.clone();
                                    let note = p.note.clone();
                                    let note_for_rename = note.clone();
                                    let deletable = custom_path.is_some();
                                    let row = div()
                                        .id(SharedString::from(format!("ws-preset-{i}")))
                                        .flex()
                                        .items_center()
                                        .gap(px(8.0))
                                        .p(px(10.0))
                                        .rounded(px(R_CARD))
                                        .border(px(1.0))
                                        .border_color(rgb(LINE))
                                        .bg(rgb(S1))
                                        .cursor_pointer()
                                        .hover(|s| s.bg(rgb(BRAND_SOFT)))
                                        .on_click(cx.listener(
                                            move |this: &mut FileCatApp,
                                                  _: &gpui::ClickEvent,
                                                  _window: &mut Window,
                                                  cx| {
                                                let count = rule_count;
                                                this.workspace.apply_preset(p.clone(), cx);
                                                this.status = format!(
                                                    "已加载预设「{}」（{count} 条规则）",
                                                    name_for_click
                                                )
                                                .into();
                                                cx.notify();
                                            },
                                        ))
                                        .child(
                                            div()
                                                .flex_1()
                                                .min_w(px(0.0))
                                                .flex()
                                                .flex_col()
                                                .gap(px(2.0))
                                                .child(text(
                                                    format!(
                                                        "{} · {} 条规则",
                                                        if deletable { "自定义" } else { "内置" },
                                                        rule_count
                                                    ),
                                                    11.0,
                                                    T2,
                                                    false,
                                                ))
                                                .child(text(name, 13.0, T1, false))
                                                .child(text(
                                                    if note.is_empty() { "（无说明）".to_string() } else { note },
                                                    11.0,
                                                    T3,
                                                    false,
                                                )),
                                        );
                                    if deletable {
                                        let path = custom_path.clone().unwrap_or_default();
                                        let dir_for_delete = dir_text.clone();
                                        let path_for_rename = path.clone();
                                        let row = row.child(
                                            div()
                                                .id(SharedString::from(format!("ws-preset-ren-{i}")))
                                                .cursor_pointer()
                                                .hover(|s| s.opacity(0.6))
                                                .on_click(cx.listener(move |this: &mut FileCatApp, _: &gpui::ClickEvent, _window: &mut Window, cx| {
                                                    cx.stop_propagation();
                                                    this.workspace.rename_preset_builtin = false;
                                                    this.workspace.rename_preset_path = Some(path_for_rename.clone());
                                                    let name = name_for_rename.clone();
                                                    let note = note_for_rename.clone();
                                                    this.workspace.rename_preset_input.update(cx, |input, cx| input.set_text(name, cx));
                                                    this.workspace.rename_preset_note_input.update(cx, |input, cx| input.set_text(note, cx));
                                                    cx.notify();
                                                }))
                                                .child(icon("pencil", T3, 14.0)),
                                        );
                                        row.child(
                                            div()
                                                .id(SharedString::from(format!("ws-preset-export-{i}")))
                                                .cursor_pointer()
                                                .hover(|s| s.opacity(0.6))
                                                .on_click({
                                                    let path = path.clone();
                                                    cx.listener(move |this: &mut FileCatApp, _: &gpui::ClickEvent, _window: &mut Window, cx| {
                                                        cx.stop_propagation();
                                                        if let Some(dest) = rfd::FileDialog::new()
                                                            .add_filter("FileCat 预设", &["json"])
                                                            .set_file_name("FileCat-预设.json")
                                                            .save_file()
                                                        {
                                                            let src = std::path::Path::new(&path);
                                                            let result = std::fs::read(src)
                                                                .and_then(|bytes| std::fs::write(&dest, bytes));
                                                            this.status = match result {
                                                                Ok(()) => format!("已导出预设：{}", dest.to_string_lossy()).into(),
                                                                Err(err) => format!("导出预设失败：{err}").into(),
                                                            };
                                                            cx.notify();
                                                        }
                                                    })
                                                })
                                                .child(icon("save", T3, 14.0)),
                                        )
                                        .child(
                                            div()
                                                .id(SharedString::from(format!("ws-preset-del-{i}")))
                                                .cursor_pointer()
                                                .hover(|s| s.opacity(0.6))
                                                .on_click(cx.listener(
                                                    move |this: &mut FileCatApp, _: &gpui::ClickEvent, _window: &mut Window, cx| {
                                                        cx.stop_propagation();
                                                        this.workspace.pending_preset_delete =
                                                            Some(PendingPresetDelete {
                                                                name: name_for_delete.clone(),
                                                                builtin: false,
                                                                path: path.clone(),
                                                            });
                                                        let _ = &dir_for_delete;
                                                        cx.notify();
                                                    },
                                                ))
                                                .child(icon("trash", T3, 14.0)),
                                        )
                                    } else {
                                        let hidden_name = name_for_rename.clone();
                                        let edit_name = name_for_rename.clone();
                                        let edit_note = note_for_rename.clone();
                                        let row = row.child(
                                            div()
                                                .id(SharedString::from(format!("ws-preset-ren-{i}")))
                                                .cursor_pointer()
                                                .hover(|s| s.opacity(0.6))
                                                .on_click(cx.listener(
                                                    move |this: &mut FileCatApp, _: &gpui::ClickEvent, _window: &mut Window, cx| {
                                                        cx.stop_propagation();
                                                        this.workspace.rename_preset_builtin = true;
                                                        this.workspace.rename_preset_path = Some(edit_name.clone());
                                                        let name = edit_name.clone();
                                                        let note = edit_note.clone();
                                                        this.workspace.rename_preset_input.update(cx, |input, cx| input.set_text(name, cx));
                                                        this.workspace.rename_preset_note_input.update(cx, |input, cx| input.set_text(note, cx));
                                                        cx.notify();
                                                    },
                                                ))
                                                .child(icon("pencil", T3, 14.0)),
                                        );
                                        row.child(
                                            div()
                                                .id(SharedString::from(format!("ws-preset-del-{i}")))
                                                .cursor_pointer()
                                                .hover(|s| s.opacity(0.6))
                                                .on_click(cx.listener(
                                                    move |this: &mut FileCatApp, _: &gpui::ClickEvent, _window: &mut Window, cx| {
                                                        cx.stop_propagation();
                                                        this.workspace.pending_preset_delete =
                                                            Some(PendingPresetDelete {
                                                                name: hidden_name.clone(),
                                                                builtin: true,
                                                                path: String::new(),
                                                            });
                                                        cx.notify();
                                                    },
                                                ))
                                                .child(icon("trash", T3, 14.0)),
                                        )
                                    }
                                }))
                                .children(bad_paths.into_iter().enumerate().map(|(i, path)| {
                                    let file_name = std::path::Path::new(&path)
                                        .file_name()
                                        .map(|v| v.to_string_lossy().into_owned())
                                        .unwrap_or_else(|| path.clone());
                                    div()
                                        .id(SharedString::from(format!("ws-preset-bad-{i}")))
                                        .flex()
                                        .items_center()
                                        .gap(px(8.0))
                                        .px(px(10.0))
                                        .py(px(8.0))
                                        .rounded(px(R_CARD))
                                        .border(px(1.0))
                                        .border_color(rgb(LINE))
                                        .bg(rgb(S1))
                                        .child(text(file_name, 12.0, T1, false))
                                        .child(badge("读取失败", Tone::Err))
                                        .child(text("预设 JSON 解析失败，已跳过；可打开目录检查或删除该文件", 11.0, T3, false))
                                }))
                                .child(summary),
                        ),
                )
                .when(self.pending_preset_delete.is_some(), |d| {
                    let pending = self.pending_preset_delete.clone().unwrap();
                    let message = if pending.builtin {
                        format!(
                            "隐藏内置预设「{}」？\n\n只写入 gui.json.deleted_builtin，不删除文件；可在标题栏「恢复内置」找回。",
                            pending.name
                        )
                    } else {
                        format!(
                            "删除自定义预设「{}」？\n\n对应预设 JSON 文件会从本机目录移除，无法通过恢复内置找回。",
                            pending.name
                        )
                    };
                    let dir_for_confirm = dir_text.clone();
                    d.child(
                        div()
                            .id("ws-preset-delete-confirm")
                            .absolute()
                            .top(px(0.0))
                            .left(px(0.0))
                            .size_full()
                            .flex()
                            .items_center()
                            .justify_center()
                            .bg(rgba(0x00000066))
                            .occlude()
                            .child(
                                div()
                                    .w(px(460.0))
                                    .flex()
                                    .flex_col()
                                    .gap(px(12.0))
                                    .p(px(20.0))
                                    .rounded(px(8.0))
                                    .bg(rgb(WHITE))
                                    .border(px(1.0))
                                    .border_color(rgb(LINE))
                                    .shadow_lg()
                                    .child(text(if pending.builtin { "隐藏内置预设" } else { "删除自定义预设" }, 16.0, T1, true))
                                    .child(text(message, 12.0, T2, false))
                                    .child(
                                        div()
                                            .flex()
                                            .justify_end()
                                            .gap(px(8.0))
                                            .child(button("ws-preset-del-cancel", "取消", ButtonKind::Normal, None, false).on_click(
                                                cx.listener(|this: &mut FileCatApp, _: &gpui::ClickEvent, _window: &mut Window, cx| {
                                                    this.workspace.pending_preset_delete = None;
                                                    cx.notify();
                                                }),
                                            ))
                                            .child(button("ws-preset-del-confirm", if pending.builtin { "隐藏" } else { "删除" }, ButtonKind::Primary, None, false).on_click(
                                                cx.listener(move |this: &mut FileCatApp, _: &gpui::ClickEvent, _window: &mut Window, cx| {
                                                    let p = pending.clone();
                                                    if p.builtin {
                                                        let mut hidden = crate::backend::prefs::hidden_builtin_presets();
                                                        if !hidden.iter().any(|h| h == &p.name) {
                                                            hidden.push(p.name.clone());
                                                        }
                                                        crate::backend::prefs::set_hidden_builtin_presets(&hidden);
                                                        this.status = format!("已隐藏内置预设「{}」，可用「恢复内置」找回", p.name).into();
                                                    } else {
                                                        let ok = presets::delete(&p.path, &dir_for_confirm);
                                                        this.status = if ok {
                                                            format!("已删除自定义预设「{}」", p.name).into()
                                                        } else {
                                                            "删除预设失败".into()
                                                        };
                                                    }
                                                    this.workspace.pending_preset_delete = None;
                                                    cx.notify();
                                                }),
                                            )),
                                    ),
                            ),
                    )
                })
                .into_any_element()
        } else {
            div().into_any_element()
        };
        div()
            .relative()
            .size_full()
            .flex()
            .flex_col()
            .gap(px(GAP))
            .px(px(MARGIN_X))
            .pt(px(MARGIN_T))
            .pb(px(MARGIN_B))
            .on_drop(cx.listener(
                |this: &mut FileCatApp, paths: &ExternalPaths, _window: &mut Window, cx| {
                    let mut items = dedup_drop_paths(paths.paths());
                    if !drop_items_exist(&items) {
                        return;
                    }
                    if items.len() <= 64 {
                        items.retain(|p| p.exists());
                    }
                    let Some(first) = items.first() else {
                        return;
                    };
                    let (dir, selected, strict) = if items.len() == 1 && first.is_dir() {
                        (first.clone(), None, false)
                    } else {
                        let mut parts: Vec<std::path::PathBuf> = Vec::new();
                        for p in &items {
                            if let Some(parent) = p.parent() {
                                parts.push(parent.to_path_buf());
                            }
                            if p.is_dir() {
                                parts.push(p.clone());
                            }
                        }
                        let chosen = common_ancestor(&parts);
                        (
                            chosen.clone().unwrap_or_else(|| {
                                first
                                    .parent()
                                    .map(|p| p.to_path_buf())
                                    .unwrap_or_else(|| first.clone())
                            }),
                            Some(
                                items
                                    .iter()
                                    .map(|p| p.to_string_lossy().into_owned())
                                    .collect(),
                            ),
                            chosen.is_none(),
                        )
                    };
                    let root = dir.to_string_lossy().into_owned();
                    this.workspace.root = root.clone();
                    this.workspace.scan_result = None;
                    this.workspace.plan = None;
                    this.workspace.scanned = 0;
                    this.workspace.unchecked.clear();
                    this.workspace.drop_selected = selected;
                    this.workspace.drop_strict = strict;
                    this.workspace
                        .path_input
                        .update(cx, |input, cx| input.set_text(root.clone(), cx));
                    this.status_path = root.clone().into();
                    this.workspace.scan_current();
                    if !this.workspace.rules.is_empty() {
                        this.workspace.recompute(cx);
                    }
                    this.status = if this.workspace.scan_result.is_some() {
                        format!("已拖入并扫描 {} 项", this.workspace.scanned).into()
                    } else {
                        format!("已拖入路径：{root}").into()
                    };
                    this.start_workspace_llm(cx);
                    crate::backend::prefs::save_last_root(&root);
                    cx.notify();
                },
            ))
            .child(head)
            .child(self.toolbar(cx))
            .child(self.rules(cx))
            .child(self.preview(cx))
            .child(self.summary(cx))
            .child(overlay)
            .into_any_element()
    }
}
