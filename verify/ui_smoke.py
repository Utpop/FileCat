# -*- coding: utf-8 -*-
"""
verify/ui_smoke.py —— 界面交互级冒烟（离屏，不需要显示器）。

把界面上每个可点的地方都走一遍：每种规则逐条添加、规则选择弹窗、高级筛选、
编号选项、扫描→算名→勾选→CSV→执行→撤销、预设应用/保存/删除、LLM 页。
任何一步抛异常都会打印堆栈并以退出码 1 结束。

    py -3 verify/ui_smoke.py
"""
import os
import shutil
import sys
import tempfile
import traceback

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
sys.path.insert(0, ROOT)
os.environ.setdefault("QT_QPA_PLATFORM", "offscreen")
# 撤销日志统一存在程序目录的 Name_backup 里；自检把它指到临时目录，
# 否则跑一次冒烟就会往程序目录里塞日志文件
_TMP_LOGS = os.path.join(tempfile.gettempdir(), "namecat_ui_smoke_logs")
os.environ["NAMECAT_LOG_DIR"] = _TMP_LOGS

from PySide6.QtCore import QEventLoop, QTimer  # noqa: E402
from PySide6.QtWidgets import (QApplication, QDialog, QLabel, QMessageBox,  # noqa: E402
                               QPushButton, QWidget)

app = QApplication([])
from ui import base  # noqa: E402

base.FAMILY = base.load_fonts()
app.setFont(base.F(12, 400))

from adapters import engine_adapter as A  # noqa: E402
from ui.pages.workspace import AdvancedDialog, RulePicker  # noqa: E402
from ui.window import MainWindow  # noqa: E402

FAILS = []


def _ck(cond):
    if not cond:
        raise AssertionError("断言失败")


def step(name, fn):
    try:
        fn()
        print("  ok   %s" % name)
    except Exception as exc:
        FAILS.append((name, traceback.format_exc()))
        print("  FAIL %s -> %s: %s" % (name, type(exc).__name__, exc))


def head_card(widget):
    """沿父链找到表头所在的卡片（Card / DropCard）。"""
    w = widget
    while w is not None and w.__class__.__name__ not in ("Card", "DropCard"):
        w = w.parentWidget()
    return w


def head_gaps(card, kids):
    """返回表头行的 (上方留白, 下方留白)，以卡片 1px 边框内侧为基准。

    这两个数必须相等：表头行靠上下等距居中，不靠猜像素。
    """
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


def wait_until(pred, timeout_ms=6000):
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


print("== 1. 启动 ==")
w = MainWindow({})
w.resize(1440, 900)
w.show()
app.processEvents()
ws = w.page_ws

print("== 2. 添加规则（全部种类全走一遍）==")
tmpdir = tempfile.mkdtemp(prefix="nc_bug_")
from namecat_py.rules import RULE_KINDS  # 只为拿全量 kind 列表做遍历
for kind, text, _params, _note in RULE_KINDS:
    step("add_rule(%s)" % kind, lambda k=kind: ws.add_rule(k))
print("   规则数：", len(ws.rules))

print("== 3. 规则选择弹窗 ==")


def picker():
    dlg = RulePicker(ws)
    dlg._filter("正则")
    dlg._take("regex")
    assert dlg.chosen() == "regex"


step("RulePicker 构造/过滤/选择", picker)


def picker_unique():
    # 同一个 kind 不能在弹窗里出现两次（insert 曾在「增删」和「修饰」里各列一遍，
    # 用户以为是两套不同的规则）。也顺带保证没有漏掉任何一种规则。
    dlg = RulePicker(ws)
    kinds = [k for k, _b in dlg._rows]
    dups = sorted({k for k in kinds if kinds.count(k) > 1})
    assert not dups, "规则重复出现：%s" % dups
    from namecat_py.rules import RULE_KIND_IDS
    missing = sorted(set(RULE_KIND_IDS) - set(kinds))
    assert not missing, "规则漏列：%s" % missing


step("RulePicker 每条规则只列一次且无遗漏", picker_unique)

print("== 4. 高级筛选弹窗 ==")


def advanced():
    dlg = AdvancedDialog(ws.state, ws)
    dlg.only_match.setText("IMG")
    dlg.exclude_exts.setText("tmp")
    dlg._apply()
    assert ws.state.only_match == "IMG", ws.state.only_match


step("AdvancedDialog 构造/应用", advanced)

print("== 4a. 扫描对象下拉 ==")


