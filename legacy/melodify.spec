# -*- mode: python ; coding: utf-8 -*-
from PyInstaller.utils.hooks import collect_all, collect_submodules
import os

block_cipher = None

# Collect everything for heavy packages
yt_dlp_datas, yt_dlp_bins, yt_dlp_hidden = collect_all('yt_dlp')
pygame_datas, pygame_bins, pygame_hidden = collect_all('pygame')
pypresence_datas, pypresence_bins, pypresence_hidden = collect_all('pypresence')

a = Analysis(
    ['melodifywebview.py'],
    pathex=[],
    binaries=yt_dlp_bins + pygame_bins + pypresence_bins,
    datas=[
        ('web', 'web'),
        ('icon.ico', '.'),
    ] + yt_dlp_datas + pygame_datas + pypresence_datas,
    hiddenimports=[
        'yt_dlp', 'yt_dlp.extractor', 'yt_dlp.downloader',
        'pytubefix',
        'pygame', 'pygame.mixer',
        'pypresence',
        'requests',
        'PIL', 'PIL.Image',
        'webview', 'webview.platforms.winforms',
    ] + yt_dlp_hidden + pygame_hidden + pypresence_hidden,
    hookspath=[],
    hooksconfig={},
    runtime_hooks=[],
    excludes=[],
    win_no_prefer_redirects=False,
    win_private_assemblies=False,
    cipher=block_cipher,
    noarchive=False,
)

pyz = PYZ(a.pure, a.zipped_data, cipher=block_cipher)

exe = EXE(
    pyz,
    a.scripts,
    a.binaries,
    a.zipfiles,
    a.datas,
    [],
    name='Melodify',
    debug=False,
    bootloader_ignore_signals=False,
    strip=False,
    upx=True,
    upx_exclude=[],
    runtime_tmpdir=None,
    console=False,           # windowed app
    disable_windowed_traceback=False,
    argv_emulation=False,
    target_arch=None,
    codesign_identity=None,
    entitlements_file=None,
    icon='icon.ico',         # <--- THE ICON for exe, taskbar, explorer
    version='file_version_info.txt' if os.path.exists('file_version_info.txt') else None,
)
