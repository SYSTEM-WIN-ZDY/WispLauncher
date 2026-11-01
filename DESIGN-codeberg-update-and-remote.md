# 设计文档：WispLauncher 更新与远控信息（codeberg）

## 背景

当前实现：
- **更新**：`tauri-updater.conf.json` 的 endpoint `https://update.axlmc.org/latest`（自有 Update Server），`updater_impl.rs` 中 `UPDATE_SERVER_LATEST_URL` / `UPDATE_SERVER_API` 等常量；RPM 构建时带 `plugins.updater.pubkey`（minisign 签名）。
- **通知**：前端 `RemoteAnnouncements.vue` 从 `VITE_AXO_ANNOUNCEMENTS_URL` 或默认的 `https://admin.axlmc.org/api/public/announcements` 拉取远端公告列表（JSON `{ announcements: [...] }`），本地缓存到 localStorage。
- 本地 catalog `apps/app-frontend/src/announcements/catalog.ts` 是随包发布的版本更新日志，不联网。

目标：把「更新」与「远控信息/通知」改为 codeberg 渠道，删掉其他渠道。

---

## 一、软件更新（codeberg releases）

### 1.1 数据源

仓库：`https://codeberg.org/SYSTEM-WIN-ZDY/WispLauncher`

- 查询最新版本：`GET /api/v1/repos/SYSTEM-WIN-ZDY/WispLauncher/releases?limit=1`
- 下载附件：`GET /api/v1/repos/{owner}/{repo}/releases/{id}/assets/{name}`
  或资产直链：`https://codeberg.org/SYSTEM-WIN-ZDY/WispLauncher/attachments/{sha}/{filename}`

### 1.2 各平台资产命名约定（需要你确认）

| 平台 | 资产文件名 | 类型 |
|---|---|---|
| Windows x64 | `WispLauncher-{ver}-windows-x64-setup.exe` | NSIS 安装包 |
| Linux aarch64 | `WispLauncher-{ver}-linux-aarch64.deb` | deb |
| Linux aarch64（备用） | `WispLauncher-{ver}-linux-aarch64.AppImage` | AppImage |
| 签名 | `WispLauncher-{ver}.x64-windows-setup.exe.sig` 等（可选） | minisign |

> 需要你确认：资产是否按上述命名发布？是否保留 minisign 签名校验（pubkey 是否沿用现有 `tauri-updater.conf.json` 里那把公钥）？codeberg 附件是**未签名**的裸文件，若要求签名，需要在发布时额外上传 `.sig` 资产。

### 1.3 更新检查流程（替代 tauri updater）

```
GET /api/v1/repos/.../WispLauncher/releases?limit=1
→ 取 tag_name / name / body / published_at / assets[]
→ 过滤出当前平台 + 当前通道（按资产名里的 channel 段，如 -beta）
→ 版本比较（semver，beta 只对 beta 通道可见）
→ 命中 → 弹出「发现更新」，下载对应资产
```

### 1.4 需要改动

| 文件 | 改动 |
|---|---|
| `apps/app/src/updater_impl.rs` | 删掉 `UPDATE_SERVER_*` 常量；`check_with_updater`/`check_with_updater` 改为调 codeberg API；Windows 用 `.exe` 替换安装，Linux 用 `.deb`（保留 apt 逻辑？见下）；保留 minisign 校验（若启用） |
| `apps/app/tauri-release.conf.json` | 移除 `plugins.updater`（pubkey/endpoints），或改为 codeberg；`features: ["updater"]` 保留 |
| `apps/app/tauri.conf.json` | 同上清理 `plugins.updater` |
| `packages/app-lib/src/util/download/constants.rs` | 更新渠道常量统一指向 codeberg |
| `apps/app/src/api/settings.rs` / 前端 `UpdateSettings.vue` | 「检查更新」命令保持；删掉「其他渠道」入口（如 apt/deb 源、modrinth 等，见 1.5） |

### 1.5 删除的旧渠道（需要你确认是否全删）

当前存在这些，建议保留哪个？

1. `UPDATE_SERVER_LATEST_URL` / `UPDATE_SERVER_API` / `UPDATE_SERVER_BASE`（`update.axlmc.org`）
2. apt/deb 更新（`updater_impl.rs` 的 `is_apt_linux` / `fetch_apt_deb_asset` / Debian 仓库逻辑）
3. `tauri-plugin-updater` 的 minisign 签名校验（codeberg 附件本身不带签名）
4. 前端更新设置里可能有的「自动下载 / 更新通道」选项（保留通道切换？）