def only_combo():
    # 原样式：无前置标签、宽 148；默认「所有文件类型」(file) —— 与引擎
    # ScanOptions::default() 的 kinds=[file] 及 CLI 不写 --only 时一致。
    assert ws.state.only == "file", ws.state.only
    opts = [v for v, _ in ws.only._opts]
    assert "all" not in opts, "「文件 + 文件夹」不应出现在下拉里：%s" % opts
    # "file" 档是全集（图片/视频也算文件），文案为「所有文件类型」：
    # 带「仅」字会读成"只收普通文件"，与引擎行为相反。
    assert dict(ws.only._opts)["file"] == "所有文件类型"
    # 收起态必须完整显示，不能被省略号截断（148px 下拉可用文字宽 109px）
    assert ws.only.fontMetrics().horizontalAdvance("所有文件类型") <= 109
    assert dict(ws.only._opts)["media"] == "图片 + 视频"
    assert ws.only.width() == 148, ws.only.width()
    # 旧预设里的 kinds 命中 all 时回落到「所有文件类型」（覆盖 file/image/video）
    st = A.FormState()
    st.apply_scan_dict({"kinds": ["file", "dir", "image", "video"]})
    assert st.only == "file", st.only


step("扫描对象下拉（原样式 / 无 all / 所有文件类型 / 默认全量）", only_combo)

print("== 4b. 预览卡表头的排序方式下拉 ==")


def sort_combo():
    # 排序方式从高级筛选挪到预览卡表头：换档写回 state 并触发重扫
    assert hasattr(ws, "sort"), "预览卡表头应有排序下拉"
    before = ws.state.sort_mode
    ws._on_sort_changed("mtime_asc")
    assert ws.state.sort_mode == "mtime_asc", ws.state.sort_mode
    ws._on_sort_changed(before)     # 还原
    assert ws.state.sort_mode == before


step("排序方式下拉（预览卡表头）", sort_combo)

print("== 4c. 预览卡表头：控件居中、上下等距 ==")


def head_centered():
    from ui.pages.workspace import HEAD_GAP
    card = head_card(ws.sort)
    kids = [ws.sort, ws.btn_all, ws.btn_none, ws.btn_expand,
            ws.preview_hint, ws.sort_lb]
    above, below = head_gaps(card, kids)
    _ck(above == below)
    _ck(above == HEAD_GAP)
    # 同一行里所有可点控件必须共用同一条垂直中线（±0.5px 只容得下 1px 取整）
    centers = set()
    for k in kids:
        p = k.mapTo(card, k.rect().topLeft())
        centers.add(round(p.y() + k.height() / 2.0))
    _ck(max(centers) - min(centers) <= 1)


step("表头居中且上下留白相等", head_centered)

print("== 4d. 规则属性面板：装得下就不许出滚动条 ==")


def props_no_scrollbar():
    from namecat_py.rules import RULE_KINDS
    keep_rules, keep_sel = list(ws.rules), ws.selected_id
    bad = []
    for kind, text, _p, _n in RULE_KINDS:
        ws.rules = [A.new_rule(kind)]
        ws.selected_id = ws.rules[0].id
        ws._refresh_rules()
        for _ in range(4):
            app.processEvents()
        sc = ws.props_scroll
        need = sc.widget().minimumSizeHint().height()
        room = sc.viewport().height()
        bar = sc.verticalScrollBar()
        # 24 种规则的属性现在都装得下 240 高的卡片：只要有一条冒出滚动条就是回归
        if bar.maximum() != 0:
            bad.append((kind, text, need, room, bar.maximum()))
    ws.rules, ws.selected_id = keep_rules, keep_sel
    ws._refresh_rules()
    app.processEvents()
    assert not bad, "属性面板不该有滚动条：%s" % bad


step("属性面板全部规则都无滚动条", props_no_scrollbar)


def flag_row_horizontal():
    # 多个开关必须横排一行：每个开关独占一行会把面板撑出滚动条
    keep_rules, keep_sel = list(ws.rules), ws.selected_id
    ws.rules = [A.new_rule("cut")]          # skip_ext + keep_sep 两个开关
    ws.selected_id = ws.rules[0].id
    ws._refresh_rules()
    for _ in range(4):
        app.processEvents()
    holder = ws.props_scroll.widget()
    rows = {}
    for lb in holder.findChildren(QLabel):
        if lb.text() in ("不作用于扩展名", "保留分隔符"):
            rows[lb.text()] = lb.mapTo(holder, lb.rect().topLeft())
    ws.rules, ws.selected_id = keep_rules, keep_sel
    ws._refresh_rules()
    app.processEvents()
    assert len(rows) == 2, "两个开关都要渲染：%s" % sorted(rows)
    a, b = rows["不作用于扩展名"], rows["保留分隔符"]
    assert a.y() == b.y(), "两个开关应同一行：y=%d vs %d" % (a.y(), b.y())
    assert b.x() > a.x(), "第二个开关应在第一个右侧：x=%d vs %d" % (a.x(), b.x())


