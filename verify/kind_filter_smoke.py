# -*- coding: utf-8 -*-
"""verify/kind_filter_smoke.py —— 「提取类型」（全部 / 视频 / 图片）的有效性验证。

不复用单元测试的纯函数路径，而是**在真目录上真扫描、真提取、真撤销**，
因为类型筛选一旦与排除规则串了顺序，只有落盘结果才看得出来。

样本树（共 21 个文件，其中 4 个本来就在根目录）：
  视频 8：v/a.mp4  v/b.MKV  c.avi  v/w/d.mov  v/e.webm  v/f.ts  v/g.tar.mp4  .h.mp4
  图片 7：i/a.jpg  i/b.JPEG  i/c.png  i/d.heic  i/e.webp  i/f.tiff  .g.png
  其他 6：o/a.txt  o/b.pdf  o/c.mp3  o/d.zip  o/e.mp4.txt  noext
"""
import os
import shutil
import sys
import tempfile

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
for p in (os.path.join(ROOT, "_vendor"), ROOT):
    if p not in sys.path:
        sys.path.insert(0, p)

import engine                                   # noqa: E402
from adapters import extract_adapter as EA      # noqa: E402
from namecat_py import extract as X             # noqa: E402

FAILS = []


def ck(cond, msg):
    print(("  ok   " if cond else "  FAIL ") + msg)
    if not cond:
        FAILS.append(msg)


SAMPLE = ["v/a.mp4", "v/b.MKV", "c.avi", "v/w/d.mov", "v/e.webm", "v/f.ts",
          "v/g.tar.mp4", ".h.mp4",
          "i/a.jpg", "i/b.JPEG", "i/c.png", "i/d.heic", "i/e.webp", "i/f.tiff", ".g.png",
          "o/a.txt", "o/b.pdf", "o/c.mp3", "o/d.zip", "o/e.mp4.txt", "noext"]
# 清单里给的是文件名（不带目录），期望集合也只能写 basename
VIDEO = {"a.mp4", "b.MKV", "c.avi", "d.mov", "e.webm", "f.ts", "g.tar.mp4", ".h.mp4"}
IMAGE = {"a.jpg", "b.JPEG", "c.png", "d.heic", "e.webp", "f.tiff", ".g.png"}


def make_tree(base):
    root = os.path.join(base, "data")
    os.makedirs(root)
    for rel in SAMPLE:
        p = os.path.join(root, rel.replace("/", os.sep))
        os.makedirs(os.path.dirname(p), exist_ok=True)
        with open(p, "wb") as f:
            f.write(b"x" * 16)
    return root


def opts(root, program, kind="all", exts="", dirs=""):
    return {"root": root, "program_root": program, "mode": "flatten",
            "conflict": "rename", "kind": kind, "max_depth": 0,
            "exclude_dirs": X.parse_list(dirs, False),
            "exclude_exts": X.parse_list(exts, True),
            "clean_empty_dirs": False, "overwrite_confirmed": False}


def names(plan):
    return sorted(it["name"] for it in plan["items"])


