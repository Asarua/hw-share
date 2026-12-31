# <img src="brand.svg" width="36" alt=""> HW Share · 文件互传

在同一局域网内发现设备，手动选择接收方，再发送文件。每一批来件都需要单独确认，30 秒内未确认会自动拒收。

[下载最新版](https://github.com/Asarua/hw-share/releases/latest) · [快速上手](#快速上手) · [平台支持](#平台支持) · [开发与构建](docs/development.md) · [安全与隐私](SECURITY.md) · [参考项目](#参考项目) · [许可范围](#许可范围)

> [!IMPORTANT]
> 本项目公开源码供个人学习、研究和非商业交流。主体代码采用 MIT 许可，**含 StarRiver 模块的完整版本仅限非商业用途**。请保留[分模块许可](LICENSE)、[第三方声明](THIRD_PARTY_NOTICES.md)与[许可原文](LICENSES/)。

<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="docs/images/desktop-dark.png">
    <img src="docs/images/desktop.png" width="74%" alt="桌面端在左侧雷达中选择附近设备，在右侧核对接收方和待发文件">
  </picture>
  <img src="docs/images/mobile.png" width="23%" alt="移动端纵向排列设备和文件，底部提供页面导航">
</p>

<p align="center"><sub>桌面与移动布局预览。设备和文件使用模拟数据。</sub></p>

## 快速上手

从 [GitHub Releases](https://github.com/Asarua/hw-share/releases) 下载对应平台的安装包，用同一版本的 `SHA256SUMS.txt` 校验文件。Windows 和 Linux 提供 x64、ARM64 版本，macOS 提供 Intel 和 Apple 芯片版本。iOS ARM64 的 IPA 仍需开发者签名后测试。

**Android 手机优先下载以 `android-arm64.apk` 结尾的文件。** 从 v0.2.3 起，Release 中的 APK 已签名，可直接安装。使用 x86 设备或模拟器时，根据架构选择 `android-x86.apk`（32 位）或 `android-x86_64.apk`（64 位）。v0.2.2 发布的 APK 和从 Actions 下载的 APK 仍未签名。

后续版本沿用同一签名，可覆盖更新。如果之前安装过自行签名的版本或调试版，遇到签名冲突，请先在旧版「偏好设置 → 收件箱」用「另存为」导出文件，确认备份可用后再决定是否卸载。详见[Android 签名与更新](docs/development.md#android-签名与更新)。

当前源码构建的 macOS 应用使用 [Ad-Hoc 签名](https://v2.tauri.app/distribute/sign/macos/#ad-hoc-signing)保护应用包完整性，未经 Apple Developer ID 签名或公证，首次打开时仍可能被系统拦截。请核对下载来源和校验值，并参考 [Apple 的安全提示](https://support.apple.com/zh-cn/102445)。Windows 安装包未配置开发者签名。

HW Share 使用 StarRiver / DFile 进行局域网互传。两端需要运行兼容的客户端，并允许局域网访问。

1. **开启共享。** 每次启动应用时共享都处于关闭状态，即使上次关机前正在共享。可先在「偏好设置」更改设备名称，再手动打开「局域网共享」。对方也需要开启共享。
2. **选定设备。** 在「附近设备」中点选接收方。同名设备请与对方核对地址。刷新、设备离线或地址变更后，需要重新选择。
3. **添加文件。** 点「选择文件」，桌面端也可以拖入普通文件。核对目标和文件清单后，点「发送文件」。桌面端添加大文件时需要时间校验内容。源文件修改后，请重新选择该文件。
4. **确认收件。** 接收方核对发送者、文件数量和总大小，选择「接收」或「拒绝」。邀请中可能不包含文件名。

桌面端默认将文件保存在下载目录下的 `HW Share` 文件夹。关闭共享后可更改接收目录。移动端请在「偏好设置 → 收件箱」中查看收到的文件，点击「另存为」可导出到系统文件夹。收发时请保持应用在前台。

**从旧版切换**　HW Share 使用独立的应用标识。旧版偏好设置、设备身份和收件箱不会自动迁移。请先在旧版导出需要保留的移动端文件，关闭旧版共享，再在 HW Share 中设置设备名称和接收位置。

**Windows 右键发送**　使用安装版时，在资源管理器中选中一个或多个本机普通文件，右键选择「用 HW Share 发送」。Windows 11 可在「显示更多选项」中找到它。应用会打开或唤醒主窗口，将可读取的文件加入待发列表，并提示跳过的文件数量。等待「正在添加文件」提示消失后，请核对列表，再手动开启共享、选择设备并点击「发送文件」。便携版不注册菜单。

**桌面操作**　拖动顶栏空白处可移动窗口，双击可最大化或还原。发现设备后，可在「附近设备」右上角切换雷达和列表。超过 4 台时自动使用列表。界面跟随系统切换浅色和深色模式。

**使用系统托盘**　在支持托盘的桌面上，可在「偏好设置」中切换「启用系统托盘」。启用后，关闭窗口会将应用隐藏到托盘，已开启的共享仍然有效。要停止收发，请关闭共享或从托盘菜单退出应用。关闭托盘功能后，关闭窗口会退出应用。

**登录时自动启动**　在桌面端的「偏好设置」中打开「登录时自动启动」，下次登录系统时生效。默认关闭。启用托盘后，应用会直接进入托盘，手动打开应用即可显示主窗口。托盘关闭或不可用时，登录后会直接显示主窗口。登录启动后也需要从主窗口或托盘手动开启共享。使用便携版时，请先将程序放到固定位置，移动前先关闭自动启动。

**找不到设备？** 请确认两端位于同一 IPv4 子网，路由器未启用客户端隔离，且系统允许该应用在可信网络使用 UDP 和 TCP `5684`。传输时还需要建立临时 TCP 连接。如果旧版程序仍在使用该端口，请先停止旧版，再重新开启共享。

## 平台支持

桌面与移动端共用 Rust 编写的业务核心和传输协议。Windows、macOS、Linux、Android 和 iOS 通过 Tauri 2 接入系统能力。OpenHarmony 通过 ArkTS 和 N-API 调用同一份 [Rust 业务核心和传输协议](docs/development.md#共用业务与平台接口)，在 ArkWeb 加载本地 React 移动界面。当前版本专注局域网传输，已移除旧版 Windows 服务、蓝牙发现和 Wi-Fi Direct。

| 平台 | 界面与系统能力 | 使用条件 |
| --- | --- | --- |
| Windows | 内嵌窗口按钮、拖放、安装版右键发送、可选托盘 | 需要 WebView2 |
| macOS | 原生窗口按钮、拖放、可选托盘 | 允许本地网络访问 |
| Linux | 内嵌窗口按钮、拖放、可选托盘 | 托盘可用性取决于桌面环境和 AppIndicator 支持 |
| Android | 底部导航、系统选文件、应用内收件 | 需要网络权限和前台运行 |
| iOS | 底部导航、系统选文件、应用内收件 | 需要本地网络授权和包含组播权限的签名配置 |
| [OpenHarmony](docs/openharmony.md)（实验性） | 手机与平板布局、系统文件选择、应用内收件与另存为 | API 12，ARM64、ARMv7、x86_64、RISC-V 64 和 LoongArch64 各有独立 HAP，需签名并保持前台运行 |

移动端的权限、文件选择和设备互传仍需真机验证。配置步骤见[移动端开发](docs/development.md#移动端开发)。

## 隐私与反馈

共享开启后，同一网络中的设备可能看到本机名称、地址和稳定的协议标识。设备名称可以重复，发现信息也可能被仿冒。只在可信网络开启共享，发送前请与接收方核对身份。

传输记录只保留本次运行最近 100 条，可以手动清空。反馈问题请提供版本、平台及复现步骤，移除真实文件名、设备地址、私钥和未脱敏的日志。安全问题请参阅 [SECURITY.md](SECURITY.md)。

## 从源码构建

安装稳定版 Rust、Node.js 22.12 或更高版本、pnpm 12.31.0 和 [Tauri 平台依赖](https://v2.tauri.app/start/prerequisites/)，在仓库根目录运行以下命令。

```sh
pnpm install --frozen-lockfile
pnpm run desktop
```

退出开发程序后，可运行 `pnpm run package` 生成本机安装包。OpenHarmony 使用独立的 [Stage 工程](src-openharmony/) 和 [构建步骤](docs/openharmony.md)。GitHub Actions 在 Ubuntu 24.04 上分架构打包，首次发布含此改动的新版本时会附上五个未签名的 HAP。前端测试、Rust 测试、平台接口和移动构建说明见[开发指南](docs/development.md)。

## 参考项目

本项目是 [ahuaiab/fenxiang](https://github.com/ahuaiab/fenxiang) 的独立衍生版本。项目与华为及其他设备厂商没有隶属、合作或背书关系。文中产品名称仅用于说明兼容性，商标归各自权利人所有。感谢下列项目的作者与贡献者。

| 项目 | 参考范围 |
| --- | --- |
| [ahuaiab/fenxiang](https://github.com/ahuaiab/fenxiang/tree/fd4b706606dd5e3889398a71b9822197b93ca612) | 直接上游，基于 v0.3.7 的 `fd4b706` 继续开发。Rust 传输模块沿用了上游的局域网协议格式和交互流程 |
| [SoulLinkIly/HiShare](https://github.com/SoulLinkIly/HiShare) | StarRiver 局域网互操作协议参考，作者 LCH |
| [NaiDao233/Flow-PCManager-1.1](https://github.com/NaiDao233/Flow-PCManager-1.1/tree/main/src/starriver-share) | 上游列出的协议移植参考，具体为 `src/starriver-share` 模块 |

## 许可范围

- **MIT 部分**　除受限模块和另有声明的第三方内容外，项目代码采用 [MIT License](LICENSE)。复制或分发全部或实质性部分时，应保留版权与许可声明。
- **StarRiver 模块**　[`crates/hw-share-protocol/src/lan/`](crates/hw-share-protocol/src/lan/) 沿用上游的 [PolyForm Noncommercial 1.0.0](LICENSES/HiShare-LICENSE.md) 非商业使用限制。
- **完整版本**　按上游声明，包含上述模块的版本仅限个人学习和开源非商业用途使用与分发。商业使用前需移除或独立替换受限模块，或取得相关权利人的商业授权。关闭共享开关不会移除模块。

分发源码或安装包时，请随附 [LICENSE](LICENSE)、[第三方声明](THIRD_PARTY_NOTICES.md) 和 [LICENSES](LICENSES/) 中的相关原文，保留作者署名和 `Required Notice:` 声明。依赖及许可证更新方式见[开发指南](docs/development.md#依赖许可与分发检查)。
