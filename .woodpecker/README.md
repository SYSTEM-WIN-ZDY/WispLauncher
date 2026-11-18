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
| `release-windows.yaml` | Windows x64（NSIS + portable） | 默认禁用 | 自托管 `windows/amd64` |
| `release-macos.yaml` | macOS universal（.app/.dmg） | 默认禁用 | 自托管 `darwin/arm64` + `darwin/amd64` |

> 为什么只有 Linux x64 默认启用：Windows 安装程序打包（`package-windows.mjs:22`）和 macOS universal 打包（`package-macos-universal.mjs:19`）在脚本里硬性要求原生平台，无法在 Linux 上交叉打包；Codeberg 官方 CI 也只提供 `linux/amd64`。因此 Windows/macOS/arm64 需要你提供对应平台的自托管 agent。

## 需要配置的 Secrets

在 Woodpecker → 仓库 → Settings → Secrets 添加：

| Secret | 用途 |
|--------|------|
| `codeberg_token` | 有仓库写权限的 PAT：创建 Release、上传资产、推送 `latest.json` |
| `tauri_signing_key` | `TAURI_SIGNING_PRIVATE_KEY`，为更新归档签 `.sig` |
| `tauri_signing_password` | `TAURI_SIGNING_PRIVATE_KEY_PASSWORD` |
| `curseforge_api_key` | `CURSEFORGE_API_KEY`，构建期使用（可选） |

## 启用其他平台

默认禁用的平台通过仓库变量（Woodpecker → 仓库 → Settings → Variables）控制，设为字符串 `"true"` 即启用：

| 平台 | 变量 |
|------|------|
| Linux arm64 | `ENABLE_LINUX_ARM64` |
| Windows x64 | `ENABLE_WINDOWS` |
| macOS | `ENABLE_MACOS` |

同时要提供带匹配 `platform` 标签的自托管 agent（例如 `platform=windows/amd64`）。各平台的工具链要求参照 `.github/actions/setup-desktop-build/action.yml`：

- **Linux**：`libwebkit2gtk-4.1-dev libayatana-appindicator3-dev librsvg2-dev patchelf xdg-utils rpm` + Rust 1.95 + Node/pnpm
- **Windows**：Rust 1.95 + MSYS2 UCRT64 gcc（用于 cubiomes，`AXOLOTL_CUBIOMES_CC`）+ NSIS/makensis + Node/pnpm
- **macOS**：Rust 1.95 + Xcode 工具链（`lipo`），两个架构的 target

## 发布流程

每个平台构建后调用 `scripts/axolotl/codeberg-release.mjs publish`：

1. 复用/创建同 tag 的 Codeberg Release（幂等，可多平台增量上传）
2. 上传该平台的产物到 Release；跳过已存在的资产
3. 从 Release 当前全量资产重新生成 Tauri updater `latest.json`（v1 兼容格式）
   - 只为带 `.sig` 的更新归档生成 platform 项，缺失的平台自动省略
4. 把 `latest.json` 上传到 Release，并推送到仓库 `main` 分支根目录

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