def main():
    base = tempfile.mkdtemp(prefix="filecat_kind_probe_")
    program = os.path.join(base, "program")
    os.makedirs(program)
    root = make_tree(base)
    print("样本：%d 个文件（视频 8 / 图片 7 / 其他 6）" % len(SAMPLE))

    print("== 1. 三档基本语义 ==")
    pa = X.build_plan(opts(root, program, "all"))
    ck(pa["scanned_count"] == 21, "全部：清单 21 项（实际 %d）" % pa["scanned_count"])
    ck(pa["kind_excluded_count"] == 0, "全部：没有文件被类型挡掉")

    pv = X.build_plan(opts(root, program, "video"))
    ck(set(names(pv)) == VIDEO, "视频：清单与预期集合完全一致")
    ck(pv["kind_excluded_count"] == 13, "视频：类型跳过 13（实际 %d）" % pv["kind_excluded_count"])
    ck(pv["excluded_count"] == 0, "视频：排除计数 0——类型不混进排除")

    pi = X.build_plan(opts(root, program, "image"))
    ck(set(names(pi)) == IMAGE, "图片：清单与预期集合完全一致")
    ck(pi["kind_excluded_count"] == 14, "图片：类型跳过 14（实际 %d）" % pi["kind_excluded_count"])

    print("== 2. 判据与「排除扩展名」同源 ==")
    ck("b.MKV" in names(pv), "大写 .MKV 认得")
    ck("g.tar.mp4" in names(pv), "双扩展名 g.tar.mp4 认得")
    ck(".h.mp4" in names(pv), "隐藏式 .h.mp4 认得（Path::extension 认不出，此处必须认）")
    ck("e.mp4.txt" not in names(pv), "e.mp4.txt 不算视频（后缀必须结尾）")
    ck("noext" not in names(pv), "无扩展名不算视频")

    print("== 3. 与排除规则叠加：排除永远优先 ==")
    pc = X.build_plan(opts(root, program, "video", exts=".mp4, .mkv"))
    ck(set(names(pc)) == {"c.avi", "d.mov", "e.webm", "f.ts"},
       "视频+排除 mp4/mkv：剩 c.avi/d.mov/e.webm/f.ts（实际 %s）" % names(pc))
    ck(pc["excluded_count"] == 4, "排除命中 4（3×mp4 + 1×mkv，实际 %d）" % pc["excluded_count"])
    ck(pc["kind_excluded_count"] == 13, "类型仍记 13，不重复计入排除（实际 %d）"
       % pc["kind_excluded_count"])
    ck("a.mp4" not in names(pc), "被排除的 .mp4 绝不被类型筛回来")

    pd = X.build_plan(opts(root, program, "video", dirs="v"))
    ck(names(pd) == [".h.mp4", "c.avi"],
       "视频+排除目录 v：只剩根目录 .h.mp4 / c.avi（实际 %s）" % names(pd))

    # .ts / .mts 同时是 TypeScript 后缀：类型表里按视频算（MPEG-TS / AVCHD 是真实
    # 视频格式），但排除表必须能压住它，否则代码目录里满是「视频」。
    pt = X.build_plan(opts(root, program, "video", exts=".ts"))
    ck("f.ts" not in names(pt), "歧义后缀 .ts：写进排除表就不会被当成视频")
    ck("a.mp4" in names(pt), "排除 .ts 不影响其他视频")

    print("== 4. 真提取：只搬选中的类型 ==")
    work = os.path.join(base, "work")
    os.makedirs(work)
    wroot = make_tree(work)
    wprog = os.path.join(work, "program")
    os.makedirs(wprog)
    o = opts(wroot, wprog, "video")
    res = X.execute(o, X.build_plan(o), False, "kind_probe_exec")
    ck(res["failed"] == 0, "真提取：零失败（%s）" % res["errors"][:1])
    ck(res["succeeded"] == 6, "真提取：搬走 6 项（实际 %d）" % res["succeeded"])
    ck(res["skipped"] == 2, "真提取：跳过 2 项（已在根目录），实际 %d" % res["skipped"])
    root_files = sorted(n for n in os.listdir(wroot)
                        if os.path.isfile(os.path.join(wroot, n)))
    moved = set(root_files) - {"c.avi", ".h.mp4", ".g.png", "noext"}
    ck(moved == {"a.mp4", "b.MKV", "d.mov", "e.webm", "f.ts", "g.tar.mp4"},
       "真提取：落盘新增的恰是 6 个视频（实际 %s）" % sorted(moved))
    for rel, label in (("i/a.jpg", "图片"), ("i/b.JPEG", "图片"),
                       ("o/a.txt", "文本"), ("o/e.mp4.txt", ".mp4.txt"),
                       ("noext", "无扩展名"), (".g.png", "隐藏式图片")):
        ck(os.path.isfile(os.path.join(wroot, rel)), "真提取：%s（%s）原地未动" % (rel, label))
    ck(not os.path.exists(os.path.join(wroot, "v", "a.mp4")), "真提取：v/a.mp4 已离开原位")

    print("== 5. 撤销可完整还原 ==")
    und = X.undo_latest(wprog)
    ck(und["succeeded"] == 6, "撤销：6 项全部还原（失败 %d）" % und["failed"])
    ck(os.path.isfile(os.path.join(wroot, "v", "a.mp4")), "撤销：v/a.mp4 回到 v/")
    ck(os.path.isfile(os.path.join(wroot, "v", "w", "d.mov")), "撤销：v/w/d.mov 回到原层级")

    print("== 6. 适配层与引擎契约 ==")
    st = EA.ExtractFormState(root=root, kind="video")
    ck(st.to_options(program)["kind"] == "video", "适配层：kind 透传进 options")
    ck(EA.KIND_TEXT["video"] == "视频", "适配层：KIND_TEXT 文案")
    ck(EA.kind_clash("video", ".mp4, .txt") == [".mp4"], "撞车只报当前类型相关扩展名")
    ck(EA.kind_clash("image", ".mp4") == [], "图片档不报 .mp4")
    ck(EA.kind_clash("all", ".mp4") == [], "全部档永远不报撞车")
    ck(X.KINDS == ["all", "video", "image"], "引擎：KINDS 三档")
    ck(".mkv" in X.kind_exts("video") and ".heic" in X.kind_exts("image"),
       "引擎：kind_exts 是扩展名表唯一出处")
    ck(X.kind_exts("all") == [], "引擎：全部档没有扩展名表")
    # 两张表不能有交集，否则同一文件两种类型都算
    ck(not (set(X.kind_exts("video")) & set(X.kind_exts("image"))),
       "引擎：视频表与图片表无交集")

    shutil.rmtree(base, ignore_errors=True)
    print()
    if FAILS:
        print("失败 %d 项：" % len(FAILS))
        for f in FAILS:
            print("  -", f)
        return 1
    print("全部通过（全部/视频/图片 × 排除扩展名/排除目录 × 真提取 × 撤销）")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
