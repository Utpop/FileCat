
# -*- coding: utf-8 -*-
"""verify/history_detail_smoke.py —— 执行记录「点击展开详情」的离屏验证。

借 MainWindow 真跑一次重命名 + 一次文件提取（复用 history_merge_smoke 的做法，
不自己拼引擎参数），然后断言：
  1. A.history_log_detail 能把两类日志摊平成同构结构；
  2. 点行能展开详情面板、再点能收起；
  3. 收起的面板在列表刷新后不会被 fit_scroll_content 重新摊开。
"""
import os, sys, tempfile
ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
for p in (os.path.join(ROOT, "_vendor"), ROOT):
    if p not in sys.path:
        sys.path.insert(0, p)
os.environ.setdefault("QT_QPA_PLATFORM", "offscreen")
_TMP = tempfile.mkdtemp(prefix="filecat_detail_")
os.environ["NAMECAT_LOG_DIR"] = os.path.join(_TMP, "rename_logs")

from PySide6.QtCore import QEventLoop, QTimer
from PySide6.QtWidgets import QApplication, QLabel, QMessageBox, QPushButton, QWidget
app = QApplication([])
from ui import base
base.FAMILY = base.load_fonts()
app.setFont(base.F(12, 400))

from ui.window import MainWindow
from adapters import engine_adapter as A
from adapters import extract_adapter as EA
from workers import task_workers as W
from ui.base import C
from ui.pages.history import HistoryPage

FAILS = []


def check(cond, msg):
    print(("  ok   " if cond else "  FAIL ") + msg)
    if not cond:
        FAILS.append(msg)


