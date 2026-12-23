# Android / 网页版 v1.0.0

「西部计划工作记录器」的 Android 横屏 WebView 外壳与单文件离线网页版，对应 tag `android-v1.0.0`。

## 下载资产

- `WestPlanRecorder-Android-v1.0.0.apk`：Android 7.0+（API 24+）横屏体验包；包含 WebView 页面和保存文件桥接。该 APK 为 Debug 签名，仅适合个人安装体验。
- `WestPlanRecorder-Web-v1.0.0.html`：单文件离线网页版，可在任意现代浏览器直接打开；数据存当前浏览器 `localStorage`。

## 功能

- 沿用原版单页应用的界面：左侧记录录入、右侧甘特图、筛选、分类、JSON/CSV/Word 导出。
- 数据保存在本机：Android 用 WebView 的 localStorage；网页版用浏览器 localStorage，不上传到网站服务器。
- Android 保存文件优先通过 `AndroidBridge` 写入系统“下载/西部计划工作记录器”；没有桥接时自动回退到浏览器下载。
- 屏幕方向为横屏，适配全面屏刘海和软键盘。
- 支持导入/导出 JSON 备份，数据可迁移到桌面版。

## 构建说明

- Android 源码位于仓库 `android/AndroidApp/`，采用无 Gradle 的 `build_apk.py`：直接调用 build-tools 34 的 `aapt2`、`zipalign`、`apksigner` 与 JDK 的 `javac`、`keytool`、`d8.jar`。
- 需要 Android build-tools 34、platform 34、JDK 17+；脚本会自动寻找 `ANDROID_SDK_ROOT` 或默认的 SDK 目录。
- 缺少 `keystore/westplan.jks` 时，脚本会在本机自动生成 Debug keystore；**真实发布签名库、口令绝不提交到本仓库**。
- 网页版源码在仓库 `web/index.html`；Android 的 `app/assets/index.html` 单独包含文件保存桥接。

## 隐私

- APK 与 HTML 中未嵌入真实工作记录、DeepSeek API Key 或其他凭据。
- 网页端只有主动配置 Key 并在页面中点击 AI 总结时，对应记录才会发送到 DeepSeek；所有记录默认只在本机浏览器中。
- 正式使用请自行做好 JSON 导出备份；清理浏览器数据或卸载应用可能清除本机 localStorage 数据。

## 相关链接

- 仓库主页：<https://github.com/xuanqingdaoren/westplan-work-recorder>
- Android 说明：[android/README.md](https://github.com/xuanqingdaoren/westplan-work-recorder/blob/main/android/README.md)
- 在线演示（博客内旧版演示）：<https://xuanqingdaoren.github.io/demo/xibu/index.html>
- Rust 重构版（推荐）：Release `rust-v2.0.0`
- Python 桌面版：Release `python-v1.0.0`
