# 第三方声明与致谢

[HW Share](https://github.com/Asarua/hw-share) 是 Fenxiang 的独立衍生版本。以下分别说明直接继承的代码、上游列出的协议参考和本分支引入的依赖。项目名称、商标及版权归各自权利人所有。

## 1. 直接上游

**[ahuaiab/fenxiang](https://github.com/ahuaiab/fenxiang)** · [v0.3.7 源码基线](https://github.com/ahuaiab/fenxiang/tree/fd4b706606dd5e3889398a71b9822197b93ca612)

Copyright (c) 2026 Fenxiang Contributors

本仓库以该版本的局域网协议实现为基础，将设备发现、握手和文件收发移植到 Rust，保留了 StarRiver 协议格式和非商业限制。桌面端和移动端共用 Tauri 客户端、设备选择与确认机制、会话管理和传输代码。

上游的 [原始许可](LICENSES/Fenxiang-LICENSE.txt) 包含 MIT 正文和单独的非商业使用声明。另见[上游第三方说明](https://github.com/ahuaiab/fenxiang/blob/fd4b706606dd5e3889398a71b9822197b93ca612/THIRD_PARTY_NOTICES.md)。本仓库的适用范围见 [LICENSE](LICENSE)。

## 2. StarRiver 局域网互操作

### [SoulLinkIly/HiShare](https://github.com/SoulLinkIly/HiShare)

Required Notice: Copyright (c) 2026 LCH (https://github.com/SoulLinkIly/HiShare)

上游将 HiShare 列为局域网高速传输协议参考。原 StarRiver 模块在本项目中的对应目录为 [crates/hw-share-protocol/src/lan/](crates/hw-share-protocol/src/lan/)，包含设备发现、会话、协议编解码与 DFile 文件收发。

- 许可证为 [PolyForm Noncommercial License 1.0.0](https://polyformproject.org/licenses/noncommercial/1.0.0)。[随附原文](LICENSES/HiShare-LICENSE.md) 保留了原作者指定的署名。
- 所有包含上述模块的版本沿用原许可限制。仅关闭界面开关不等于移除模块。

- 分发包含该模块的版本时，请保留原许可证全文与上方 `Required Notice:` 行。有关其他用途和授权联系方式，请查阅 [HiShare 的 NOTICE](https://github.com/SoulLinkIly/HiShare/blob/main/NOTICE.md)。

### [NaiDao233/Flow-PCManager-1.1](https://github.com/NaiDao233/Flow-PCManager-1.1)

上游列出的 协议移植参考为 [`src/starriver-share`](https://github.com/NaiDao233/Flow-PCManager-1.1/tree/main/src/starriver-share)。Flow 的[仓库说明](https://github.com/NaiDao233/Flow-PCManager-1.1#readme)将主体代码列为 AGPL-3.0，另将该独立模块列为仅限个人非商业学习研究。该模块的[许可说明](https://github.com/NaiDao233/Flow-PCManager-1.1/blob/main/src/starriver-share/README.md)同时列出 HiShare 和 PolyForm Noncommercial 1.0.0。此处记录的是上游列出的模块参考关系。

## 3. 协议与规范参考

下表记录源代码注释中提及的互操作目标及公开规范。列出这些参考资料不代表相关项目为本仓库背书。

| 参考 | 用途 |
| --- | --- |
| [OpenHarmony communication_dsoftbus](https://github.com/openharmony/communication_dsoftbus) 与 NStackX | SoftBus 帧格式、局域网发现及 DFile 传输格式 |
| [RFC 7252](https://www.rfc-editor.org/rfc/rfc7252) | CoAP 消息格式 |
| [RFC 8439](https://www.rfc-editor.org/rfc/rfc8439) | StarRiver 组件中的 ChaCha20 和 Poly1305 规范 |

上游局域网接口过滤规则的注释另提到了 HwPcMod 的 `net_guard`。现有记录不足以确认其独立仓库和授权版本。

## 4. 客户端依赖

| 组件 | 主要用途 | 上游许可 |
| --- | --- | --- |
| [Tauri 2](https://github.com/tauri-apps/tauri) 与 [官方插件](https://github.com/tauri-apps/plugins-workspace) | 桌面运行时、窗口、托盘、对话框、打开目录、单实例与登录启动 | MIT 或 Apache-2.0 |
| [Tauri Specta](https://github.com/specta-rs/tauri-specta) | 从 Rust 命令和事件生成 TypeScript 绑定及事件辅助函数 | [MIT](LICENSES/tauri-specta-LICENSE.txt) |
| [ohos-rs](https://github.com/ohos-rs/ohos-rs) | OpenHarmony 的 Rust N-API 绑定与导出宏 | [MIT](LICENSES/ohos-rs-LICENSE.txt) |
| [auto-launch](https://github.com/zzzgydi/auto-launch) | 仅为当前 Windows 用户启用登录启动 | MIT |
| [windows-registry](https://github.com/microsoft/windows-rs) | 移除当前 Windows 用户的登录启动项 | MIT 或 Apache-2.0 |
| [React、React DOM、Scheduler](https://github.com/facebook/react) | 前端界面与调度 | MIT |
| [Lucide](https://github.com/lucide-icons/lucide) 与 [Feather](https://github.com/feathericons/feather) | 界面图标 | Lucide 部分为 ISC，源自 Feather 的部分为 MIT |
| [Serde](https://github.com/serde-rs/serde)、[serde_json](https://github.com/serde-rs/json)、[tempfile](https://github.com/Stebalien/tempfile) | 消息序列化和偏好文件写入 | MIT 或 Apache-2.0 |
| [RustCrypto](https://github.com/RustCrypto) 和 [RSA](https://github.com/RustCrypto/RSA) | 协议加密、消息认证和设备身份 | 按各 crate 的许可 |
| [if-addrs](https://crates.io/crates/if-addrs) 与 [rand](https://crates.io/crates/rand) | 枚举网络接口、随机标识 | 按各 crate 的许可 |
| [jni](https://crates.io/crates/jni) | Android 文档显示名称 | MIT 或 Apache-2.0 |

具体版本由 [pnpm 锁文件](pnpm-lock.yaml)、[共享核心与 OpenHarmony 锁文件](Cargo.lock) 和 [Tauri 锁文件](src-tauri/Cargo.lock) 固定。[跨平台依赖许可汇编](LICENSES/dependencies.txt) 汇总前端生产依赖和两个宿主的 Cargo 常规依赖，含过程宏与不同平台的可选实现。每个平台只使用其中一部分。

### 随构建引入的代码与工具

| 范围 | 来源与声明 |
| --- | --- |
| 前端 | [Vite 与预加载兼容代码](LICENSES/frontend-vite.txt)、[esbuild 运行时辅助代码](LICENSES/frontend-esbuild.txt) |
| Windows | [Microsoft WebView2 Loader](LICENSES/windows-webview2-loader.txt) 静态链接进应用，WebView2 Runtime 另行安装 |
| Windows 安装程序 | [NSIS 与 LZMA](LICENSES/windows-nsis.txt)、[安装器组件](LICENSES/windows-nsis-components.txt)、[Tauri 安装器插件](LICENSES/windows-nsis-tauri-utils.txt) |
| OpenHarmony LoongArch64 | [rustix 1.1.7](https://crates.io/crates/rustix/1.1.7) 采用其 MIT 许可选项，版权与条款见跨平台依赖许可汇编。HW Share 在构建副本的 `src/backend/libc/fs/types.rs` 和 `syscalls.rs` 中将 musl 条件扩展至 OHOS，改动见[构建脚本](scripts/openharmony-rustix.mjs) |
| Apple 平台 | objc2 系列绑定由 Mads Marquart 和项目贡献者维护。其许可和 SDK 说明见跨平台依赖许可汇编及[上游声明](https://github.com/madsmtm/objc2/blob/d7d2fa23ceaa5e6096c923b081040e5d81b3b9df/LICENSE.md) |

未修改的 Rust 依赖可从 [crates.io](https://crates.io/) 按包名和锁定版本取得源码。采用 MPL-2.0 的组件可按对应版本从下列项目页下载。

[cssparser 0.38.0](https://crates.io/crates/cssparser/0.38.0)、[cssparser-macros 0.7.1](https://crates.io/crates/cssparser-macros/0.7.1)、[dtoa-short 0.3.5](https://crates.io/crates/dtoa-short/0.3.5)、[option-ext 0.2.0](https://crates.io/crates/option-ext/0.2.0)、[selectors 0.41.0](https://crates.io/crates/selectors/0.41.0)。

## 5. 分发时请保留

保留根目录的 [LICENSE](LICENSE)、本文件和 [LICENSES](LICENSES/) 中适用于所发版本的版权、许可和必要声明。更新依赖、切换平台或重新打包时，按实际包含的代码和运行时复核相应条款。独立项目或规范的署名不会赋予额外使用权。
