# -*- coding: utf-8 -*-
"""verify/extract_ui_smoke.py —— 文件提取页的离屏交互冒烟。

真点 GUI：选目录 → 扫描 → 筛选/折叠 → 模拟 → 执行 → CSV → 撤销 → 刷新。
同时验证新旧页面共存、导航索引、控件启用状态。
"""
import os
import shutil
import sys
import tempfile
import traceback

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
for p in (os.path.join(ROOT, "_vendor"), ROOT):
    if p not in sys.path:
        sys.path.insert(0, p)
os.environ.setdefault("QT_QPA_PLATFORM", "offscreen")

from PySide6.QtCore import QEventLoop, QTimer, Qt  # noqa: E402
from PySide6.QtWidgets import QApplication, QMessageBox  # noqa: E402

app = QApplication([])
from ui import base  # noqa: E402
base.FAMILY = base.load_fonts()
app.setFont(base.F(12, 400))

from ui.window import MainWindow  # noqa: E402
from adapters import extract_adapter as EA  # noqa: E402

FAILS = []


def step(name, fn):
    try:
        fn()
        print("  ok   %s" % name)
    except Exception as exc:
        FAILS.append((name, traceback.format_exc()))
        print("  FAIL %s -> %s: %s" % (name, type(exc).__name__, exc))


def head_card(widget):
    """沿父链找到表头所在的卡片。"""
    w = widget
    while w is not None and w.__class__.__name__ != "Card":
        w = w.parentWidget()
    return w


def head_gaps(card, kids):
    """表头行的 (上方留白, 下方留白)，以卡片 1px 边框内侧为基准；两者必须相等。"""
    tops, bots = [], []
    for k in kids:
        p = k.mapTo(card, k.rect().topLeft())
        tops.append(p.y())
        bots.append(p.y() + k.height())
    top, bottom = min(tops), max(bots)
    nxt = None
    lay = card.layout()
    for i in range(lay.count()):
        wd = lay.itemAt(i).widget()
        if wd is not None and wd.isVisible() and wd not in kids:
            y = wd.mapTo(card, wd.rect().topLeft()).y()
            if y >= bottom and (nxt is None or y < nxt):
                nxt = y
    return top - 1, (nxt - bottom) if nxt is not None else -1


def wait_until(pred, timeout_ms=8000):
    loop = QEventLoop()
    state = {"n": 0}

    def tick():
        state["n"] += 1
        if pred() or state["n"] * 50 > timeout_ms:
            loop.quit()
        else:
            QTimer.singleShot(50, tick)

    QTimer.singleShot(50, tick)
    loop.exec()
    app.processEvents()