step("多个开关横排一行", flag_row_horizontal)


def skip_ext_default():
    # 新建规则默认打开「不作用于扩展名」（用户 2026-12-13 要求）。
    # 只对支持该开关的 kind 生效：template / llm / extension / ext_fix / renumber
    # 在 KIND_FLAGS 里没有 skip_ext，打开它也没意义。
    from adapters import engine_adapter as EA
    for kind in ("cut", "replace", "regex", "case", "insert", "trim", "number",
                 "randomize", "move", "hash", "date_insert", "pad_numbers",
                 "slug", "translit", "filename_clean", "collapse", "zhconv",
                 "remove_chars", "delete"):
        rule = EA.new_rule(kind)
        assert rule.skip_ext is True, "新建 %s 规则应默认勾上「不作用于扩展名」" % kind
    for kind in ("template", "llm", "extension", "ext_fix", "renumber"):
        rule = EA.new_rule(kind)
        assert rule.skip_ext is False, "%s 不支持该开关，不该被打开" % kind
    # 语义本身由 run_tests 的 A19 覆盖（那里带 ctx，才能区分主干与扩展名）；
    # 这里只钉住「新建时默认打开」这件事。
    assert EA.SKIP_EXT_KINDS, "应至少有一个 kind 支持该开关"


step("新建规则默认不作用于扩展名", skip_ext_default)

print("== 5. 编号规则：发号 + 插号同一条 ==")


def number_rule():
    rule = A.new_rule("number")
    ws.rules = [rule]
    ws.selected_id = rule.id
    ws._refresh_rules()                      # 属性面板要能装下这一整条（不挤不溢）
    A.set_field(rule, "extras.step", "2")
    A.set_field(rule, "extras.reverse", "1")
    A.set_field(rule, "b", "3")
    ws._refresh_rules()
    assert A.get_field(rule, "extras.step") == "2"
    assert A.get_field(rule, "extras.reverse") == "1"
    A.set_field(rule, "extras.reverse", "")  # 关掉倒序
    ws._refresh_rules()
    assert A.get_field(rule, "extras.reverse") == ""


step("编号规则参数（起始/步长/补零/范围/倒序）", number_rule)

print("== 5b. 可点区域点击信号（防止事件覆盖失效回归）==")
from PySide6.QtTest import QTest  # noqa: E402


def click_sigs():
    from PySide6.QtCore import Qt as Qta
    # 直接点：处理器会弹模态框，所以用记录桩验证「点击 → 处理器」这条链
    called = []
    ws._advanced = lambda: called.append("adv")
    QTest.mouseClick(ws.adv_holder, Qta.LeftButton)
    assert called == ["adv"], called
    assert isinstance(w.findChild(QWidget, "HelpBtn"), QPushButton), "帮助按钮应存在"


step("高级筛选 点击", click_sigs)

print("== 6. 扫描 → 算名 ==")
for i in range(1, 4):
    with open(os.path.join(tmpdir, "IMG_%04d.jpg" % i), "w") as fh:
        fh.write("x")
ws.path.setText(tmpdir)
ws.state.root = tmpdir
ws.rules = [A.new_rule("replace")]
ws.rules[0].a, ws.rules[0].b = "IMG_", "P_"
ws.selected_id = ws.rules[0].id
ws._refresh_rules()
ws.scan(plan_after=True)
wait_until(lambda: ws.bundle is not None and ws.bundle.has_plan)
print("   items:", len(ws.bundle.items()), "stats:", ws.bundle.stats())

print("== 6b. 工具栏进度条与状态胶囊共存 ==")


