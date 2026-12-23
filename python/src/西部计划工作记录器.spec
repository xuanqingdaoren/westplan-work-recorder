# -*- mode: python ; coding: utf-8 -*-
import os
import sys

from PyInstaller.utils.hooks import collect_submodules

BASE_DIR = os.path.dirname(os.path.abspath(SPEC))
TKWIN11_DIR = os.path.join(BASE_DIR, 'tkwin11-main')
sys.path.insert(0, TKWIN11_DIR)

hiddenimports = ['docx', 'openpyxl', 'requests']
hiddenimports += collect_submodules('tkwin11')


a = Analysis(
    ['西部计划工作记录器.py'],
    pathex=[TKWIN11_DIR],
    binaries=[],
    datas=[],
    hiddenimports=hiddenimports,
    hookspath=[],
    hooksconfig={},
    runtime_hooks=[],
    excludes=['PIL', 'numpy', 'pandas', 'matplotlib', 'scipy', 'IPython', 'PyQt5', 'PyQt6', 'PySide2', 'PySide6', 'notebook', 'jupyter', 'pytest', 'sqlalchemy', 'django', 'flask', 'torch', 'tensorflow', 'sklearn', 'seaborn', 'plotly'],
    noarchive=False,
    optimize=0,
)
pyz = PYZ(a.pure)

exe = EXE(
    pyz,
    a.scripts,
    [],
    exclude_binaries=True,
    name='西部计划工作记录器',
    debug=False,
    bootloader_ignore_signals=False,
    strip=False,
    upx=False,
    upx_exclude=[],
    runtime_tmpdir=None,
    console=False,
    disable_windowed_traceback=False,
    argv_emulation=False,
    target_arch=None,
    codesign_identity=None,
    entitlements_file=None,
)

coll = COLLECT(
    exe,
    a.binaries,
    a.datas,
    strip=False,
    upx=False,
    upx_exclude=[],
    name='西部计划工作记录器',
)
