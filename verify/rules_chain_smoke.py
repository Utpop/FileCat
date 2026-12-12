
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
    # 切点两侧的空白必须削掉，否则 Windows 判非法名字（结尾不能是空格）
    check(R.transform(R.make_rule("cut", "remove", "[", "after"),
                      "NO.032 White Rabbit [91P-327MB]") == "NO.032 White Rabbit",
          "按 [ 取左段：尾随空格被削掉")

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
    # ---- 4b. 正常文件绝不能被误改：这比「多认几种格式」更要紧 ----
    # 这些扩展名本来就是 zip 容器，白名单漏一个就会被改成 .zip
    print("== 4b. zip 容器白名单：正常文件一个都不许改 ==")
    ZIP = b"PK\x03\x04" + b"\x00" * 120
    legit = ["kra", "ora", "sb3", "love", "crx", "nupkg", "aab", "dotx", "potx",
             "xltx", "pages", "numbers", "key", "usdz", "watch", "docx", "xlsx",
             "pptx", "jar", "apk", "epub", "cbz", "3mf", "whl", "vsix", "xpi",
             "ipa", "kmz", "sketch", "fig"]
    wrong = []
    for ext in legit:
        name = "正常." + ext
        got = R.transform(fix, name, ctx=ctx_for(mk(name, ZIP), name))
        if got != name:
            wrong.append("%s→%s" % (ext, got))
    check(not wrong, "30 个正常容器扩展名都不被改成 .zip：%s" % (wrong or "无"))

    # ---- 4c. OLE2 复合文档按目录项流名分 doc/xls/ppt/msg/msi ----
    print("== 4c. OLE2 复合文档按流名区分 ==")
    import struct

    def ole2(stream):
        S = 512
        buf = bytearray(S * 3)
        buf[0:8] = bytes([0xd0, 0xcf, 0x11, 0xe0, 0xa1, 0xb1, 0x1a, 0xe1])
        buf[0x1e:0x20] = struct.pack("<H", 9)
        buf[0x20:0x22] = struct.pack("<H", 6)
        buf[0x30:0x34] = struct.pack("<I", 1)
        buf[0x4c:0x50] = struct.pack("<I", 0)
        buf[S:S + 4] = struct.pack("<I", 0xFFFFFFFD)
        buf[S + 4:S + 8] = struct.pack("<I", 0xFFFFFFFE)
        d = S * 2
        u = stream.encode("utf-16-le")
        buf[d:d + len(u)] = u
        buf[d + 64:d + 66] = struct.pack("<H", len(u) + 2)
        buf[d + 66] = 2
        return bytes(buf)

    for stream, want in (("WordDocument", ".doc"), ("Book", ".xls"),
                         ("PowerPoint Document", ".ppt"),
                         ("__properties_version1.0", ".msg"),
                         ("_StringPool", ".msi")):
        name = "复合文档" + want
        got = R.transform(fix, name, ctx=ctx_for(mk(name, ole2(stream)), name))
        check(got == name, "OLE2 %s → %s（流名已能区分）" % (stream, want), got)

    # ---- 4d. ISO-BMFF 家族：分得清 heic/avif/m4a，且同族不互斥 ----
    print("== 4d. ISO-BMFF 按 brand 细分，同族不互改 ==")

    def ftyp(brand, compat=b""):
        b = brand.encode("ascii") if isinstance(brand, str) else brand
        if not isinstance(compat, bytes):
            compat = compat.encode("ascii")
        v = bytearray(b"\x00\x00\x00\x20ftyp" + b + b"\x00\x00\x00\x00" + compat)
        v.extend(b"\x00" * (128 - len(v)))
        return bytes(v)

    for brand, compat, cur, want in (("heic", b"heicmif1", ".jpg", ".heic"),
                                     ("avif", b"avifmif1", ".webp", ".avif"),
                                     ("M4A ", b"M4A mp42", ".mp3", ".m4a"),
                                     ("qt  ", b"qt  ", ".mkv", ".mov"),
                                     ("3gp4", b"3gp4", ".mkv", ".3gp")):
        name = "音视频" + cur
        got = R.transform(fix, name, ctx=ctx_for(mk(name, ftyp(brand, compat)), name))
        check(got == "音视频" + want, "brand %s → %s" % (brand.strip(), want), got)
    # 同族互相之间不该改（.mov 存成 mp4 容器是合法的）
    for ext in (".mov", ".m4v", ".f4v", ".3gp", ".m4b"):
        name = "家族" + ext
        got = R.transform(fix, name, ctx=ctx_for(mk(name, ftyp(b"M4A ", b"M4A mp42")), name))
        check(got == name, "ISO-BMFF 同族 %s 不被改成别的后缀" % ext, got)

    # ---- 4e. MPEG-TS 要多个同步字节，别把 G 开头的文本判成视频 ----
    print("== 4e. MPEG-TS 多点同步 ==")
    ts = bytearray(600)
    for off in (0, 188, 376):
        ts[off] = 0x47
    name = "节目.mp4"
    got = R.transform(fix, name, ctx=ctx_for(mk(name, bytes(ts)), name))
    check(got == "节目.ts", "MPEG-TS → .ts", got)
    name = "G开头.txt"
    got = R.transform(fix, name, ctx=ctx_for(mk(name, b"Great news, plain text."), name))
    check(got == name, "G 开头的文本不被判成 MPEG-TS", got)

    # ---- 4f. zip 中央目录细分：光有 PK 魔数只能知道"是个 zip" ----
    print("== 4f. zip 容器按中央目录细分 ==")
    import zipfile

    def mkzip(name, entries, stored_mime=None):
        p = os.path.join(box, name)
        with zipfile.ZipFile(p, "w") as z:
            if stored_mime:
                zi = zipfile.ZipInfo("mimetype")
                zi.compress_type = zipfile.ZIP_STORED
                z.writestr(zi, stored_mime)
            for en, body in entries:
                z.writestr(en, body)
        return p

    sub = [
        ("书.jpg", [("META-INF/container.xml", "<x/>")], "application/epub+zip", ".epub"),
        ("画.jpg", [("preview.png", "x")], "application/x-krita", ".kra"),
        ("文.jpg", [], "application/vnd.oasis.opendocument.text", ".odt"),
        ("表.jpg", [], "application/vnd.oasis.opendocument.spreadsheet", ".ods"),
        ("文档.jpg", [("[Content_Types].xml",
                      '<Override PartName="/word/document.xml"/>')], None, ".docx"),
        ("表格.jpg", [("[Content_Types].xml",
                      '<Override PartName="/xl/workbook.xml"/>')], None, ".xlsx"),
        ("幻灯.jpg", [("[Content_Types].xml",
                      '<Override PartName="/ppt/presentation.xml"/>')], None, ".pptx"),
        ("应用.jpg", [("AndroidManifest.xml", "bin")], None, ".apk"),
        ("库.jpg", [("META-INF/MANIFEST.MF", "Manifest-Version: 1.0")], None, ".jar"),
        ("模型.jpg", [("3D/3dmodel.model", "xml")], None, ".3mf"),
        ("认不出.jpg", [("a.txt", "hello")], None, ".zip"),
    ]
    for name, entries, mime, want in sub:
        p = mkzip(name, entries, mime)
        got = R.transform(fix, name, ctx=ctx_for(p, name))
        check(got == os.path.splitext(name)[0] + want,
              "zip 细分 %s → %s" % (name, want), got)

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
