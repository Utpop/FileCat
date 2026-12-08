# -*- coding: utf-8 -*-
"""
adapters.extract_adapter —— 界面 ⇄ 文件提取引擎的唯一通道。

与 `engine_adapter.py` 平行、互不 import：
    · 界面只调本模块，不直接碰 `namecat_py.extract`；
    · 本模块不实现任何提取算法，只做两件事：
        1) 把界面表单翻译成引擎的 ExtractOptions / plan 字典；
        2) 把引擎返回的字典翻译成界面要展示的文案与统计；
    · 不含 Qt、不含业务状态机（状态机在 ui/pages/extract.py）。

所有行为以 `namecat_py.extract`（独立 Rust core）为准，不从设计稿反推。
"""

from __future__ import annotations

import os
import shutil
import sys
from dataclasses import dataclass, field
from typing import Any, Dict, List, Optional

from namecat_py import extract as X

# --------------------------------------------------------------------------- #
# 常量与文案（界面下拉框、状态列）
# --------------------------------------------------------------------------- #

MODES: List[tuple] = [
    ("flatten", "一次到底"),
    ("one_level", "逐级上移"),
]
POLICIES: List[tuple] = [
    ("rename", "自动改名"),
    ("skip", "跳过"),
    ("overwrite", "覆盖（危险）"),
]
DEPTHS: List[tuple] = [
    ("0", "不限深度"),
    ("1", "1 层"), ("2", "2 层"), ("3", "3 层"),
    ("4", "4 层"), ("5", "5 层"), ("6", "6 层"), ("8", "8 层"), ("10", "10 层"),
]
# 提取类型：全部 / 视频 / 图片。引擎侧判据是「文件名末尾后缀匹配」，
# 与「排除扩展名」同源；两者是叠加的两个减法，排除永远先跑、永远优先，
# 所以「排除 .mp4 + 只提视频」的结果是「一个 .mp4 都不提」，不会被筛回来。
KINDS: List[tuple] = [
    ("all", "全部"),
    ("video", "视频"),
    ("image", "图片"),
]
KIND_TEXT: Dict[str, str] = dict(KINDS)
# 选择具体类型时，状态槽要说清「还有多少个是被类型挡掉的」，否则用户看到的
# 数量比磁盘上少，会以为是扫描漏了。
KIND_HINT: Dict[str, str] = {
    "all": "",
    "video": "只提出视频（图片与其他类型按类型跳过，排除规则仍然优先）",
    "image": "只提出图片（视频与其他类型按类型跳过，排除规则仍然优先）",
}

STATUS_TEXT: Dict[str, str] = {
    "pending": "待处理", "ready": "可执行", "renamed": "已改名",
    "conflict": "冲突", "skip": "跳过", "error": "失败",
    "done": "完成", "stopped": "已停止", "dry_run": "模拟",
}
STATUS_TONE: Dict[str, str] = {
    "pending": "muted", "ready": "info", "renamed": "info",
    "conflict": "warn", "skip": "muted", "error": "err",
    "done": "ok", "stopped": "muted", "dry_run": "info",
}
# 与全局状态胶囊色一致（ui/base.py 的 C 令牌）
STATUS_COLOR: Dict[str, str] = {
    "pending": "t2", "ready": "info", "renamed": "info",
    "conflict": "warn", "skip": "t3", "error": "err",
    "done": "ok", "stopped": "t3", "dry_run": "info",
}


def status_text(status: str) -> str:
    return STATUS_TEXT.get(status, status or "")


def status_color(status: str) -> str:
    return STATUS_COLOR.get(status, "t2")


def human_size(n: int) -> str:
    """文件大小的展示文案（引擎给的是字节数）。"""
    n = int(n or 0)
    for unit, div in (("GB", 1024 ** 3), ("MB", 1024 ** 2), ("KB", 1024)):
        if n >= div:
            return "%.1f %s" % (n / div, unit)
    return "%d B" % n


# --------------------------------------------------------------------------- #
# 表单状态（纯数据，不含 Qt）
# --------------------------------------------------------------------------- #

@dataclass
class ExtractFormState:
    root: str = ""
    mode: str = "flatten"
    conflict: str = "rename"
    kind: str = "all"                # 全部 / video / image
    max_depth: int = 0
    exclude_dirs: str = ""           # 逗号分隔原文，交给引擎解析
    exclude_exts: str = ""
    clean_empty_dirs: bool = True
    overwrite_confirmed: bool = False

    def to_options(self, program_root: str) -> Dict[str, Any]:
        """表单 → 引擎 ExtractOptions 字典（唯一出处）。"""
        return {
            "root": self.root,
            "program_root": program_root,
            "mode": self.mode,
            "conflict": self.conflict,
            # 引擎认不出的值会退回「全部」，这里不做校验：一个过期预设不该让
            # 整次扫描失败（最坏是多提几种文件，用户看得见、可撤销）。
            "kind": self.kind or "all",
            "max_depth": int(self.max_depth),
            "exclude_dirs": X.parse_list(self.exclude_dirs, False),
            "exclude_exts": X.parse_list(self.exclude_exts, True),
            "clean_empty_dirs": bool(self.clean_empty_dirs),
            "overwrite_confirmed": bool(self.overwrite_confirmed),
        }


