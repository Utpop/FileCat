# -*- coding: utf-8 -*-
"""ui.pages.history —— 执行记录与撤销（同时显示重命名与文件提取两类日志）。

两类日志由各自的 Adapter 读取、各自的引擎撤销，界面只做归并展示：
    · 重命名   → engine_adapter.logs / undo，日志在 %APPDATA%/FileCat/Name_backup
    · 文件提取 → extract_adapter.list_logs / undo_path，日志在 %APPDATA%/FileCat/Extract/Rollback_Log

两者现在同源（都落在用户数据目录），程序目录只读也不影响写日志。
"""

from __future__ import annotations

import os
from typing import List

from PySide6.QtCore import Qt, Signal
from PySide6.QtWidgets import (QFrame, QLabel, QMessageBox, QPushButton, QSizePolicy,
                               QWidget)

from adapters import engine_adapter as A
from adapters import extract_adapter as EA
from ui.base import (C, F, Badge, Button, Card, Clickable, Elided, Label, NoticeBar,
                     PageHead, Strip, fit_scroll_content, grid_row, hbox, hline,
                     scroll_area, svg_pixmap, vbox)
from ui.pages.workspace import Item
from workers import task_workers as W


class HistoryPage(QWidget):

    status_message = Signal(str)

    # 详情面板最多列多少条文件：一份提取日志可能上万条，全铺上去界面就废了。
    MAX_FILES = 300

    # 列宽表：按表头顺序排，0 表示这一列是 1fr（只有「目标目录」一条）。
    # 表头与数据行都从这一份数字取宽度，改一处才不可能只改到一半。
    COL_W = (24, 150, 84, 0, 96, 150, 200, 90)
    KIND_W = COL_W[2]       # 类型胶囊所在列
    COUNT_W = COL_W[4]      # 数量列
    LOG_W = COL_W[6]        # 日志文件名所在列
    ACT_W = COL_W[7]        # 操作列
    # 结果列按**本批记录里最长的结果文字**定宽，再夹在上下限之间。
    # 写死 150 的时候「成功 12776」只有 96px，右边平白空出 54px —— 就是那条
    # 又宽又没内容的竖带。结果列永远左对齐，宽度跟着内容走才对得上眼。
    RES_MIN = 40            # 下限：只防止极端情况下列被压成一条线
    RES_MAX = 200           # 上限：免得多一条超长附注就把整行推开
    RES_PAD = 16            # 文字右侧留白，与 COUNT_RES_GAP 同宽，列间距一致
    RES_W = COL_W[5]        # 兜底宽度（_res_width 会给真实值）
    KIND_GAP = 12           # 胶囊与「目标目录」之间的呼吸距离
    COUNT_RES_GAP = 16      # 数量与结果之间的空隙：两列都左对齐，靠它撑开
    PATH_GAP = 16           # 目标目录与「数量」之间的空隙（省略号不要贴到数字上）
    ACT_PAD = 44            # 「操作」/撤销距右边缘的留白（往里收，别贴卡片边）
    HEAD_PAD = 14           # 表头左右外边距，与数据行一致
    SCROLL_PAD = 10         # 滚动条占的宽度：表头同步让出，列位才不会跳

    def __init__(self, parent=None):
        super().__init__(parent)
        self.setObjectName("Root")
        self._root = ""            # 空 = 看全部目录的日志
        self._rows: List[dict] = []
        self.runner = W.TaskRunner(self, max_threads=1)
        # 展开状态：按日志路径记，刷新列表后仍保持展开的那几条
        self._open: set = set()
        self._detail_cache: dict = {}   # path -> 已读到的详情（不重复读盘）
        self._detail_w: dict = {}       # path -> 当前挂在界面上的详情面板
        self._chev: dict = {}           # path -> 行首的箭头标签
        # 详情读取走独立线程池：列表刷新（reload）会占住主 runner，
        # 共用的话「点开一行」得排队等一整次日志扫描才响应。
        self.detail_runner = W.TaskRunner(self, max_threads=2)

        outer = vbox(self, (20, 18, 20, 12), 12)
        refresh = Button("刷新", "refresh")
        refresh.clicked.connect(self.reload)
        open_btn = Button("打开日志目录", "open")
        open_btn.clicked.connect(self.open_dir)
        outer.addWidget(PageHead(
            "执行记录", "同时列出重命名与文件提取两类记录；各自独立撤销，互不干扰",
            [refresh, open_btn]))

        self.notice = NoticeBar(
            "两类日志都存放在 %APPDATA%\\FileCat 下（Name_backup / Extract\\Rollback_Log）；"
            "合并展示，撤销各自走对应引擎")
        outer.addWidget(self.notice)

        bar = QFrame()
        bar.setObjectName("DirBar")
        bar.setAttribute(Qt.WA_StyledBackground, True)
        bar.setFixedHeight(48)
        bl = hbox(bar, (12, 0, 12, 0), 10)
        ic = Label("", 0)
        ic.setPixmap(svg_pixmap("folder", C["t2"], 15))
        ic.setFixedSize(15, 15)
        bl.addWidget(ic, 0, Qt.AlignVCenter)
        self.path_label = Elided("全部目录", 12, 500, C["t1"])
        self.path_label.setMinimumWidth(240)
        bl.addWidget(self.path_label, 0, Qt.AlignVCenter)
        self.meta = Elided("", 11, 400, C["t3"])
        self.meta.setMinimumWidth(0)
        bl.addWidget(self.meta, 1, Qt.AlignVCenter)
        bl.addWidget(QWidget(), 1)
        all_btn = Button("全部目录", kind="mid")
        all_btn.clicked.connect(self._show_all)
        bl.addWidget(all_btn, 0, Qt.AlignVCenter)
        browse = Button("选择目录", kind="mid")
        browse.clicked.connect(self._browse)
        bl.addWidget(browse, 0, Qt.AlignVCenter)
        use_ws = Button("用工作台目录", kind="mid")
        use_ws.clicked.connect(self._use_workspace)
        bl.addWidget(use_ws, 0, Qt.AlignVCenter)
        outer.addWidget(bar)

        card = Card()
        lay = vbox(card, 0, 0)
        # 列宽只有「目标目录」是 1fr，其余全部定宽。两个 1fr 会让剩余空间
        # 被对半分，结果列后面拖出一大片空白（就是我们一开始看到的怪样子）。
        lay.addWidget(self._header())
        lay.addWidget(hline())
        self.body = QWidget()
        self.body_lay = vbox(self.body, 0, 0)
        # 滚动条**常驻**：按需显隐的话，出现的那一刻视口突然窄 10px，数据行
        # 比表头窄，右边几列整片左移 —— 而 rangeChanged 早于可见性刷新，
        # 想事后补那 10px 也补不上。常驻 + 表头同样让出 SCROLL_PAD，
        # 无论几行记录，两边宽度都是同一个数。
        self.body_scroll = scroll_area(self.body, min_height=62 * 3)
        self.body_scroll.setVerticalScrollBarPolicy(Qt.ScrollBarAlwaysOn)
        lay.addWidget(self.body_scroll, 1)
        lay.addWidget(hline())

        foot = Strip(C["s1"])
        foot.setFixedHeight(44)
        fl = hbox(foot, (14, 0, 14, 0), 8)
        self.foot_left = Label("", 12, 400, C["t2"])
        fl.addWidget(self.foot_left, 1)
        self.foot_right = Label("", 11, 400, C["t3"])
        fl.addWidget(self.foot_right, 0)
        lay.addWidget(foot)
        outer.addWidget(card, 1)
        self._fill()

    # ---------------- 表头 ----------------
    def _header(self) -> QWidget:
        """表头：每一格都跟数据行的同名格**同宽、同对齐**，不是"看起来差不多"。

        表头和数据行各写一遍列宽是这类错位的根源：改了一边、另一边还是旧值，
        于是表头比数据宽/窄几个像素，扫一眼就觉得没对齐。现在两边都取 COL_W，
        对齐方式也成对出现（类型=居中、数量/结果=左、操作=右内缩）。
        """
        def cell(text, width, align, pad_right=0, pad_left=0):
            it = Item((text, width))
            it.setAlignment(align | Qt.AlignVCenter)
            if pad_right or pad_left:
                it.setContentsMargins(pad_left, 0, pad_right, 0)
            return (it, width)

        kind_head = cell("类型", self.KIND_W, Qt.AlignHCenter)
        # 「目标目录」在数据行里让出了 KIND_GAP（胶囊与文字之间的呼吸距离），
        # 表头若不跟着让，标题就比它下面的路径左移 12px —— 上一版就是这么错开的。
        # 这一格是唯一能拉伸的列，所以不进 cell()（cell 会固定宽度、失去拉伸）。
        dir_head = Item("目标目录")
        dir_head.setAlignment(Qt.AlignLeft | Qt.AlignVCenter)
        dir_head.setContentsMargins(self.KIND_GAP, 0, 0, 0)
        count_head = cell("数量", self.COUNT_W, Qt.AlignLeft, self.COUNT_RES_GAP)
        # 结果列宽按内容算（见 _res_width），表头取同一个值，两边不会错开
        res_head = cell("结果", self._res_width(), Qt.AlignLeft)
        act_head = cell("操作", self.ACT_W, Qt.AlignRight, self.ACT_PAD)
        self._head = grid_row([Item(("", 24)), (Item(("执行时间", 150)), 150),
                               kind_head, dir_head, count_head, res_head,
                               (Item(("日志文件", self.LOG_W)), self.LOG_W), act_head],
                              36, pad=(0, self.HEAD_PAD), holder=Strip(C["s1"]))
        return self._head

    def _measure_res_width(self) -> int:
        """结果列宽 = 本批记录里最长那条结果文字 + RES_PAD，夹在上下限之间。

        写死宽度时短文本右边会拖出一大片空白，看着像「结果」和「日志文件」
        之间裂开一条缝。这里只在 _fill 开头算一次并缓存：每建一行都去遍历
        全部记录的话，几千条日志就是平方级开销。
        """
        fm = Label("", 12, 500).fontMetrics()
        w = 0
        for row in self._rows:
            w = max(w, fm.horizontalAdvance(self._result_text(row)))
        return max(self.RES_MIN, min(self.RES_MAX, w + self.RES_PAD))

    def _res_width(self) -> int:
        """当前结果列宽（_fill 算好后缓存的），表头与每一行共用这一个数。"""
        return getattr(self, "_res_w", self.RES_MIN)

    def _sync_res_width(self):
        """表头「结果」格跟着数据列的宽度走。

        表头是 __init__ 里建的，那时一行记录都没有，宽度只能是 RES_MIN；
        记录读进来后真实宽度变了，不把表头那格改成同一个数，它就和数据列错开。
        """
        head = getattr(self, "_head", None)
        if head is None or head.layout() is None:
            return
        cell = head.layout().itemAt(5).widget()
        w = self._res_width()
        if cell is not None and cell.width() != w:
            cell.setFixedWidth(w)
            cell.updateGeometry()
            head.layout().activate()

    def _sync_head_pad(self):
        """表头右边让出滚动条那条宽度。

        表头在滚动区外面，数据行的可用宽度被常驻滚动条吃掉 10px。表头不让出
        同样宽度的话，它就比数据行宽 10px，撑在 1fr 上的「目标目录」一分走，
        右边的数量/结果/日志/操作整体错开 10px。
        """
        head = getattr(self, "_head", None)
        if head is None or head.layout() is None:
            return
        want = self.HEAD_PAD + self.SCROLL_PAD
        m = head.layout().contentsMargins()
        if m.right() != want:
            head.layout().setContentsMargins(self.HEAD_PAD, 0, want, 0)

    def resizeEvent(self, event):  # noqa: N802 - Qt 命名
        super().resizeEvent(event)
        self._sync_head_pad()

    # ---------------- 目录 ----------------
    def set_root(self, root: str, reload: bool = True):
        """指定只看某个目录的日志；传空串 = 看全部。"""
        root = (root or "").strip()
        if root == self._root and self._rows:
            return
        self._root = root
        self.path_label.setText(root or "全部目录")
        if reload:
            self.reload()

    def _browse(self):
        from PySide6.QtWidgets import QFileDialog
        start = self._root or os.path.expanduser("~")
        path = QFileDialog.getExistingDirectory(self, "只看这个目录的执行记录", start)
        if path:
            self.set_root(path)

    def _use_workspace(self):
        main = self.window()
        getter = getattr(main, "workspace_root", None)
        root = getter() if callable(getter) else ""
        if not root:
            self.notice.set_text("工作台还没有选择目录", "warn")
            self.notice.show()
            return
        self.set_root(root)

    def _show_all(self):
        self.set_root("")

    # ---------------- 读取 ----------------
    def reload(self):
        if self.runner.busy():
            return
        # 一次读两类日志（各自走自己的 Adapter），归并后按时间倒序
        task = W.history_all_task(self._root)
        task.signals.done.connect(self._done)
        task.signals.failed.connect(self._failed)
        self.runner.submit(task)

    def _done(self, rows):
        self._rows = list(rows or [])
        self._fill()
        n_ren = sum(1 for r in self._rows if r.get("record_type") == "rename")
        n_ext = len(self._rows) - n_ren
        text = "已读取 %d 份记录（重命名 %d · 文件提取 %d）" % (len(self._rows), n_ren, n_ext)
        self.notice.set_text(text, "info")
        if self._rows:
            self.notice.hide()
        self.status_message.emit(text)

    def _failed(self, message):
        self._rows = []
        self._fill()
        self.notice.set_text("读取日志失败：%s" % message, "error")
        self.notice.show()

    def _fill(self):
        while self.body_lay.count():
            item = self.body_lay.takeAt(0)
            w = item.widget()
            if w is not None:
                w.deleteLater()
        self._detail_w = {}
        self._chev = {}
        self._res_w = self._measure_res_width()
        for row in self._rows:
            self.body_lay.addWidget(self._block(row))
        fit_scroll_content(self.body_scroll)
        self._sync_res_width()
        self._sync_head_pad()
        if not self._rows:
            tip = Label("还没有执行记录；执行一次重命名或文件提取后会出现在这里。"
                        if not self._root else "这个目录里还没有执行记录。",
                        12, 400, C["t3"])
            tip.setAlignment(Qt.AlignCenter)
            self.body_lay.addWidget(tip, 1)
        else:
            self.body_lay.addStretch(1)
        n_ren = sum(1 for r in self._rows if r.get("record_type") == "rename")
        n_ext = len(self._rows) - n_ren
        scope = "全部目录" if not self._root else "当前目录"
        self.meta.setText("%s · 共 %d 条（重命名 %d · 提取 %d）"
                          % (scope, len(self._rows), n_ren, n_ext))
        self.meta.setToolTip("重命名日志：%s\n提取日志：%s"
                             % (A.backup_dir(), EA.rollback_dir()))
        self.foot_left.setText(
            "共 %d 条记录（重命名 %d · 文件提取 %d）· 撤销各自走对应引擎，不互相覆盖"
            % (len(self._rows), n_ren, n_ext))
        self.foot_right.setText("%APPDATA%\\FileCat 下 Name_backup 与 Extract\\Rollback_Log")

    # ---------------- 行 + 可展开详情 ----------------
    def _block(self, row) -> QWidget:
        """一条记录 = 一行可点击的摘要 + 一个默认收起的详情面板。

        用容器包住两者，点击行只切容器里那块面板的可见性，滚动区里始终只有
        「条数」这么多个顶层控件，不会因为展开而重建整个列表。
        """
        path = str(row.get("path") or "")
        box = QWidget()
        bl = vbox(box, 0, 0)
        bl.addWidget(self._row(row))
        panel = self._detail_panel(path)
        open_now = path in self._open
        # collapsed 属性是给 fit_scroll_content 看的：它会把滚动区里所有
        # 「因为还没显示过而 isHidden」的控件统一 show 一遍，收起的详情面板
        # 必须能被它认出来跳过，否则刷新一次抽屉就自己弹开了。
        panel.setProperty("collapsed", not open_now)
        panel.setVisible(open_now)
        bl.addWidget(panel)
        self._detail_w[path] = panel
        return box

    def _row(self, row):
        is_extract = row.get("record_type") == "extract"
        pairs = row.get("pairs") or []
        path = str(row.get("path") or "")

        # 行本身是 Clickable（左键 = 展开 / 收起），里面的「撤销」是独立按钮，
        # 点它不会冒泡成展开 —— 撤销是破坏性动作，不该跟浏览混在一次点击里。
        w = Clickable()
        w.setObjectName("LRow")
        w.setAttribute(Qt.WA_StyledBackground, True)
        w.setFixedHeight(52)
        w.setToolTip("点击查看这份日志的详情")
        w.clicked.connect(lambda p=path: self._toggle(p))
        lay = hbox(w, (14, 4, 14, 4), 0)

        # 展开箭头：收起时朝右，展开时朝下
        chev = QLabel()
        chev.setFixedSize(24, 24)
        chev.setAlignment(Qt.AlignCenter)
        chev.setPixmap(svg_pixmap("down" if path in self._open else "right", C["t3"], 13))
        chev.setStyleSheet("background: transparent;")
        self._chev[path] = chev
        lay.addWidget(chev, 0, Qt.AlignVCenter)

        when = Label(str(row.get("time") or "未记录"), 12, 400, C["t1"])
        when.setFixedWidth(150)
        # 类型徽章：一眼区分两类记录，不靠颜色单独表意
        # 两类记录用两种语气：提取=蓝、重命名=绿。绿色更贴「改名成功」的语义，
        # 也跟结果列的绿色对上，一眼扫过去不会把两类记录混成一片灰色。
        kind = Badge("文件提取" if is_extract else "文件重命名",
                     "info" if is_extract else "ok")
        # 表头「类型」与数据列是同一个盒：都取 KIND_W、内容居中。
        # 胶囊本身只按文字撑开、在这个盒里居中 —— 原来把它拉满整列，
        # 绿色块变成一条通栏色带，读的人把色带左右边当成"列边界"，
        # 反而觉得表头没对齐；胶囊贴着文字的时候，两者是同心的一眼可见。
        kind_box = QWidget()
        kind_box.setFixedWidth(self.KIND_W)
        kl = hbox(kind_box, 0, 0)
        kl.addWidget(kind, 0, Qt.AlignCenter)
        # 目标目录：日志现在全存在一个文件夹里，这一列必须看得出是哪个目录
        root = str(row.get("root") or "")
        target = Elided(root, 12, 400, C["t1"])
        target.setToolTip(root)
        target.setMinimumWidth(0)
        # 胶囊与目录原来首尾相接，读起来像 "文件提取C:\..." 一坨。
        target.setContentsMargins(self.KIND_GAP, 0, self.PATH_GAP, 0)
        # 唯一的 1fr 列。QLabel 默认 Preferred 只肯拿 sizeHint 那么宽，短路径
        # 的行就停在自身宽度、后面的列跟着左移；改 Ignored 才真正按栅格分配。
        target.setSizePolicy(QSizePolicy.Ignored, QSizePolicy.Preferred)

        # 数量、结果两列都左对齐。右对齐会把「12776 项」推到列的左边缘之外、
        # 紧贴「成功 12776」，两个数字糊成一团；左对齐后各自从列首起排，
        # 中间的空隙由 COUNT_RES_GAP 统一给出，看得清是两列两个数。
        count = Label("%d 项" % (row.get("count") or 0), 12, 400, C["t2"])
        count.setFixedWidth(self.COUNT_W)
        count.setAlignment(Qt.AlignLeft | Qt.AlignVCenter)
        count.setContentsMargins(0, 0, self.COUNT_RES_GAP, 0)

        res = self._result(row)
        res.setFixedWidth(self._res_width())
        res.setAlignment(Qt.AlignLeft | Qt.AlignVCenter)

        log = Elided(str(row.get("name") or ""), 11, 400, C["t2"])
        # Elided 构造时把横向策略设成 Ignored（长文本交给布局去压），这里却是
        # 定宽列：不先改回 Fixed，QHBoxLayout 仍按 Ignored 给它排 0 宽，
        # 日志名就会保持 200px 的实际宽度、原地压在「操作」列的撤销按钮下面。
        log.setSizePolicy(QSizePolicy.Fixed, QSizePolicy.Preferred)
        log.setFixedWidth(self.LOG_W)
        log.setToolTip("日志文件：%s" % path)
        # 定宽单元格必须给 Fixed/Preferred 策略：Ignored 会让 QWidgetItem 的
        # sizeHint 变成 0，布局按 0 分配宽度，控件却被定宽夹回 200px ——
        # 「不占位但占地方」，右侧的「操作」列就叠到日志名上。Ignored 只给
        # 唯一那条 1fr 的「目标目录」列用。

        act_w = QWidget()
        act_w.setFixedWidth(self.ACT_W)
        # 右留白：撤销贴到卡片边框上既难点、也不像可点的链接
        al = hbox(act_w, (0, 0, self.ACT_PAD, 0), 0)
        al.addStretch(1)
        # 提取日志已撤销 / 重命名日志无 pairs → 不显示撤销按钮
        already_undone = is_extract and row.get("state") == "undone"
        if pairs and not already_undone:
            b = QPushButton("撤销")
            b.setFont(F(12))
            b.setCursor(Qt.PointingHandCursor)
            b.setStyleSheet("QPushButton{border:0;background:transparent;color:%s;padding:0;}"
                            "QPushButton:hover{text-decoration:underline;}" % C["t1"])
            b.clicked.connect(lambda: self._undo(row))
            al.addWidget(b, 0, Qt.AlignRight | Qt.AlignVCenter)
        else:
            al.addWidget(Label("—", 12, 400, C["t4"]), 0, Qt.AlignRight | Qt.AlignVCenter)

        lay.addWidget(when, 0)
        lay.addWidget(kind_box, 0, Qt.AlignVCenter)
        lay.addWidget(target, 1)
        lay.addWidget(count, 0)
        lay.addWidget(res, 0)
        lay.addWidget(log, 0)
        lay.addWidget(act_w, 0)
        return w

    def _detail_panel(self, path) -> QWidget:
        """详情面板骨架：先放「正在读取」，读到后由 _detail_done 填充内容。"""
        panel = QWidget()
        panel.setObjectName("DetailPanel")
        panel.setAttribute(Qt.WA_StyledBackground, True)
        lay = vbox(panel, (38, 8, 16, 12), 6)
        tip = Label("正在读取日志…" if path else "这条记录没有日志文件路径", 11, 400, C["t3"])
        lay.addWidget(tip)
        panel.setProperty("loaded", False)
        return panel

    def _toggle(self, path: str):
        if not path:
            return
        panel = self._detail_w.get(path)
        if panel is None:
            return
        # 用 isHidden() 而不是 isVisible()：页面没切到前台时，isVisible()
        # 对所有子控件都是 False，会让人以为「一直是收起的」，点一下反而收起。
        # isHidden() 只看这个控件自己有没有被显式藏起来。
        opening = panel.isHidden()
        panel.setProperty("collapsed", not opening)
        panel.setVisible(opening)
        if opening:
            self._open.add(path)
            if not panel.property("loaded"):
                self._load_detail(path, panel)
        else:
            self._open.discard(path)
        chev = self._chev.get(path)
        if chev is not None:
            chev.setPixmap(svg_pixmap("down" if opening else "right", C["t3"], 13))
        fit_scroll_content(self.body_scroll)

    def _load_detail(self, path: str, panel: QWidget):
        row = next((r for r in self._rows if str(r.get("path") or "") == path), {})
        cached = self._detail_cache.get(path)
        if cached is not None:
            self._fill_detail(panel, cached)
            return
        task = W.history_detail_task(row)
        task.signals.done.connect(
            lambda data, p=path, w=panel: self._detail_done(p, w, data))
        task.signals.failed.connect(
            lambda msg, w=panel: self._detail_failed(w, msg))
        # 详情读取走自己的池子：列表刷新（reload）会把主 runner 占满，
        # 这里再排队会让「点开没反应」。独立池子互不阻塞。
        self.detail_runner.submit(task)

    def _detail_done(self, path: str, panel: QWidget, data):
        if not isinstance(data, dict):
            self._detail_failed(panel, "日志内容无法解析")
            return
        self._detail_cache[path] = data
        self._fill_detail(panel, data)

    def _detail_failed(self, panel: QWidget, message):
        self._clear_layout(panel.layout())
        lab = Label("读不出这份日志：%s" % message, 11, 400, C["err"])
        lab.setWordWrap(True)
        panel.layout().addWidget(lab)
        panel.setProperty("loaded", True)
        fit_scroll_content(self.body_scroll)

    @staticmethod
    def _clear_layout(lay):
        while lay.count():
            item = lay.takeAt(0)
            w = item.widget()
            if w is not None:
                w.deleteLater()

    def _fill_detail(self, panel: QWidget, data: dict):
        lay = panel.layout()
        self._clear_layout(lay)
        files = data.get("files") or []
        dirs = data.get("dirs") or []
        errors = data.get("errors") or []

        # 顶部：日志元信息（文件数 / 类型 / schema / 路径），一行读完
        meta = " · ".join(x for x in (
            "%s %s" % (data.get("app") or "FileCat", data.get("version") or ""),
            "schema %s" % data.get("schema") if data.get("schema") else "",
            "%d 个文件" % len(files),
            "%d 个目录" % len(dirs) if dirs else "",
            "%d 条错误" % len(errors) if errors else "",
            data.get("conflict") or "",
            "试运行" if data.get("dry_run") else "",
        ) if str(x).strip())
        head = Elided(meta, 11, 400, C["t3"])
        head.setTextInteractionFlags(Qt.TextSelectableByMouse)
        lay.addWidget(head)

        path_lab = Elided("日志文件：%s" % (data.get("path") or ""), 11, 400, C["t4"])
        path_lab.setTextInteractionFlags(Qt.TextSelectableByMouse)
        lay.addWidget(path_lab)

        if not files:
            lay.addWidget(Label("这份日志里没有文件条目（空计划或已全部撤销）。",
                                11, 400, C["t3"]))
        else:
            # 表内最多列 MAX_FILES 条：一份日志能有上万条，全铺上去会把界面
            # 拖死；超出部分明确写出总数，并提示用「打开日志目录」看原文件。
            shown = files[:self.MAX_FILES]
            grid = QWidget()
            gl = vbox(grid, 0, 0)
            for it in shown:
                gl.addWidget(self._detail_line(it))
            lay.addWidget(grid)
            if len(files) > len(shown):
                lay.addWidget(Label("… 其余 %d 条未列出（点「打开日志目录」看完整 JSON）"
                                    % (len(files) - len(shown)), 11, 400, C["t3"]))
        if dirs:
            lay.addWidget(Label("清理的空目录 %d 个（撤销时会一并恢复）" % len(dirs),
                                11, 400, C["t3"]))
        for err in errors[:5]:
            lab = Label("· %s" % err, 11, 400, C["err"])
            lab.setWordWrap(True)
            lay.addWidget(lab)
        panel.setProperty("loaded", True)
        for child in panel.findChildren(QWidget):
            if child.isHidden():
                child.show()
        fit_scroll_content(self.body_scroll)

    def _detail_line(self, item) -> QWidget:
        """一条文件条目：原名 → 新名（+ 状态 / 大小）。"""
        w = QWidget()
        w.setObjectName("DetailLine")
        lay = hbox(w, (0, 2, 0, 2), 8)
        src = str(item.get("from") or "")
        dst = str(item.get("to") or "")
        arrow = Label("→", 11, 400, C["t4"])
        arrow.setFixedWidth(14)
        left = Elided(os.path.basename(src) or src, 11, 400, C["t2"])
        left.setToolTip(src)
        left.setSizePolicy(QSizePolicy.Ignored, QSizePolicy.Preferred)
        right = Elided(os.path.basename(dst) or dst, 11, 400, C["t1"])
        right.setToolTip(dst)
        right.setSizePolicy(QSizePolicy.Ignored, QSizePolicy.Preferred)
        size = int(item.get("size") or 0)
        tail_bits = []
        if size:
            tail_bits.append(EA.human_size(size))
        if item.get("overwritten"):
            tail_bits.append("已覆盖")
        tail = Label(" · ".join(tail_bits), 11, 400, C["t3"])
        tail.setFixedWidth(110)
        tail.setAlignment(Qt.AlignRight | Qt.AlignVCenter)
        lay.addWidget(left, 1)
        lay.addWidget(arrow, 0)
        lay.addWidget(right, 1)
        lay.addWidget(tail, 0)
        return w

    @staticmethod
    def _result_text(row) -> str:
        """结果列的文字（纯文本）。表头量宽度、数据行建标签都走这一个函数。

        这一列只回答「成没成」，不再跟在「成功」后面报数 —— 具体多少件
        左边「数量」列已经写了（"12776 项"），结果列再写一遍"成功 12776"
        就是同一句话在一行里说了两次，还把列撑得老宽。
        """
        ok_n, bad_n, phrase, tone = HistoryPage._result_bits(row)
        if phrase:
            return phrase
        if ok_n is None:
            return "无统计信息"
        return "成功" if not bad_n else "失败 %d" % bad_n

    @staticmethod
    def _result_tip(row) -> str:
        """结果列的详细说明（鼠标悬停）。「成功/失败」只有一个词，细节都在这里。"""
        ok_n, bad_n, phrase, _ = HistoryPage._result_bits(row)
        bits = []
        if ok_n is not None:
            bits.append("成功 %d 项" % ok_n)
        if bad_n:
            bits.append("失败 %d 项" % bad_n)
        summary = row.get("summary") or {}
        if isinstance(summary, dict) and not phrase:
            for key, label in (("same", "名称未变"), ("skip", "跳过"),
                               ("conflict", "冲突")):
                n = int(summary.get(key, 0) or 0)
                if n:
                    bits.append("%s %d 项" % (label, n))
        if phrase:
            bits.append(phrase)
        return " · ".join(bits)

    @staticmethod
    def _result(row):
        """结果列：两类记录用**同一套说法**，且不再重复报数。

        · 全部成功            → 「成功」（绿）
        · 有失败              → 「失败 N」（红，N 就是失败件数）
        · 已停止/已撤销/执行中 → 状态短语
        · 老日志没统计        → 「无统计信息」
        """
        tone = HistoryPage._result_bits(row)[3]
        lab = Label(HistoryPage._result_text(row), 12, 500, tone)
        tip = HistoryPage._result_tip(row)
        if tip:
            lab.setToolTip(tip)
        return lab

    @staticmethod
    def _result_bits(row):
        """把任意一种日志折成 (成功数, 失败数, 短语, 语气)。

        短语非空表示这行不是"做完 N 个"（已停止 / 已撤销 / 执行中），此时前两个
        数不用；成功数返回 None 表示连数字都没有（老日志）。
        """
        if row.get("record_type") == "extract":
            result = str(row.get("result") or "")
            state = str(row.get("state") or "active")
            total = int(row.get("count") or 0)
            if result.startswith("completed_with_errors"):
                # completed_with_errors:成功/失败 —— 引擎就是这么写实的
                tail = result.split(":", 1)[1] if ":" in result else ""
                left, _, right = tail.partition("/")
                try:
                    return int(left), int(right), "", C["err"]
                except ValueError:
                    return 0, 0, "", C["err"]
            if result == "completed":
                if state == "undone":
                    return None, None, "已撤销", C["t2"]
                return total, 0, "", C["ok"]
            if result == "stopped":
                return None, None, "已停止", C["warn"]
            if result == "undone":
                return None, None, "已撤销", C["t2"]
            if result.startswith("undo_partial"):
                return None, None, "部分撤销", C["warn"]
            if result == "running":
                return None, None, "执行中", C["info"]
            if state == "partial":
                return None, None, "部分完成", C["warn"]
            return None, None, result or "无统计信息", C["t2"]
        # 重命名：优先用执行阶段的真实成败（schema 5 的 exec 段）
        ex = row.get("exec") or {}
        if isinstance(ex, dict) and ("done" in ex or "failed" in ex):
            done = int(ex.get("done") or 0)
            failed = int(ex.get("failed") or 0)
            return done, failed, "", (C["err"] if failed else C["ok"])
        # 老日志没有 exec 段：回落到校验阶段的 summary。口径仍然统一 ——
        # 成功 = ok，失败 = error + conflict，"名称未变 / 跳过"不是失败也不是成功，
        # 拼在末尾当附注（它们本来就一件文件都没动）。
        summary = row.get("summary") or {}
        ok_n = int(summary.get("ok", 0) or 0)
        bad_n = int(summary.get("error", 0) or 0) + int(summary.get("conflict", 0) or 0)
        tone = C["err"] if bad_n else (C["ok"] if ok_n else C["t2"])
        # 细节（名称未变 / 跳过 / 冲突）走 tooltip，不再挤进结果列 ——
        # 这一列只说「成功」还是「失败 N」，附注混进来会让每行长短不一。
        if not ok_n and not bad_n:
            return None, None, None, tone
        return ok_n, bad_n, "", tone

    # ---------------- 撤销 ----------------
    def _undo(self, row):
        is_extract = row.get("record_type") == "extract"
        pairs = row.get("pairs") or []
        if not pairs:
            # 静默 return 会让用户以为按钮坏了：0 条目日志（空计划 / 重复
            # 执行旧计划产生）没有可还原项，明确告知而不是什么都不做。
            self.notice.set_text(
                "这份记录没有可还原的文件（0 项），无需撤销。", "info")
            self.notice.show()
            return
        if is_extract:
            msg = ("类型：文件提取\n目标目录：%s\n日志：%s\n执行时间：%s\n可还原 %d 项。\n\n"
                   "只撤销实际执行成功的项；目标被后续修改或原位置已有文件时跳过并报告，"
                   "不会强制覆盖。撤销失败会保留日志与备份。"
                   % (row.get("root") or "未记录", row.get("name", ""),
                      row.get("time") or "未记录", len(pairs)))
            title = "撤销文件提取"
        else:
            msg = ("类型：文件重命名\n目标目录：%s\n日志：%s\n执行时间：%s\n可还原 %d 项。\n\n"
                   "撤销会把这些对象改回原名；目标已存在时会跳过而不是覆盖。"
                   % (row.get("root") or "未记录", row.get("name", ""),
                      row.get("time") or "未记录", len(pairs)))
            title = "撤销重命名"
        if QMessageBox.question(self, title, msg,
                                QMessageBox.Yes | QMessageBox.No,
                                QMessageBox.No) != QMessageBox.Yes:
            return
        if self.runner.busy():
            return
        if is_extract:
            task = W.history_extract_undo_task(str(row.get("path") or ""))
        else:
            task = W.undo_task(str(row.get("path") or ""))
        task.signals.done.connect(lambda r, ext=is_extract: self._undo_done(r, ext))
        task.signals.failed.connect(
            lambda m: (self.notice.set_text("撤销失败：%s" % m, "error"), self.notice.show()))
        self.runner.submit(task)

    def _undo_done(self, result, is_extract=False):
        if is_extract:
            r = result if isinstance(result, dict) else {}
            complete = bool(r.get("complete"))
            text = ("文件提取撤销完成：成功 %d · 跳过 %d · 失败 %d · 恢复目录 %d"
                    % (r.get("succeeded", 0), r.get("skipped", 0),
                       r.get("failed", 0), r.get("restored_dirs", 0)))
            if not complete:
                text += "（日志与备份已保留，可再次撤销）"
            tone = "success" if complete else "warn"
        else:
            ok, errors = result if isinstance(result, tuple) and len(result) == 2 else (False, [])
            errors = list(errors or [])
            text = "重命名撤销完成" if ok else "重命名撤销有 %d 处未完成" % len(errors)
            tone = "success" if ok else "error"
        self.notice.set_text(text, tone)
        self.notice.show()
        self.status_message.emit(text)
        # 撤销改了磁盘：两类页面各自的旧清单都失效，通知它们刷新。
        win = self.window()
        ws = getattr(win, "page_ws", None)
        if ws is not None and hasattr(ws, "mark_scan_outdated"):
            ws.mark_scan_outdated("撤销完成，正在按磁盘现状刷新预览…")
        ep = getattr(win, "page_extract", None)
        if ep is not None and hasattr(ep, "bundle"):
            ep.bundle = None
            ep._refresh_ui()
        # done 回调里 runner.busy() 仍可能是 True（线程刚回收、回调未走完），
        # reload() 开头的守卫会把它静默跳过，撤销后列表还停在旧状态。
        # 延后一拍等 finished 信号把线程池状态清干净再刷。
        from PySide6.QtCore import QTimer
        QTimer.singleShot(0, self.reload)

    def open_dir(self):
        path = A.backup_dir()
        try:
            os.makedirs(path, exist_ok=True)
            os.startfile(path)  # noqa: S606
        except Exception as exc:
            self.notice.set_text("打不开资源管理器：%s" % exc, "warn")
            self.notice.show()

    def shutdown(self):
        self.runner.wait(2000)
        self.detail_runner.wait(2000)
