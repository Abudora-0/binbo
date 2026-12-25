<p align="center">
  <img src="../../site/assets/mark.svg" width="96" alt="Binbo">
</p>

<h1 align="center">Binbo</h1>

<p align="center">在一个 Windows 应用里使用所有云盘。</p>

<p align="center">
  <a href="https://binbo-drive.vercel.app">网站</a> |
  <a href="https://binbo-drive.vercel.app/download">下载</a> |
  <a href="https://binbo-drive.vercel.app/docs">使用指南</a>
</p>

<p align="center">
  <img src="https://img.shields.io/badge/version-1.6.0-2f6fdb" alt="">
  <img src="https://img.shields.io/badge/platform-Windows%2010%20%7C%2011-14213d" alt="">
  <img src="https://img.shields.io/badge/license-MIT-2f6fdb" alt="">
</p>

<p align="center">
  <a href="../../README.md">English</a> |
  <a href="README.ur.md">اردو</a> |
  <a href="README.hi.md">हिन्दी</a> |
  <a href="README.es.md">Español</a> |
  <b>简体中文</b> |
  <a href="README.ar.md">العربية</a> |
  <a href="README.fr.md">Français</a> |
  <a href="README.pt-BR.md">Português</a>
</p>

Binbo 并排显示你的 Google Drive、MEGA、Koofr 和 Backblaze B2 账号，不必反复登录和退出。

## 能做什么

- 浏览、预览、上传和移动文件，也可以把多个云盘当作一个来显示。
- 让电脑上的文件夹与云盘同步：上传、下载或双向。
- 第一次同步前，你能看到每个将要改变的文件。
- 如果一次同步要删除超过 20% 的文件，Binbo 会停下来询问。

## 工作原理

<p align="center">
  <img src="../../docs/how-it-works.svg" alt="Binbo: 工作原理">
</p>

1. 你登录每个服务，登录信息加密保存在你的电脑上。
2. 文件由 [rclone](https://rclone.org/) 传输，Binbo 是它的窗口。
3. 被删除的文件会进入云盘的回收站或 Windows 回收站。

## 安装

[下载安装程序并运行](https://binbo-drive.vercel.app/download)。安装程序没有代码签名，首次运行时 Windows SmartScreen 可能会提示。请选择**更多信息**，再选择**仍要运行**。

使用 Google Drive 时，你需要自己创建一个免费的 Google 应用。只需一次，大约 10 分钟。

## 更多

- 这是简短版本。完整说明和编译方法请看[英文 README](../../README.md)。
- 欢迎报告问题和提出建议：[CONTRIBUTING](../../CONTRIBUTING.md)
- 许可证：[MIT](../../LICENSE)
