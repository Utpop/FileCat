
# -*- coding: utf-8 -*-
"""verify/rules_chain_smoke.py —— 合并规则后「每条规则都还能正常用」的回归闸门。

背景：四条切取规则并成 cut、前后缀并进 insert、新增 ext_fix。合并本身容易，
难的是**合完之后每条规则仍然工作、旧预设仍然产出同名**。本脚本按种类逐条跑：

  1. 每条 RULE_KINDS 都能 make_rule + transform，不抛异常、不返回 None；
  2. cut 的四方向与旧实现逐条对拍（含 occurrence / keep_sep / 空分隔符）；
  3. 旧 kind（keep_after/keep_before/remove_after/remove_before/prefix/suffix）
     经 normalize 后产出与旧实现完全相同的名字；
  4. ext_fix 按魔数纠错：压缩包.jpg → .zip，且不误伤 .docx/.apk/.zip 这些
     同属 zip 容器的正常后缀；
  5. renumber（音视频序列化）保持原样：整名换号、扩展名不动。
"""
import os
import sys
import tempfile

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
for p in (os.path.join(ROOT, "_vendor"), ROOT):
    if p not in sys.path:
        sys.path.insert(0, p)

from namecat_py import rules as R          # noqa: E402
from namecat_py.context import NameContext  # noqa: E402

FAILS = []


def check(cond, msg, extra=""):
    print(("  ok   " if cond else "  FAIL ") + msg + ("" if cond else "  ← " + str(extra)))
    if not cond:
        FAILS.append(msg)


def ctx_for(path, name=None, is_dir=False):
    return NameContext(path=path, name=name or os.path.basename(path), is_dir=is_dir)


