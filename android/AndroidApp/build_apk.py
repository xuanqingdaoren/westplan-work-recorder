"""构建「西部计划工作记录器」Android APK（无 Gradle，直接调用 aapt2 / javac / d8 / apksigner）。

准备（首次）：
    build-tools 34 + platform 34 解压到 %TEMP%\\android-sdk 下的 bt/android-14、plat/android-34，
    或设置环境变量 ANDROID_SDK_ROOT 指向标准 SDK 目录。

运行：
    python AndroidApp/build_apk.py
产物：
    AndroidApp/dist/西部计划工作记录器.apk
"""

from __future__ import annotations

import os
import re
import shutil
import subprocess
import sys
import zipfile
from pathlib import Path

ROOT = Path(__file__).resolve().parent
APP = ROOT / 'app'
BUILD = ROOT / 'build'
DIST = ROOT / 'dist'
APK_NAME = '西部计划工作记录器.apk'
MIN_SDK = '24'
TARGET_SDK = '34'


def log(msg: str) -> None:
    print(f'[build] {msg}', flush=True)


def run(cmd: list[str], **kwargs) -> subprocess.CompletedProcess:
    log('> ' + ' '.join(str(c) for c in cmd[:4]) + (' ...' if len(cmd) > 4 else ''))
    result = subprocess.run([str(c) for c in cmd], capture_output=True, text=True,
                            encoding='utf-8', errors='replace', **kwargs)
    if result.returncode != 0:
        sys.stdout.write(result.stdout or '')
        sys.stderr.write(result.stderr or '')
        raise SystemExit(f'命令失败（{result.returncode}）：{cmd[0]}')
    return result


def locate_sdk() -> tuple[Path, Path]:
    """返回 (build-tools 目录, platform 目录)。"""
    candidates = []
    for env in ('ANDROID_SDK_ROOT', 'ANDROID_HOME'):
        value = os.environ.get(env, '').strip()
        if value:
            candidates.append(Path(value))
    candidates.append(Path(os.environ.get('TEMP', '')) / 'android-sdk')
    candidates.append(Path.home() / 'AppData' / 'Local' / 'Android' / 'Sdk')

    for root in candidates:
        if not root.is_dir():
            continue
        bt = None
        bt_root = root / 'build-tools'
        if bt_root.is_dir():
            versions = sorted((p for p in bt_root.iterdir() if p.is_dir()),
                              key=lambda p: p.name, reverse=True)
            bt = versions[0] if versions else None
        for alt in (root / 'bt' / 'android-14', root / 'bt'):
            if bt is None and (alt / 'aapt2.exe').is_file():
                bt = alt
        plat = None
        plat_root = root / 'platforms'
        if plat_root.is_dir():
            found = [p for p in plat_root.iterdir() if (p / 'android.jar').is_file()]
            if found:
                plat = sorted(found, key=lambda p: p.name)[-1]
        for alt in (root / 'plat' / 'android-34', root / 'plat'):
            if plat is None and (alt / 'android.jar').is_file():
                plat = alt
        if bt and plat:
            return bt, plat
    raise SystemExit('未找到 Android SDK（build-tools + platform）。'
                     '请设置 ANDROID_SDK_ROOT 或先解压到 %TEMP%\\android-sdk。')


def compile_resources(aapt2: Path, android_jar: Path) -> tuple[Path, Path]:
    res_zip = BUILD / 'res.zip'
    gen_dir = BUILD / 'gen'
    gen_dir.mkdir(parents=True, exist_ok=True)
    # aapt2 无法打开含中文的绝对路径，改为在项目目录下用相对路径调用
    run([aapt2, 'compile', '--dir', Path('app/res'), '-o', Path('build/res.zip')],
        cwd=ROOT)

    unsigned = BUILD / 'unsigned.apk'
    run([aapt2, 'link', '-o', Path('build/unsigned.apk'),
         '-I', android_jar,
         '--manifest', Path('app/AndroidManifest.xml'),
         '-R', Path('build/res.zip'),
         '-A', Path('app/assets'),
         '--java', Path('build/gen'),
         '--min-sdk-version', MIN_SDK,
         '--target-sdk-version', TARGET_SDK,
         '--auto-add-overlay'], cwd=ROOT)
    return unsigned, gen_dir


