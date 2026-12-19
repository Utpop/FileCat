//! 重命名的纯 Rust 服务层：直接调用 `namecat_core::scan`，不经过 PyO3。

use std::cell::RefCell;

use namecat_core::context::{NameCtx, NumArg};
use namecat_core::ctx::VarSource;
use namecat_core::plan::{self, NumberInput, PlanOptions};
use namecat_core::rules::{self, Rule};
use namecat_core::scan::{self, ScanItem, ScanOptions, ScanResult};
use namecat_core::validate::{self, RealFs, ValidateItem};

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

pub fn scan_root(
    root: &str,
    only_idx: usize,
    recursive: bool,
    include_hidden: bool,
    sort_idx: usize,
) -> ScanResult {
    let modes = scan::sort_modes();
    let sort_mode = modes.get(sort_idx).map(|m| m.0).unwrap_or("path_asc");
    let opts = ScanOptions {
        root: root.trim().to_string(),
        kinds: kinds_for(only_idx),
        recursive,
        include_hidden,
        sort_mode: sort_mode.to_string(),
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
    let mut popts = plan::with_number_rule(&PlanOptions::default(), chain);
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
    let assigned = plan::assign_numbers(&number_inputs, &popts);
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
        assert!(
            names.iter().all(|n| base.join(n).exists()),
            "plan computation must not rename files"
        );
        let _ = fs::remove_dir_all(&base);
    }
}