def progress_bar():
    # 进度条与「已扫描 N 项」胶囊都在工具栏第二行；空闲时进度条隐藏，
    # 且 progress_wrap 是唯一 stretch 项，胶囊不会被挤压或与进度条折叠到一起。
    assert hasattr(ws, "progress_bar") and hasattr(ws, "progress_wrap")
    assert not ws.progress_bar.isVisible(), "空闲时进度条应隐藏"
    assert ws.scan_status.isVisible(), "状态胶囊应始终可见"
    # busy 态：进度条显示、胶囊仍在、且两者不重叠
    ws._busy_set(True, "自检中…")
    app.processEvents()
    assert ws.progress_bar.isVisible(), "忙时进度条应显示"
    assert ws.scan_status.isVisible(), "忙时状态胶囊不应被挤掉"
    bar_right = ws.progress_bar.mapToGlobal(ws.progress_bar.rect().topRight()).x()
    cap_left = ws.scan_status.mapToGlobal(ws.scan_status.rect().topLeft()).x()
    assert bar_right <= cap_left, "进度条与状态胶囊重叠：%d > %d" % (bar_right, cap_left)
    ws._on_progress(2, 4, "算名")
    assert ws.progress_bar.value() == 2 and ws.progress_bar.maximum() == 4
    ws._busy_set(False)
    app.processEvents()
    assert not ws.progress_bar.isVisible(), "任务结束后进度条应收起"


step("进度条 / 状态胶囊布局", progress_bar)

print("== 7. 勾选排除 ==")


def toggle():
    rows = ws._row_widgets()
    rows[0]._cb.setChecked(False)
    app.processEvents()
    assert ws.bundle.stats()["skip"] == 1, ws.bundle.stats()
    rows[0]._cb.setChecked(True)
    app.processEvents()
    assert ws.bundle.stats()["skip"] == 0


step("单行取消勾选", toggle)
step("全不选", lambda: (ws._check_all(False), ws._check_all(True)))

print("== 8. CSV 导出 ==")
csv_path = os.path.join(tmpdir, "plan.csv")
step("A.export_csv", lambda: A.export_csv(ws.bundle.plan, csv_path))
print("   csv:", os.path.isfile(csv_path))

print("== 9. 执行落盘 ==")
QMessageBox.question = staticmethod(lambda *a, **k: QMessageBox.Yes)
# 步骤 4 的高级筛选设了「名称包含 IMG」；执行后文件名变成 P_0001.jpg，
# 带着旧过滤条件重扫只会得到空表，验证不到刷新本身。这里先清掉过滤，
# 让「按磁盘现状重扫」拿到完整清单（plan.csv 也在目录里，两侧都会算上）。
ws.state.only_match = ""
ws.state.exclude_exts = ""
# 这段断言要求「预览 = 目录里全部文件」。默认档已改成「所有文件类型」，
# 本身就能覆盖全量；这里仍显式设一次，避免将来默认值再变时这条用例失真。
ws.state.only = "file"
ws.only.set_value("file")
ws.confirm_apply()
# 执行完会自动按磁盘现状重扫：等重扫结束，再断言预览与目录一致。
wait_until(lambda: not ws._scan_outdated and not ws._rescan_after_apply
           and not ws._busy and not ws.runner.busy(), 12000)
on_disk = sorted(n for n in os.listdir(tmpdir) if os.path.isfile(os.path.join(tmpdir, n)))
shown = sorted(getattr(it, "name", "") for it in ws.bundle.items())
assert not ws._scan_outdated, "执行后清单仍标成失效，预览没有刷新"
assert shown == on_disk, "执行后预览未跟上磁盘：table=%s disk=%s" % (shown, on_disk)
assert not ws.btn_apply.isEnabled(), "刷新清单前不该允许再次执行旧计划"
step("执行后自动重扫预览", lambda: None)
print("   目录：", sorted(os.listdir(tmpdir))[:6])

print("== 10. 执行记录 + 撤销 ==")
w._goto(2)  # 执行记录页（文件提取页占 index 1）
w.page_history.set_root(tmpdir)
wait_until(lambda: bool(w.page_history._rows), 6000)
print("   日志条数：", len(w.page_history._rows))


def history_all():
    # 日志统一存在 Name_backup 里，不给目录 = 看全部目录的日志
    w.page_history.set_root("")
    wait_until(lambda: bool(w.page_history._rows), 6000)
    assert w.page_history._rows, "全部目录里应有日志"
    assert not os.path.isdir(os.path.join(tmpdir, "_rename_logs")), \
        "目标目录里不该再留 _rename_logs"
    # 自检把日志目录指到了临时目录（NAMECAT_LOG_DIR），所以这里查的是那个
    assert os.path.isdir(A.backup_dir()), "统一的备份目录应存在"
    assert A.backup_dir() == _TMP_LOGS, "备份目录应遵循 NAMECAT_LOG_DIR"


step("执行记录（全部目录）", history_all)

step("撤销", lambda: (w.page_history._undo(w.page_history._rows[0]),
                    wait_until(lambda: not w.page_history.runner.busy(), 8000)))
# 撤销同样改了磁盘：工作台要按磁盘现状重建预览。
wait_until(lambda: not ws._scan_outdated and not ws._rescan_after_apply
           and not ws._busy and not ws.runner.busy(), 12000)