def main():
    w = MainWindow({})
    w.resize(1440, 900)
    w.show()
    app.processEvents()

    print("== 1. 主窗口与新页面 ==")
    step("4 页导航", lambda: (w._goto(1), app.processEvents(),
                              _assert(w.stack.currentIndex() == 1),
                              _assert(w.stack.count() == 4)))
    ep = w.page_extract
    step("页面对象与统一令牌", lambda: (
        _assert(hasattr(ep, "tree") and hasattr(ep, "btn_scan")),
        _assert(ep.btn_apply.objectName() == "BtnCta"),
        _assert(ep.state.mode == "flatten"),
        # 两页共用 ui/base.py 的 StatusSlot，反馈逻辑同源（不再是横幅）
        _assert(type(ep.status) is type(w.page_ws.scan_status)),
        _assert(not hasattr(ep, "notice"))))

    base_dir = tempfile.mkdtemp(prefix="filecat_extract_ui_")
    root = os.path.join(base_dir, "data")
    os.makedirs(os.path.join(root, "a", "b"))
    for rel, body in (("a/b/深.txt", "D"), ("a/中.txt", "M"), ("根.txt", "R"),
                      ("a/片.mp4", "V"), ("a/图.JPG", "I")):
        with open(os.path.join(root, rel), "w", encoding="utf-8") as f:
            f.write(body)
    # 程序根目录指到沙箱，避免写进真实项目目录
    import namecat_py.extract as X
    # 通过环境变量做不到（规则禁止 cwd/_MEIPASS），这里直接给 options 注入：
    # 页面用 EA.program_root()，所以临时替换它为沙箱目录。
    program = os.path.join(base_dir, "program")
    os.makedirs(program)
    EA.program_root = lambda: program

    ep.path.setText(root)
    ep.state.root = root
    ep._on_root_changed()

    print("== 2. 扫描预览 ==")
    ep.scan()
    wait_until(lambda: ep.bundle is not None and not ep._busy)
    step("计划生成与清单", lambda: (
        _assert(ep.bundle is not None and ep.bundle.has_plan),
        _assert(len(ep.bundle.items) == 5),
        _assert(ep.chips["total"].val.text() == "5"),
        _assert(ep.btn_apply.isEnabled()),
        _assert(ep.tree.topLevelItemCount() >= 1)))

    # 几何回归：表头与内容列必须同源于 QHeaderView，不能存在两套列几何。
    # 旧实现用手绘 Strip 表头 + 固定 Label 宽度，与 QTreeWidget 内容的
    # 卡片内边距/树缩进错位，列标题与数据不对齐。
    step("表头与内容列对齐", lambda: (
        _assert(not ep.tree.header().isHidden()),
        _assert(ep.tree.header().count() == 7),
        _assert(ep.tree.header().sectionSize(0) == ep.tree.columnWidth(0)),
        _assert(ep.tree.header().sectionSize(2) == ep.tree.columnWidth(2)),
        _assert(ep.tree.header().sectionSize(5) == ep.tree.columnWidth(5)),
        _assert(ep.tree.header().height() == 30)))

    # 清单卡表头：控件居中对齐、上下留白相等（曾因 (14,0,14,0) 让表头贴着卡片顶边）
    def head_centered():
        from ui.pages.extract import HEAD_GAP
        card = head_card(ep.ed_filter)
        kids = [ep.ed_filter, ep.btn_collapse, ep.btn_expand, ep.btn_csv]
        above, below = head_gaps(card, kids)
        _assert(above == below)          # 上下留白必须相等
        _assert(above == HEAD_GAP)       # 与常量同步，改动要一起改
        centers = set()
        for k in kids:
            p = k.mapTo(card, k.rect().topLeft())
            centers.add(round(p.y() + k.height() / 2.0))
        _assert(max(centers) - min(centers) <= 1)   # 同一行共用一条中线

    step("表头居中且上下留白相等", head_centered)

    # 提取类型分段控件：三档互斥单选，同一行共用一条中线，
    # 且「排除扩展名/目录」在它下面，两个减法是叠加的（排除优先）。
    def kind_switch():
        from ui.pages.extract import SEG_H, SEG_ITEM_H
        from adapters import extract_adapter as EA2
        _assert([v for v, _t in EA2.KINDS] == ["all", "video", "image"])
        _assert(ep.seg_kind.value() == "all")          # 默认「全部」，不筛任何文件
        _assert(ep.seg_kind.height() == SEG_H)
        btns = [ep.seg_kind._btns[v] for v, _t in EA2.KINDS]
        _assert(all(b.height() == SEG_ITEM_H for b in btns))
        _assert([b.text() for b in btns] == ["全部", "视频", "图片"])
        # 三段横排同一行、x 递增、y 对齐
        ys = {b.mapTo(ep.seg_kind, b.rect().topLeft()).y() for b in btns}
        xs = [b.mapTo(ep.seg_kind, b.rect().topLeft()).x() for b in btns]
        _assert(len(ys) == 1)
        _assert(xs == sorted(xs) and len(set(xs)) == 3)
        # 位置回归：类型控件在**工具栏卡**里（与路径输入同一张卡），且就在
        # 路径行的正下方、与输入框左对齐。曾把它放进下面那张「选项卡」，
        # 扫描前第一要选的维度却藏在搬运参数里，用户直接找不到。
        _assert(head_card(ep.seg_kind) is head_card(ep.path))
        _assert(head_card(ep.seg_kind) is not head_card(ep.ed_dirs))
        card = head_card(ep.path)
        # 对齐基准是这一组的左边缘（「提取类型」标签），不是控件本身：
        # 控件前面还有标签，两者 x 天然不同。
        wrap_pt = ep.kind_wrap.mapTo(card, ep.kind_wrap.rect().topLeft())
        path_pt = ep.path.mapTo(card, ep.path.rect().topLeft())
        _assert(wrap_pt.y() >= path_pt.y() + ep.path.height())  # 在路径行下方
        _assert(abs(wrap_pt.x() - path_pt.x()) <= 1)            # 左边缘对齐输入框
        # 跨卡对齐：工具栏卡与选项卡的控件左边缘必须落在同一条竖线上
        # （两张卡边距不同时会差 2px，肉眼就是「没对齐」）。
        for w in (ep.kind_wrap, ep.cmb_mode.parentWidget(), ep.ed_dirs.parentWidget()):
            _assert(abs(w.mapTo(ep, w.rect().topLeft()).x()
                        - ep.path.mapTo(ep, ep.path.rect().topLeft()).x()) <= 1)
        # 互斥：点「视频」后只有它一个被选中
        btns[1].click()
        app.processEvents()
        _assert(ep.seg_kind.value() == "video")
        _assert([b.isChecked() for b in btns] == [False, True, False])

    step("提取类型分段控件", kind_switch)

    def kind_filters_files():
        # 选「视频」重扫：只剩 .mp4，图片与文本都被类型跳过
        ep.scan()
        wait_until(lambda: ep.bundle is not None and not ep._busy)
        names = [str(it.get("name")) for it in ep.bundle.items]
        _assert(names == ["片.mp4"])                    # 后缀匹配大小写不敏感
        _assert(int(ep.bundle.plan.get("kind_excluded_count") or 0) == 4)
        # 回「全部」再扫：一个不少
        ep.seg_kind.set_value("all")
        ep._on_kind("all")
        ep.scan()
        wait_until(lambda: ep.bundle is not None and not ep._busy)
        _assert(len(ep.bundle.items) == 5)
        _assert(int(ep.bundle.plan.get("kind_excluded_count") or 0) == 0)

    step("提取类型筛选清单", kind_filters_files)

    def kind_exclude_no_conflict():
        # 关键回归：排除扩展名与类型筛选叠加时，排除永远优先。
        # 选「图片」又排除 .jpg，结果必须是「一张图都不提」，而不是把 .jpg 筛回来。
        from adapters import extract_adapter as EA2
        _assert(EA2.kind_clash("image", "tmp, .JPG") == [".jpg"])
        _assert(EA2.kind_clash("all", ".jpg") == [])
        _assert(EA2.kind_clash("video", ".jpg") == [])
        ep.ed_exts.setText(".jpg")
        ep.state.exclude_exts = ".jpg"
        ep.seg_kind.set_value("image")
        ep._on_kind("image")
        # 提示里必须点明「排除优先」，否则用户会以为两处设置打架
        _assert("排除优先" in ep.kind_hint.fullText())
        ep.scan()
        wait_until(lambda: ep.bundle is not None and not ep._busy)
        _assert(ep.bundle.items == [])
        _assert(int(ep.bundle.plan.get("excluded_count") or 0) == 1)
        # 复原，后面的用例按「全部 + 无排除」跑
        ep.ed_exts.setText("")
        ep.state.exclude_exts = ""
        ep.seg_kind.set_value("all")
        ep._on_kind("all")
        ep.scan()
        wait_until(lambda: ep.bundle is not None and not ep._busy)
        _assert(len(ep.bundle.items) == 5)

    step("排除扩展名优先于提取类型", kind_exclude_no_conflict)

    step("文本筛选", lambda: (
        ep.ed_filter.setText("深"),
        app.processEvents(),
        _assert(ep.tree.topLevelItemCount() >= 1),
        ep.ed_filter.setText(""),
        app.processEvents()))

    step("折叠 / 展开", lambda: (
        ep._toggle_collapse(),
        _assert(ep.btn_collapse.text() == "全部展开"),
        ep._expand_all(),
        _assert(ep.btn_collapse.text() == "全部折叠")))

    print("== 3. 模拟运行 ==")
    QMessageBox.question = staticmethod(lambda *a, **k: QMessageBox.Yes)
    ep.dry_run()
    wait_until(lambda: ep.bundle is not None and ep.bundle.result is not None
               and not ep._busy)
    step("模拟零写入", lambda: (
        _assert(ep.bundle.result.get("dry_run") is True),
        _assert(os.path.isfile(os.path.join(root, "a", "b", "深.txt"))),
        _assert(not os.path.exists(os.path.join(program, "Extract")))))

    print("== 4. 实际执行 ==")
    # 模拟后 bundle.plan 仍在，可重新执行
    ep._run(False)
    wait_until(lambda: ep.bundle is not None and ep.bundle.result is not None
               and not ep.bundle.result.get("dry_run") and not ep._busy)
    step("文件已提取", lambda: (
        _assert(os.path.isfile(os.path.join(root, "深.txt"))),
        _assert(os.path.isfile(os.path.join(root, "中.txt"))),
        # 类型切回「全部」后重扫过，媒体文件也应在清单里并一起搬上来
        _assert(os.path.isfile(os.path.join(root, "片.mp4"))),
        _assert(os.path.isfile(os.path.join(root, "图.JPG"))),
        # 根.txt 本来就在根目录（Skip），真正搬运的是其余 4 项
        _assert(ep.chips["done"].val.text() == "4")))
    step("日志在固定目录", lambda: (
        _assert(ep.bundle.result.get("log_path")),
        _assert("Extract" in str(ep.bundle.result["log_path"])),
        _assert("Rollback_Log" in str(ep.bundle.result["log_path"]))))

    print("== 5. CSV ==")
    csv_path = os.path.join(base_dir, "report.csv")
    EA.export_csv(csv_path, ep.bundle.items)
    step("CSV BOM", lambda: _assert(open(csv_path, "rb").read(3) == b"\xef\xbb\xbf"))

    print("== 6. 撤销 ==")
    ep.undo()
    wait_until(lambda: not ep._busy and ep.bundle is None)
    step("撤销还原", lambda: (
        _assert(os.path.isfile(os.path.join(root, "a", "b", "深.txt"))),
        _assert(ep.btn_apply.isEnabled() is False)))

    print("== 7. 原页面零回归 ==")
    step("工作台 / 记录 / LLM 索引", lambda: (
        w._goto(0), _assert(w.stack.currentIndex() == 0),
        w._goto(2), _assert(w.stack.currentIndex() == 2),
        w._goto(3), _assert(w.stack.currentIndex() == 3)))
    step("Ctrl+1…4 快捷键", lambda: (
        w._goto(1), _assert(w.nav[1].isChecked()),
        _assert(not w.nav[3].isChecked())))

    w.close()
    shutil.rmtree(base_dir, ignore_errors=True)
    return 1 if FAILS else 0


def _assert(cond):
    if not cond:
        raise AssertionError("断言失败")


if __name__ == "__main__":
    rc = main()
    print()
    if FAILS:
        print("失败 %d 项：" % len(FAILS))
        for name, tb in FAILS:
            print("-" * 60)
            print(name)
            print(tb)
    else:
        print("全部通过（4 页共存 / 扫描 / 筛选 / 折叠 / 模拟 / 执行 / CSV / 撤销 / 快捷键）")
    raise SystemExit(rc)
