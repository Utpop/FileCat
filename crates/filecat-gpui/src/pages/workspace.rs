//! 文件重命名工作台（纯 Rust GPUI）：布局、令牌、文案与 Python `ui/pages/workspace.py` 对照。

use gpui::prelude::*;
use gpui::{
    AnyElement, Bounds, Context, Entity, ExternalPaths, ListAlignment, ListState, Pixels, Point,
    ScrollHandle, SharedString, Window, div, list, px, rgb, rgba,
};

use crate::app::FileCatApp;
use crate::backend::rename::{
    AdvancedScanFilter, PlannedItem, compute_plan_with_item_llm, compute_plan_with_llm_rules,
    scan_root_selected_filtered,
};
use crate::dropdown::DropdownItem;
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
        "llm" => "留空沿用全局要求；例如：只保留剧名和集数",
        "regex" => "例如 \\d+ 表示连续数字，^IMG_ 表示以 IMG_ 开头",
        "remove_chars" => "逐个删除列出的字符，例如 -_. 和空格",
        "trim" => "只从首尾去掉列出的字符；留空则去首尾空白和结尾的点",
        "template" => "例如：{year}-{month}-{day}_{name}",
        "delete" => "输入要整段删除的完整文字（区分大小写）",
        "replace" => "输入要查找的文字（区分大小写）",
        "insert" => "请直接在上方选择插入位置",
        "cut" => "请直接在上方选择保留哪部分",
        "case" => "请直接在上方选择改法",
        "hash" => "请直接在上方选择计算方式",
        "move" => "从第几位开始数（从 1 开始），例如 2",
        "slug" => "单词之间用什么符号连接，例如 _ 或 -（留空用 _）",
        "randomize" => "随机串长度，1 到 64（留空默认 8）",
        "date_insert" => "年 yyyy、月 mm、日 dd、时 hh、分 nn、秒 ss，如 yyyy-mm-dd",
        "zhconv" => "请直接在上方选择简体转繁体或繁体转简体",
        "extension" => "换成什么扩展名，例如 pdf 或 .pdf",
        "collapse" => "连续重复就合并成一个，例如填一个空格可把多个空格变一个",
        "translit" => "不用填写，直接按下方方式转换",
        "pad_numbers" => "数字补到几位，例如填 3 会把 1 变成 001",
        "number" => "从几开始，例如 1",
        "renumber" => "从几开始，例如 1",
        "filename_clean" => "不用填写",
        "ext_fix" => "请直接在上方选择",
        _ => "请填写",
    }
}

pub fn rule_b_placeholder(kind: &str) -> &'static str {
    match kind {
        "insert" => "要插在哪段文字的前/后面，就填哪段完整文字（区分大小写）",
        "replace" => "换成什么（留空就是删掉找到的文字）",
        "regex" => "换成什么（留空删除）；可用 \\1 引用第 1 个括号里的内容",
        "cut" => "完整分隔符，区分大小写（留空则取前一半）",
        "hash" => "例如填 8 就只取前 8 位；留空或填 0 则全部保留",
        "filename_clean" => "非法字符换成哪个字符（只取第一个，留空默认 _）",
        "move" => "一共取几个字，例如 1",
        "pad_numbers" => "不够位时在前面补什么（只取第一个，留空默认 0）",
        "randomize" => "允许出现哪些字符，逐个写出（留空用数字和小写字母）",
        "number" | "renumber" => "要补齐到几位（留空自动）",
        _ => "无需填写",
    }
}

pub fn rule_c_placeholder(kind: &str) -> &'static str {
    match kind {
        "insert" => "要加进去的文字，会原样插入",
        "move" => "要放到第几位（从 1 开始），例如 1",
        "llm" => "名字最多保留几个字，例如 24",
        _ => "无需填写",
    }
}

/// 规则选择器卡片上的大白话用途说明，不展示参数代号。
pub fn rule_picker_hint(kind: &str) -> &'static str {
    match kind {
        "insert" => "在名字开头、末尾，或某段文字的前后加上内容",
        "delete" => "删掉名字里所有出现的一模一样的文字",
        "remove_chars" => "列出的每个字符都删掉，例如去掉 -、_ 和空格",
        "replace" => "把找到的文字换成新文字，区分大小写",
        "regex" => "按正则规律查找并替换，适合名字有固定格式的批量处理",
        "cut" => "按完整文字切开名字，只保留前面或后面",
        "case" => "把英文字母全部变小写、全部变大写，或只改开头字母",
        "trim" => "去掉名字两端的空白或指定字符；留空时还会去掉结尾的点",
        "collapse" => "把连续重复的内容合成一个，例如多个空格变一个空格",
        "slug" => "转成只含英文字母、数字和连接符的小写名字；中文会被去掉",
        "translit" => "把俄文、希腊文等字母转成拉丁字母读音；中文保持不变",
        "zhconv" => "把简体字和繁体字互相转换，数字、英文和符号不变",
        "hash" => "根据文件内容算出一串字符加到名字里，内容一变这串字符也会变",
        "filename_clean" => "清理 Windows 不允许的字符、结尾空格和点，避开保留名",
        "move" => "从第几位开始取出几个字，再插到另一个位置（都从 1 开始数）",
        "pad_numbers" => "把名字里每一段连续数字补足位数，例如 1 变成 001",
        "number" => "自动添加连续编号，可设从几开始、每次加几、补齐几位和放的位置",
        "renumber" => "把整个名字换成序号（如 0001），保留扩展名，适合照片视频",
        "randomize" => "在名字开头或末尾加入随机字符，预览什么样，执行后就是什么样",
        "date_insert" => "把文件最后修改的日期加到名字开头或末尾",
        "ext_fix" => "按文件真实内容改正明显对不上的扩展名，如其实是 PNG",
        "extension" => "换掉扩展名、删掉扩展名，或只把扩展名改成大写/小写",
        "llm" => "让大模型按要求精简文件名；需先在「供应商配置」填好密钥",
        "template" => "用大括号插入原名称、序号、日期等，拼出新名字",
        _ => "请按右侧属性填写",
    }
}

