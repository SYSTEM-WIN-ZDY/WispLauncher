# Wisp 发布流水线（Codeberg Woodpecker CI）

这套流水线在 Codeberg 上用 [Woodpecker CI](https://docs.codeberg.org/ci/) 编译 WispLauncher 安装程序并发布到 Codeberg Releases。

## 触发方式

推送一个 `v` 开头的版本标签即可触发，例如：

```sh
git tag -a v0.0.1-beta1 -m "WispLauncher 0.0.1-beta1"
git push origin v0.0.1-beta1
```

当前版本为 `0.0.1-beta1`（`v0.0.1-beta1` 是预发布/prerelease，因为标签含 `-`）。软件内部版本（`apps/app-frontend/package.json`、两个 `Cargo.toml`、`Cargo.lock`）已由 `scripts/axolotl/set-version.mjs` 统一。

## 流水线文件

| 文件 | 平台 | 状态 | 需要的 agent |
|------|------|------|--------------|
| `release.yaml` | Linux x64 | **默认启用** | Codeberg 官方 `linux/amd64` |
| `release-linux-arm64.yaml` | Linux arm64 | 默认禁用 | 自托管 `linux/arm64` |
| `release-windows.yaml` | Windows x64（NSIS 安装程序） | 默认禁用 | linux/amd64（交叉编译） |
| `release-macos.yaml` | macOS universal（.app/.dmg） | 默认禁用 | 自托管 `darwin/arm64` + `darwin/amd64` |

> **Windows x64 已在 Linux 上交叉编译验证通过**：`x86_64-pc-windows-gnu` target + mingw-w64 链接器 + Linux 版 makensis，产出有效的 NSIS 安装程序（PE32 Nullsoft Installer）。旧 `package-windows.mjs:22` 硬编码要求 Windows，但那只是脚本限制；`woodpecker-build.sh` 的 `windows` 分支直接调用 Tauri 跨平台 bundler 绕过了它。交叉编译时需安装 `gcc-mingw-w64-x86-64` 和 `nsis`。macOS universal 打包（`package-macos-universal.mjs:19`）仍依赖 `lipo`/Xcode SDK，需要原生 macOS agent。

## 需要配置的 Secrets

在 Woodpecker → 仓库 → Settings → Secrets 添加：

| Secret | 用途 |
|--------|------|
| `codeberg_token` | 有仓库写权限的 PAT：创建 Release、上传资产、推送 `latest.json` |
| `tauri_signing_key` | `TAURI_SIGNING_PRIVATE_KEY`，为更新归档签 `.sig` |
| `tauri_signing_password` | `TAURI_SIGNING_PRIVATE_KEY_PASSWORD` |
| `curseforge_api_key` | `CURSEFORGE_API_KEY`，构建期使用（可选） |

## 更新签名（Tauri updater）

Tauri 自动更新要用 minisign 密钥对给更新归档签名，客户端用固化在 `apps/app/tauri-release.conf.json:15` 的公钥验证。

### 密钥对

当前 beta 使用的密钥对（私钥妥善保管，丢失后无法为后续更新签名）：

- **私钥**（`TAURI_SIGNING_PRIVATE_KEY` / secret `tauri_signing_key`）：
  ```
  dW50cnVzdGVkIGNvbW1lbnQ6IHJzaWduIGVuY3J5cHRlZCBzZWNyZXQga2V5ClJXUlRZMEl5WERaZ0xkSU95M0hablp6aVNqcVpBSzNPYm8xMk5zenBURTBCSmdDUGpSd0FBQkFBQUFBQUFBQUFBQUlBQUFBQURCbnFib1drYWpWR1JYQnk3eHRKOTVsNmpWblRHWGNpK3g4OWF6QnFKOHVSTmQ5WDVIOHJwaE80V0NzRExVY2xtQXp6K3RaUlVXa2RzWUR6REhsMWN0SStBdm1lVi9naGtvRGVLQm1MWit4Y2l4azNIVTBTVkFGWFl4eEtFNlV6MEZxbjljUVNFUWM9Cg==
  ```
- **密码**（`TAURI_SIGNING_PRIVATE_KEY_PASSWORD` / secret `tauri_signing_password`）：`WispBeta2026`
- **公钥**（已固化在客户端，key ID `FE50B7037A8B336E`）：
  ```
  dW50cnVzdGVkIGNvbW1lbnQ6IG1pbmlzaWduIHB1YmxpYyBrZXk6IEZFNTBCNzAzN0E4QjMzNkUKUldSdU00dDZBN2RRL253RFZVQ2hjcDZKSDdmbm5uSFBSdEhXdlJzQ2tTWmFyRUdDaXo5SkxOcFAK
  ```

### 重新生成密钥对

```sh
cd apps/app
tauri signer generate --ci --password '<密码>' -w <输出路径>/tauri
# 生成 <输出路径>/tauri（私钥）和 tauri.pub（公钥）
```

### 轮换公钥的代价

公钥是编译时嵌入二进制的。**更换公钥后必须重新编译所有平台的二进制**，且任何固化了旧公钥的历史版本都无法再自动更新到新版本（验证会失败）。因此除非必要，不要轮换公钥。

### 签名在什么阶段发生

- 打包 Windows NSIS 时，Tauri 读取 `TAURI_SIGNING_PRIVATE_KEY`（**私钥内容字符串，不是文件路径**）为 `*-setup.nsis.zip` 签出 `.zip.sig`；Linux `.AppImage.tar.gz`、macOS `.app.tar.gz` 同理。
- `codeberg-release.mjs` 从 Release 资产里找 `.sig`，写进 `latest.json` 的 `platforms.<target>.signature`。
- 交叉编译时若只设了 `TAURI_SIGNING_PRIVATE_KEY_PATH` 而没设 `TAURI_SIGNING_PRIVATE_KEY`，Tauri 会报 "A public key has been found, but no private key"。

## 启用其他平台

默认禁用的平台通过仓库变量（Woodpecker → 仓库 → Settings → Variables）控制，设为字符串 `"true"` 即启用：

| 平台 | 变量 |
|------|------|
| Linux arm64 | `ENABLE_LINUX_ARM64` |
| Windows x64 | `ENABLE_WINDOWS` |
| macOS | `ENABLE_MACOS` |

Linux x64 和 Windows x64（交叉编译）用 Codeberg 官方 linux/amd64 runner 即可。Linux arm64 和 macOS 需要带匹配 `platform` 标签的自托管 agent（如 `platform=linux/arm64`、`platform=darwin/arm64`）。各平台工具链：

- **Linux x64**：`libwebkit2gtk-4.1-dev libayatana-appindicator3-dev librsvg2-dev patchelf xdg-utils rpm` + Rust 1.95 + Node/pnpm + JDK 17
- **Windows x64（Linux 交叉编译）**：`gcc-mingw-w64-x86-64` + `nsis` + Rust target `x86_64-pc-windows-gnu` + Node/pnpm + JDK 17
- **Linux arm64**：原生 linux/arm64 agent + 同上 Linux 依赖；fat LTO 需额外 swap
- **macOS**：Rust 1.95 + Xcode 工具链（`lipo`），两个架构的 target

## 发布流程

每个平台构建后调用 `scripts/axolotl/codeberg-release.mjs publish`：

1. 复用/创建同 tag 的 Codeberg Release（幂等，可多平台增量上传）
2. 上传该平台的产物到 Release；跳过已存在的资产
3. 从 Release 当前全量资产重新生成 Tauri updater `latest.json`（v1 兼容格式）
   - 只为带 `.sig` 的更新归档生成 platform 项，缺失的平台自动省略
4. 把 `latest.json` 上传到 Release，并推送到仓库 `main` 分支根目录
5. 自动维护 Release 正文：列出该下载的安装包（`.exe`/`.deb`/`.AppImage` 等），并附上「请勿手动下载更新文件（`*.nsis.zip`、`*.sig`、`latest.json`）」的中英文提示，避免用户误下更新归档

updater 端点（`apps/app/tauri-release.conf.json:16`）指向：

```
https://codeberg.org/SYSTEM-WIN-ZDY/Wisp/raw/branch/main/latest.json
```

`latest.json` 里的资产 URL 指向 Codeberg Release 下载链接，与签名公钥（`tauri-release.conf.json:15`）配套。

## 本地验证

```sh
# 验证发布脚本的 manifest 生成（不发请求）
node scripts/axolotl/codeberg-release.mjs publish v0.0.1-beta1 <assets-dir> --dry-run

# 校验流水线 YAML
node --input-type=module -e 'import fs from "node:fs"; import YAML from "yaml"; for (const f of fs.readdirSync(".woodpecker").filter(x=>x.endsWith(".yaml"))) YAML.parse(fs.readFileSync(".woodpecker/"+f,"utf8")); console.log("ok")'

# 校验构建入口脚本语法
bash -n scripts/axolotl/woodpecker-build.sh
```
