# Copying guidelines

Packages retain their respective upstream licenses. Axolotl's desktop packages are GPL-3.0-only and include package-level copying notices.

Modrinth trademarks, logos, cover images, and other restricted branding are not part of the Axolotl Launcher brand and must not be reintroduced by upstream synchronization.

Axolotl Launcher, its independent brand assets, and Garbage Human Studio attribution are maintained separately from the upstream project.

The desktop launcher's Chinese content search includes an unmodified `WikiEntries.txt` snapshot from Plain Craft Launcher commit `fd7b722346523d9574678a8a4a02928d31cd1e0c`. Plain Craft Launcher is copyright Chengdu Gua Pi Long Technology Co., Ltd. and distributed under the [PCL Limited Distribution License](https://github.com/Meloong-Git/PCL/blob/fd7b722346523d9574678a8a4a02928d31cd1e0c/LICENCE). The snapshot contains Chinese project-name information contributed by [MC Encyclopedia](https://www.mcmod.cn/).

The UI package's log viewer is adapted from [LogShare-Web-UI](https://github.com/NingZeStudio/LogShare-Web-UI), Copyright (c) 2024 LogShare.CN Team, distributed under the MIT License; see `packages/ui/COPYING.md` and [third-party/licenses/MIT.txt](third-party/licenses/MIT.txt) for details.

The desktop launcher's LogAgent is adapted with authorization from [LogShare](https://github.com/anylyralabs/LogShare); see [apps/app-frontend/COPYING.md](apps/app-frontend/COPYING.md#local-logagent-attribution) for details.

## MCTier protocol compatibility

The multiplayer room transport under `packages/app-lib/src/api/mctier/` implements the publicly documented MCTier signaling protocol v3 (message inventory at `shared/signaling-protocol.json`, P-256 challenge-response identity) independently, for the purpose of interoperability between Wisp rooms and MCTier lobbies. No MCTier source code is copied. MCTier is developed by 青云制作_彭明航 (MCTier Team) at [github.com/pmh1314520/MCTier](https://github.com/pmh1314520/MCTier); its own code is distributed under a custom source-available, non-commercial license, while its bundled third-party components (including EasyTier, LGPL-3.0) carry their own licenses. Wisp's implementation covers only protocol-compatible signaling and contains none of MCTier's proprietary or third-party code.