on_disk = sorted(n for n in os.listdir(tmpdir) if os.path.isfile(os.path.join(tmpdir, n)))
shown = sorted(getattr(it, "name", "") for it in ws.bundle.items())
assert shown == on_disk, "撤销后预览未跟上磁盘：table=%s disk=%s" % (shown, on_disk)
step("撤销后自动重扫预览", lambda: None)
print("   撤销后目录：", sorted(os.listdir(tmpdir))[:6])

print("== 11. 预设：应用 / 保存 / 删除 ==")
name, preset = A.builtin_presets()[0]
step("应用内置预设", lambda: (w.apply_preset(preset), None))
print("   应用后规则数：", len(ws.rules), "only:", ws.state.only)


def save_preset():
    p = ws.collect_preset("自检预设")
    path = A.save_preset(p, os.path.join(tmpdir, "自检预设.json"))
    assert os.path.isfile(path)


step("保存预设", save_preset)
from ui.pages.presets import PresetDialog
dlg = PresetDialog(w)
dlg.reload()
print("   预设对话框行数：", len(dlg._rows))
step("预设对话框含编辑/删除操作", lambda: (
    _ck(hasattr(dlg, "_edit") and hasattr(dlg, "_delete")),
    _ck(len(dlg._rows) >= 4)))
step("预设对话框 应用信号", lambda: dlg._apply(dlg._rows[0]))
dlg.close()
# 「加载预设」按钮走的是弹窗，不再是主窗口的一页
step("加载预设按钮弹出对话框", lambda: (
    _ck(hasattr(w, "open_preset_dialog")),
    _ck(w.stack.count() == 4),
    _ck(not hasattr(w, "page_presets"))))
called = []
w.open_preset_dialog = lambda: called.append(1)
ws.load_preset_requested.emit()
app.processEvents()
step("加载预设信号连到弹窗", lambda: _ck(called == [1]))
step("删除预设", lambda: A.delete_preset(os.path.join(tmpdir, "自检预设.json")))

print("== 12. LLM 页 ==")
step("读取要求文件", lambda: A.llm_read_instruction())
step("写要求文件（临时路径）",
     lambda: A.llm_write_instruction("自检要求", custom=os.path.join(tmpdir, "req.txt")))
step("环境变量来源", lambda: (len(A.llm_env_sources()) > 0) or (_ for _ in ()).throw(AssertionError))
step("客户端", lambda: A.llm_client())


def llm_page():
    w._goto(3)  # 供应商配置页
    app.processEvents()
    w.page_llm.reload(True)
    w.page_llm.overrides()


step("LLM 页刷新", llm_page)

print("== 13. 帮助按钮 ==")
# 帮助正文里有 %APPDATA%\FileCat 这种路径。曾经用 % 做格式化，%A 被当成
# 占位符直接抛 ValueError，而异常被 Qt 的槽吞掉 —— 表现是点按钮毫无反应。
# 断言两件事：能弹出来、正文里带着真实路径。
_help = {}
_orig_info = QMessageBox.information
QMessageBox.information = staticmethod(
    lambda parent, title, text, *a, **k:
    (_help.update(title=title, text=text), QMessageBox.Ok)[1])
try:
    step("点帮助按钮", lambda: w.findChild(QPushButton, "HelpBtn").click())
    app.processEvents()
    step("帮助框弹出", lambda: _help.get("title") == "帮助" or (_ for _ in ()).throw(
        AssertionError("没有弹出帮助框（异常被吞了？）")))
    step("正文含 %APPDATA% 路径", lambda: "%APPDATA%" in _help.get("text", "") or (
        _ for _ in ()).throw(AssertionError("正文里没有存储位置")))
    step("正文含仓库地址", lambda: "github.com/Utpop/FileCat" in _help.get("text", "") or (
        _ for _ in ()).throw(AssertionError("正文里没有仓库地址")))
    step("正文含撤销日志目录", lambda: A.backup_dir() in _help.get("text", "") or (
        _ for _ in ()).throw(AssertionError("正文里没有撤销日志目录")))
finally:
    QMessageBox.information = _orig_info

print("== 14. 收尾 ==")
w.close()
shutil.rmtree(_TMP_LOGS, ignore_errors=True)
print()
if FAILS:
    print("失败 %d 项：" % len(FAILS))
    for name, tb in FAILS:
        print("-" * 60)
        print(name)
        print(tb)
    sys.exit(1)
print("全部通过（全部规则 + 全流程 + 撤销 + 预设 + LLM）")