/// 属性面板底部的白话补充说明：只解释最容易误解的地方，不重复字段标题。
/// 每行控制在约 40 个汉字以内，避免在常规窗口宽度下被截断。
pub fn rule_help_lines(kind: &str) -> &'static [&'static str] {
    match kind {
        "delete" => &["会把名字里出现的一模一样的文字全部删掉，区分大小写。"],
        "remove_chars" => &["列出的每个字符都会被删掉，名字里出现几次就删几次。"],
        "replace" => &["区分大小写；「换成什么」留空，就表示把找到的文字删掉。"],
        "regex" => &["用符号描述要找的文字，如 \\d+ 是连续数字；\\1 代表第 1 个括号里的内容。"],
        "cut" => &["分隔符按完整文字匹配，区分大小写；找不到就不改名字。"],
        "case" => &["只影响英文字母等有大小写之分的字符，中文、数字和符号不变。"],
        "trim" => &["只去掉名字最前和最后两头的字符，不会删中间的内容。"],
        "collapse" => &["同一段文字连续出现多次时只留下一个；只出现一次的不变。"],
        "slug" => &["只保留英文字母、数字和连接符并转成小写；中文会被去掉。"],
        "translit" => &["例如 Привет 会变成 Privet；中文保持原样，不需要填写。"],
        "zhconv" => &["只转换汉字，英文、数字和符号都保持原样。"],
        "filename_clean" => &["Windows 不允许的字符会换成指定字符，并去掉结尾的空格和点。"],
        "pad_numbers" => &["名字里的每一段连续数字都会补足位数，例如 1 变成 001。"],
        "renumber" => &["原来的名字会被序号完全替换；文件的扩展名保持原样。"],
        "date_insert" => &["日期取自文件最后修改时间，不是今天的日期。"],
        "ext_fix" => &["会读取文件内容判断真实格式，只纠正明显对不上的扩展名。"],
        "extension" => &["只改最后一个点后面的扩展名，名字主体保持不变。"],
        "template" => &[
            "直接写的文字原样保留；大括号 {} 用于插入会变化的内容。",
            "{name}原名称（不含扩展名）、{n}序号（{n:03}表示补成3位）、{ext}原扩展名。",
            "{parent}所在目录、{year}/{month}/{day}文件日期、{date}今天。",
        ],
        _ => &[],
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
        "move" => ("2", "1", "1"),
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
            .insert("reverse".into(), Value::String("0".into()));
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
        assert!(rule_a_placeholder("llm").contains("留空沿用全局要求"));
        assert_eq!(
            rule_a_placeholder("replace"),
            "输入要查找的文字（区分大小写）"
        );
        assert!(rule_a_placeholder("regex").contains("\\d+"));
        assert_ne!(rule_a_placeholder("llm"), rule_a_placeholder("replace"));
        assert_eq!(rule_a_placeholder("unknown"), "请填写");
        for kind in rules::RULE_KINDS {
            assert!(
                !rule_a_placeholder(kind.id).is_empty(),
                "kind {} should have a hint",
                kind.id
            );
            assert!(!rule_b_placeholder(kind.id).is_empty());
            assert!(!rule_c_placeholder(kind.id).is_empty());
            let picker_hint = rule_picker_hint(kind.id);
            assert!(picker_hint.chars().count() > 4);
            // 卡片内宽约 184px：12px 字号最多排两行、每行约 15 个汉字。
            assert!(
                picker_hint.chars().count() <= 30,
                "{} 的卡片说明超过两行：{picker_hint}",
                kind.id
            );
        }
        // 容易误解的属性都在右侧给出白话补充，且每行不会长到常规窗口放不下。
        for kind in [
            "delete",
            "remove_chars",
            "replace",
            "regex",
            "cut",
            "case",
            "trim",
            "collapse",
            "slug",
            "translit",
            "zhconv",
            "filename_clean",
            "pad_numbers",
            "renumber",
            "date_insert",
            "ext_fix",
            "extension",
            "template",
        ] {
            let lines = rule_help_lines(kind);
            assert!(!lines.is_empty(), "{kind} 应有易懂的补充说明");
            for line in lines {
                assert!(line.chars().count() <= 48, "{kind} 说明过长：{line}");
            }
        }
        assert_eq!(rule_help_lines("template").len(), 3);
    }

    #[test]
    fn chinese_choice_controls_map_to_core_values_and_cycle_without_losing_current() {
        for (options, expected_first) in [
            (INSERT_POSITION, "suffix"),
            (CUT_SIDE, "after"),
            (CASE_MODE, "lower"),
            (NUMBER_POSITION, "prefix"),
            (NUMBER_SCOPE, "global"),
            (ZHCONV_DIRECTION, "s2t"),
            (HASH_ALGORITHM, "md5"),
            (PREFIX_SUFFIX, "suffix"),
            (EXTENSION_MODE, ""),
            (EXT_FIX_FALLBACK, "keep"),
            (LLM_LANGUAGE, "zh"),
            (LLM_STYLE, "natural"),
            (SCOPE_CHOICES, "text"),
        ] {
            assert_eq!(options[0].0, expected_first);
            for (value, label) in options {
                assert!(!label.is_empty(), "{value} 应有中文标签");
                assert_eq!(choice_label(options, value), *label);
                for raw in [
                    "prefix", "suffix", "before", "after", "natural", "kebab", "snake",
                ] {
                    assert!(
                        !label.eq_ignore_ascii_case(raw),
                        "界面不能直接展示原始代号 {raw}"
                    );
                }
            }
        }
        // 每种选择器都从当前值走到下一个选项，走到末尾回到第一项。
        for options in [
            CASE_MODE,
            EXTENSION_MODE,
            NUMBER_SCOPE,
            SCOPE_CHOICES,
            LLM_STYLE,
        ] {
            let mut chain = vec![default_rule("case")];
            let field = RuleChoiceField::A;
            chain[0].a = options[0].0.to_string();
            for index in 1..options.len() {
                assert!(cycle_rule_choice(&mut chain, 0, field, options));
                assert_eq!(chain[0].a, options[index].0);
            }
            assert!(cycle_rule_choice(&mut chain, 0, field, options));
            assert_eq!(chain[0].a, options[0].0, "循环回到第一项");
        }
        // extras 字段（编号范围 / LLM 风格）也直接写回核心配置。
        let mut chain = vec![default_rule("llm")];
        assert!(cycle_rule_choice(
            &mut chain,
            0,
            RuleChoiceField::Extra("style"),
            LLM_STYLE
        ));
        assert_eq!(
            chain[0].extras.get("style").and_then(Value::as_str),
            Some("short")
        );
        assert!(
            cycle_rule_choice(&mut chain, 9, RuleChoiceField::Extra("style"), LLM_STYLE) == false
        );
        // 真实下拉选择直接写入指定选项，不再依赖点击循环。
        assert!(set_rule_choice(
            &mut chain,
            0,
            RuleChoiceField::Extra("style"),
            "camel"
        ));
        assert_eq!(
            chain[0].extras.get("style").and_then(Value::as_str),
            Some("camel")
        );
        assert!(!set_rule_choice(
            &mut chain,
            9,
            RuleChoiceField::Extra("style"),
            "short"
        ));
    }

    #[test]
    fn only_relevant_attributes_are_shown_and_old_raw_footer_is_gone() {
        assert_eq!(rule_label_width("hash"), 67.0);
        assert_eq!(RULE_PROP_GAP, 14.0);
        assert_eq!(rule_label_width("replace"), 55.0);
        assert_eq!(rule_label_width("randomize"), 67.0);
        assert_eq!(rule_label_width("number"), 55.0);
        assert_eq!(rule_label_width("filename_clean"), 91.0);
        assert_eq!(rule_label_width("llm"), 67.0);
        assert_eq!(rule_label_width("slug"), 79.0);
        assert_eq!(rule_label_width("move"), 79.0);
        assert_eq!(rule_label_width("extension"), 79.0);
        assert_eq!(rule_label_width("template"), 67.0);
        assert_eq!(rule_label_width("delete"), 79.0);
        assert_eq!(rule_label_width("cut"), 67.0);
        for kind in TEXT_RULE_KINDS {
            assert!(rule_label_width(kind) >= 55.0);
        }
        assert!(!supports_scope("extension"));
        assert!(!supports_scope("ext_fix"));
        assert!(!supports_scope("number"));
        assert!(!supports_scope("renumber"));
        assert!(!supports_scope("llm"));
        for kind in TEXT_RULE_KINDS {
            if !matches!(
                kind,
                "extension" | "ext_fix" | "number" | "renumber" | "llm"
            ) {
                assert!(supports_scope(kind), "{kind} 应可使用作用范围");
            }
        }
        assert!(!needs_occurrence("cut", "text"));
        assert!(!needs_occurrence("replace", "text"));
        assert!(needs_occurrence("replace", "after"));
        assert!(!needs_occurrence("replace", "range"));
        assert!(needs_scope_charset("replace", "range"));
        assert!(needs_scope_charset("hash", "before"));
        assert!(!needs_scope_charset("replace", "text"));
        assert!(!needs_scope_charset("number", "before"));
        let src = include_str!("workspace.rs");
        let removed_footer = ["已开放全部 24 种规则", "；LLM 精简的 A/B/C"].concat();
        assert!(!src.contains(&removed_footer));
        // 切取属性只保留两个直白选项，旧术语不再出现在界面源码。
        assert_eq!(choice_label(CUT_SIDE, "after"), "只保留分隔符后面的内容");
        assert_eq!(choice_label(CUT_SIDE, "before"), "只保留分隔符前面的内容");
        assert_eq!(CUT_SIDE.len(), 2, "切取只保留前/后两个直白选项");
        let mut cut = default_rule("cut");
        assert_eq!((cut.a.as_str(), cut.c.as_str()), ("keep", "after"));
        assert!(set_rule_choice(
            std::slice::from_mut(&mut cut),
            0,
            RuleChoiceField::C,
            "before"
        ));
        assert_eq!((cut.a.as_str(), cut.c.as_str()), ("keep", "before"));
        // 大小写不再展示两个结果完全相同的选项。
        assert!(CASE_MODE.iter().all(|(value, _)| *value != "sentence"));
        let folded_case = rules::make_rule("case", "sentence", "", "");
        assert_eq!(folded_case.a, "capitalize");
        assert_eq!(
            choice_label(CASE_MODE, &folded_case.a),
            "开头字母大写，其余变小写"
        );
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

    struct UiRuleTestCtx {
        path: String,
    }

    impl namecat_core::ctx::VarSource for UiRuleTestCtx {
        fn var(&self, key: &str) -> Option<String> {
            key.starts_with("date:").then(|| "2024-06-07".to_string())
        }
        fn seed_key(&self) -> String {
            "seed".to_string()
        }
        fn path(&self) -> Option<String> {
            Some(self.path.clone())
        }
        fn is_dir(&self) -> Option<bool> {
            Some(false)
        }
        fn num(&self) -> Option<i64> {
            None
        }
        fn width(&self) -> Option<i64> {
            None
        }
        fn extra(&self, key: &str) -> Option<String> {
            (key == "llm").then(|| "海边日落".to_string())
        }
    }

    #[test]
    fn all_24_ui_default_and_localized_options_produce_real_transformations() {
        let base = std::env::temp_dir().join(format!("filecat_gpui_rules_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&base);
        std::fs::create_dir_all(&base).expect("create isolated rule fixture");
        let image_path = base.join("photo.jpg");
        // 真实 PNG 文件头，故意用 .jpg 扩展名供“按真实类型改正扩展名”识别。
        std::fs::write(
            &image_path,
            [0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A],
        )
        .expect("write image fixture");
        let ctx = UiRuleTestCtx {
            path: image_path.to_string_lossy().into_owned(),
        };
        let run = |kind: &str, text: &str, configure: &dyn Fn(&mut Rule)| -> String {
            let mut rule = default_rule(kind);
            configure(&mut rule);
            rules::transform(&rule, text, 7, 3, Some(&ctx))
        };
        let unchanged = |_: &mut Rule| {};
        for kind in TEXT_RULE_KINDS {
            let desc = rules::describe(&default_rule(kind));
            assert!(!desc.contains(" @"), "{kind} 摘要不应含 @ 代号：{desc}");
            for raw in [
                "natural", "kebab", "snake", "prefix", "suffix", "keep", "remove",
            ] {
                assert!(
                    !desc
                        .split(|c: char| !c.is_alphanumeric() && c != '_' && c != '-')
                        .any(|word| word.eq_ignore_ascii_case(raw)),
                    "{kind} 摘要仍显示原始代号 {raw}：{desc}"
                );
            }
        }
        assert_eq!(run("insert", "abc", &unchanged), "abc补充");
        assert_eq!(run("insert", "abc", &|r| r.a = "prefix".into()), "补充abc");
        assert_eq!(
            run("insert", "a-b", &|r| {
                r.a = "before".into();
                r.b = "-".into();
                r.c = "X".into();
            }),
            "aX-b"
        );
        assert_eq!(run("delete", "a-b-c", &|r| r.a = "-".into()), "abc");
        assert_eq!(run("remove_chars", "a-b_c", &|r| r.a = "-_".into()), "abc");
        assert_eq!(
            run("replace", "a-a", &|r| {
                r.a = "a".into();
                r.b = "X".into();
            }),
            "X-X"
        );
        assert_eq!(
            run("regex", "ab12cd", &|r| {
                r.a = "\\d+".into();
                r.b = "N".into();
            }),
            "abNcd"
        );
        assert_eq!(run("cut", "abc-def", &unchanged), "def");
        assert_eq!(
            run("cut", "abc-def", &|r| {
                r.a = "keep".into();
                r.c = "before".into();
            }),
            "abc"
        );
        assert_eq!(
            run("cut", "abc-def", &|r| {
                r.a = "remove".into();
                r.c = "after".into();
            }),
            "abc"
        );
        assert_eq!(run("case", "AbC", &unchanged), "abc");
        assert_eq!(run("case", "AbC", &|r| r.a = "upper".into()), "ABC");
        assert_eq!(run("case", "ab cd", &|r| r.a = "title".into()), "Ab Cd");
        assert_eq!(run("trim", " abc. ", &unchanged), "abc");
        assert_eq!(run("collapse", "a   b", &unchanged), "a b");
        let numbered = run("number", "abc", &unchanged);
        assert!(numbered.contains('7') && numbered != "abc");
        assert_eq!(run("renumber", "任意长文件名", &unchanged), "0007");
        assert_eq!(run("template", "abc", &unchanged), "007");
        assert_eq!(run("slug", "Hello, World!", &unchanged), "hello_world");
        assert_eq!(run("translit", "Привет", &unchanged), "Privet");
        assert_eq!(run("zhconv", "汉字", &unchanged), "漢字");
        let hashed = run("hash", "abc", &unchanged);
        assert!(hashed.starts_with("abc") && hashed.len() == 11, "{hashed}");
        assert_eq!(run("filename_clean", "a:b?c", &unchanged), "a_b_c");
        assert_eq!(run("move", "abcd", &unchanged), "bacd");
        assert_eq!(run("pad_numbers", "a1", &unchanged), "a001");
        let randomized = run("randomize", "abc", &unchanged);
        assert!(randomized != "abc" && randomized.ends_with("abc"));
        assert_eq!(run("date_insert", "abc", &unchanged), "abc2024-06-07");
        assert_eq!(run("ext_fix", "photo.jpg", &unchanged), "photo.png");
        assert_eq!(run("extension", "a.jpg", &unchanged), "a.txt");
        assert_eq!(
            run("extension", "a.JPG", &|r| r.b = "lower".into()),
            "a.jpg"
        );
        assert_eq!(run("extension", "a.jpg", &|r| r.b = "remove".into()), "a");
        assert_eq!(
            run("extension", "a.JPG", &|r| r.b = "upper".into()),
            "a.JPG"
        );
        let unknown_path = base.join("plain.unknown");
        std::fs::write(&unknown_path, b"not a recognized file format")
            .expect("write unknown fixture");
        let unknown_ctx = UiRuleTestCtx {
            path: unknown_path.to_string_lossy().into_owned(),
        };
        let mut guess = default_rule("ext_fix");
        guess.a = "guess".into();
        assert_eq!(
            rules::transform(&guess, "photo.unknown", 7, 3, Some(&unknown_ctx)),
            "photo.bin"
        );
        assert_eq!(run("llm", "IMG_001", &unchanged), "海边日落");
        let _ = std::fs::remove_dir_all(&base);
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

/// 用户点“执行重命名”那一刻冻结的计划。确认只能执行它，不能读取之后可能
/// 被 F5、规则输入或后台 LLM 回调改写的 workspace.plan。
#[derive(Clone, Debug)]
pub struct ApplySnapshot {
    pub root: String,
    pub items: Vec<namecat_core::scan::ScanItem>,
    pub planned: Vec<PlannedItem>,
    pub rules: Vec<Rule>,
    pub revision: u64,
}

/// 工作台虚拟列表一行的只读展示数据。每帧只准备轻量字符串，真正创建 GPUI
/// 元素的数量由可视窗口决定，而不是由扫描条目总数决定。
struct WorkspaceRowModel {
    index: usize,
    number: String,
    kind: String,
    name: String,
    new_name: String,
    new_color: u32,
    folder: String,
    status: String,
    status_color: u32,
    note: String,
    checked: bool,
}

/// 所有规则属性输入框/下拉框的统一宽度，避免长短参差。
pub const RULE_CONTROL_WIDTH: f32 = 300.0;
/// 标签文字右缘与控件左缘之间的留白（比上一版10px略宽）。
pub const RULE_PROP_GAP: f32 = 14.0;

/// 标签列宽只由当前规则最长标签决定：字数×12px + 固定 7px 余量。
/// 因此不同规则标签左缘留白一致，也不会让短标签规则多出一截空白；
/// 文字右对齐、控件左对齐。
pub fn rule_label_width(kind: &str) -> f32 {
    let chars = match kind {
        "insert" | "delete" | "remove_chars" | "trim" | "collapse" => 6,
        "filename_clean" => 7,
        "regex" | "hash" | "pad_numbers" | "randomize" | "ext_fix" | "llm" | "template" | "cut" => {
            5
        }
        "slug" | "move" | "extension" => 6,
        _ => 4,
    };
    (chars as f32) * 12.0 + 7.0
}

#[derive(Clone, Copy)]
pub struct OpenRuleChoice {
    pub index: usize,
    pub field: RuleChoiceField,
    pub options: RuleChoice,
    pub at: Point<Pixels>,
    pub width: f32,
}

/// 属性面板里可循环切换的中文选项（值为核心识别的参数，界面只展示中文标签）。
pub type RuleChoice = &'static [(&'static str, &'static str)];

pub const INSERT_POSITION: RuleChoice = &[
    ("suffix", "加到名字末尾"),
    ("prefix", "加到名字开头"),
    ("before", "插到指定文字前面"),
    ("after", "插到指定文字后面"),
];
pub const CUT_SIDE: RuleChoice = &[
    ("after", "只保留分隔符后面的内容"),
    ("before", "只保留分隔符前面的内容"),
];
pub const CASE_MODE: RuleChoice = &[
    ("lower", "全部改成小写"),
    ("upper", "全部改成大写"),
    ("title", "每个英文单词首字母大写"),
    ("capitalize", "开头字母大写，其余变小写"),
    ("swap", "大写和小写互换"),
];
pub const NUMBER_POSITION: RuleChoice = &[
    ("prefix", "放在名字最前面"),
    ("suffix", "放在名字最后面"),
    ("before", "放在指定文字前面"),
    ("after", "放在指定文字后面"),
];
pub const NUMBER_SCOPE: RuleChoice = &[
    ("global", "全部一起连续编号"),
    ("folder", "每个文件夹单独编号"),
    ("kind", "每种类型单独编号"),
    ("folder_kind", "每个文件夹内再按类型编号"),
];
pub const ZHCONV_DIRECTION: RuleChoice =
    &[("s2t", "简体中文转繁体中文"), ("t2s", "繁体中文转简体中文")];
pub const HASH_ALGORITHM: RuleChoice = &[
    ("md5", "MD5（最常用）"),
    ("sha1", "SHA-1"),
    ("sha256", "SHA-256"),
    ("crc32", "CRC-32"),
];
pub const PREFIX_SUFFIX: RuleChoice = &[("suffix", "放到名字末尾"), ("prefix", "放到名字开头")];
pub const EXTENSION_MODE: RuleChoice = &[
    ("", "换成新的扩展名"),
    ("remove", "删掉扩展名"),
    ("lower", "只把扩展名改成小写"),
    ("upper", "只把扩展名改成大写"),
];
pub const EXT_FIX_FALLBACK: RuleChoice = &[("keep", "保持原扩展名"), ("guess", "一律改成 .bin")];
pub const LLM_LANGUAGE: RuleChoice = &[
    ("zh", "中文"),
    ("en", "英文"),
    ("ja", "日文"),
    ("ko", "韩文"),
    ("fr", "法文"),
    ("de", "德文"),
];
pub const LLM_STYLE: RuleChoice = &[
    ("natural", "自然顺口（默认）"),
    ("short", "尽量简短的关键词"),
    ("kebab", "小写英文，用短横线连接"),
    ("snake", "小写英文，用下划线连接"),
    ("camel", "英文单词首字母大写连写"),
];
pub const SCOPE_CHOICES: RuleChoice = &[
    ("text", "整个名字"),
    ("after", "只改这段文字之后（不含它）"),
    ("before", "只改这段文字之前（不含它）"),
    ("from", "从这段文字开始一直改到末尾（含它）"),
    ("until", "从开头一直改到这段文字为止（含它）"),
    ("range", "只改指定的第几个到第几个字"),
];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RuleChoiceField {
    A,
    B,
    C,
    Selector,
    Extra(&'static str),
}

fn rule_choice_value(rule: &Rule, field: RuleChoiceField) -> String {
    match field {
        RuleChoiceField::A => rule.a.clone(),
        RuleChoiceField::B => rule.b.clone(),
        RuleChoiceField::C => rule.c.clone(),
        RuleChoiceField::Selector => rule.selector.clone(),
        RuleChoiceField::Extra(key) => rule
            .extras
            .get(key)
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_string(),
    }
}

/// 当前值对应的中文标签；旧预设里的别名/未知值也回退成可读中文。
pub fn choice_label(options: RuleChoice, current: &str) -> &'static str {
    let normalized = current.trim().to_lowercase();
    let pos = options
        .iter()
        .position(|(value, _)| value.eq_ignore_ascii_case(&normalized));
    options[pos.unwrap_or(0)].1
}

/// 将指定字段切换为下一个中文选项；返回是否发生变化。
#[cfg(test)]
pub fn cycle_rule_choice(
    rules: &mut [Rule],
    index: usize,
    field: RuleChoiceField,
    options: RuleChoice,
) -> bool {
    let Some(rule) = rules.get_mut(index) else {
        return false;
    };
    let current = rule_choice_value(rule, field);
    let pos = options
        .iter()
        .position(|(value, _)| value.eq_ignore_ascii_case(current.trim()));
    let next = options[(pos.map_or(0, |p| p + 1)) % options.len()].0;
    match field {
        RuleChoiceField::A => rule.a = next.to_string(),
        RuleChoiceField::B => rule.b = next.to_string(),
        RuleChoiceField::C => rule.c = next.to_string(),
        RuleChoiceField::Selector => rule.selector = next.to_string(),
        RuleChoiceField::Extra(key) => {
            rule.extras
                .insert(key.to_string(), Value::String(next.to_string()));
        }
    }
    true
}

/// 从下拉菜单选定一个选项，直接写回核心参数。返回是否找到对应规则。
pub fn set_rule_choice(
    rules: &mut [Rule],
    index: usize,
    field: RuleChoiceField,
    value: &str,
) -> bool {
    let Some(rule) = rules.get_mut(index) else {
        return false;
    };
    match field {
        RuleChoiceField::A => rule.a = value.to_string(),
        RuleChoiceField::B => rule.b = value.to_string(),
        RuleChoiceField::C => rule.c = value.to_string(),
        RuleChoiceField::Selector => rule.selector = value.to_string(),
        RuleChoiceField::Extra(key) => {
            rule.extras
                .insert(key.to_string(), Value::String(value.to_string()));
        }
    }
    true
}

/// 某类规则是否真正使用「作用范围（selector）」及其定位字符/第几次出现。
pub fn supports_scope(kind: &str) -> bool {
    !matches!(
        kind,
        "extension" | "ext_fix" | "renumber" | "number" | "llm"
    )
}

/// 只有选中的高级范围需要时，才显示「第几次出现」。
pub fn needs_occurrence(kind: &str, selector: &str) -> bool {
    let _ = kind;
    matches!(selector, "after" | "before" | "from" | "until")
}

/// 只有「定位到某段文字」的高级范围才需要填写定位文字/区间。
pub fn needs_scope_charset(kind: &str, selector: &str) -> bool {
    supports_scope(kind) && matches!(selector, "after" | "before" | "from" | "until" | "range")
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
    pub open_choice: Option<OpenRuleChoice>,
    pub choice_bounds:
        std::rc::Rc<std::cell::RefCell<std::collections::HashMap<&'static str, Bounds<Pixels>>>>,
    pub rule_list_scroll: ScrollHandle,
    pub preview_scroll: ListState,
    pub props_scroll: ScrollHandle,
    pub picker_scroll: ScrollHandle,
    pub presets_scroll: ScrollHandle,
    /// 放大预览：隐藏页头、工具栏和规则区，让预览卡占满整页；Esc 或再点一次还原。
    pub preview_focus: bool,
    pub advanced_open: bool,
    pub advanced_at: Point<Pixels>,
    pub advanced_filter: AdvancedScanFilter,
    pub adv_only_input: Entity<TextInput>,
    pub adv_exclude_input: Entity<TextInput>,
    pub adv_include_exts_input: Entity<TextInput>,
    pub adv_exclude_exts_input: Entity<TextInput>,
    pub adv_depth_input: Entity<TextInput>,
    pub adv_verify_draft: bool,
    pub plan: Option<Vec<PlannedItem>>,
    pub scanning: bool,
    pub planning: bool,
    pub executing: bool,
    pub scan_generation: u64,
    pub plan_generation: u64,
    pub plan_revision: u64,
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
            open_choice: None,
            choice_bounds: std::rc::Rc::new(std::cell::RefCell::new(
                std::collections::HashMap::new(),
            )),
            rule_list_scroll: ScrollHandle::new(),
            preview_scroll: ListState::new(0, ListAlignment::Top, px(238.0)),
            props_scroll: ScrollHandle::new(),
            picker_scroll: ScrollHandle::new(),
            presets_scroll: ScrollHandle::new(),
            preview_focus: false,
            advanced_open: false,
            advanced_at: gpui::point(px(0.0), px(0.0)),
            advanced_filter: AdvancedScanFilter::default(),
            adv_only_input: cx
                .new(|cx| TextInput::new(cx, "", "例如 IMG_ 或 2024", 300.0, 30.0, 12.0)),
            adv_exclude_input: cx
                .new(|cx| TextInput::new(cx, "", "例如 副本 或 .tmp", 300.0, 30.0, 12.0)),
            adv_include_exts_input: cx.new(|cx| {
                TextInput::new(cx, "", "例如 jpg, png（留空不限扩展名）", 300.0, 30.0, 12.0)
            }),
            adv_exclude_exts_input: cx.new(|cx| {
                TextInput::new(
                    cx,
                    "",
                    "例如 tmp, log, bak（留空不排除）",
                    300.0,
                    30.0,
                    12.0,
                )
            }),
            adv_depth_input: cx
                .new(|cx| TextInput::new(cx, "", "留空=最多12层；可填 1 到 64", 300.0, 30.0, 12.0)),
            adv_verify_draft: false,
            plan: None,
            scanning: false,
            planning: false,
            executing: false,
            scan_generation: 0,
            plan_generation: 0,
            plan_revision: 0,
            unchecked: std::collections::HashSet::new(),
            drop_selected: None,
            drop_strict: false,
            rule_a_input: cx.new(|cx| {
                TextInput::new(cx, "", "要查找的文字", 0.0, 30.0, 12.0).flexible_framed()
            }),
            rule_b_input: cx.new(|cx| {
                TextInput::new(cx, "", "替换为（可留空）", 0.0, 30.0, 12.0).flexible_framed()
            }),
            rule_c_input: cx.new(|cx| {
                TextInput::new(cx, "", "参数 C（部分规则使用）", 0.0, 30.0, 12.0).flexible_framed()
            }),
            rule_step_input: cx.new(|cx| {
                TextInput::new(cx, "1", "每次加几，默认 1", 0.0, 30.0, 12.0).flexible_framed()
            }),
            rule_scope_input: cx.new(|cx| {
                TextInput::new(
                    cx,
                    "global",
                    "global/folder/kind/folder_kind",
                    0.0,
                    30.0,
                    12.0,
                )
                .flexible_framed()
            }),
            rule_reverse_input: cx.new(|cx| {
                TextInput::new(cx, "0", "倒序 1，否 0", 0.0, 30.0, 12.0).flexible_framed()
            }),
            rule_selector_input: cx.new(|cx| {
                TextInput::new(
                    cx,
                    "text",
                    "text/after/before/from/until/range",
                    0.0,
                    30.0,
                    12.0,
                )
                .flexible_framed()
            }),
            rule_charset_input: cx
                .new(|cx| TextInput::new(cx, "", "定位文字", 0.0, 30.0, 12.0).flexible_framed()),
            rule_occurrence_input: cx.new(|cx| {
                TextInput::new(cx, "1", "第几次出现，默认 1", 0.0, 30.0, 12.0).flexible_framed()
            }),
            rule_style_input: cx.new(|cx| {
                TextInput::new(cx, "natural", "natural / concise / …", 0.0, 30.0, 12.0)
                    .flexible_framed()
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

    /// 切换「放大预览」：放大时关闭会随页头/规则区一起隐藏的浮层；返回切换后的状态。
    pub fn toggle_preview_focus(&mut self) -> bool {
        self.preview_focus = !self.preview_focus;
        if self.preview_focus {
            self.advanced_open = false;
            self.open_choice = None;
            self.presets_open = false;
        }
        self.preview_focus
    }

    fn toolbar(&self, cx: &mut Context<FileCatApp>) -> AnyElement {
        let row1 = div()
            .flex()
            .items_center()
            .gap(px(10.0))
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
                            this.workspace.scan(cx);
                            this.status = if this.workspace.root.trim().is_empty() {
                                "请先选择要处理的文件夹".into()
                            } else {
                                "正在后台扫描…".into()
                            };
                            cx.notify();
                        },
                    ),
                ),
            );

        let only_probe = crate::dropdown::probe("ws-only");
        let only = div()
            .relative()
            .flex_none()
            .child(
                select_box("ws-only", ONLY_LABELS[self.only_idx], 148.0, 32.0).on_click(
                    cx.listener(
                        |this: &mut FileCatApp,
                         event: &gpui::ClickEvent,
                         _window: &mut Window,
                         cx| {
                            let items = ONLY_LABELS
                                .iter()
                                .enumerate()
                                .map(|(i, label)| DropdownItem::new(i.to_string(), *label))
                                .collect();
                            let p = event.position();
                            let selected = this.workspace.only_idx.to_string();
                            this.dropdown.open_at(
                                "ws-only",
                                148.0,
                                items,
                                Some(selected),
                                gpui::point(p.x - px(74.0), p.y + px(8.0)),
                            );
                            cx.notify();
                        },
                    ),
                ),
            )
            .child(only_probe);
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
        let active_filters = self.advanced_filter.active_count();
        let advanced = div()
            .id("ws-advanced")
            .flex()
            .flex_none()
            .items_center()
            .gap(px(4.0))
            .cursor_pointer()
            .hover(|s| s.opacity(0.75))
            .on_click(cx.listener(
                |this: &mut FileCatApp, event: &gpui::ClickEvent, _window: &mut Window, cx| {
                    if this.workspace.advanced_open {
                        this.workspace.discard_advanced_drafts(cx);
                    } else {
                        let p = event.position();
                        this.workspace
                            .open_advanced(gpui::point(p.x - px(24.0), p.y + px(18.0)), cx);
                    }
                    cx.notify();
                },
            ))
            .child(text(
                "高级筛选",
                12.0,
                if active_filters > 0 { BRAND } else { T2 },
                active_filters > 0,
            ))
            .when(active_filters > 0, |d| {
                d.child(text(
                    format!("已设 {active_filters} 项"),
                    12.0,
                    BRAND,
                    false,
                ))
            })
            .child(icon(
                if self.advanced_open {
                    "arrdown"
                } else {
                    "right"
                },
                T2,
                12.0,
            ));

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
                    .child(text("规则链", 16.0, T1, false))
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
                                this.workspace.advanced_open = false;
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
                    .relative()
                    .flex_1()
                    .min_h(px(0.0))
                    .flex()
                    .flex_col()
                    .child(
                        div()
                            .id("ws-rule-list")
                            .flex_1()
                            .min_h(px(0.0))
                            .overflow_y_scroll()
                            .track_scroll(&self.rule_list_scroll)
                            .flex()
                            .flex_col()
                            .gap(px(4.0))
                            .p(px(6.0))
                            .bg(rgb(WHITE))
                            .border(px(1.0))
                            .border_color(rgb(LINE))
                            .rounded(px(8.0))
                            .children(self.rules.iter().enumerate().map(|(i, rule)| {
                                let selected = self.selected_rule == Some(i);
                                let title = rules::rule_kind_text(&rule.kind).unwrap_or("规则");
                                let desc = rules::describe(rule);
                                let summary = desc
                                    .strip_prefix(title)
                                    .map(str::trim)
                                    .filter(|text| !text.is_empty())
                                    .unwrap_or(desc.as_str());
                                div()
                            .id(SharedString::from(format!("ws-rule-{i}")))
                            .h(px(36.0))
                            .flex_none()
                            .flex()
                            .items_center()
                            .gap(px(8.0))
                            .pl(px(8.0))
                            .pr(px(16.0))
                            .rounded(px(R_SM))
                            // 未启用规则用更深的中性灰底 + 淡字 + 「未启用」徽标，和正常/选中状态一眼区分。
                            .bg(rgb(if !rule.enabled {
                                0xECEEF2
                            } else if selected {
                                BRAND_SOFT
                            } else {
                                0xF7F7F7
                            }))
                            .cursor_pointer()
                            .when(rule.enabled, |d| d.hover(|s| s.bg(rgb(BRAND_SOFT_HI))))
                            .when(!rule.enabled, |d| {
                                d.hover(|s| s.bg(rgb(0xE4E7EC)))
                            })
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
                                                this.workspace.invalidate_plan();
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
                                    .text_size(px(12.0))
                                    .text_color(rgb(if rule.enabled { T2 } else { T3 }))
                                    .child(summary.to_string()),
                            )
                            .when(!rule.enabled, |d| {
                                d.child(badge("未启用", Tone::Muted))
                            })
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
                            })),
                    )
                    .child(crate::scrollbar::vertical(&self.rule_list_scroll))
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
                    .h(px(32.0))
                    .flex_none()
                    .flex()
                    .items_center()
                    .gap(px(12.0))
                    .child(text("规则属性", 16.0, T1, false))
                    .child(div().flex_1())
                    .child(match self.selected_rule.and_then(|i| self.rules.get(i)) {
                        Some(_) => div()
                            .id("ws-rule-kind")
                            .flex_none()
                            .flex()
                            .items_center()
                            .gap(px(5.0))
                            .py(px(3.0))
                            .cursor_pointer()
                            .hover(|s| s.opacity(0.62))
                            .on_click(cx.listener(
                                |this: &mut FileCatApp,
                                 _: &gpui::ClickEvent,
                                 _window: &mut Window,
                                 cx| {
                                    let Some(i) = this.workspace.selected_rule else {
                                        return;
                                    };
                                    this.workspace.open_choice = None;
                                    this.workspace.rule_picker = Some(RulePickerMode::Replace(i));
                                    cx.notify();
                                },
                            ))
                            .child(text(
                                format!(
                                    "第 {} 条 / 共 {} 条 · 更改类型",
                                    self.selected_rule.map_or(0, |i| i + 1),
                                    self.rules.len()
                                ),
                                11.0,
                                T3,
                                false,
                            ))
                            .child(icon("arrdown", T3, 11.0))
                            .into_any_element(),
                        None => div().into_any_element(),
                    }),
            )
            .child(
                if let Some(rule) = self.selected_rule.and_then(|i| self.rules.get(i)) {
                    self.rule_properties(rule, cx)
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
            // 最高规则（随机化/哈希/切取/移动等 5 行）内容总高约184px；给足视口，
            // 全部规则属性完整显示且不出现仅有几像素可滚的“极小滚动条”。
            .h(px(252.0))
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
        let sort_probe = crate::dropdown::probe("ws-sort");
        let sort = div()
            .relative()
            .flex_none()
            .child(
                select_box("ws-sort", sort_label, 200.0, 26.0).on_click(cx.listener(
                    |this: &mut FileCatApp, event: &gpui::ClickEvent, _window: &mut Window, cx| {
                        let items = scan::sort_modes()
                            .into_iter()
                            .enumerate()
                            .map(|(i, (_, label))| DropdownItem::new(i.to_string(), label))
                            .collect();
                        let p = event.position();
                        let selected = this.workspace.sort_idx.to_string();
                        this.dropdown.open_at(
                            "ws-sort",
                            200.0,
                            items,
                            Some(selected),
                            gpui::point(p.x - px(100.0), p.y + px(8.0)),
                        );
                        cx.notify();
                    },
                )),
            )
            .child(sort_probe);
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
            .on_click(cx.listener(
                |this: &mut FileCatApp, _: &gpui::ClickEvent, _window: &mut Window, cx| {
                    this.dropdown.close();
                    let focused = this.workspace.toggle_preview_focus();
                    this.status = if focused {
                        "已放大预览；点右上角箭头或按 Esc 还原".into()
                    } else {
                        "已还原预览布局".into()
                    };
                    cx.notify();
                },
            ))
            .child(icon(
                if self.preview_focus {
                    "shrink"
                } else {
                    "expand"
                },
                T1,
                14.0,
            ));
        let head = div()
            .flex_none()
            .flex()
            .items_center()
            .gap(px(8.0))
            .py(px(7.0))
            .child(text("预览", 16.0, T1, false))
            .child(div().flex_1())
            .child(text("排序方式", 12.0, T2, false))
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
        let models: Vec<WorkspaceRowModel> = result
            .items
            .iter()
            .enumerate()
            .map(|(i, it)| {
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
                let planned = self.plan.as_ref().and_then(|p| p.get(i));
                let (new_name, new_color) = match planned {
                    Some(p) => (
                        p.new_name.clone(),
                        if p.status == "same" {
                            T3
                        } else if p.status == "ok" {
                            T1
                        } else {
                            ERR
                        },
                    ),
                    None => ("—".into(), T2),
                };
                let (status, status_color) = match planned.map(|p| p.status.as_str()) {
                    Some("ok") => ("待重命名", OK),
                    Some("same") => ("名称未变", T2),
                    Some("conflict") => ("冲突", WARN),
                    Some("error") => ("无效", ERR),
                    Some("skip") => ("已跳过", T3),
                    _ => ("已扫描", T2),
                };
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
                WorkspaceRowModel {
                    index: i,
                    number: format!("{:02}", i + 1),
                    kind: kind_text(&it.kind).to_string(),
                    name: it.name.clone(),
                    new_name,
                    new_color,
                    folder,
                    status: status.to_string(),
                    status_color,
                    note,
                    checked: !self.unchecked.contains(&i),
                }
            })
            .collect();
        let row_count = models.len();
        if self.preview_scroll.item_count() != row_count {
            self.preview_scroll
                .reset_with_uniform_height(row_count, px(34.0));
        }
        let entity = cx.entity();
        let rows = list(self.preview_scroll.clone(), move |i, _window, _cx| {
            let model = &models[i];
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
            let index = model.index;
            let checked = model.checked;
            let toggle = entity.clone();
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
                        .on_click(move |_: &gpui::ClickEvent, _: &mut Window, cx: &mut App| {
                            toggle.update(cx, |this, cx| {
                                if !this.workspace.unchecked.remove(&index) {
                                    this.workspace.unchecked.insert(index);
                                }
                                this.workspace.plan_revision =
                                    this.workspace.plan_revision.wrapping_add(1);
                                cx.notify();
                            });
                        })
                        .child(checkbox(checked)),
                )
                .child(cell(model.number.clone(), T2, Some(56.0), false))
                .child(cell(model.kind.clone(), T1, Some(74.0), false))
                .child(cell(model.name.clone(), T1, None, true))
                .child(cell(model.new_name.clone(), model.new_color, None, true))
                .child(cell(model.folder.clone(), T2, Some(200.0), false))
                .child(cell(
                    model.status.clone(),
                    model.status_color,
                    Some(104.0),
                    false,
                ))
                .child(cell(model.note.clone(), T3, None, true))
                .into_any_element()
        })
        .flex_1()
        .min_h(px(0.0))
        .w_full();
        div()
            .flex_1()
            .min_h(px(0.0))
            .flex()
            .flex_col()
            .gap(px(0.0))
            .child(head)
            .child(hline(LINE))
            .child(
                div()
                    .relative()
                    .flex_1()
                    .min_h(px(0.0))
                    .flex()
                    .flex_col()
                    .child(rows)
                    .child(crate::scrollbar::vertical_virtual(&self.preview_scroll)),
            )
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
                    ok_count == 0 || self.scanning || self.planning || self.executing,
                )
                .on_click(cx.listener(
                    move |this: &mut FileCatApp, _: &gpui::ClickEvent, _window: &mut Window, cx| {
                        let _ = skipped;
                        this.request_workspace_apply(cx);
                    },
                )),
            )
            .into_any_element()
    }

    pub fn scan_placeholder(&mut self, cx: &mut Context<FileCatApp>) {
        let _ = cx;
    }

    pub fn scan(&mut self, cx: &mut Context<FileCatApp>) {
        self.drop_selected = None;
        self.drop_strict = false;
        self.scan_current(cx);
    }

    /// 作废当前预览及所有在途计划任务。确认框持有旧 revision，会被拒绝。
    pub fn invalidate_plan(&mut self) {
        self.plan_generation = self.plan_generation.wrapping_add(1);
        self.planning = false;
        self.plan = None;
        self.plan_revision = self.plan_revision.wrapping_add(1);
    }

    /// 在后台扫描；使用当前 root 与已设置的拖放路径集合（不清空 drop_selected）。
    /// 扫描/哈希/读文件类型的耗时工作不占 GPUI 主线程。完成后若已有规则，自动
    /// 提交后台计划任务；旧 generation 的扫描结果直接丢弃。
    pub fn scan_current(&mut self, cx: &mut Context<FileCatApp>) {
        if self.executing {
            return;
        }
        self.scan_generation = self.scan_generation.wrapping_add(1);
        let generation = self.scan_generation;
        self.invalidate_plan();
        self.unchecked.clear();
        self.scanning = false;
        let root = self.root.trim().to_string();
        if root.is_empty() {
            self.scan_result = None;
            self.scanned = 0;
            cx.notify();
            return;
        }
        self.scanning = true;
        let only = self.only_idx;
        let recursive = self.recursive;
        let hidden = self.include_hidden;
        let sort = self.sort_idx;
        let selected = self.drop_selected.clone();
        let strict = self.drop_strict;
        let filter = self.advanced_filter.clone();
        cx.spawn(async move |this, cx| {
            let result = cx
                .background_executor()
                .spawn(async move {
                    scan_root_selected_filtered(
                        &root, only, recursive, hidden, sort, selected, strict, &filter,
                    )
                })
                .await;
            let _ = this.update(cx, |this, cx| {
                if this.workspace.scan_generation != generation {
                    return;
                }
                this.workspace.scanning = false;
                this.workspace.scanned = result.total();
                this.workspace.scan_result = Some(result);
                if !this.workspace.root.trim().is_empty() {
                    crate::backend::prefs::save_last_root(this.workspace.root.trim());
                }
                this.status = format!("已扫描 {} 项", this.workspace.scanned).into();
                if !this.workspace.rules.is_empty() {
                    this.workspace.recompute(cx);
                    this.start_workspace_llm(cx);
                }
                cx.notify();
            });
        })
        .detach();
        cx.notify();
    }

    /// 从属性面板读回选中规则的 a/b/c 字段，并在已有扫描清单上重新算名校验。
    pub fn on_rule_edited(&mut self, cx: &App) {
        let Some(idx) = self.selected_rule else {
            return;
        };
        let mut invalidated = false;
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
                invalidated = true;
            }
        }
        if invalidated {
            self.invalidate_plan();
        }
    }

    pub fn recompute(&mut self, cx: &mut Context<FileCatApp>) {
        self.refresh_plan(cx);
    }

    /// 冻结当前已完成的预览。扫描/计划/执行仍在进行时不接受新确认。
    pub fn apply_snapshot(&self) -> Option<ApplySnapshot> {
        if self.scanning || self.planning || self.executing {
            return None;
        }
        let scan = self.scan_result.as_ref()?;
        let mut planned = self.plan.clone()?;
        if planned.is_empty() || self.rules.is_empty() {
            return None;
        }
        for i in &self.unchecked {
            if let Some(p) = planned.get_mut(*i) {
                if p.status == "ok" {
                    p.status = "skip".into();
                    p.note = "未勾选，已跳过".into();
                }
            }
        }
        if planned.iter().all(|p| p.status != "ok") {
            return None;
        }
        Some(ApplySnapshot {
            root: self.root.clone(),
            items: scan.items.clone(),
            planned,
            rules: self.rules.clone(),
            revision: self.plan_revision,
        })
    }

    fn sync_rule_fields(&mut self, cx: &mut Context<FileCatApp>) {
        let (a, b, c, step, scope, reverse, _selector, charset, occurrence, style) = self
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
        let kind = self
            .selected_rule
            .and_then(|i| self.rules.get(i))
            .map(|rule| rule.kind.clone())
            .unwrap_or_default();
        let b_hint = rule_b_placeholder(&kind);
        self.rule_b_input
            .update(cx, |input, cx| input.set_placeholder(b_hint, cx));
        let c_hint = rule_c_placeholder(&kind);
        self.rule_c_input
            .update(cx, |input, cx| input.set_placeholder(c_hint, cx));
        let selector = self
            .selected_rule
            .and_then(|i| self.rules.get(i))
            .map(|rule| rule.selector.clone())
            .unwrap_or_default();
        let charset_hint = if kind == "number" {
            "编号要靠着哪段文字放，就填这段完整文字（区分大小写）"
        } else if selector == "range" {
            "例如 2-4 表示只处理第 2 到第 4 个字（含两端，从 1 开始数）"
        } else {
            "要定位的完整文字，区分大小写，例如 .The（找不到就不修改）"
        };
        self.rule_charset_input
            .update(cx, |input, cx| input.set_placeholder(charset_hint, cx));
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
        self.invalidate_plan();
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
        self.invalidate_plan();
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
        self.invalidate_plan();
        self.sync_rule_fields(cx);
    }

    /// 后台计算规则链与校验。plan_generation 是计划的版本：规则、预设、扫描、
    /// LLM 回填每改变一次就换新任务；旧任务即使迟到也不能覆盖新计划。
    fn refresh_plan(&mut self, cx: &mut Context<FileCatApp>) {
        if self.scanning || self.executing {
            return;
        }
        let Some(scan_items) = self.scan_result.as_ref().map(|s| s.items.clone()) else {
            return;
        };
        if self.rules.is_empty() {
            self.invalidate_plan();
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
        let rules = self.rules.clone();
        let overrides = self.plan_overrides.clone();
        let by_item = self.llm_item_by_rule.clone();
        let by_rule = self.llm_by_rule.clone();
        self.plan_generation = self.plan_generation.wrapping_add(1);
        let generation = self.plan_generation;
        self.planning = true;
        self.plan = None;
        self.plan_revision = self.plan_revision.wrapping_add(1);
        cx.notify();
        cx.spawn(async move |this, cx| {
            let plan = cx
                .background_executor()
                .spawn(async move {
                    if !by_item.is_empty() {
                        compute_plan_with_item_llm(&scan_items, &rules, &overrides, Some(&by_item))
                    } else {
                        let llm_by_rule = if by_rule.is_empty() {
                            None
                        } else {
                            Some(&by_rule)
                        };
                        compute_plan_with_llm_rules(&scan_items, &rules, &overrides, llm_by_rule)
                    }
                })
                .await;
            let _ = this.update(cx, |this, cx| {
                if this.workspace.plan_generation != generation || this.workspace.executing {
                    return;
                }
                this.workspace.planning = false;
                this.workspace.plan = Some(plan);
                this.workspace.plan_revision = this.workspace.plan_revision.wrapping_add(1);
                this.status = format!("预览已更新：{} 项", this.workspace.scanned).into();
                cx.notify();
            });
        })
        .detach();
    }

    pub fn apply_preset(&mut self, preset: Preset, cx: &mut Context<FileCatApp>) {
        self.rules = preset.rules;
        self.selected_rule = if self.rules.is_empty() { None } else { Some(0) };
        self.invalidate_plan();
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

    fn prop_row(
        label: &'static str,
        label_width: f32,
        gap: f32,
        control: AnyElement,
    ) -> AnyElement {
        div()
            .flex()
            .items_center()
            .gap(px(gap))
            .child(
                div()
                    .w(px(label_width))
                    .flex_none()
                    .flex()
                    .justify_end()
                    .child(text(label, 12.0, T2, false)),
            )
            .child(control)
            .into_any_element()
    }

    fn choice_row(
        &self,
        cx: &mut Context<FileCatApp>,
        id: &'static str,
        label: &'static str,
        current: &str,
        field: RuleChoiceField,
        options: RuleChoice,
        _width: f32,
    ) -> AnyElement {
        let Some(index) = self.selected_rule else {
            return div().into_any_element();
        };
        let shown = choice_label(options, current);
        let bounds_for_click = self.choice_bounds.clone();
        let bounds_for_paint = self.choice_bounds.clone();
        let probe = gpui::canvas(
            move |bounds, _, _| {
                bounds_for_paint.borrow_mut().insert(id, bounds);
            },
            |_, _, _, _| {},
        )
        .absolute()
        .top(px(0.0))
        .left(px(0.0))
        .w_full()
        .h_full();
        Self::prop_row(
            label,
            rule_label_width(
                self.rules
                    .get(index)
                    .map(|rule| rule.kind.as_str())
                    .unwrap_or_default(),
            ),
            RULE_PROP_GAP,
            div()
                .relative()
                .flex_1()
                .min_w(px(0.0))
                .child(select_box(id, shown, 0.0, 30.0).on_click(cx.listener(
                    move |this: &mut FileCatApp,
                          event: &gpui::ClickEvent,
                          _window: &mut Window,
                          cx| {
                        let bounds = bounds_for_click.borrow().get(id).copied();
                        let menu_width = bounds
                            .map(|rect| rect.size.width / px(1.0))
                            .unwrap_or(RULE_CONTROL_WIDTH);
                        let at = bounds
                            .map(|rect| gpui::point(rect.left(), rect.bottom() + px(4.0)))
                            .unwrap_or_else(|| {
                                let p = event.position();
                                gpui::point(p.x - px(menu_width * 0.5), p.y + px(8.0))
                            });
                        this.workspace.open_choice = Some(OpenRuleChoice {
                            index,
                            field,
                            options,
                            at,
                            width: menu_width,
                        });
                        cx.notify();
                    },
                )))
                .child(probe)
                .into_any_element(),
        )
    }

    fn text_row(label: &'static str, input: Entity<TextInput>) -> AnyElement {
        Self::prop_row(label, 90.0, 8.0, input.into_any_element())
    }

    fn rule_text_row(&self, label: &'static str, input: Entity<TextInput>) -> AnyElement {
        let width = self
            .selected_rule
            .and_then(|i| self.rules.get(i))
            .map(|rule| rule_label_width(&rule.kind))
            .unwrap_or(62.0);
        Self::prop_row(label, width, RULE_PROP_GAP, input.into_any_element())
    }

    /// 旧版 Python `_number_props`：起始值 / 步长 / 补零宽度 三项压在同一行，
    /// 每项是紧凑标签 + 56×30 输入框；其余编号属性再按普通行排列。
    fn number_head_row(&self, label_width: f32) -> AnyElement {
        let compact = |label: &'static str, input: Entity<TextInput>| {
            div()
                .flex()
                .items_center()
                .gap(px(6.0))
                .child(text(label, 12.0, T2, false))
                .child(div().w(px(56.0)).flex_none().child(input))
        };
        div()
            .h(px(30.0))
            .flex()
            .items_center()
            // 首个标签与下方所有普通属性共用同一动态标签列，右缘严格对齐；
            // 首个输入也与下方控件同一左起点，其余紧凑字段依次排在后面。
            .child(
                div()
                    .w(px(label_width))
                    .flex_none()
                    .flex()
                    .justify_end()
                    .child(text("从几开始", 12.0, T2, false)),
            )
            .child(
                div()
                    .ml(px(RULE_PROP_GAP))
                    .w(px(56.0))
                    .flex_none()
                    .child(self.rule_a_input.clone()),
            )
            .child(
                div()
                    .ml(px(16.0))
                    .child(compact("每次加几", self.rule_step_input.clone())),
            )
            .child(
                div()
                    .ml(px(16.0))
                    .child(compact("补到几位", self.rule_b_input.clone())),
            )
            .into_any_element()
    }

    fn reverse_number_row(
        &self,
        index: usize,
        reversed: bool,
        indent: f32,
        cx: &mut Context<FileCatApp>,
    ) -> AnyElement {
        div()
            .id("ws-rule-reverse-number")
            .h(px(24.0))
            .flex()
            .items_center()
            .gap(px(6.0))
            .cursor_pointer()
            .on_click(cx.listener(
                move |this: &mut FileCatApp, _: &gpui::ClickEvent, _window: &mut Window, cx| {
                    let Some(rule) = this.workspace.rules.get_mut(index) else {
                        return;
                    };
                    let current = rule.extras.get("reverse").is_some_and(rules::truthy);
                    rule.extras.insert(
                        "reverse".into(),
                        Value::String(if current { "0" } else { "1" }.into()),
                    );
                    this.workspace.invalidate_plan();
                    this.workspace.sync_rule_fields(cx);
                    cx.notify();
                },
            ))
            .child(div().w(px(indent)).flex_none())
            .child(checkbox(reversed))
            .child(text("倒序编号（从大到小）", 12.0, T1, false))
            .into_any_element()
    }

    fn rule_properties(&self, rule: &Rule, cx: &mut Context<FileCatApp>) -> AnyElement {
        let Some(index) = self.selected_rule else {
            return empty_state(
                "pencil",
                "还没有选中规则",
                "在左边点一条规则，这里就会展示它的参数。",
            )
            .into_any_element();
        };
        let kind = rule.kind.as_str();
        let mut rows: Vec<AnyElement> = Vec::new();

        match kind {
            "insert" => {
                rows.push(self.choice_row(
                    cx,
                    "ws-rule-insert-position",
                    "插入位置",
                    &rule.a,
                    RuleChoiceField::A,
                    INSERT_POSITION,
                    280.0,
                ));
                if matches!(rule.a.trim().to_lowercase().as_str(), "before" | "after") {
                    rows.push(self.rule_text_row("定位文字", self.rule_b_input.clone()));
                }
                rows.push(self.rule_text_row("要插入的文字", self.rule_c_input.clone()));
            }
            "delete" => rows.push(self.rule_text_row("要删除的文字", self.rule_a_input.clone())),
            "remove_chars" => {
                rows.push(self.rule_text_row("要删除的字符", self.rule_a_input.clone()))
            }
            "replace" => {
                rows.push(self.rule_text_row("查找文字", self.rule_a_input.clone()));
                rows.push(self.rule_text_row("换成什么", self.rule_b_input.clone()));
            }
            "regex" => {
                rows.push(self.rule_text_row("正则表达式", self.rule_a_input.clone()));
                rows.push(self.rule_text_row("换成什么", self.rule_b_input.clone()));
            }
            "cut" => {
                rows.push(self.rule_text_row("分隔符", self.rule_b_input.clone()));
                if rule.b.trim().is_empty() {
                    rows.push(Self::prop_row(
                        "留空时",
                        rule_label_width(kind),
                        RULE_PROP_GAP,
                        div()
                            .h(px(30.0))
                            .flex()
                            .items_center()
                            .child(text("只保留前一半文字（按字符数对半）", 12.0, T2, false))
                            .into_any_element(),
                    ));
                } else {
                    rows.push(self.choice_row(
                        cx,
                        "ws-rule-cut-side",
                        "保留哪部分",
                        &rule.c,
                        RuleChoiceField::C,
                        CUT_SIDE,
                        320.0,
                    ));
                }
            }
            "case" => rows.push(self.choice_row(
                cx,
                "ws-rule-case-mode",
                "怎么改写",
                &rule.a,
                RuleChoiceField::A,
                CASE_MODE,
                300.0,
            )),
            "trim" => rows.push(self.rule_text_row("去掉首尾字符", self.rule_a_input.clone())),
            "collapse" => rows.push(self.rule_text_row("合并重复内容", self.rule_a_input.clone())),
            "number" => {
                rows.push(self.number_head_row(rule_label_width(kind)));
                rows.push(
                    self.choice_row(
                        cx,
                        "ws-number-scope",
                        "编号范围",
                        rule.extras
                            .get("scope")
                            .and_then(Value::as_str)
                            .unwrap_or("global"),
                        RuleChoiceField::Extra("scope"),
                        NUMBER_SCOPE,
                        RULE_CONTROL_WIDTH,
                    ),
                );
                rows.push(self.reverse_number_row(
                    index,
                    rule.extras.get("reverse").is_some_and(rules::truthy),
                    rule_label_width(kind) + RULE_PROP_GAP,
                    cx,
                ));
                rows.push(self.choice_row(
                    cx,
                    "ws-rule-number-position",
                    "编号放哪",
                    &rule.c,
                    RuleChoiceField::C,
                    NUMBER_POSITION,
                    RULE_CONTROL_WIDTH,
                ));
                if matches!(rule.c.trim().to_lowercase().as_str(), "before" | "after") {
                    rows.push(self.rule_text_row("定位文字", self.rule_charset_input.clone()));
                }
            }
            "template" => rows.push(self.rule_text_row("名字怎么写", self.rule_a_input.clone())),
            "slug" => rows.push(self.rule_text_row("单词间连接符", self.rule_a_input.clone())),
            "translit" => rows.push(Self::prop_row(
                "处理方式",
                rule_label_width(kind),
                RULE_PROP_GAP,
                text("不用填写，自动转换", 12.0, T2, false).into_any_element(),
            )),
            "zhconv" => rows.push(self.choice_row(
                cx,
                "ws-rule-zhconv-direction",
                "怎么转换",
                &rule.a,
                RuleChoiceField::A,
                ZHCONV_DIRECTION,
                300.0,
            )),
            "hash" => {
                rows.push(self.choice_row(
                    cx,
                    "ws-rule-hash-algorithm",
                    "计算方式",
                    &rule.a,
                    RuleChoiceField::A,
                    HASH_ALGORITHM,
                    300.0,
                ));
                rows.push(self.rule_text_row("取前几位", self.rule_b_input.clone()));
                rows.push(self.choice_row(
                    cx,
                    "ws-rule-hash-position",
                    "放在哪里",
                    &rule.c,
                    RuleChoiceField::C,
                    PREFIX_SUFFIX,
                    300.0,
                ));
            }
            "filename_clean" => {
                rows.push(self.rule_text_row("非法字符换成", self.rule_b_input.clone()))
            }
            "move" => {
                rows.push(self.rule_text_row("从第几位开始", self.rule_a_input.clone()));
                rows.push(self.rule_text_row("取几个字", self.rule_b_input.clone()));
                rows.push(self.rule_text_row("移到第几位", self.rule_c_input.clone()));
            }
            "pad_numbers" => {
                rows.push(self.rule_text_row("补到几位", self.rule_a_input.clone()));
                rows.push(self.rule_text_row("前面补什么", self.rule_b_input.clone()));
            }
            "renumber" => {
                rows.push(self.number_head_row(rule_label_width(kind)));
                rows.push(
                    self.choice_row(
                        cx,
                        "ws-renumber-scope",
                        "编号范围",
                        rule.extras
                            .get("scope")
                            .and_then(Value::as_str)
                            .unwrap_or("folder"),
                        RuleChoiceField::Extra("scope"),
                        NUMBER_SCOPE,
                        RULE_CONTROL_WIDTH,
                    ),
                );
                rows.push(self.reverse_number_row(
                    index,
                    rule.extras.get("reverse").is_some_and(rules::truthy),
                    rule_label_width(kind) + RULE_PROP_GAP,
                    cx,
                ));
            }
            "randomize" => {
                rows.push(self.rule_text_row("随机串长度", self.rule_a_input.clone()));
                rows.push(self.rule_text_row("用哪些字符", self.rule_b_input.clone()));
                rows.push(self.choice_row(
                    cx,
                    "ws-rule-random-position",
                    "放在哪里",
                    &rule.c,
                    RuleChoiceField::C,
                    PREFIX_SUFFIX,
                    300.0,
                ));
            }
            "date_insert" => {
                rows.push(self.rule_text_row("日期怎么写", self.rule_a_input.clone()));
                rows.push(self.choice_row(
                    cx,
                    "ws-rule-date-position",
                    "放在哪里",
                    &rule.c,
                    RuleChoiceField::C,
                    PREFIX_SUFFIX,
                    300.0,
                ));
            }
            "ext_fix" => rows.push(self.choice_row(
                cx,
                "ws-rule-ext-fix-fallback",
                "认不出时",
                &rule.a,
                RuleChoiceField::A,
                EXT_FIX_FALLBACK,
                300.0,
            )),
            "extension" => {
                rows.push(self.choice_row(
                    cx,
                    "ws-rule-extension-mode",
                    "扩展名怎么改",
                    &rule.b,
                    RuleChoiceField::B,
                    EXTENSION_MODE,
                    300.0,
                ));
                if !matches!(
                    rule.b.trim().to_lowercase().as_str(),
                    "remove" | "lower" | "upper"
                ) {
                    rows.push(self.rule_text_row("新扩展名", self.rule_a_input.clone()));
                }
            }
            "llm" => {
                rows.push(self.rule_text_row("改名要求", self.rule_a_input.clone()));
                rows.push(
                    self.choice_row(
                        cx,
                        "ws-rule-llm-language",
                        "输出语言",
                        rule.extras
                            .get("lang")
                            .and_then(Value::as_str)
                            .unwrap_or("zh"),
                        RuleChoiceField::Extra("lang"),
                        LLM_LANGUAGE,
                        260.0,
                    ),
                );
                rows.push(
                    self.choice_row(
                        cx,
                        "ws-rule-llm-style",
                        "名字风格",
                        rule.extras
                            .get("style")
                            .and_then(Value::as_str)
                            .unwrap_or("natural"),
                        RuleChoiceField::Extra("style"),
                        LLM_STYLE,
                        300.0,
                    ),
                );
                rows.push(self.rule_text_row("最多几个字", self.rule_c_input.clone()));
            }
            _ => {}
        }

        if supports_scope(kind) {
            rows.push(self.choice_row(
                cx,
                "ws-rule-selector",
                "改哪部分",
                &rule.selector,
                RuleChoiceField::Selector,
                SCOPE_CHOICES,
                300.0,
            ));
            if needs_scope_charset(kind, &rule.selector) {
                rows.push(self.rule_text_row(
                    if rule.selector == "range" {
                        "字符区间"
                    } else {
                        "定位文字"
                    },
                    self.rule_charset_input.clone(),
                ));
            }
            if needs_occurrence(kind, &rule.selector) {
                rows.push(self.rule_text_row("第几次出现", self.rule_occurrence_input.clone()));
            }
        }
        // Python `_flag_props`：勾选项不再各自占一整行/缩进，而是在同一行从左侧起横向排列，间距 24px。
        let mut flags: Vec<AnyElement> = Vec::new();
        if !matches!(
            kind,
            "template" | "llm" | "extension" | "renumber" | "ext_fix"
        ) {
            flags.push(
                div()
                    .id("ws-rule-skip-ext")
                    .flex()
                    .items_center()
                    .gap(px(6.0))
                    .cursor_pointer()
                    .on_click(cx.listener(
                        move |this: &mut FileCatApp,
                              _: &gpui::ClickEvent,
                              _window: &mut Window,
                              cx| {
                            if let Some(r) = this.workspace.rules.get_mut(index) {
                                r.skip_ext = !r.skip_ext;
                                this.workspace.invalidate_plan();
                                this.workspace.sync_rule_fields(cx);
                            }
                            cx.notify();
                        },
                    ))
                    .child(checkbox(rule.skip_ext))
                    .child(text("扩展名保持不变，只改前面的名字", 12.0, T1, false))
                    .into_any_element(),
            );
        }
        if kind == "cut" && !rule.b.trim().is_empty() {
            flags.push(
                div()
                    .id("ws-rule-keep-sep")
                    .flex()
                    .items_center()
                    .gap(px(6.0))
                    .cursor_pointer()
                    .on_click(cx.listener(
                        move |this: &mut FileCatApp,
                              _: &gpui::ClickEvent,
                              _window: &mut Window,
                              cx| {
                            if let Some(r) = this.workspace.rules.get_mut(index) {
                                r.keep_sep = !r.keep_sep;
                                this.workspace.invalidate_plan();
                                this.workspace.sync_rule_fields(cx);
                            }
                            cx.notify();
                        },
                    ))
                    .child(checkbox(rule.keep_sep))
                    .child(text("结果里保留分隔符", 12.0, T1, false))
                    .into_any_element(),
            );
        }
        if !flags.is_empty() {
            rows.push(
                div()
                    .h(px(24.0))
                    .flex()
                    .items_center()
                    .child(
                        div()
                            .w(px(rule_label_width(kind) + RULE_PROP_GAP))
                            .flex_none(),
                    )
                    .child(div().flex().items_center().gap(px(24.0)).children(flags))
                    .into_any_element(),
            );
        }
        let hints = rule_help_lines(kind);
        if !hints.is_empty() {
            rows.push(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(2.0))
                    .pl(px(rule_label_width(kind) + RULE_PROP_GAP))
                    .children(hints.iter().map(|line| text(*line, 12.0, T2, false)))
                    .into_any_element(),
            );
        }
        div()
            .relative()
            .flex_1()
            .min_h(px(0.0))
            .flex()
            .flex_col()
            .child(
                div()
                    .id("ws-rule-props")
                    .flex_1()
                    .min_h(px(0.0))
                    .overflow_y_scroll()
                    .track_scroll(&self.props_scroll)
                    .flex()
                    .flex_col()
                    .gap(px(10.0))
                    // 给右侧可见滚动条预留独立槽位，输入框/下拉框右缘不会与滚动条重叠。
                    .pr(px(10.0))
                    .children(rows),
            )
            .child(crate::scrollbar::vertical(&self.props_scroll))
            .into_any_element()
    }

    fn fill_advanced_inputs(&mut self, cx: &mut Context<FileCatApp>) {
        let f = self.advanced_filter.clone();
        self.adv_only_input
            .update(cx, |input, cx| input.set_text(f.only_match, cx));
        self.adv_exclude_input
            .update(cx, |input, cx| input.set_text(f.exclude_match, cx));
        self.adv_include_exts_input.update(cx, |input, cx| {
            input.set_text(f.include_exts.join(", "), cx)
        });
        self.adv_exclude_exts_input.update(cx, |input, cx| {
            input.set_text(f.exclude_exts.join(", "), cx)
        });
        self.adv_depth_input.update(cx, |input, cx| {
            input.set_text(f.max_depth.map(|d| d.to_string()).unwrap_or_default(), cx)
        });
        self.adv_verify_draft = f.verify_content;
    }

    fn open_advanced(&mut self, at: Point<Pixels>, cx: &mut Context<FileCatApp>) {
        self.advanced_open = true;
        self.advanced_at = at;
        self.fill_advanced_inputs(cx);
    }

    fn discard_advanced_drafts(&mut self, cx: &mut Context<FileCatApp>) {
        self.advanced_open = false;
        self.fill_advanced_inputs(cx);
    }

    fn advanced_panel(&self, cx: &mut Context<FileCatApp>) -> AnyElement {
        div()
            .id("ws-advanced-popup")
            .w(px(560.0))
            .flex()
            .flex_col()
            .gap(px(8.0))
            .p(px(14.0))
            .rounded(px(8.0))
            .bg(rgb(WHITE))
            .border(px(1.0))
            .border_color(rgb(LINE2))
            .shadow_lg()
            .occlude()
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(8.0))
                    .child(text("高级筛选", 16.0, T1, true))
                    .child(text("只保留符合条件的文件或文件夹", 12.0, T3, false)),
            )
            .child(Self::text_row("文件名包含", self.adv_only_input.clone()))
            .child(Self::text_row("文件名不含", self.adv_exclude_input.clone()))
            .child(Self::text_row(
                "只扫描扩展名",
                self.adv_include_exts_input.clone(),
            ))
            .child(Self::text_row(
                "排除扩展名",
                self.adv_exclude_exts_input.clone(),
            ))
            .child(Self::text_row("最大深度", self.adv_depth_input.clone()))
            .child(
                div()
                    .id("ws-adv-verify")
                    .flex()
                    .items_center()
                    .gap(px(8.0))
                    .cursor_pointer()
                    .on_click(cx.listener(
                        |this: &mut FileCatApp, _: &gpui::ClickEvent, _window: &mut Window, cx| {
                            this.workspace.adv_verify_draft = !this.workspace.adv_verify_draft;
                            cx.notify();
                        },
                    ))
                    .child(checkbox(self.adv_verify_draft))
                    .child(text(
                        "校验文件内容：跳过扩展名与真实格式不符的文件",
                        12.0,
                        T1,
                        false,
                    )),
            )
            .child(text(
                "包含子文件夹、隐藏项和扫描类型由上方主工具栏控制。",
                12.0,
                T3,
                false,
            ))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(8.0))
                    .child(
                        button("ws-adv-clear", "清空条件", ButtonKind::Normal, None, false)
                            .on_click(cx.listener(
                                |this: &mut FileCatApp,
                                 _: &gpui::ClickEvent,
                                 _window: &mut Window,
                                 cx| {
                                    for input in [
                                        &this.workspace.adv_only_input,
                                        &this.workspace.adv_exclude_input,
                                        &this.workspace.adv_include_exts_input,
                                        &this.workspace.adv_exclude_exts_input,
                                        &this.workspace.adv_depth_input,
                                    ] {
                                        input.update(cx, |input, cx| input.set_text("", cx));
                                    }
                                    this.workspace.adv_verify_draft = false;
                                    cx.notify();
                                },
                            )),
                    )
                    .child(div().flex_1())
                    .child(
                        button("ws-adv-cancel", "取消", ButtonKind::Normal, None, false).on_click(
                            cx.listener(
                                |this: &mut FileCatApp,
                                 _: &gpui::ClickEvent,
                                 _window: &mut Window,
                                 cx| {
                                    this.workspace.discard_advanced_drafts(cx);
                                    cx.notify();
                                },
                            ),
                        ),
                    )
                    .child(
                        button(
                            "ws-adv-apply",
                            "保存要求",
                            ButtonKind::Primary,
                            None,
                            false,
                        )
                        .on_click(cx.listener(
                            |this: &mut FileCatApp,
                             _: &gpui::ClickEvent,
                             _window: &mut Window,
                             cx| {
                                let only = this.workspace.adv_only_input.read(cx).text();
                                let exclude = this.workspace.adv_exclude_input.read(cx).text();
                                let inc = this.workspace.adv_include_exts_input.read(cx).text();
                                let exc = this.workspace.adv_exclude_exts_input.read(cx).text();
                                let depth = this.workspace.adv_depth_input.read(cx).text();
                                match AdvancedScanFilter::from_inputs(
                                    &only,
                                    &exclude,
                                    &inc,
                                    &exc,
                                    this.workspace.adv_verify_draft,
                                    &depth,
                                ) {
                                    Ok(filter) => {
                                        let count = filter.active_count();
                                        this.workspace.advanced_filter = filter;
                                        this.workspace.advanced_open = false;
                                        this.status = format!(
                                            "已保存高级筛选要求（{count} 项条件），点击「开始扫描」或按 F5 后生效"
                                        )
                                        .into();
                                    }
                                    Err(err) => {
                                        this.status = format!("高级筛选条件无效：{err}").into();
                                    }
                                }
                                cx.notify();
                            },
                        )),
                    ),
            )
            .into_any_element()
    }

    fn choice_overlay(&self, open: OpenRuleChoice, cx: &mut Context<FileCatApp>) -> AnyElement {
        let current = self
            .rules
            .get(open.index)
            .map(|rule| rule_choice_value(rule, open.field))
            .unwrap_or_default();
        let menu = div()
            .id("ws-choice-menu")
            .w(px(open.width))
            .flex()
            .flex_col()
            .gap(px(2.0))
            .p(px(4.0))
            .rounded(px(R_SM))
            .bg(rgb(WHITE))
            .border(px(1.0))
            .border_color(rgb(LINE2))
            .shadow_lg()
            .occlude()
            .children(open.options.iter().enumerate().map(|(i, (value, label))| {
                let value = *value;
                let label = *label;
                let active = value.eq_ignore_ascii_case(current.trim());
                div()
                    .id(SharedString::from(format!("ws-choice-option-{i}-{value}")))
                    .h(px(32.0))
                    .flex_none()
                    .flex()
                    .items_center()
                    .gap(px(8.0))
                    .px(px(10.0))
                    .rounded(px(R_XS))
                    .bg(rgb(if active { BRAND_SOFT } else { WHITE }))
                    .hover(|s| s.bg(rgb(BRAND_SOFT_HI)))
                    .cursor_pointer()
                    .on_click(cx.listener(
                        move |this: &mut FileCatApp,
                              _: &gpui::ClickEvent,
                              _window: &mut Window,
                              cx| {
                            cx.stop_propagation();
                            let changed = set_rule_choice(
                                &mut this.workspace.rules,
                                open.index,
                                open.field,
                                value,
                            );
                            if changed {
                                this.workspace.invalidate_plan();
                                this.workspace.sync_rule_fields(cx);
                            }
                            this.workspace.open_choice = None;
                            cx.notify();
                        },
                    ))
                    .child(text(label, 12.0, if active { BRAND } else { T1 }, active))
                    .when(active, |d| {
                        d.child(div().flex_1()).child(icon("check", BRAND, 13.0))
                    })
            }));
        let floating =
            gpui::deferred(gpui::anchored().position(open.at).child(menu)).with_priority(20);
        div()
            .id("ws-choice-dismiss")
            .absolute()
            .top(px(0.0))
            .left(px(0.0))
            .size_full()
            .occlude()
            .on_click(cx.listener(
                |this: &mut FileCatApp, _: &gpui::ClickEvent, _window: &mut Window, cx| {
                    this.workspace.open_choice = None;
                    cx.notify();
                },
            ))
            .child(floating)
            .into_any_element()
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
                this.workspace.advanced_open = false;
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
                this.workspace.advanced_open = false;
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
                                .relative()
                                .flex_1()
                                .min_h(px(0.0))
                                .flex()
                                .flex_col()
                                .child(
                                    div()
                                        .id("ws-rule-picker-list")
                                        .flex_1()
                                        .min_h(px(0.0))
                                        .overflow_y_scroll()
                                        .track_scroll(&self.picker_scroll)
                                        .flex()
                                        .flex_col()
                                        .gap(px(8.0))
                                        .pr(px(8.0))
                                        .children(RULE_PICKER_GROUPS.iter().map(
                                    |(group_name, kinds)| {
                                        div()
                                            .flex_none()
                                            .flex()
                                            .flex_col()
                                            .gap(px(5.0))
                                            .child(text(*group_name, 12.0, T3, true))
                                            .child(
                                                div()
                                                    .flex()
                                                    .flex_wrap()
                                                    .gap(px(6.0))
                                                    .children(kinds.iter().map(|kind| {
                                                        let label = rules::rule_kind_text(kind)
                                                            .unwrap_or(kind);
                                                        let hint = rule_picker_hint(kind);
                                                        let active = current_kind
                                                            .is_some_and(|current| current == *kind);
                                                        div()
                                                            .id(SharedString::from(format!(
                                                                "ws-rule-pick-{kind}"
                                                            )))
                                                            .w(px(204.0))
                                                            .h(px(66.0))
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
                                                                        this.workspace.invalidate_plan();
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
                                                                .whitespace_normal()
                                                                .line_height(px(16.0))
                                                                .font_family(FONT)
                                                                .text_size(px(12.0))
                                                                .text_color(rgb(T3))
                                                                .child(hint),
                                                            )
                                                    }))
                                            )
                                    },
                                        )),
                                )
                                .child(crate::scrollbar::vertical(&self.picker_scroll)),
                        )
                        .child(
                            div()
                                .flex_none()
                                .flex()
                                .items_center()
                                .gap(px(8.0))
                                .child(text(
                                    "参数在选中规则的右侧「规则属性」中填写；预览后才会落盘。",
                                    12.0,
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
                                .relative()
                                .flex()
                                .flex_col()
                                .child(
                                    div()
                                        .id("ws-preset-list")
                                        .max_h(px(360.0))
                                        .overflow_y_scroll()
                                        .track_scroll(&self.presets_scroll)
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
                                                .child(text(name, 16.0, T1, false))
                                                .child(text(
                                                    if note.is_empty() { "（无说明）".to_string() } else { note },
                                                    12.0,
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
                                        .child(text("预设 JSON 解析失败，已跳过；可打开目录检查或删除该文件", 12.0, T3, false))
                                        }))
                                        .child(summary),
                                )
                                .child(crate::scrollbar::vertical(&self.presets_scroll)),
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
        } else if let Some(open) = self.open_choice {
            self.choice_overlay(open, cx)
        } else if self.advanced_open {
            gpui::deferred(
                gpui::anchored()
                    .position(self.advanced_at)
                    .child(self.advanced_panel(cx)),
            )
            .with_priority(15)
            .into_any_element()
        } else {
            div().into_any_element()
        };
        let mut page = div()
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
                    this.workspace.invalidate_plan();
                    this.workspace.scanned = 0;
                    this.workspace.unchecked.clear();
                    this.workspace.drop_selected = selected;
                    this.workspace.drop_strict = strict;
                    this.workspace
                        .path_input
                        .update(cx, |input, cx| input.set_text(root.clone(), cx));
                    this.status_path = root.clone().into();
                    this.workspace.scan_current(cx);
                    this.status = "正在后台扫描拖入的路径…".into();
                    crate::backend::prefs::save_last_root(&root);
                    cx.notify();
                },
            ));
        if !self.preview_focus {
            page = page
                .child(head)
                .child(self.toolbar(cx))
                .child(self.rules(cx));
        }
        let page = page.child(self.preview(cx)).child(self.summary(cx));
        div()
            .relative()
            .size_full()
            .child(page)
            .child(
                div()
                    .absolute()
                    .top(px(0.0))
                    .left(px(0.0))
                    .size_full()
                    .child(overlay),
            )
            .into_any_element()
    }
}