@dataclass
class ExtractBundle:
    """一次「扫描 + 执行」的结果包。计划是纯 dict，方便 JSON/测试。"""
    options: Dict[str, Any] = field(default_factory=dict)
    plan: Optional[Dict[str, Any]] = None
    result: Optional[Dict[str, Any]] = None
    state: ExtractFormState = field(default_factory=ExtractFormState)

    @property
    def has_plan(self) -> bool:
        return self.plan is not None

    @property
    def items(self) -> List[Dict[str, Any]]:
        """界面清单该显示的东西：执行后优先执行结果，否则计划项。"""
        if self.result is not None:
            return list(self.result.get("items") or [])
        if self.plan is not None:
            return list(self.plan.get("items") or [])
        return []

    def stats(self) -> Dict[str, int]:
        """统计唯一来源（与引擎 plan_stats 同口径，界面不自己数数）。"""
        counts = {k: 0 for k in ("total", "pending", "done", "skipped",
                                  "conflict", "error", "renamed")}
        items = self.items
        counts["total"] = len(items)
        for it in items:
            st = str(it.get("status") or "pending")
            if st in ("pending", "ready", "dry_run"):
                counts["pending"] += 1
            elif st == "done":
                counts["done"] += 1
            elif st in ("skip", "stopped"):
                counts["skipped"] += 1
            elif st == "conflict":
                counts["conflict"] += 1
            elif st == "error":
                counts["error"] += 1
            elif st == "renamed":
                counts["renamed"] += 1
        return counts


# --------------------------------------------------------------------------- #
# 引擎调用（全部同步；后台线程由 workers 负责）
# --------------------------------------------------------------------------- #

_ROOT_CACHE = ""
_ADOPTED = False


def program_root() -> str:
    """提取日志的存放根：统一落在用户数据目录 `%APPDATA%\\FileCat`。

    以前这里返回「程序根」（源码 = 项目根，EXE = exe 所在目录），于是同一批
    日志被写进两个地方：重命名日志在 APPDATA/Name_backup，提取日志却固定扎在
    exe 同目录的 Extract/Rollback_Log。单文件 exe 的 exe 目录就是用户桌面，
    用户于是同时看到两个日志位置。

    现在两边同源：都走 engine.appdata_dir()。环境变量 NAMECAT_LOG_DIR 优先，
    验证脚本靠它把两类日志一起指进沙箱。
    """
    global _ROOT_CACHE, _ADOPTED
    from engine import appdata_dir
    override = os.environ.get("NAMECAT_LOG_DIR")
    if override:
        return os.path.abspath(os.path.expanduser(override))
    if _ROOT_CACHE:
        return _ROOT_CACHE
    _ROOT_CACHE = appdata_dir()
    if not _ADOPTED:
        _ADOPTED = True
        _adopt_legacy_extract_logs(_ROOT_CACHE)
    return _ROOT_CACHE


def _adopt_legacy_extract_logs(target_root: str) -> None:
    """把旧位置的提取撤销日志复制到新的统一目录（幂等、失败不抛）。

    旧位置有两处：exe 同目录的 Extract/Rollback_Log，以及更早的
    APPDATA/NameCat|NameKit/Extract/Rollback_Log。这些日志是用户唯一的
    「原文件还能不能还原」凭据，迁移只做复制 —— 旧位置原样保留，出问题
    还能回退。
    """
    legacy_roots = []
    try:
        # frozen（真 EXE）时 program_root_hint 就是 exe 所在目录，正是旧行为里
        # 提取日志落地的地方；源码运行时它给项目根。两种情况都要迁。
        legacy_roots.append(X.program_root_hint())
    except Exception:  # noqa: BLE001 - 拿不到就只是少迁一处
        pass
    exe_dir = os.path.dirname(os.path.abspath(sys.executable))
    if exe_dir not in legacy_roots:
        legacy_roots.append(exe_dir)
    base = os.environ.get("APPDATA") or os.path.expanduser("~")
    for name in ("NameCat", "NameKit"):
        legacy_roots.append(os.path.join(base, name))
    target = os.path.join(target_root, X.INTERNAL_DIR_NAME, X.ROLLBACK_DIR_NAME)
    target_abs = os.path.normcase(os.path.abspath(target))
    for legacy_root in legacy_roots:
        src = os.path.join(legacy_root, X.INTERNAL_DIR_NAME, X.ROLLBACK_DIR_NAME)
        src = os.path.abspath(src)
        if not os.path.isdir(src) or os.path.normcase(src) == target_abs:
            continue
        try:
            names = os.listdir(src)
        except OSError:
            continue
        for name in names:
            # 这个目录本来就是本程序专用的：.json 是日志、.pending 是检查点、
            # backups 是覆盖前备份。历史上日志前缀改过（back_ → rollback_），
            # 所以按后缀认，不按前缀认，老日志也能一起带过来。
            src_path = os.path.join(src, name)
            if os.path.isdir(src_path):
                if name == "backups":
                    _copy_tree_missing(src_path, os.path.join(target, name))
                continue
            if not (name.endswith(".json") or name.endswith(".pending")):
                continue
            dest = os.path.join(target, name)
            if os.path.exists(dest):
                continue
            try:
                os.makedirs(target, exist_ok=True)
                shutil.copy2(src_path, dest)
            except OSError:
                pass


