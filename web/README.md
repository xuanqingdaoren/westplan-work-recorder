# 单文件离线网页版

`西部计划工作记录器_Android.html` 是与 Android 版共享界面的单文件应用：

- 直接用现代浏览器打开，无需服务器与网络（AI 总结需要网络）。
- 数据保存在浏览器 `localStorage`；请通过页面导出 JSON 做备份。
- 支持记录增删改、甘特图、工作分类、JSON/Excel 导入导出和可选的 DeepSeek 总结。
- Android WebView 使用 `android/AndroidApp/app/assets/index.html`，它在此基础上包含 `AndroidBridge` 保存桥接。

在线体验可在 [博客的西部计划工作记录器文章](https://xuanqingdaoren.github.io/2026/12/14/%E8%A5%BF%E9%83%A8%E8%AE%A1%E5%88%92%E5%B7%A5%E4%BD%9C%E8%AE%B0%E5%BD%95%E5%99%A8/) 中打开演示页，或下载 Release `android-v1.0.0` 的 HTML 资产。
