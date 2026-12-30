# 第三方声明与致谢

[Asarua/hw-share](https://github.com/Asarua/hw-share) 是 Fenxiang 的独立衍生版本。以下分别说明直接继承的代码、上游列出的协议参考和本分支引入的依赖。项目名称、商标及版权归各自权利人所有。

## 1. 直接上游

**[ahuaiab/fenxiang](https://github.com/ahuaiab/fenxiang)** · [v0.3.7 源码基线](https://github.com/ahuaiab/fenxiang/tree/fd4b706606dd5e3889398a71b9822197b93ca612)

Copyright (c) 2026 Fenxiang Contributors

本仓库继承上游的 `Fenxiang.App`、`Fenxiang.Core`、`Fenxiang.Radio`、`Fenxiang.Tests` 和相关文档。在此基础上修改了收发确认、设备选择、服务控制与托盘行为，并新增 `Fenxiang.Bridge` 和 `tauri-app`。这些改动由本分支维护。

上游的 [原始许可](LICENSES/Fenxiang-LICENSE.txt) 包含 MIT 正文和单独的非商业使用声明。另见[上游第三方说明](https://github.com/ahuaiab/fenxiang/blob/fd4b706606dd5e3889398a71b9822197b93ca612/THIRD_PARTY_NOTICES.md)。本仓库的适用范围见 [LICENSE](LICENSE)。

## 2. StarRiver 局域网互操作

### [SoulLinkIly/HiShare](https://github.com/SoulLinkIly/HiShare)

Required Notice: Copyright (c) 2026 LCH (https://github.com/SoulLinkIly/HiShare)

上游将 HiShare 列为局域网高速传输协议参考，明确将 `Fenxiang.Core/StarRiver/` 纳入非商业限制。该目录包括 `NetworkFilter.cs`、`StarRiverCrypto.cs`、`StarRiverDiscovery.cs` 和 `StarRiverEngine.cs`。

- 许可证为 [PolyForm Noncommercial License 1.0.0](https://polyformproject.org/licenses/noncommercial/1.0.0)。[随附原文](LICENSES/HiShare-LICENSE.md) 保留了原作者指定的署名。
- Tauri 桌面版通过 `fenxiang-bridge` 使用该模块。Windows 服务版通过 `Fenxiang.Core` 使用该模块。分成两个进程或关闭界面开关均未移除受限组件。
- 分发包含该模块的版本时，请保留原许可证全文与上方 `Required Notice:` 行。有关其他用途和授权联系方式，请查阅 [HiShare 的 NOTICE](https://github.com/SoulLinkIly/HiShare/blob/main/NOTICE.md)。

### [NaiDao233/Flow-PCManager-1.1](https://github.com/NaiDao233/Flow-PCManager-1.1)

上游列出的 C# / .NET 8 协议移植参考为 [`src/starriver-share`](https://github.com/NaiDao233/Flow-PCManager-1.1/tree/main/src/starriver-share)。Flow 的[仓库说明](https://github.com/NaiDao233/Flow-PCManager-1.1#readme)将主体代码列为 AGPL-3.0，另将该独立模块列为仅限个人非商业学习研究。该模块的[许可说明](https://github.com/NaiDao233/Flow-PCManager-1.1/blob/main/src/starriver-share/README.md)同时列出 HiShare 和 PolyForm Noncommercial 1.0.0。此处记录的是上游列出的模块参考关系。

## 3. 协议与规范参考

下表记录源代码注释中提及的互操作目标及公开规范。列出这些参考资料不代表相关项目为本仓库背书。

| 参考 | 用途 |
| --- | --- |
| [OpenHarmony communication_dsoftbus](https://github.com/openharmony/communication_dsoftbus) 与 NStackX | SoftBus 帧格式、局域网发现及 DFile 传输格式 |
| [Android Open Source Project · Bluetooth HCI](https://source.android.com/docs/core/connect/bluetooth/hci_requirements) | Windows 无线电组件中的 BLE 多广播扩展 |
| [RFC 7252](https://www.rfc-editor.org/rfc/rfc7252) | CoAP 消息格式 |
| [RFC 8439](https://www.rfc-editor.org/rfc/rfc8439) | StarRiver 组件中的 ChaCha20 和 Poly1305 规范 |

上游 `NetworkFilter.cs` 注释另提到 HwPcMod 的 `net_guard` 规则。部分 `Fenxiang.Core/Protocol/` 文件提到 Python 参考实现。现有记录不足以确定其独立仓库与授权版本，因此不另行推定作者或许可。

## 4. 桌面客户端依赖

| 组件 | 主要用途 | 上游许可 |
| --- | --- | --- |
| [Tauri 2](https://github.com/tauri-apps/tauri) 与 [官方插件](https://github.com/tauri-apps/plugins-workspace) | 桌面运行时、窗口、托盘、对话框、打开目录与单实例 | MIT 或 Apache-2.0 |
| [React、React DOM、Scheduler](https://github.com/facebook/react) | 前端界面与调度 | MIT |
| [Lucide](https://github.com/lucide-icons/lucide) 与 [Feather](https://github.com/feathericons/feather) | 界面图标 | Lucide 部分为 ISC，源自 Feather 的部分为 MIT |
| [Serde](https://github.com/serde-rs/serde)、[serde_json](https://github.com/serde-rs/json)、[tempfile](https://github.com/Stebalien/tempfile) | 消息序列化和偏好文件写入 | MIT 或 Apache-2.0 |
| [.NET Runtime](https://github.com/dotnet/runtime) | 自包含的局域网协议进程 | MIT 及运行时附带的第三方声明 |

版本以源码仓库中的 `tauri-app/package-lock.json` 和 `tauri-app/src-tauri/Cargo.lock` 为准。开发工具与各平台的间接依赖各有许可。上述表格仅列主要组件。

本次 Windows x64 构建的[依赖许可汇编](LICENSES/desktop-dependencies.txt)保留了对应原文，包括 Lucide 与 Feather 的两段许可。自包含协议组件使用的 .NET 运行时另附 [MIT 许可](LICENSES/dotnet-LICENSE.txt) 和 [第三方声明](LICENSES/dotnet-THIRD-PARTY-NOTICES.txt)。

未修改的 Rust 依赖可从 [crates.io](https://crates.io/) 按包名和锁定版本取得源码。采用 MPL-2.0 的组件可按对应版本从下列项目页下载。

[cssparser 0.38.0](https://crates.io/crates/cssparser/0.38.0)、[cssparser-macros 0.7.1](https://crates.io/crates/cssparser-macros/0.7.1)、[dtoa-short 0.3.5](https://crates.io/crates/dtoa-short/0.3.5)、[option-ext 0.2.0](https://crates.io/crates/option-ext/0.2.0)、[selectors 0.41.0](https://crates.io/crates/selectors/0.41.0)。

## 5. 分发时请保留

保留根目录的 [LICENSE](LICENSE)、本文件和 [LICENSES](LICENSES/) 中适用于所发版本的版权、许可和必要声明。更新依赖、切换平台或重新打包时，按实际包含的代码和运行时复核相应条款。独立项目或规范的署名不会赋予额外使用权。
