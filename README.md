<div align="center">

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="assets/brand/rclash-app-icon-dark-1024.png">
  <img src="assets/brand/rclash-app-icon-light-1024.png" alt="Rclash Logo" width="112" height="112">
</picture>

# Rclash

**用 Rust 和 GPUI 构建的轻量桌面代理客户端**

[![Release](https://img.shields.io/github/v/release/2716190547/Rclash?label=Release&color=3D6599&style=flat-square)](https://github.com/2716190547/Rclash/releases/latest)
[![Rust](https://img.shields.io/badge/Rust-1.100.0-AD583B?logo=rust&logoColor=white&style=flat-square)](rust-toolchain.toml)
[![GPUI](https://img.shields.io/badge/UI-GPUI-3D6599?style=flat-square)](https://www.gpui.rs/)
[![Platforms](https://img.shields.io/badge/macOS%20%7C%20Windows%20%7C%20Linux-485260?style=flat-square)](https://github.com/2716190547/Rclash/releases/latest)
[![License](https://img.shields.io/badge/License-MIT%20OR%20Apache--2.0-537566?style=flat-square)](LICENSE-MIT)

**简体中文** · [English](README.en.md) · [官网](https://2716190547.github.io/Rclash/zh-cn/) · [下载正式版](https://github.com/2716190547/Rclash/releases/latest) · [快速上手](#快速上手) · [更新记录](CHANGELOG.md)

</div>

在概览页看出口、测延迟、换节点。想知道某个请求为什么走了这条线路？在「连接」里搜索域名，就能查看命中的规则和实际代理链路。关闭主窗口后，Rclash 继续在托盘运行。

| 浅色 · 展开侧栏 | 深色 · 折叠侧栏 |
| :---: | :---: |
| [![浅色 · 展开侧栏](docs/screenshots/v0.2.0/home-zh-light.png)](docs/screenshots/v0.2.0/home-zh-light.png) | [![深色 · 折叠侧栏](docs/screenshots/v0.2.0/home-zh-dark.png)](docs/screenshots/v0.2.0/home-zh-dark.png) |

<p align="center"><sub>Rclash v0.2.0 · macOS 概览页。图中节点、流量和内存读数均为示例数据。点击图片查看原图。</sub></p>

## 下载与安装

从 [GitHub Releases](https://github.com/2716190547/Rclash/releases/latest) 或 [Gitee 镜像](https://gitee.com/zeng_sc/rclash-releases/releases) 下载对应平台的文件，用同页的 `SHA256SUMS` 核对校验值。

| 平台 | 安装包 | 使用方法 |
| --- | --- | --- |
| macOS · Apple Silicon | `macos-arm64.dmg`、`macos-arm64.zip` | 打开 DMG 或解压 ZIP，将 `Rclash.app` 拖入「应用程序」。应用使用 ad-hoc 签名，尚未公证。 |
| macOS · Intel (x86_64) | `macos-x86_64.dmg`、`macos-x86_64.zip` | 打开 DMG 或解压 ZIP，将 `Rclash.app` 拖入「应用程序」。应用使用 ad-hoc 签名，尚未公证。 |
| Windows · x86_64 | `windows-x86_64-setup.exe`、`windows-x86_64.zip` | 运行安装器后从开始菜单启动，或完整解压 ZIP 后运行 `rclash_app.exe`。程序未签名；开启 TUN 时按提示通过 UAC 安装内置系统服务。 |
| Linux · x86_64 | `linux-x86_64.deb`、`linux-x86_64.tar.gz` | Debian / Ubuntu 可用 `sudo apt install ./Rclash-*.deb` 安装。也可解压 tar.gz 后运行 `Rclash.AppDir/usr/bin/rclash_app`。 |

可用格式以所选版本的附件为准。Windows 和 Linux 用户请使用 v0.2.2 或更新版本，避免 v0.2.0 的启动闪退问题。

App 默认跟随系统语言，支持 12 种界面语言，也可以在「设置 → 界面语言」中单独选择。外观可跟随系统或固定为浅色、深色。

### 应用更新

旧版用户请先手动升级。自 v0.2.2 起，正式版默认在启动 30 秒后检查更新，之后每 6 小时检查一次。可在「设置 → 关于与诊断」关闭自动更新或手动检查。

macOS（Apple Silicon 与 Intel）和 Windows 默认安装版会在后台下载并校验更新。准备好后，概览右上角和设置页的版本旁会出现「安装更新」。窄窗口中，概览只显示下载图标。点击后，Rclash 会安装更新并自动重启。托管代理会短暂重启，恢复失败时会尝试回滚。暂时不安装也可以，下次启动会重新验证已下载的更新。

Windows 便携版和 Linux 可在「关于与诊断」查看新版下载入口。

## 快速上手

请自备订阅链接或 Clash YAML 配置。Rclash 不提供节点。

1. 首次使用时，如果「概览」检测到 Clash Verge、Clash Verge Rev 或 FlClash，点击对应的「一键导入」即可。也可以在「配置与端点 → 配置与覆写」添加订阅或新建本地配置。
2. 点击「立即启动托管内核」。如果概览已显示「已连接」，直接进入「代理」页测速并选择节点。
3. 在「概览」选择「规则」模式，开启「系统代理」。用遵循系统代理的浏览器访问网页，再到「连接」搜索域名，确认请求的去向。

**使用便携版或未自动识别？** 在「配置与端点 → 配置与覆写」点击「选择目录…」。选择包含 `profiles.yaml` 的 Clash Verge 数据目录，或包含 `database.sqlite` 和 `profiles/` 的 FlClash 数据目录。选中目录后自动导入。

导入会复制订阅和本地 YAML，原客户端可继续运行。首次导入优先选中原客户端的当前配置，并在「导入报告」中列出跳过项。已有配置时保留 Rclash 当前选择。导入不会启动内核或切换系统代理、TUN。

- **Clash Verge / Rev** 支持迁移 Merge、JavaScript 和规则等覆写。新旧版并存时优先检测 Rev，也可手动选择旧版目录。
- **FlClash** 保留普通订阅地址和本地配置。自定义配置、加密订阅、额外脚本及应用内附加规则不随配置迁移。

**已有自己的内核？** 在「配置与端点」中添加 HTTP/HTTPS 控制端点即可。安装包仅附带 [Concord 0b9ec3d](https://github.com/concord-net/concord/tree/0b9ec3d6200428f03647bda4de7a534878021aa7)，也可在设置中下载 Mihomo、meow-rs、clash-rs 或指定本地可执行文件。发布包不含 GeoDB，使用地理分流规则时请按配置补齐数据文件。

## 日常使用

- **管理配置**　从 Clash Verge、Clash Verge Rev 或 FlClash 导入配置，叠加全局或单个配置的 YAML 合并和 JavaScript 脚本，应用前预览差异。
- **切换线路**　置顶常用策略组，单独或整组测速。切换后可在概览查看出口和常用服务的连通状态。
- **排查连接**　按域名查找请求，对照规则、代理链路和实时速率。需要更多上下文时，可暂停日志并筛选记录。

## 如何降低常驻占用

Rust 和 GPUI 直接绘制 GPU 加速的桌面界面，无需随应用分发 Chromium。Tokio 在后台处理内核通信和订阅更新，界面根据当前页面决定要接收哪些数据。

| 使用场景 | 客户端做了什么 |
| --- | --- |
| 查看概览 | 每隔约 3 秒获取一次连接快照，进入「连接」页才订阅实时连接流。 |
| 查看日志 | 仅在日志页订阅内核日志，按批处理。默认保留最近 5,000 条，流量图保留 60 个采样点，避免历史数据无限增长。 |
| 关闭主窗口 | 停止连接、日志和内存采集，释放连接列表、规则和差异预览等缓存。开启 macOS 菜单栏网速时，仅保留流量订阅。 |

在「概览」中可以分别查看应用和内核的内存占用。实际数值随规则库、连接数和所选内核变化。实现细节见[数据订阅策略](crates/rclash_backend/src/external_backend.rs)、[定长缓冲区](crates/rclash_core/src/buffers.rs)和[窗口缓存管理](crates/rclash_app/src/state.rs)。

## 开发与发布

[工具链](rust-toolchain.toml)固定为 Rust 1.100.0。界面复用 [Mark UI](vendor/mark-ui) 控件，配色与尺寸见[设计规范](docs/design/design-system.md)。首次打包会通过 [release-core.py](scripts/release-core.py) 下载并校验固定版本的 Concord 源码。各平台构建依赖见[发布工作流](.github/workflows/release.yml)。

| macOS | Windows (PowerShell) | Linux |
| --- | --- | --- |
| `./packaging/build-macos.sh` | `./packaging/build-windows.ps1` | `./packaging/build-linux.sh` |

Windows 安装器需要 NSIS 3，Linux DEB 需要 `dpkg-dev`。仅生成压缩包时，三个平台分别传入 `--no-dmg`、`-ZipOnly`、`--tar-only`。

本机 macOS 更新使用 `./packaging/build-macos.sh --install --no-dmg`。首次发布前需[配置更新签名密钥](docs/release-updates.md)。发布前同步 `Cargo.toml` 的工作区版本、`Cargo.lock` 和 [CHANGELOG.md](CHANGELOG.md)。将待发布提交推送到 `main` 后，在 Apple Silicon Mac 的干净工作区执行 `./scripts/release-macos.sh`。它会在本机打包 DMG 与 ZIP，上传到草稿，并触发 Desktop release 构建 Windows 和 Linux 版本、签署更新清单并发布。仅正式版同步到 Gitee。已发布标签不重用。

## 许可与友链

Rclash 源码可选用 [MIT](LICENSE-MIT) 或 [Apache-2.0](LICENSE-APACHE) 许可。随包分发的 Concord 使用独立的 [GPL-3.0 许可](https://github.com/concord-net/concord/blob/0b9ec3d6200428f03647bda4de7a534878021aa7/LICENSE)。

友情链接　[LINUX DO](https://linux.do/) · 技术交流社区