def compile_java(java_home_bin: Path, android_jar: Path, gen_dir: Path) -> Path:
    sources = sorted(str(p) for p in (APP / 'java').rglob('*.java'))
    sources += sorted(str(p) for p in gen_dir.rglob('*.java'))
    if not sources:
        raise SystemExit('没有找到 Java 源码')

    classes = BUILD / 'classes'
    classes.mkdir(parents=True, exist_ok=True)
    javac = java_home_bin / ('javac.exe' if os.name == 'nt' else 'javac')
    run([javac, '-encoding', 'UTF-8', '--release', '8',
         '-classpath', android_jar, '-d', classes] + sources)

    jar = BUILD / 'classes.jar'
    with zipfile.ZipFile(jar, 'w', zipfile.ZIP_DEFLATED) as zf:
        for path in classes.rglob('*'):
            if path.is_file():
                zf.write(path, path.relative_to(classes).as_posix())
    return jar


def dex(java: Path, d8_jar: Path, android_jar: Path, classes_jar: Path) -> Path:
    out = BUILD / 'dex'
    if out.exists():
        shutil.rmtree(out)
    out.mkdir(parents=True)
    run([java, '-cp', d8_jar, 'com.android.tools.r8.D8',
         '--release', '--min-api', MIN_SDK, '--lib', android_jar,
         '--output', out, classes_jar])
    dex_file = out / 'classes.dex'
    if not dex_file.is_file():
        raise SystemExit('d8 未生成 classes.dex')
    return dex_file


def merge_apk(unsigned: Path, dex_file: Path, target: Path) -> None:
    """把 classes.dex 合入 APK。

    注意：resources.arsc 必须保持 STORED（不压缩），否则 Android 11+
    （含 MIUI/HyperOS）在 targetSdk≥30 时会直接拒绝安装，表现为
    “应用与系统不兼容”。其余条目沿用 aapt2 原始的压缩方式。
    """
    with zipfile.ZipFile(unsigned) as src, \
            zipfile.ZipFile(target, 'w', zipfile.ZIP_DEFLATED) as dst:
        for item in src.infolist():
            data = src.read(item.filename)
            info = zipfile.ZipInfo(item.filename, date_time=item.date_time)
            info.compress_type = (zipfile.ZIP_STORED if item.filename == 'resources.arsc'
                                  else item.compress_type)
            info.external_attr = item.external_attr
            info.create_system = 0
            dst.writestr(info, data)
        dex_info = zipfile.ZipInfo('classes.dex', date_time=(1980, 1, 1, 0, 0, 0))
        dex_info.compress_type = zipfile.ZIP_DEFLATED
        dst.writestr(dex_info, dex_file.read_bytes())


def ensure_keystore(keytool: Path) -> Path:
    keystore = ROOT / 'keystore' / 'westplan.jks'
    keystore.parent.mkdir(parents=True, exist_ok=True)
    if keystore.is_file():
        return keystore
    run([keytool, '-genkeypair', '-v',
         '-keystore', keystore, '-storepass', 'android', '-keypass', 'android',
         '-alias', 'androiddebugkey', '-keyalg', 'RSA', '-keysize', '2048',
         '-validity', '10000', '-dname', 'CN=Android Debug,O=Android,C=US'])
    return keystore


def sign(java: Path, apksigner_jar: Path, zipalign: Path, keystore: Path,
         unaligned: Path) -> Path:
    aligned = BUILD / 'aligned.apk'
    run([zipalign, '-p', '-f', '4', unaligned, aligned])
    DIST.mkdir(parents=True, exist_ok=True)
    final = DIST / APK_NAME
    if final.exists():
        final.unlink()
    run([java, '-cp', apksigner_jar, 'com.android.apksigner.ApkSignerTool', 'sign',
         '--ks', keystore, '--ks-pass', 'pass:android', '--key-pass', 'pass:android',
         '--ks-key-alias', 'androiddebugkey', '--v1-signing-enabled', 'true',
         '--v2-signing-enabled', 'true', '--v3-signing-enabled', 'true',
         '--v4-signing-enabled', 'false',
         '--min-sdk-version', '21',
         '--out', final, aligned])
    return final