---

## 二、远控信息 + 通知（codeberg `Wisp-informations` 仓库）

### 2.1 数据源

仓库：`https://codeberg.org/SYSTEM-WIN-ZDY/Wisp-informations`

- 仓库内容（远控信息）：取默认分支的 raw 文件，例如
  `https://codeberg.org/SYSTEM-WIN-ZDY/Wisp-informations/raw/branch/main/{path}`
- 发布界面（通知 + 远控信息）：`GET /api/v1/repos/SYSTEM-WIN-ZDY/Wisp-informations/releases`
  每条 release 的 `body` / `assets` 里带通知与远控信息

### 2.2 文件格式设计（需要你确认或提替代）

我在仓库根目录放**两个** JSON 文件（raw 直读，无需鉴权，codeberg 支持 raw 端点）：

**① `remote-info.json` —— 远控信息**（仓库内容，实时生效）

```json
{
  "schema": 1,
  "updatedAt": "2026-10-24T12:00:00Z",
  "remoteInfo": {
    "enableUpdateCheck": true,
    "updateChannel": "release",
    "announcementPolicy": "show",
    "links": {
      "community": "https://codeberg.org/SYSTEM-WIN-ZDY/WispLauncher",
      "docs": "https://codeberg.org/SYSTEM-WIN-ZDY/Wisp-informations"
    },
    "flags": {
      "enableTerraCotta": false,
      "enableQuickPlay": true
    }
  }
}
```

**② 通知**（走 release 的 `body`，结构化）—— 每个 release 的 body 为固定 JSON 片段，或单独在仓库里放 `announcements.json`：

```json
{
  "schema": 1,
  "announcements": [
    {
      "id": "2026-10-24-1",
      "title": "WispLauncher 更新说明",
      "summary": "本次包含若干修复",
      "content": "支持新功能 …",
      "type": "notification",
      "priority": "normal",
      "publishedAt": "2026-10-24T12:00:00Z",
      "endsAt": null,
      "actionUrl": "https://codeberg.org/SYSTEM-WIN-ZDY/WispLauncher/releases",
      "actionLabel": "查看发布"
    }
  ]
}
```

> 说明：codeberg 仓库的 raw 端点对**公开仓库**免鉴权即可读取。若 `Wisp-informations` 是私有仓库，则需要改走 release 的 HTML/`api/v1/.../releases`（公开 release 才免鉴权），或加一个 codeberg 的 personal access token 到构建/远端。
>
> 需要你确认：
> 1. `Wisp-informations` 仓库当前是**空**的（contents 返回 `[]`），是否要我现在帮你初始化这两个文件？还是你已有约定格式？
> 2. 「远控信息」具体要控制哪些行为？我上面列的 `enableUpdateCheck / updateChannel / announcementPolicy / links / flags` 是猜测，请按你要的字段增删。
> 3. 通知与远控信息都要从该仓库取：**仓库内容**放 `remote-info.json`（远控），**发布 release** 放通知？还是全部放仓库里的 `announcements.json`？

### 2.3 需要改动

| 文件 | 改动 |
|---|---|
| `apps/app-frontend/src/helpers/remote-announcements.ts` | 数据源 URL 改为 codeberg raw（`announcements.json` + `remote-info.json`） |
| `apps/app-frontend/src/components/ui/RemoteAnnouncements.vue` | `endpoint` 改为 codeberg；新增读取 `remote-info.json` 并应用远控标志 |
| 新增 `apps/app-frontend/src/helpers/remote-info.ts`（建议） | 拉取并解析 `remote-info.json`，分发到各设置项 |
| `packages/app-lib/src/brand.rs` | 远端默认 URL 常量改为 codeberg |

---

## 三、需要你确认的清单

1. **更新资产命名**（1.2 表格）—— 按上面命名，还是你有现成的发布规范？
2. **是否保留 minisign 签名校验**（codeberg 附件未签名）？保留则需发布时附 `.sig`。
3. **删除的旧渠道**（1.5）—— 全部删，还是保留 apt？
4. **`Wisp-informations` 仓库**是否要我现在初始化 `remote-info.json` / `announcements.json`？格式（2.2）是否 OK，要增删哪些远控字段？
5. 通知/远控信息**拉取时机**：应用启动时拉一次 + 手动刷新？（沿用现有 1 天 localStorage 缓存即可？）

确认后我就按上面动手开发。
