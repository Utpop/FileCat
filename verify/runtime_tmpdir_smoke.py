# -*- coding: utf-8 -*-
r"""verify/runtime_tmpdir_smoke.py —— 单文件 exe 的自解包目录必须固定。

背景：PyInstaller 默认把自身解包到 %TEMP%，而 %TEMP% 的值**随进程权限变**。
普通用户是 C:\Users\<user>\AppData\Local\Temp；管理员身份下会变成
C:\WINDOWS\TEMP —— 那个目录允许普通用户建目录、却不允许删除，引导器管理
不了自己的解包目录，直接弹 "Could not create temporary directory!"。

那个弹窗来自引导器的 C 代码，发生在 Python 解释器启动之前：没有 traceback、
没有日志，用户只会以为是"需要管理员权限"。

所以 build_exe.py 必须给 runtime_tmpdir 一个与权限无关的固定值。本脚本守三条：
  1. 常量非空、指向 %LOCALAPPDATA% 下（用户可读写），且不是 %TEMP%；
  2. 生成的 .spec 里 runtime_tmpdir 用的是它，不是 None；
  3. 用 %VAR% 写法而不是绝对路径 —— 引导器会展开，换机器/换账号也能用。
"""
import os
import re
import sys

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
for p in (os.path.join(ROOT, "_vendor"), ROOT):
    if p not in sys.path:
        sys.path.insert(0, p)

FAILS = []


def check(cond, msg):
    print(("  ok   " if cond else "  FAIL ") + msg)
    if not cond:
        FAILS.append(msg)


def main():
    import build_exe as B

    print("== 1. RUNTIME_TMPDIR 常量 ==")
    tmpdir = getattr(B, "RUNTIME_TMPDIR", None)
    check(bool(tmpdir), "定义了 RUNTIME_TMPDIR：%r" % (tmpdir,))
    if not tmpdir:
        return
    up = tmpdir.upper()
    check("LOCALAPPDATA" in up, "指向 %%LOCALAPPDATA%% 下（当前用户可读写）：%s" % tmpdir)
    check("%TEMP%" not in up and "%TMP%" not in up,
          "不依赖 %%TEMP%%（它会随权限变到 C:\\WINDOWS\\TEMP）：%s" % tmpdir)
    # 也不能落在 ...\Temp\ 下面：火绒的 sysdiag.sys 对「向 Temp 写 PE」有独立
    # HIPS 规则，触发时引导器报 "Could not create temporary directory!"，且该规则
    # 不进 Defender 事件日志、没有可见开关，排查成本极高。
    check("\\TEMP\\" not in up and up.rstrip("\\").endswith("RUNTIME"),
          "不落在 Temp 目录下（火绒会对向 Temp 写 exe 拦截）：%s" % tmpdir)
    check("FileCat" in tmpdir, "带独立子目录，不和别的程序混用：%s" % tmpdir)
    check(":" not in tmpdir,
          "用环境变量而不是绝对路径（引导器会展开，换机器/账号也能用）：%s" % tmpdir)

    print("== 2. spec 里确实是这个值 ==")
    src = open(os.path.join(ROOT, "build_exe.py"), encoding="utf-8").read()
    check("runtime_tmpdir=@TMPDIR@" in src.replace("\r\n", "\n"),
          "spec 模板用 @TMPDIR@ 占位（而不是写死 None）")
    check('("@TMPDIR@", RUNTIME_TMPDIR)' in src.replace("\r\n", "\n"),
          "占位符被替换成 RUNTIME_TMPDIR")
    check("runtime_tmpdir=None" not in src.replace("\r\n", "\n"),
          "模板里没有残留 runtime_tmpdir=None")

    spec = os.path.join(ROOT, "FileCat.spec")
    if os.path.isfile(spec):
        text = open(spec, encoding="utf-8").read()
        m = re.search(r"runtime_tmpdir=(.+?),?\s*$", text, re.M)
        check(m is not None, "已生成的 .spec 带 runtime_tmpdir")
        if m:
            value = m.group(1).strip().rstrip(",")
            check(value != "None", ".spec 里不是 None：%s" % value)
            check("LOCALAPPDATA" in value.upper(),
                  ".spec 里指向 %%LOCALAPPDATA%%：%s" % value)
    else:
        print("  ..   还没有 FileCat.spec（没打过包），跳过此项")


main()
print()
print("全部通过" if not FAILS else ("失败 %d 项" % len(FAILS)))
sys.exit(1 if FAILS else 0)
