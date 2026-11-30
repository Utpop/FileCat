
# -*- coding: utf-8 -*-
"""verify/log_location_smoke.py —— 两类撤销日志必须落在同一个用户数据目录。

曾经的问题：单文件 exe 下重命名日志写进解包目录（%TEMP%/_MEIxxxx/Name_backup），
文件提取日志却写进 exe 同目录（桌面上的 Extract/Rollback_Log）—— 用户看到两个
日志位置，还以为是两套不同的东西。本脚本锁死「同源」这件事：

  1. 重命名日志在 %APPDATA%/FileCat/Name_backup
  2. 提取日志在   %APPDATA%/FileCat/Extract/Rollback_Log
  3. 两者的共同上级是同一个 %APPDATA%/FileCat
  4. 程序目录（exe 所在目录）里不写任何东西
  5. 旧位置的日志会被复制过来，且旧位置原样保留
"""
import os
import sys
import tempfile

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
    base = tempfile.mkdtemp(prefix="filecat_locs_")
    fake_exe = os.path.join(base, "program")          # 模拟 exe 所在目录
    os.makedirs(fake_exe)
    appdata = os.path.join(base, "appdata")
    legacy_rename = os.path.join(appdata, "NameCat", "Name_backup")
    legacy_extract = os.path.join(fake_exe, "Extract", "Rollback_Log")
    os.makedirs(legacy_rename)
    os.makedirs(os.path.join(legacy_extract, "backups"))
    for path in (os.path.join(legacy_rename, "rename_20260101_000000_aaaaaa.json"),
                 os.path.join(legacy_extract, "back_20260101_000000_aaaaaa_0000.json"),
                 os.path.join(legacy_extract, "backups", "op_0001_a.bak")):
        with open(path, "w", encoding="utf-8") as f:
            f.write("{}" if path.endswith(".json") else "b")

    os.environ.pop("NAMECAT_LOG_DIR", None)
    os.environ["APPDATA"] = appdata

    import engine
    from adapters import extract_adapter as EA
    from namecat_py import extract as X

    engine._BACKUP_DIR = ""
    engine._MIGRATED = False
    EA._ROOT_CACHE = ""
    EA._ADOPTED = False
    X.program_root_hint = lambda: fake_exe

    rename_dir = engine.backup_dir()
    extract_dir = EA.rollback_dir()
    data_root = os.path.join(appdata, "FileCat")

    check(os.path.normcase(rename_dir) == os.path.normcase(
        os.path.join(data_root, "Name_backup")), "重命名日志在 %APPDATA%/FileCat/Name_backup")
    check(os.path.normcase(extract_dir) == os.path.normcase(
        os.path.join(data_root, "Extract", "Rollback_Log")),
        "提取日志在 %APPDATA%/FileCat/Extract/Rollback_Log")
    check(os.path.dirname(rename_dir) == data_root == os.path.dirname(
        os.path.dirname(extract_dir)), "两类日志的共同上级是同一个用户数据目录")
    check(os.path.normcase(EA.program_root()) == os.path.normcase(data_root),
          "提取引擎的 program_root 指向用户数据目录，而不是 exe 目录")
    check(not os.path.normcase(rename_dir).startswith(os.path.normcase(fake_exe)),
          "重命名日志不写进程序目录")
    check(not os.path.normcase(extract_dir).startswith(os.path.normcase(fake_exe)),
          "提取日志不写进程序目录")
    check(os.listdir(fake_exe) == ["Extract"], "程序目录里没有新写出来的东西")

    check(os.path.isfile(os.path.join(rename_dir,
                                     "rename_20260101_000000_aaaaaa.json")),
          "旧位置的重命名日志已复制过来")
    check(os.path.isfile(os.path.join(extract_dir,
                                     "back_20260101_000000_aaaaaa_0000.json")),
          "旧位置的提取日志已复制过来")
    check(os.path.isfile(os.path.join(extract_dir, "backups", "op_0001_a.bak")),
          "覆盖备份目录也一起迁过来")
    check(os.path.isfile(os.path.join(legacy_rename,
                                     "rename_20260101_000000_aaaaaa.json")),
          "旧位置原样保留（可回退）")

    # NAMECAT_LOG_DIR 仍然优先于一切（验证脚本靠它隔离）
    sandbox = os.path.join(base, "sandbox_logs")
    os.environ["NAMECAT_LOG_DIR"] = sandbox
    engine._BACKUP_DIR = ""
    EA._ROOT_CACHE = ""
    check(os.path.normcase(engine.backup_dir()) == os.path.normcase(sandbox),
          "NAMECAT_LOG_DIR 优先（重命名）")
    check(os.path.normcase(EA.program_root()) == os.path.normcase(sandbox),
          "NAMECAT_LOG_DIR 优先（提取）")
    check(os.path.normcase(EA.rollback_dir()).startswith(os.path.normcase(sandbox)),
          "提取日志跟着环境变量走")


main()
print()
print("全部通过" if not FAILS else ("失败 %d 项" % len(FAILS)))
sys.exit(1 if FAILS else 0)
