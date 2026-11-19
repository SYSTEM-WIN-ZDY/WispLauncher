<div align="center">
  <img src="./apps/app/icons/128x128.png" width="128" height="128" alt="WispLauncher Logo" />
  <h1>WispLauncher</h1>
  <p><strong>次世代 Minecraft 桌面客户端，全能、美观、全平台覆盖。</strong></p>

  <p>
    <a href="https://codeberg.org/SYSTEM-WIN-ZDY/Wisp">
      <img src="https://img.shields.io/badge/Codeberg-SYSTEM--WIN--ZDY%2FWisp-2185D0.svg?style=for-the-badge&logo=codeberg" alt="Codeberg" />
    </a>
    <a href="COPYING.md">
      <img src="https://img.shields.io/badge/License-GPL_3.0-blue.svg?style=for-the-badge" alt="License" />
    </a>
  </p>

  <p>
    <a href="https://codeberg.org/SYSTEM-WIN-ZDY/Wisp">源码仓库</a> ｜
    <a href="https://codeberg.org/SYSTEM-WIN-ZDY/Wisp/releases/latest">下载最新版</a> ｜
    <a href="CONTRIBUTING.md">参与贡献</a>
    ｜ <a href="CODE_OF_CONDUCT.md">行为准则</a>
  </p>
</div>

---

**WispLauncher** 是一款免费、开源、跨平台的 Minecraft Java 版第三方启动器，支持在一个客户端中搜索、安装和更新来自 Modrinth 与 CurseForge 的模组、整合包、资源包和光影，并提供实例管理、多种账户认证、个性化外观与实验室工具。

本项目基于 [Modrinth App](https://github.com/modrinth/code) 构建，移除了不适用于本项目的商业化模块，专注于提供纯净、无广告的桌面启动体验。

_(注：本项目是调用 Modrinth 公开 API 的独立客户端，与 Rinth, Inc. 无任何关联。)_

## 核心优势

- **真跨平台体验**：告别繁琐的环境配置，原生支持 Windows、macOS（完美兼容 Intel 与 Apple Silicon）及各类主流 Linux 发行版。
- **现代化内容生态**：集成 Modrinth 和 CurseForge，可在启动器中一键浏览。游戏实例、整合包、模组、资源包及光影均可一键安装与升级，彻底告别手动管理依赖的痛苦。
- **高度定制化**：无论是主题色调、背景图片，还是离线皮肤，核心功能与视觉展现均由你自由支配。
- **All in one 全新体验**：启动器内置 “实验室” 功能，囊括种子地图、投影工坊等海量使用工具，带来全新原生轮椅体验。

## 下载与安装

请前往 [Codeberg Releases](https://codeberg.org/SYSTEM-WIN-ZDY/Wisp/releases/latest) 下载适合你操作系统的最新安装包。
已安装的用户每次均可通过内置的 Tauri 签名校验机制，自动在后台完成更新，无需手动下载安装更新。

| 系统平台                | 推荐下载文件                              |
| ----------------------- | ----------------------------------------- |
| **Windows** (10/11 x64) | 下载 `.exe` (NSIS) 安装程序               |
| **macOS**               | 下载 `通用 .dmg` 镜像文件                 |
| **Linux** (x64)         | 提供 `.AppImage`，`.deb`，`.rpm` 多种格式 |

<details>
<summary><b>Linux 包管理器快捷安装指令</b></summary>
<br>

**Arch Linux (AUR)**：

```bash
# 源码构建版
yay -S wisp-launcher

# 预编译二进制版
yay -S wisp-launcher-bin
```

**使用 Nix(启用Flake功能) 的任意发行版**：

> 小提示：
> 由于 WispLauncher 的主分支代码更新较快，可以在下面用到的网址后面加上`/?`和参数来锁定，以免过于频繁地更新。多个参数用`&`连接。
>
> - 使用`shallow=1`避免克隆历史代码 \
>   `git+https://codeberg.org/SYSTEM-WIN-ZDY/Wisp/?shallow=1`
> - 使用`ref=`指定分支（例如`main`分支）\
>   `git+https://codeberg.org/SYSTEM-WIN-ZDY/Wisp/?ref=main`
> - 使用`ref=`指定版本标签（例如`v0.0.1-beta1`）\
>   `git+https://codeberg.org/SYSTEM-WIN-ZDY/Wisp/?ref=refs/tags/v0.0.1-beta1`

```bash
nix profile add 'git+https://codeberg.org/SYSTEM-WIN-ZDY/Wisp'
```

**使用 Home-Manager 的任意发行版**

将此 Flake 加入你的 `flake.nix`

```nix
# flake.nix
{
  inputs = {
    # nixpkgs home-manager 等其他输入...
    wisp-launcher = {
      url = "git+https://codeberg.org/SYSTEM-WIN-ZDY/Wisp";
    # inputs.nixpkgs.follows = "nixpkgs";
    # ↑ 通常不建议跟随本地nixpkgs，因为nixpkgs版本不一致会难以命中缓存、从下载缓存回退成本地编译。
    };
  };
  outputs = { wisp-launcher, <其他输入>, ... }: {
    homeConfigurations = {
      <用户名> = home-manager.lib.homeManagerConfiguration {
        modules = [
          home.nix
          wisp-launcher.homeModules
          # 其他模块
        ];
      };
    };
  };
}
```

然后在 `home.nix` 中配置

```nix
# home.nix
{
  programs.wisp-launcher = {
    enable = true;
  };
}
```

可选属性

| 键        | 类型    | 默认值  | 说明                                                                                                                               |
| --------- | ------- | ------- | ---------------------------------------------------------------------------------------------------------------------------------- |
| enable    | `bool`  | `false` | 设置为`true`以启用 WispLauncher。                                                                                                  |
| launchEnv | `attrs` | `{ }`   | WispLauncher 启动时额外的环境变量。例如`{ HELLO = 1; world = "two"; }`能为 WispLauncher 设置额外的环境变量`HELLO=1`和`world=two`。 |

</details>

## 参与项目开发

WispLauncher 的进步离不开社区的反馈与贡献。
如果遇到 Bug 或有新的功能点子，欢迎提交 Issue。如需搭建本地开发环境或查阅打包发布规范，请阅读详细的 [贡献指南 (CONTRIBUTING.md)](CONTRIBUTING.md)。
参与社区和贡献代码前，也请先阅读[行为准则 (CODE_OF_CONDUCT.md)](CODE_OF_CONDUCT.md)。

---