def main():
    box = tempfile.mkdtemp(prefix="filecat_rules_")

    def mk(name, data):
        path = os.path.join(box, name)
        with open(path, "wb") as f:
            f.write(data)
        return path

    print("== 1. 每条规则都能跑 ==")
    sample = mk("样例 文件.jpg", b"\xff\xd8\xff\xe0" + b"\x00" * 200)
    text = "样例 文件.jpg"
    ctx = ctx_for(sample, text)
    # template 的默认参数是空模板，空模板产出空名是既有语义（界面会拦住空模板），
    # 所以给它一个真实模板再跑，其余用默认参数。
    overrides = {"template": ("{n}-{name}", "", "")}
    for kind in R.RULE_KIND_IDS:
        a, b, c = overrides.get(kind, ("", "", ""))
        rule = R.make_rule(kind, a, b, c)
        try:
            out = R.transform(rule, text, ctx=ctx)
            ok = isinstance(out, str) and out != ""
            check(ok, "%-14s 产出 %r" % (kind, out), out)
        except Exception as exc:  # noqa: BLE001 - 这里就是要抓住任何异常
            check(False, "%-14s 抛异常" % kind, repr(exc))
    print("  规则总数：%d（%s）" % (len(R.RULE_KIND_IDS), " / ".join(R.RULE_KIND_IDS)))

    print("== 2. cut 四方向与旧实现逐条对拍 ==")
    for act, side, want in (("keep", "after", "b-c"), ("keep", "before", "a"),
                            ("remove", "after", "a"), ("remove", "before", "b-c")):
        got = R.transform(R.make_rule("cut", act, "-", side), "a-b-c")
        check(got == want, "cut %s+%s → %r" % (act, side, want), got)
    check(R.transform(R.make_rule("cut", "keep", "!", "after"), "abc") == "abc",
          "找不到分隔符原样返回")
    check(R.transform(R.make_rule("cut", "keep", "-", "after", occurrence=-1), "a-b-c") == "c",
          "occurrence=-1 取最后一次")
    keep_sep = R.make_rule("cut", "remove", "-", "after")
    keep_sep.keep_sep = True
    check(R.transform(keep_sep, "a-b-c") == "a-", "keep_sep 保留分隔符")
    check(R.transform(R.make_rule("cut", "keep", "", "after"), "abcdef") == "abc",
          "空分隔符按长度对半截断")

    print("== 3. 旧 kind 迁移后与旧结果一致 ==")
    legacy = [
        ("keep_after", "-", "b-c"),
        ("keep_before", "-", "a"),
        ("remove_after", "-", "a"),
        ("remove_before", "-", "b-c"),
        ("prefix", "P_", "P_a.txt"),
        ("suffix", "_x", "a.txt_x"),
    ]
    for kind, arg, want in legacy:
        text_in = "a.txt" if kind in ("prefix", "suffix") else "a-b-c"
        rule = R.normalize(R.Rule(kind=kind, a=arg))
        got = R.transform(rule, text_in)
        check(got == want, "旧 %s(%s) → %r" % (kind, arg, want), got)
    check(R.normalize(R.Rule(kind="keep_after", a="-")).kind == "cut", "keep_after 归一到 cut")
    check(R.normalize(R.Rule(kind="prefix", a="P")).kind == "insert", "prefix 归一到 insert")

    print("== 4. ext_fix 按内容纠错 ==")
    cases = [
        ("压缩包.jpg", b"PK\x03\x04" + b"\x00" * 80, "压缩包.zip"),
        ("图片.txt", b"\x89PNG\r\n\x1a\n" + b"\x00" * 80, "图片.png"),
        ("说明.md", b"%PDF-1.7\n" + b"\x00" * 80, "说明.pdf"),
        ("报告.docx", b"PK\x03\x04" + b"\x00" * 80, "报告.docx"),
        ("应用.apk", b"PK\x03\x04" + b"\x00" * 80, "应用.apk"),
        ("正常.zip", b"PK\x03\x04" + b"\x00" * 80, "正常.zip"),
        ("照片.jpg", b"\xff\xd8\xff\xe0" + b"\x00" * 80, "照片.jpg"),
        ("无名.bin", b"no-magic-here", "无名.bin"),
    ]
    fix = R.make_rule("ext_fix", "keep", "", "")
    for name, data, want in cases:
        path = mk(name, data)
        got = R.transform(fix, name, ctx=ctx_for(path, name))
        check(got == want, "ext_fix %s → %r" % (name, want), got)
    guess = R.make_rule("ext_fix", "guess", "", "")
    path = mk("认不出.bin", b"no-magic-here")
    check(R.transform(guess, "认不出.bin", ctx=ctx_for(path)) == "认不出.bin",
          "guess 模式对认不出的文件不改（保持保守）")
    chained = R.apply_chain([fix, R.make_rule("trim", "", "", "")], "  压缩包 .jpg",
                            ctx=ctx_for(mk("  压缩包 .jpg", b"PK\x03\x04" + b"\x00" * 80)))
    check(chained == "压缩包 .zip", "整链 ext_fix→trim → '压缩包 .zip'", chained)

    print("== 5. renumber（音视频文件序列化）保持原样 ==")
    re_num = R.make_rule("renumber", "1", "4", "")
    check(R.RULE_KIND_TEXT[re_num.kind] == "音视频文件序列化", "规则名仍是「音视频文件序列化」")
    for name, num, want in (("a.mp4", 7, "0007.mp4"), ("song.mp3", 3, "0003.mp3"),
                            ("无扩展名", 12, "0012")):
        got = R.apply_chain([re_num], name, num=num, width=4, ctx=ctx_for("/x/y/" + name, name))
        check(got == want, "renumber %s #%d → %r" % (name, num, want), got)

    print("== 6. 命令行旧写法 ==")
    for spec, kind, extra in (
        ("remove-after=-", "cut", ("remove", "-", "after")),
        ("keep-before=_", "cut", ("keep", "_", "before")),
        ("prefix=P_", "insert", ("prefix", "", "P_")),
        ("suffix=_x", "insert", ("suffix", "", "_x")),
    ):
        rule = R.parse_cli_rule(spec)
        got = (rule.kind, rule.a, rule.b, rule.c)
        want = (kind,) + extra
        check(got == want, "CLI %-16s → %r" % (spec, want), got)
    option = R.parse_cli_rule("remove-after=-;occ=-1")
    check((option.occurrence, option.b) == (-1, "-"), "CLI 翻译后 occ 选项不丢",
          (option.occurrence, option.b))


main()
print()
print("全部通过" if not FAILS else ("失败 %d 项" % len(FAILS)))
sys.exit(1 if FAILS else 0)
