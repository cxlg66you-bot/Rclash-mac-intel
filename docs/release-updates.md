# 发布应用更新

从 v0.2.2 开始，正式版优先从 GitHub Releases 获取 `Rclash-update.json`，连接失败时可从 [Gitee 镜像](https://gitee.com/zeng_sc/rclash-releases/releases) 获取。旧客户端需要先手动安装一次。更新使用独立的 Ed25519 密钥，macOS 仍使用 ad-hoc 签名，Windows 安装器仍未做 Authenticode 签名。

## 首次配置

如果已有用于 Rclash 更新的密钥，请沿用原密钥。首次生成可在仓库外的安全目录中用 OpenSSL 3 执行以下命令。

```bash
umask 077
openssl genpkey -algorithm ED25519 -out rclash-update.pem
openssl pkey -in rclash-update.pem -pubout -outform DER | tail -c 32 | od -An -v -tx1 | tr -d ' \n'
echo
```

在仓库的 **Settings → Secrets and variables → Actions** 中配置下列各项。妥善保管私钥的离线备份，避免将私钥写入仓库、构建日志或聊天。

| 类型 | 名称 | 内容 |
| --- | --- | --- |
| Repository variable | `RCLASH_UPDATE_PUBLIC_KEY` | 第二条命令输出的 64 位十六进制公钥 |
| Repository secret | `RCLASH_UPDATE_PRIVATE_KEY` | 完整的未加密 PKCS#8 PEM，含首尾行与换行 |
| Repository secret | `GITEE_RELEASE_TOKEN` | 用于创建 Gitee 发行版和上传附件的访问令牌，仅镜像任务使用 |

客户端编译时嵌入公钥。直接切换密钥会导致已安装版本拒绝新清单，需要先用旧密钥发布支持新公钥的过渡版本。限制发布标签和工作流的写权限。

## 发布流程

在 Apple Silicon Mac 上安装项目工具链与 Xcode，使用 `gh auth login` 登录有发布权限的 GitHub 账号。同步 `Cargo.toml`、`Cargo.lock` 与 `CHANGELOG.md` 后，将待发布提交推到 `main`。在与远端 `main` 一致的干净工作区执行

```bash
./scripts/release-macos.sh
```

1. 本机从仓库变量读取更新公钥，运行完整的 macOS release 构建，检查应用签名与 arm64 架构。脚本不安装、不重启，不采用个人 GeoDB 目录或自定义内核路径。DMG 供手动安装，ZIP 供应用内更新。
2. 脚本将两份安装包上传到以提交 SHA 为目标的 GitHub 草稿，草稿正文暂存公钥和两个 SHA-256。随后触发 `main` 上的 Desktop release。云端在 Windows 和 macOS Intel（`macos-15-intel`，产物为 `macos-x86_64.zip/.dmg`）各构建两份安装包，不再构建 Linux 安装包。日常 CI 仍包括 macOS 和 iOS 目标。
3. 发布任务核对草稿状态、提交、公钥及下载摘要。[签名脚本](../scripts/sign-update.py)只在 GitHub 的签名步骤读取私钥，为八份安装包签署更新清单。发布前再次逐项比对十份附件，含 `Rclash-update.json` 和 `SHA256SUMS`。发布时用对应版本的变更记录替换草稿正文。
4. 含预发布标识的版本仅发布为 Pre-release。正式版同步 Gitee，并从 `website` 分支部署官网。只有开启 Beta 通道的客户端接收测试版。

### 分步操作与恢复

- 仅打本机包用 `./packaging/build-macos.sh`。设置 `RCLASH_MACOS_ARCH=x86_64` 可在 Apple Silicon Mac 上交叉构建 Intel 包。仅构建 Windows 和 macOS Intel 时，在 Desktop release 留空 `publish_tag`。
- `./scripts/release-macos.sh --stage-only` 只上传草稿。随后在同一提交上手动运行 Desktop release 并填写 `publish_tag`，或推送对应的版本标签。两种方式选其一。单独推标签无法生成 macOS 包。
- 草稿完整但触发失败时，可从 `main` 手动触发。云端任务中断时优先重跑原任务的失败步骤，保留已上传且摘要相同的附件。不要修改草稿正文或手动发布。若草稿不完整、版本或摘要不符，先检查对应提交和文件，仅在确认未发布后清理错误草稿，已发布标签不得重用。

### 构建耗时与缓存

| 场景 | 如何减少重复工作 |
| --- | --- |
| 本机 macOS 安装 | `./packaging/build-macos.sh --install --no-dmg` 使用开启增量编译的 `release-local`，跳过 DMG 和 ZIP。已有归档不会刷新。需要分发时运行不带参数的脚本。 |
| 日常 CI | 仅改网站、文档或根目录 Markdown 时跳过 Rust CI。其余变更在三平台执行工作区测试，保留脚本集成测试需要的独立 runner，省去先跑一轮 `cargo check`。 |
| 正式发布 | macOS 复用本机 Cargo 和 Concord 缓存，Windows 与 macOS Intel 优先从 `main` 触发以复用 Actions 缓存。正式包保留 ThinLTO。 |
| 打包与签名 | Windows 和 macOS Intel 安装包上传为 Actions artifact，macOS arm64 包从草稿读取。签名脚本复用六个包的 SHA-256，另算一次签名清单摘要生成 `SHA256SUMS`。 |

macOS 的 `release-local` 安装包在签名前裁剪本地符号。排查崩溃时，可使用同一次构建保存在 `target/release-local/` 下的原始可执行文件。

macOS 默认不随包附带 GeoDB，也不会自动读取 `.cache/core-assets/`。已有安装继续使用用户目录中的数据库。若要让新安装离线使用地理分流规则，打包时将 `RCLASH_GEODB_DIR` 指向备有相应数据的目录。例如，在 Apple Silicon 上使用已缓存的数据库时运行以下命令。

```bash
RCLASH_GEODB_DIR="$PWD/.cache/core-assets/arm64/geodb" ./packaging/build-macos.sh --install --no-dmg
```

脚本只打包该目录中已有且非空的 `Country.mmdb`、`geoip.dat`、`geosite.dat` 和 `ASN.mmdb`。指定目录中没有符合条件的文件时，脚本会在编译前退出。

比较构建时间时，按平台区分冷构建与缓存命中。先看 `concord-cache` 命中后是否跳过源码准备和 Go 安装，再看 Rust 缓存恢复、平台打包和上传各自耗时。镜像同步时间单独记录。

#### v0.2.2 编译耗时记录

以下取自 [首次构建](https://github.com/2716190547/Rclash/actions/runs/49758688728) 和 [发布构建](https://github.com/2716190547/Rclash/actions/runs/49763913326) 的 Cargo 日志。首次构建在上传安装包并保存内核缓存后取消，以便纳入字体修复。发布构建复用了 Rust 依赖和固定版本的 Concord。两次提交有少量差异，数据用于定位耗时，不含排队、恢复缓存、打包和上传。

| 平台 | 首次编译 Rclash | 首次编译 Concord | 缓存命中后合计 |
| --- | ---: | ---: | ---: |
| macOS arm64 | 9 分 42 秒 | 9 分 37 秒 | 3 分 03 秒 |
| Linux x86_64 | 7 分 51 秒 | 8 分 26 秒 | 2 分 13 秒 |
| Windows x86_64 | 11 分 14 秒 | 14 分 00 秒 | 3 分 13 秒 |

### Gitee 正式版镜像

发布任务直接调用 [镜像工作流](../.github/workflows/mirror-gitee.yml)。手工在 GitHub 发布正式版时也会触发同步。镜像只存放发行附件和下载说明，源码保留在 GitHub。草稿和预发布版不参与同步。

[镜像脚本](../scripts/mirror-gitee.py) 读取 GitHub 发行页，只下载缺失的附件，按 GitHub 提供的 SHA-256 校验后上传。确认三个平台共六个安装包都已就位，再依次同步 `SHA256SUMS` 和原始的 `Rclash-update.json`。客户端只使用镜像 API 提供的稳定版标签，在固定域名下载并按内置公钥验证。

若镜像失败，保留已发布的 GitHub 版本，在 **Mirror stable release to Gitee** 中指定原标签补传即可。也可待线上任务结束后，在已登录 `gh` 并配置了 `GITEE_TOKEN` 的发布机上执行 `python3 -u scripts/mirror-gitee.py v0.2.2`。省略标签时同步最新正式版。不要重建同名安装包或重签清单。

## 下载与提示

支持自动安装的正式版默认在启动 30 秒后和此后每 6 小时检查一次。自动检查与下载不显示进度，失败只记日志，等待下次检查。手动检查会在「设置 → 关于与诊断」显示结果。关闭「自动下载更新」会停止后台检查，已就绪的安装包会保留。

客户端在数据目录的 `updates/` 保存已校验的安装包和签名清单 `release.json`。启动时在后台重新验证签名、版本、平台、文件大小和 SHA-256。验证通过后，即使离线也能显示「安装更新」。安装时会再次验证独立副本。应用更新或回滚后会清理缓存，回滚当次会话暂停自动检查。

## 切换与恢复

macOS 需要可写的 `Rclash.app` 所在目录。Windows 需要安装版目录及卸载器（支持自定义安装路径）。用户点击「安装更新」后，客户端将安装包展开到同卷临时目录。Windows 使用 NSIS 的 `/S /RCLASHSTAGE` 模式，暂不改动快捷方式和卸载信息。启用 TUN 时，在旧代理运行期间预先同步受信任内核。取消授权或准备失败会终止更新。

更新助手收到回滚配置和明确的安装信号后，等待原进程退出，再将原安装移入备份目录。切换会短暂重启托管内核。新应用确认配置匹配、托管内核运行、端口可连、系统代理与 TUN 状态恢复后，助手才清理备份。外部内核由用户自行管理。

正常启动失败时助手尝试恢复原安装和偏好设置并重新启动。若系统锁定文件导致无法复原目录，助手会尝试从同级 `.rclash-update-*/previous` 启动，并保留备份。遇到断电、磁盘损坏或回滚失败时，请保留该目录，先确认代理和应用的运行状态，再处理安装文件。
