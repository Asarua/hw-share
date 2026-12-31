# HW Share 0.1.2 开发指南

[项目首页](../README.md) · [安全与隐私](../SECURITY.md) · [许可范围](../LICENSE) · [第三方声明](../THIRD_PARTY_NOTICES.md)

项目根目录是 Tauri 2 工作区。React 与 TypeScript 负责展示，Rust 在应用进程内完成设备发现、握手、收发和用户确认。桌面端与移动端使用同一个业务核心和局域网传输实现。StarRiver 模块的许可范围见[项目许可](../LICENSE)。

## 项目标识

| 用途 | 名称 |
| --- | --- |
| 应用显示名 | HW Share |
| 前端包、Cargo 包和可执行文件 | `hw-share` |
| Rust 库 | `hw_share_lib` |
| 应用标识 | `com.asarua.hw-share` |

前端和 Rust 使用相同的包名作为 Tauri 事件名。应用显示名由 [Tauri 配置](../src-tauri/tauri.conf.json) 提供，用于界面、托盘、默认设备名和默认下载子目录。

## 桌面开发

安装稳定版 Rust、Node.js 22.12 或更高版本及 pnpm 12.31.0。按 [Tauri 环境准备指南](https://v2.tauri.app/start/prerequisites/) 安装目标平台的编译工具和系统库。Windows 需要 Microsoft C++ Build Tools 和 WebView2，macOS 需要 Xcode 开发工具，Linux 需要 WebKitGTK 4.1 等开发库。

项目在 [package.json](../package.json) 中指定 pnpm 版本。已安装 Corepack 的开发环境可通过 `corepack enable pnpm` 启用。前端依赖以 [pnpm-lock.yaml](../pnpm-lock.yaml) 为准，Rust 依赖由 Cargo 管理。

在仓库根目录安装锁定的前端依赖并启动开发窗口。

```sh
pnpm install --frozen-lockfile
pnpm run desktop
```

`pnpm run desktop` 会启动 Vite 和 Tauri 开发窗口。仅预览界面可运行 `pnpm run dev`。浏览器预览无法验证原生选文件、系统托盘、局域网发现或文件传输。

### 桌面登录启动

主窗口通过 Tauri 命令 `autostart` 查询或切换系统登录项。设置页打开或窗口重新获得焦点时会回读状态。`preferences.json` 不保存这项设置。移动端不注册该命令。

[登录启动适配器](../src-tauri/src/desktop/login.rs) 使用 [Tauri 自启动插件](https://v2.tauri.app/plugin/autostart/)。Windows 写入时使用插件底层的 `auto-launch` 并指定 `CurrentUser`，关闭时也只移除当前用户的启动项。启动参数 `--autostart` 由原生端固定，界面只能传入布尔值。

退出运行中的实例后，可给已构建的桌面程序传入 `--autostart` 模拟登录启动。启用托盘时应只显示托盘图标，关闭托盘时应打开主窗口。两种情况下共享都应保持关闭。该参数本身不会注册启动项。

### 检查与打包

退出开发窗口，再按需运行以下命令。

```sh
pnpm run check
pnpm run build
cargo test --manifest-path src-tauri/Cargo.toml --locked
pnpm run package
```

| 命令 | 范围 |
| --- | --- |
| `pnpm run check` | TypeScript 类型检查和 Vitest 测试 |
| `pnpm run build` | 类型检查及生产页面构建，输出到 `dist/web/` |
| `cargo test --manifest-path src-tauri/Cargo.toml --locked` | 运行 Rust 测试，使用仓库中的 Cargo 锁文件 |
| `pnpm run package` | Tauri 自动构建前端和当前平台的原生应用 |

桌面安装包默认位于 `src-tauri/target/release/bundle/`。平台配置分别指定 [Windows NSIS](../src-tauri/tauri.windows.conf.json)、[macOS APP 与 DMG](../src-tauri/tauri.macos.conf.json) 和 [Linux DEB 与 AppImage](../src-tauri/tauri.linux.conf.json)。请在对应平台验证安装、权限、托盘和实际收发。对外分发前检查签名及随包的 [LICENSE](../LICENSE)、[THIRD_PARTY_NOTICES.md](../THIRD_PARTY_NOTICES.md) 和 [LICENSES](../LICENSES/)。

更新前端依赖时，使用 `pnpm add` 或 `pnpm remove`，将更新后的依赖声明和锁文件一起提交。依赖的安装脚本在 [pnpm-workspace.yaml](../pnpm-workspace.yaml) 中按需授权。

### 自动发布

[构建与发布工作流](../.github/workflows/tauri-desktop.yml) 在推送到 `main`、打开或更新 PR 以及手动运行时构建十个目标。只有推送到 `main` 会尝试发布。

1. 发布新版本时，将 [package.json](../package.json)、[Tauri 配置](../src-tauri/tauri.conf.json) 和 [Cargo.toml](../src-tauri/Cargo.toml) 中的应用版本设为同一稳定版本号，例如 `0.1.2`。运行 `cargo metadata --manifest-path src-tauri/Cargo.toml --format-version 1` 更新 [Cargo.lock](../src-tauri/Cargo.lock)。一起提交并推送到 `main`，无需手动创建标签或 Release。
2. 六个桌面目标运行测试并打包，四个移动目标在临时工作区初始化原生工程，分别编译 Android ARM64、x86、x86_64 的 APK 和 iOS ARM64 的 IPA。十个构建任务全部成功后，发布任务检查本次提交是否仍是 `main` 最新提交，以及版本是否已经发布。已经发布过的版本会保留原文件，普通推送仍可在 Actions 下载本轮构建。
3. 发布任务按平台及架构收集 16 个文件，生成 `SHA256SUMS.txt`，使用本次提交创建 `v<版本号>` 标签，上传完成后发布到 [GitHub Releases](https://github.com/Asarua/hw-share/releases)。仅发布任务有 `contents: write` 权限，使用 GitHub 自动提供的令牌，无需另存个人令牌。

Windows x64 和 ARM64 分别在 `windows-2022` 和 `windows-11-arm` 上原生构建，均生成 NSIS 安装程序和便携 ZIP。工作流校验 `hw-share.exe` 的 PE 架构。[Tauri 的 ARM64 版 NSIS 安装器](https://v2.tauri.app/distribute/windows-installer/#building-for-different-architectures) 自身仍是 x86 程序，安装的应用为原生 ARM64。

Linux x64 和 ARM64 分别在 `ubuntu-22.04` 和 `ubuntu-22.04-arm` 上[原生构建 AppImage](https://v2.tauri.app/distribute/appimage/#appimages-for-arm-based-devices)。上传前会检查 DEB 的架构和 AppImage 的 ELF 头。下载时根据 `uname -m` 的结果选择 `linux-x64`（`x86_64`）或 `linux-arm64`（`aarch64`），运行 AppImage 前请先授予文件执行权限。

若发布前已有同名草稿或孤立标签，任务会停止，避免覆盖。若上传中断，请先核对草稿、标签与目标提交，再决定是否重试原任务。桌面包未配置开发者签名和 macOS 公证，移动端需要签名及相应平台权限后才能真机验证。

本地可用 Python 3.11 及以上版本运行 `python -B .github/scripts/test_release.py` 离线检查发布规则，不访问 GitHub。

## 共用业务与平台接口

| 位置 | 职责 |
| --- | --- |
| [`src/`](../src/) | React 响应式布局、交互和状态展示。[`port.ts`](../src/port.ts) 封装原生调用与事件 |
| [`model.rs`](../src-tauri/src/model.rs) | 定义操作 `Action`、界面快照 `Snapshot`、传输事件和 `Host` / `Transport` 接口 |
| [`core.rs`](../src-tauri/src/core.rs) | 协调共享开关、任务互斥、设备与文件复核、收件决策、进度及本次会话记录 |
| [`lan/`](../src-tauri/src/lan/) | 各平台共用的 Rust 协议实现。`mod.rs` 管理会话，`discovery` 负责发现和选择有效期，`auth.rs`、`wire.rs` 和 `channels.rs` 负责握手与通道，`dfile.rs` 负责文件传输 |
| [`platform.rs`](../src-tauri/src/platform.rs) | 通过 `Host` 提供偏好保存、通知、文件选择、目录和窗口能力 |
| [`desktop.rs`](../src-tauri/src/desktop.rs) | 桌面托盘、拖放、普通文件与接收目录选择 |
| [`mobile.rs`](../src-tauri/src/mobile.rs) | 移动文件授权、私有临时副本和收件目录适配 |
| [`lib.rs`](../src-tauri/src/lib.rs) | 在应用入口装配 Tauri 插件、平台能力与共享业务对象 |

新增系统能力时，先检查 Tauri 和已有插件能否提供，再在 `Host` 边界处理平台差异。业务层只接收经过授权的文件资源。前端选择文件时只引用 Rust 签发的文件标识，发送动作无需传递本地绝对路径。授权、目标设备检查和收件确认规则由同一份 Rust 代码执行。

## 移动端开发

先在根目录执行 `pnpm install --frozen-lockfile`。按 [Tauri 开发指南](https://v2.tauri.app/develop/) 配置目标平台，仅在首次生成对应的原生工程时运行 `init`。初始化后核对权限、签名和应用标识，再选择开发运行或构建。

### Android

Tauri 配置保留 `com.asarua.hw-share`。由于 [Android 的应用 ID 规则](https://developer.android.com/build/configure-app-module#application-id) 不允许使用连字符，[Tauri 构建工具](https://docs.rs/tauri-build/latest/src/tauri_build/lib.rs.html#706-718) 会将 Android 原生绑定中的末段转换为 `hw_share`。

安装 Android Studio、JDK、Android SDK、NDK 和目标架构的 Rust 工具链。

```sh
pnpm tauri android init
pnpm tauri android dev
pnpm tauri android build
```

如需只构建一种架构，运行 `pnpm tauri android build --apk --split-per-abi --target i686`，将 `i686` 替换为下表对应的目标。工作流逐个构建并核对 APK 内原生库的 ABI。

| Android ABI | Rust 目标 | Tauri `--target` | 发布文件后缀 |
| --- | --- | --- | --- |
| `arm64-v8a` | `aarch64-linux-android` | `aarch64` | `android-arm64-unsigned.apk` |
| `x86` | `i686-linux-android` | `i686` | `android-x86-unsigned.apk` |
| `x86_64` | `x86_64-linux-android` | `x86_64` | `android-x86_64-unsigned.apk` |

检查生成的 `AndroidManifest.xml` 是否声明 `android.permission.INTERNET`。若生成项目的 `targetSdk` 为 37 或更高，按 [Android 局域网权限说明](https://developer.android.com/privacy-and-security/local-network-permission) 补充 `ACCESS_LOCAL_NETWORK` 声明和运行时授权，并验证拒绝和撤销权限时的行为。选择文档后，平台层负责读取系统授予的资源，不能把 `content://` 地址当作文件系统路径。

### iOS

在 macOS 上安装 Xcode 并配置开发团队、签名和真机调试环境。

```sh
pnpm tauri ios init
pnpm tauri ios dev
pnpm tauri ios build
```

检查目标应用最终的 `Info.plist` 中是否包含 [`NSLocalNetworkUsageDescription`](https://developer.apple.com/documentation/bundleresources/information-property-list/nslocalnetworkusagedescription)。本项目通过 UDP 广播发现设备，iOS 上还需向 Apple 申请 [Multicast Networking 权限](https://developer.apple.com/documentation/bundleresources/entitlements/com.apple.developer.networking.multicast)，在应用签名与描述文件中启用 `com.apple.developer.networking.multicast`。仅配置本地网络用途文案无法授予广播权限。

### 真机联调

移动端收发时保持前台，接收文件保存在应用收件箱，可使用「另存为」导出。Android 使用私有目录，iOS 使用文稿目录下的 `HW Share/Inbox`。选取大文件前应预留临时副本的磁盘空间。设备上的开发页面需能访问开发机的 Vite 服务。若开发地址仅绑定回环接口，请使用受信任的开发网络和对应的设备调试方式，或安装构建产物验证收发。

建议使用两台设备和不含个人数据的测试文件，依次核对以下场景。

1. 两端开启共享，观察设备名称、地址和类型。刷新列表或切换网络后，旧选择应失效。
2. 发送一个小文件和一个跨多个数据块的大文件，逐批确认并核对收发双方的文件大小和摘要。
3. 分别执行拒收、30 秒不操作、发送方取消和关闭共享，检查旧邀请无法继续授权。
4. 在移动端测试切换后台、网络授权被撤销、文档访问失效和剩余空间不足。在桌面端测试托盘开关、隐藏窗口和退出后的端口释放。
