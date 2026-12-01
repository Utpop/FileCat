# -*- coding: utf-8 -*-
"""
NameCat.engine —— 合并版重命名引擎（纯逻辑层，无界面依赖）。

设计目标：一个规则引擎同时覆盖三类对象
    · 文件（可带扩展名，扩展名可排除在规则链之外）
    · 文件夹
    · 两者的混合批次，且能正确处理父子同时改名

源自：
    · ReNamer Pro 的规则清单语义（序列化 / 冲突检测 / 循环处理 / 撤销）
    · BatchRenamer 的扫描-计算-校验-执行-撤销流水线

本包刻意不 import tkinter，也不 import 任何第三方库，可自由用于单元验证。
"""

from __future__ import annotations

import os
import shutil
import sys

APP_NAME = "FileCat"
APP_VER = "3.0.10"
LOG_DIR_NAME = "_rename_logs"
# 撤销日志统一存放的文件夹名（放在**程序目录**下，与被改名的目标目录无关）
BACKUP_DIR_NAME = "Name_backup"
# 撤销日志目录的环境变量覆盖（验证脚本用它把日志写进沙箱，不污染程序目录）
LOG_DIR_ENV = "NAMECAT_LOG_DIR"
MAX_LOGS = 20
# 目标目录很多时的总量兜底（每个目录各留 MAX_LOGS 份之外再压一道）
MAX_LOGS_TOTAL = 200
TEMP_PREFIX = "__nk_tmp_"

# 用户数据目录：`%APPDATA%\<DATA_DIR_NAME>`。
# 旧版本先后叫 NameKit / NameCat，改名后仍要把用户已经存在的配置读出来 ——
# 首次访问时把旧目录里"目标不存在"的文件复制过来（只复制，不删除旧数据）。
DATA_DIR_NAME = "FileCat"
LEGACY_DATA_DIRS = ("NameCat", "NameKit")


def appdata_base() -> str:
    """`%APPDATA%`；没有该变量时退回到用户主目录。"""
    return os.environ.get("APPDATA") or os.path.expanduser("~")


def appdata_dir(*parts: str) -> str:
    """本程序的数据目录（或其子路径），并顺手完成一次旧目录迁移。"""
    migrate_legacy_appdata()
    return os.path.join(appdata_base(), DATA_DIR_NAME, *parts)


def program_dir() -> str:
    """程序所在目录（engine 包的上一级，即 main.py 所在的那一层）。

    打包成 exe 后这个目录可能没有写权限 —— 调用方要能容错。
    """
    return os.path.dirname(os.path.dirname(os.path.abspath(__file__)))


_BACKUP_DIR = ""
# 旧目录迁移是否已经跑过（每个进程一次；见 migrate_legacy_appdata）
_MIGRATED = False


def backup_dir() -> str:
    """撤销日志的统一存放目录：`%APPDATA%/FileCat/Name_backup`。

    3.0.2 之前日志写在程序目录。单文件 exe 的「程序目录」有两种含义（解压出来
    的 _MEIPASS，与用户双击的 exe 所在目录），而重命名日志走 program_dir()、
    提取日志走 exe 目录 —— 同一批日志被拆到两处：用户在 %TEMP%/_MEIxxxx/
    Name_backup 里找到重命名日志，提取日志却躺在桌面。

    现在两边同源，都落在用户数据目录：

        %APPDATA%/FileCat/Name_backup            重命名撤销日志
        %APPDATA%/FileCat/Extract/Rollback_Log   文件提取撤销日志

    · 环境变量 `NAMECAT_LOG_DIR` 仍然优先（验证脚本靠它把两类日志写进沙箱）；
    · 旧位置（程序目录、旧 APPDATA 目录）已有的日志在首次访问时复制过来，
      只复制不删除，出问题还能回退到旧版本。
    · 结果缓存起来：目录探测与迁移都是 I/O，不该每次都做。
    """
    global _BACKUP_DIR
    override = os.environ.get(LOG_DIR_ENV)
    if override:
        return os.path.abspath(os.path.expanduser(override))
    if _BACKUP_DIR:
        return _BACKUP_DIR
    _BACKUP_DIR = appdata_dir(BACKUP_DIR_NAME)
    _adopt_legacy_logs(_BACKUP_DIR, (
        os.path.join(program_dir(), BACKUP_DIR_NAME),
        os.path.join(appdata_base(), "NameCat", BACKUP_DIR_NAME),
        os.path.join(appdata_base(), "NameKit", BACKUP_DIR_NAME),
    ))
    return _BACKUP_DIR