def check_alignment(zipalign: Path, apk: Path) -> None:
    result = subprocess.run([str(zipalign), '-c', '-p', '4', str(apk)],
                            capture_output=True, text=True)
    if result.returncode != 0:
        sys.stdout.write(result.stdout or '')
        raise SystemExit('APK 未按 4 字节对齐')
    log('zipalign 校验通过（4 字节对齐）')


def verify(java: Path, apksigner_jar: Path, apk: Path) -> None:
    result = run([java, '-cp', apksigner_jar, 'com.android.apksigner.ApkSignerTool',
                  'verify', '--verbose', '--print-certs', apk])
    text = result.stdout or ''
    for line in text.splitlines():
        if re.search(r'Verified using|Signer #1 certificate DN|Number of signers', line):
            log(line.strip())


def resolve_jdk_bin() -> Path:
    """定位含 keytool 的完整 JDK（PATH 里的 javapath 往往只有 java/javac）。"""
    env_home = os.environ.get('JAVA_HOME', '').strip()
    candidates = [Path(env_home) / 'bin'] if env_home else []
    javac = shutil.which('javac')
    if javac:
        candidates.append(Path(javac).parent)
    for base in (r'C:\Program Files\Java', r'C:\Program Files\Eclipse Adoptium',
                 r'C:\Program Files\Microsoft'):
        root = Path(base)
        if root.is_dir():
            for item in sorted((p for p in root.iterdir() if p.is_dir()), reverse=True):
                candidates.append(item / 'bin')
    for candidate in candidates:
        exe = 'keytool.exe' if os.name == 'nt' else 'keytool'
        if (candidate / exe).is_file():
            return candidate
    raise SystemExit('未找到包含 keytool 的完整 JDK，请安装 JDK 17+ 并设置 JAVA_HOME')


def main() -> None:
    if BUILD.exists():
        shutil.rmtree(BUILD)
    BUILD.mkdir(parents=True)

    assets = APP / 'assets'
    assets.mkdir(parents=True, exist_ok=True)
    source_html = ROOT.parent / '西部计划工作记录器_Android.html'
    if source_html.is_file():
        shutil.copy2(source_html, assets / 'index.html')
    else:
        # 没有外部网页源文件时，直接使用已维护的 assets/index.html
        source_html = assets / 'index.html'
        if not source_html.is_file():
            raise SystemExit(f'缺少网页源文件：{source_html}')
        log('未找到外部网页源文件，直接使用 app/assets/index.html')
    log(f'打包网页 assets/index.html（{source_html.stat().st_size} 字节）')

    bt, platform = locate_sdk()
    android_jar = platform / 'android.jar'
    java_bin = resolve_jdk_bin()
    java = java_bin / ('java.exe' if os.name == 'nt' else 'java')
    log(f'build-tools: {bt}')
    log(f'platform   : {platform}')
    log(f'jdk        : {java_bin}')

    unsigned, gen_dir = compile_resources(bt / 'aapt2.exe', android_jar)
    classes_jar = compile_java(java_bin, android_jar, gen_dir)
    dex_file = dex(java, bt / 'lib' / 'd8.jar', android_jar, classes_jar)

    merged = BUILD / 'merged.apk'
    merge_apk(unsigned, dex_file, merged)
    keystore = ensure_keystore(java_bin / ('keytool.exe' if os.name == 'nt' else 'keytool'))
    apk = sign(java, bt / 'lib' / 'apksigner.jar', bt / 'zipalign.exe', keystore, merged)
    check_alignment(bt / 'zipalign.exe', apk)
    verify(java, bt / 'lib' / 'apksigner.jar', apk)

    size = apk.stat().st_size / 1024 / 1024
    log(f'完成：{apk}（{size:.2f} MB）')
    shutil.rmtree(BUILD, ignore_errors=True)


if __name__ == '__main__':
    main()
