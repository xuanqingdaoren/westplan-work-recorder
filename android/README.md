# Android 横屏版 & 网页版

移动端是一个轻量 Android WebView 外壳：`app/assets/index.html` 是单文件离线应用，`MainActivity.java` 提供文件保存与文件选择桥接。它和 `web/` 的浏览器版共用同一套界面与数据结构。

## 下载

- [android-v1.0.0](https://github.com/xuanqingdaoren/westplan-work-recorder/releases/tag/android-v1.0.0)
  - `WestPlanRecorder-Android-v1.0.0.apk`：Android 7.0+（API 24+）横屏安装包，**Debug 签名**，适合个人安装体验。
  - `WestPlanRecorder-Web-v1.0.0.html`：单文件离线网页版，任意现代浏览器可直接打开。

## Android 源码

```text
android/
└─ AndroidApp/
   ├─ app/
   │  ├─ AndroidManifest.xml
   │  ├─ assets/index.html              WebView 页面（含文件保存桥接）
   │  ├─ java/com/westplan/recorder/MainActivity.java
   │  └─ res/mipmap-*/ic_launcher.png
   ├─ build_apk.py                      无 Gradle 构建脚本
   └─ make_icon.py
```

本目录**不包含** `keystore/`、`build/` 与 `dist/`。现有体验版 APK 在 GitHub Release 资产中。

### 功能

- 横屏全屏 WebView，适配刘海/挖孔与输入法 `adjustResize`。
- `AndroidBridge.saveFile(name, mime, base64)` 优先通过 MediaStore 写入「下载/西部计划工作记录器」；Android 10 以下使用应用外部存储公共目录。没有桥接时网页回退到浏览器下载。
- `WebChromeClient.onShowFileChooser` 让网页里的“导入 JSON”可以选择本地文件。
- 其余功能由 `assets/index.html` 提供：记录、甘特图、分类、JSON/CSV/Word 导出、可选的 DeepSeek 总结。

### 构建环境

- JDK 17+（需要完整 JDK，含 `javac`、`keytool`；仅有 `java.exe` 的 Oracle javapath 不够）。
- Android build-tools 34（含 `aapt2`、`zipalign`、`lib/d8.jar`、`lib/apksigner.jar`）。
- Android platform 34（`android.jar`）。
- 脚本会查找 `ANDROID_SDK_ROOT` 或默认 SDK 目录；原始开发环境也使用过 `%TEMP%\android-sdk` 下的 `bt`、`android-14`、`plat/android-34` 目录布局。具体查找逻辑见 `build_apk.py` 中 `find_sdk`。

### 构建

```powershell
cd android/AndroidApp
python .\build_apk.py
```

输出到 `android/AndroidApp/dist/西部计划工作记录器.apk`（已被 `.gitignore` 忽略）。

### 签名说明

- `build_apk.py` 在缺少 `keystore/westplan.jks` 时会自动生成一个本地 Debug keystore 并使用公开的 debug 签名，用来生成可以安装的体验包。
- 如需正式分发，请使用你自己的发布 keystore，并把路径/口令通过环境变量或 CI secrets 注入；**不要**把 `.jks`、口令、`.env` 提交到仓库。
- 本仓库当前不包含原始签名库。

## 网页版

`web/西部计划工作记录器_Android.html` 是单文件离线应用，直接用浏览器打开即可。数据只保存在当前浏览器的 `localStorage`，重要记录请用“导出 JSON”备份；清理浏览器数据会清空本机记录。

## 安全与隐私

- Android 应用声明了 `INTERNET` 权限（可选的 DeepSeek 调用），以及 Android 9 及以下用于保存导出文件的存储权限。
- APK 页面与 `web/` 文件中没有真实工作记录、API Key 或其他凭据。
- 只有主动点击 AI 总结并配置 Key 时，对应记录才会通过 HTTPS 发送给 DeepSeek。
- 公开 APK 为 Debug 签名，后续升级到正式签名版本时 Android 可能要求先卸载旧体验包。