def wait_until(pred, timeout_ms=10000):
    loop = QEventLoop()
    st = {"n": 0}

    def tick():
        st["n"] += 1
        if pred() or st["n"] * 50 > timeout_ms:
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

    box = os.path.join(_TMP, "data")
    os.makedirs(os.path.join(box, "sub"))
    for name, rel in (("IMG_0001.jpg", ""), ("报告 final.docx", ""), ("deep.txt", "sub")):
        with open(os.path.join(box, rel, name), "w", encoding="utf-8") as f:
            f.write("x")
    program = os.path.join(_TMP, "program")
    os.makedirs(program)
    EA.program_root = lambda: program

    ws = w.page_ws
    ws.path.setText(box)
    ws.state.root = box
    ws.rules = [A.new_rule("replace")]
    ws.rules[0].a, ws.rules[0].b = "IMG_", "P_"
    ws.selected_id = ws.rules[0].id
    ws._refresh_rules()
    QMessageBox.question = staticmethod(lambda *a, **k: QMessageBox.Yes)
    ws.scan(plan_after=True)
    wait_until(lambda: ws.bundle is not None and ws.bundle.has_plan and not ws._busy)
    ws.confirm_apply()
    wait_until(lambda: not ws._scan_outdated and not ws._busy and not ws.runner.busy(), 12000)

    ep = w.page_extract
    ep.path.setText(box)
    ep.state.root = box
    ep._on_root_changed()
    ep.scan()
    wait_until(lambda: ep.bundle is not None and not ep._busy)
    ep._run(False)
    wait_until(lambda: ep.bundle is not None and ep.bundle.result is not None
               and not ep.bundle.result.get("dry_run") and not ep._busy)

    hist = w.page_history
    hist.set_root("")
    wait_until(lambda: bool(hist._rows) and not hist.runner.busy())
    kinds = [r.get("record_type") for r in hist._rows]
    check("rename" in kinds and "extract" in kinds, "两类记录都在：%s" % kinds)

    # ---- 1. 适配层：两类日志摊平成同一结构 ----
    for kind in ("rename", "extract"):
        row = next(r for r in hist._rows if r.get("record_type") == kind)
        d = A.history_log_detail(row)
        check(d["type"] == kind, "%s：type 正确" % kind)
        check(len(d["files"]) >= 1, "%s：解析出 %d 条文件" % (kind, len(d["files"])))
        check(all(f["from"] for f in d["files"]), "%s：每条都有原路径" % kind)
        check(any(f["to"] for f in d["files"]), "%s：有目标路径" % kind)
        check(bool(d["path"]), "%s：带日志路径" % kind)

    # ---- 2. 后台任务能返回详情 ----
    row = next(r for r in hist._rows if r.get("record_type") == "extract")
    task = W.history_detail_task(row)
    got = {}
    task.signals.done.connect(lambda d: got.setdefault("d", d))
    task.run()
    check(isinstance(got.get("d"), dict) and bool(got["d"].get("files")),
          "后台任务返回详情（%d 条）" % len((got.get("d") or {}).get("files") or []))

    # ---- 3. 点行展开 / 再点收起 ----
    path = str(row.get("path") or "")
    hist._toggle(path)
    wait_until(lambda: path in hist._detail_cache, 6000)
    panel = hist._detail_w.get(path)
    # 页面可能还没切到前台，isVisible() 对所有子控件都是 False；
    # 「展开」的语义是「这个控件没被自己藏起来」。
    check(panel is not None and not panel.isHidden(), "点行后详情面板展开")
    check(bool(hist._detail_cache.get(path)), "详情已读入缓存")
    check(len(panel.findChildren(QWidget)) > 3, "面板里填了内容")
    hist._toggle(path)
    check(panel.isHidden(), "再点一次收起")
    check(panel.property("collapsed") is True, "收起状态打了 collapsed 标记")

    # ---- 4. 刷新后不被 fit_scroll_content 重新摊开 ----
    hist._fill()
    app.processEvents()
    panel2 = hist._detail_w.get(path)
    check(panel2 is not None and panel2.isHidden(),
          "刷新列表后收起的面板仍是收起的")

    # ---- 5. 展开态在刷新后保持 ----
    hist._toggle(path)
    wait_until(lambda: path in hist._detail_cache, 6000)
    hist._fill()
    app.processEvents()
    panel3 = hist._detail_w.get(path)
    check(panel3 is not None and not panel3.isHidden(),
          "刷新列表后展开的面板仍是展开的")



    # ---- 6. 布局与口径（这几条曾经踩过坑，锁住）----
    from PySide6.QtCore import Qt as _Qt
    # 执行记录页一直藏在 QStackedWidget 后面时，宽高还是 640x480 的默认值，
    # 根本没经过布局：逐列几何都是未布局的初值，delta 全 0，重叠量不出来。
    # 先切到前台让它真正排版，再量。
    w.stack.setCurrentIndex(2)
    wait_until(lambda: hist.isVisible() and hist.width() > 1000, 5000)
    check(hist.isVisible() and hist.width() > 1000,
          "执行记录页已显示并完成布局：%dx%d" % (hist.width(), hist.height()))
    head = None
    for ch in hist.findChildren(QWidget):
        lay = ch.layout()
        if lay is not None and lay.count() == 8 and ch.height() <= 40 and ch.width() > 400:
            head = ch
            break
    check(head is not None, "找到表头行")
    if head is not None:
        kind_cell = head.layout().itemAt(2).widget()
        check(bool(kind_cell.alignment() & _Qt.AlignHCenter),
              "「类型」表头居中（数据行是胶囊，左对齐会看着错位）")
        # 表头每一格必须与数据行的同名格同宽，否则两边永远差几个像素
        box = hist.body_lay.itemAt(0).widget()
        body_row = None
        for ch in box.findChildren(QWidget):
            if ch.objectName() == "LRow":
                body_row = ch
                break
        check(body_row is not None, "找到数据行")
        if body_row is not None:
            deltas = []
            for i in range(8):
                hw = head.layout().itemAt(i).widget()
                rw = body_row.layout().itemAt(i).widget()
                deltas.append((hw.mapTo(hist, hw.rect().topLeft()).x()
                               - rw.mapTo(hist, rw.rect().topLeft()).x(),
                               hw.width() - rw.width()))
            check(all(d == (0, 0) for d in deltas),
                  "表头与数据行的列位逐列一致：%s" % (deltas,))
            # 数量/结果都左对齐，两者之间的空隙由内边距给出
            count_cell = body_row.layout().itemAt(4).widget()
            res_cell = body_row.layout().itemAt(5).widget()
            check(bool(count_cell.alignment() & _Qt.AlignLeft)
                  and bool(res_cell.alignment() & _Qt.AlignLeft),
                  "数量与结果都左对齐")
            check(count_cell.contentsMargins().right() >= 12,
                  "数量与结果之间有明确空隙：%dpx"
                  % count_cell.contentsMargins().right())
            # 撤销离右边框要留够距离，不能贴着卡片边
            act_cell = body_row.layout().itemAt(7).widget()
            check(act_cell.layout().contentsMargins().right() >= 24,
                  "撤销距右边缘留白：%dpx" % act_cell.layout().contentsMargins().right())
            # 日志列是定宽列，但 Elided 默认横向策略是 Ignored。策略不改回
            # Fixed 时布局按 0 宽给它排位，它却保持 200px 实际宽度，整列压在
            # 操作列下面 —— 截图里「撤销」叠在日志文件名上就是这么来的。
            log_cell = body_row.layout().itemAt(6).widget()
            log_w = hist.COL_W[6]
            log_left = log_cell.mapTo(hist, log_cell.rect().topLeft()).x()
            act_left = act_cell.mapTo(hist, act_cell.rect().topLeft()).x()
            check(log_cell.width() == log_w
                  and log_cell.minimumWidth() == log_w
                  and log_cell.maximumWidth() == log_w,
                  "日志列按 %dpx 定宽参与布局" % log_w)
            check(log_left + log_cell.width() <= act_left,
                  "日志列与操作列不重叠：日志右缘 %d <= 操作左缘 %d"
                  % (log_left + log_cell.width(), act_left))
            undo_btn = next((b for b in act_cell.findChildren(QPushButton)
                             if b.text() == "撤销"), None)
            check(undo_btn is not None, "有可撤销记录的行有撤销按钮")
            if undo_btn is not None:
                btn_left = undo_btn.mapTo(hist, undo_btn.rect().topLeft()).x()
                check(btn_left >= log_left + log_cell.width(),
                      "撤销按钮在日志列右侧：按钮左缘 %d >= 日志右缘 %d"
                      % (btn_left, log_left + log_cell.width()))
            # 结果列宽跟着内容走：写死 150 时「成功 2」右边会空出一条竖带
            res_w = res_cell.width()
            fm = res_cell.fontMetrics()
            want = fm.horizontalAdvance(res_cell.text())
            check(res_w <= want + 24,
                  "结果列不留大片空白：列宽 %d，文字 %d" % (res_w, want))
            check(res_w >= want, "结果列不裁字：列宽 %d >= 文字 %d" % (res_w, want))
        check(head.layout().itemAt(7).widget().contentsMargins().right() >= 24,
              "「操作」表头与数据行同一份右留白")

    # 窗口宽度变化后（含最小宽度）同样不能叠：逐行复核日志右缘与操作左缘。
    for win_w, win_h in ((1240, 720), (1800, 1000)):
        w.resize(win_w, win_h)
        app.processEvents()
        app.processEvents()
        overlaps = []
        for bi in range(hist.body_lay.count()):
            box = hist.body_lay.itemAt(bi).widget()
            if box is None:
                continue
            r = next((ch for ch in box.findChildren(QWidget)
                      if ch.objectName() == "LRow"), None)
            if r is None or r.layout() is None or r.layout().count() != 8:
                continue
            log_w = r.layout().itemAt(6).widget()
            act_w = r.layout().itemAt(7).widget()
            lr = log_w.mapTo(hist, log_w.rect().topLeft()).x() + log_w.width()
            al = act_w.mapTo(hist, act_w.rect().topLeft()).x()
            if lr > al:
                overlaps.append((bi, lr, al))
        check(hist.width() > 1000 and not overlaps,
              "%dx%d 下全部 %d 行日志列不压操作列：%s"
              % (win_w, win_h, len(hist._rows), overlaps[:3] or "无重叠"))
    # 两类胶囊按**类型**分别取色。原来只取"第一个匹配的标签"，而列表按时间
    # 倒序、第一条可能是文件提取（蓝），于是随机判「重命名不是绿」—— flaky
    # 了十几轮才抓到。断言必须指名道姓，不能靠"碰到的第一个"。
    badges = {}
    for lbl in hist.findChildren(QLabel):
        if lbl.text() in ("文件重命名", "文件提取"):
            badges.setdefault(lbl.text(), []).append(lbl)
    check(bool(badges), "找到类型胶囊：%s" % sorted(badges))
    rename_style = (badges.get("文件重命名") or [None])[0].styleSheet() if badges.get("文件重命名") else ""
    extract_style = (badges.get("文件提取") or [None])[0].styleSheet() if badges.get("文件提取") else ""
    if badges.get("文件重命名"):
        check("FDF4" in rename_style.upper() or "15803D" in rename_style.upper(),
              "重命名胶囊是绿色（不是灰色 muted）：%s" % rename_style)
    if badges.get("文件提取"):
        check("EFF6FF" in extract_style.upper() or "2563EB" in extract_style.upper(),
              "提取胶囊是蓝色（两类不靠颜色单独表意）：%s" % extract_style)
    # 结果口径：只报「成没成」，不再跟在「成功」后面重复报数
    # （件数在左边的「数量」列已经写了，再写一遍是同一句话说了两次）
    rename_row = next((r for r in hist._rows if r.get("record_type") == "rename"), None)
    extract_row = next((r for r in hist._rows if r.get("record_type") == "extract"), None)
    if rename_row is not None:
        ok_n, bad_n, phrase, _ = hist._result_bits(rename_row)
        text = hist._result_text(rename_row)
        check(ok_n is not None and not phrase, "重命名结果有统计口径")
        check(bool(text) and not any(ch.isdigit() for ch in text),
              "重命名结果不再写数字：%r" % text)
        check(text == ("成功" if not bad_n else "失败 %d" % bad_n),
              "重命名全成功写「成功」、有失败写「失败 N」：%r" % text)
    if extract_row is not None:
        ok_n, bad_n, phrase, _ = hist._result_bits(extract_row)
        text = hist._result_text(extract_row)
        check(phrase or ok_n is not None, "提取结果与重命名同一口径")
        if not phrase:
            check(bool(text) and not any(ch.isdigit() for ch in text),
                  "提取结果不再写数字：%r" % text)
    # 失败必须看得出件数、且是红的
    fail_row = {"record_type": "extract", "result": "completed_with_errors:280/3",
                "count": 283}
    check(hist._result_text(fail_row) == "失败 3",
          "有失败时写「失败 N」：%r" % hist._result_text(fail_row))
    check(hist._result_bits(fail_row)[3] == C["err"], "失败用红色语气")
    ok_row = {"record_type": "extract", "result": "completed", "count": 379}
    check(hist._result_text(ok_row) == "成功", "全成功只写「成功」：%r"
          % hist._result_text(ok_row))
    check(hist._result_bits(ok_row)[3] == C["ok"], "成功用绿色语气")
    # 老日志的「名称未变/跳过/冲突」细节挪到 tooltip，不挤进结果列
    legacy = {"record_type": "rename", "summary": {"ok": 5, "same": 4, "skip": 2}}
    check(hist._result_text(legacy) == "成功",
          "老日志结果列只写「成功」：%r" % hist._result_text(legacy))
    check("名称未变" in hist._result_tip(legacy), "细节进了 tooltip")

main()
print()
print("全部通过" if not FAILS else ("失败 %d 项" % len(FAILS)))
sys.exit(1 if FAILS else 0)