def _adopt_legacy_logs(target: str, sources) -> None:
    """把旧位置的撤销日志复制到新目录（幂等、失败不抛）。

    只认本程序写的 `rename_*.json`：撤销数据丢了就再也还原不了用户改过的
    文件名，所以宁可多复制一次，也不去碰别的文件。源目录保持原样。
    """
    try:
        os.makedirs(target, exist_ok=True)
    except OSError:
        return
    target_abs = os.path.normcase(os.path.abspath(target))
    for src in sources:
        src = os.path.abspath(src)
        if not os.path.isdir(src) or os.path.normcase(src) == target_abs:
            continue
        try:
            names = os.listdir(src)
        except OSError:
            continue
        for name in names:
            if not (name.startswith("rename_") and name.endswith(".json")):
                continue
            dest = os.path.join(target, name)
            if os.path.exists(dest):
                continue
            try:
                shutil.copy2(os.path.join(src, name), dest)
            except OSError:
                pass


def _writable(path: str) -> bool:
    """目录能不能建、能不能写。建不出来就换别处。"""
    try:
        os.makedirs(path, exist_ok=True)
    except OSError:
        return False
    probe = os.path.join(path, ".write_probe")
    try:
        with open(probe, "w") as fh:
            fh.write("1")
        os.remove(probe)
        return True
    except OSError:
        return False


def migrate_legacy_appdata() -> None:
    """把旧目录里的用户文件补齐到新目录（幂等，失败不抛异常）。

    只做三件安全的事：建新目录、复制缺失文件、跳过已存在文件。
    旧目录保持原样 —— 用户可能还要回退到旧版本。

    每个进程只真正走一遍：`appdata_dir()` 是热点（取配置路径、预设目录、
    密钥路径、要求文件路径都经过它），每次都 os.walk 旧目录纯属浪费。
    """
    global _MIGRATED
    if _MIGRATED:
        return
    _MIGRATED = True
    base = appdata_base()
    target = os.path.join(base, DATA_DIR_NAME)
    if not os.path.isdir(target):
        for legacy_name in LEGACY_DATA_DIRS:
            legacy = os.path.join(base, legacy_name)
            if not os.path.isdir(legacy):
                continue
            try:
                shutil.copytree(legacy, target)
            except FileExistsError:
                pass
            except OSError:
                pass
            break
    # 新目录已存在时，仍补齐旧目录里新增/缺失的文件（例如新加了指令文件）
    for legacy_name in LEGACY_DATA_DIRS:
        legacy = os.path.join(base, legacy_name)
        if not os.path.isdir(legacy):
            continue
        for root, _dirs, files in os.walk(legacy):
            rel = os.path.relpath(root, legacy)
            dest_dir = target if rel == "." else os.path.join(target, rel)
            for name in files:
                dest = os.path.join(dest_dir, name)
                if os.path.exists(dest):
                    continue
                try:
                    os.makedirs(dest_dir, exist_ok=True)
                    shutil.copy2(os.path.join(root, name), dest)
                except OSError:
                    pass

# 状态码：沿用 BatchRenamer 的 5 种，文案直接复用，界面与日志不必再翻译
ST_OK = "ok"
ST_SAME = "same"
ST_CONFLICT = "conflict"
ST_ERROR = "error"
ST_SKIP = "skip"

STATUS_TEXT = {
    ST_OK: "待重命名",
    ST_SAME: "名称未变",
    ST_CONFLICT: "冲突",
    ST_ERROR: "无效",
    ST_SKIP: "已跳过",
}

LOG_SCHEMA = 5          # 5 = 增加 exec 段（执行阶段的真实成败，4 及更早只有 summary）
UNDO_SCHEMA = 3          # 撤销日志格式版本：3 = BatchRenamer 原格式（可读旧日志）

PY_VER = sys.version_info[:2]

__all__ = ["APP_NAME", "APP_VER", "LOG_DIR_NAME", "BACKUP_DIR_NAME", "LOG_DIR_ENV",
           "MAX_LOGS", "MAX_LOGS_TOTAL", "TEMP_PREFIX",
           "DATA_DIR_NAME", "LEGACY_DATA_DIRS", "appdata_base", "appdata_dir",
           "migrate_legacy_appdata", "program_dir", "backup_dir",
           "ST_OK", "ST_SAME", "ST_CONFLICT", "ST_ERROR", "ST_SKIP",
           "STATUS_TEXT", "LOG_SCHEMA", "UNDO_SCHEMA", "PY_VER"]