def _copy_tree_missing(src: str, dest: str) -> None:
    """把 src 下缺的文件补到 dest（已存在的跳过；失败不抛）。"""
    for root, _dirs, files in os.walk(src):
        rel = os.path.relpath(root, src)
        target_dir = dest if rel == "." else os.path.join(dest, rel)
        for name in files:
            out = os.path.join(target_dir, name)
            if os.path.exists(out):
                continue
            try:
                os.makedirs(target_dir, exist_ok=True)
                shutil.copy2(os.path.join(root, name), out)
            except OSError:
                pass


def rollback_dir() -> str:
    return X.rollback_dir(program_root())


def build_plan(state: ExtractFormState, progress=None) -> ExtractBundle:
    """扫描 + 生成计划（只读文件系统）。"""
    opts = state.to_options(program_root())
    plan = X.build_plan(opts, progress)
    return ExtractBundle(options=opts, plan=plan, state=state)


def execute(bundle: ExtractBundle, dry_run: bool = False,
            task_id: str = "", progress=None) -> ExtractBundle:
    """模拟 / 实际执行。严格复用 bundle.plan，绝不重新扫描或重算。"""
    if bundle.plan is None:
        raise ValueError("还没有生成计划，无法执行")
    result = X.execute(bundle.options, bundle.plan, dry_run, task_id, progress)
    return ExtractBundle(options=bundle.options, plan=bundle.plan,
                         result=result, state=bundle.state)


def stop_task(task_id: str) -> bool:
    return X.stop_task(task_id)


def undo_latest(progress=None) -> Dict[str, Any]:
    return X.undo_latest(program_root(), progress)


def undo_path(log_path: str, progress=None) -> Dict[str, Any]:
    return X.undo_path(log_path, progress)


def list_logs() -> List[Dict[str, Any]]:
    return list(X.list_logs(program_root()) or [])


def read_log(log_path: str) -> Dict[str, Any]:
    return X.read_log(log_path)


def export_csv(path: str, items: List[Dict[str, Any]]) -> None:
    X.export_csv(path, items)


def plan_stats(plan: Dict[str, Any]) -> Dict[str, int]:
    return X.plan_stats(plan)


# --------------------------------------------------------------------------- #
# 展示辅助（纯字符串，不碰 Qt）
# --------------------------------------------------------------------------- #

def relative_dir(path: str, root: str) -> str:
    """把绝对路径缩成相对目标根的文本，失败时原样返回。"""
    if not path or not root:
        return path or ""
    try:
        rel = os.path.relpath(path, root)
        return rel if rel != "." else os.path.basename(root) or root
    except (ValueError, TypeError):
        return path


def group_key(item: Dict[str, Any]) -> str:
    """目录分组的键：目标目录（一次到底时全在根，逐级上移时按父目录分）。"""
    return str(item.get("target_dir") or item.get("source_dir") or "")


def filter_items(items: List[Dict[str, Any]], text: str) -> List[Dict[str, Any]]:
    """文本筛选：文件名 / 来源 / 目标 / 状态 / 说明，大小写不敏感。"""
    q = (text or "").strip().lower()
    if not q:
        return list(items)
    out = []
    for it in items:
        st = str(it.get("status") or "pending")
        # 界面显示的是中文状态文案，用户按「完成 / 跳过」筛选也要能命中；
        # 同时保留原始英文码，按「done」搜仍然有效。
        parts = [str(it.get(k) or "") for k in
                 ("name", "source", "source_dir", "target", "target_dir", "message")]
        parts.extend((st, status_text(st)))
        if q in " ".join(parts).lower():
            out.append(it)
    return out


def kind_clash(kind: str, exclude_text: str) -> List[str]:
    """「提取类型」与「排除扩展名」重叠的部分（只报当前类型真正相关的扩展名）。

    两个减法是叠加的：排除先跑、永远优先。用户选了「视频」却在排除表里写了
    .mp4，结果是不提 .mp4。界面要把这句话说出来，否则用户会以为两处设置打架。
    扩展名表唯一出处是引擎（X.kind_exts），不在这里另抄一份。
    """
    if not kind or kind == "all":
        return []
    try:
        allowed = set(X.kind_exts(kind))
    except Exception:      # 引擎不认的值：类型筛本身会退回「全部」，无需提示
        return []
    if not allowed:
        return []
    picked = [e for e in X.parse_list(exclude_text, True) if e in allowed]
    return sorted(set(picked))


def danger_note(conflict: str) -> str:
    if conflict == "overwrite":
        return "覆盖会替换目标位置的同名文件；执行前会先备份原目标，可在「撤销上次」恢复。"
    return ""
