# 在 OpenHarmony 上运行 HW Share

[返回项目首页](../README.md) · [共用业务与平台接口](development.md#共用业务与平台接口) · [安全与隐私](../SECURITY.md)

本工程面向 **OpenHarmony 5.0 / API 12**，为 ARM64、ARMv7、x86_64、RISC-V 64 和 LoongArch64 分别打包。目前处于实验阶段，尚需签名真机验证。在普通 Android 系统或兼容 Android 的设备上使用现有 APK，原生 OpenHarmony 工程使用 HAP。系统自带的「华为分享」是可尝试互传的另一端，能否互通取决于设备和协议版本。

## 工程结构

| 层 | 代码与职责 |
| --- | --- |
| 业务与协议 | [共享业务](../crates/hw-share-core/) 处理选择、收发与授权，[协议层](../crates/hw-share-protocol/) 处理发现与传输，[平台层](../crates/hw-share-platform/) 管理可用能力、收件箱与设置 |
| 移动界面 | [React](../src/app/App.tsx) 使用共用的 `SharePort`，构建时选择 [OpenHarmony 适配器](../src/platform/openharmony.ts)。脚本、样式和图标内嵌在本地页面，运行时不依赖 Vite 服务 |
| 系统能力 | [ArkTS Stage 工程](../src-openharmony/entry/src/main/ets/) 管理前后台切换、ArkWeb、系统文档选择和另存为。只有随包页面可调用受限的消息接口 |
| 原生桥接 | [Rust N-API 库](../src-openharmony/native/) 在工作线程处理指令，复用 `Core` 和 `Lan`，合并进度更新。只有原生端接触系统文件描述符和应用目录 |

页面和原生桥接使用[同一份 Rust 通信契约](development.md#前后端通信契约)。修改公共类型后，在有 Tauri 桌面开发环境的机器上运行 `pnpm run contracts:generate`。已有最新的 Specta 类型时，也可以运行 `pnpm run contracts:generate --shared` 单独生成校验器和 ArkTS 绑定。`Action.ets` 校验页面请求，`Native.ets` 供 ArkTS 调用原生库。允许哪些操作仍由 `WebBridge.ets` 单独控制。

Tauri 应用标识保留 `com.asarua.hw-share`。按 [OpenHarmony 包名规则](https://github.com/openharmony/docs/blob/master/zh-cn/application-dev/quick-start/app-configuration-file.md)，[本工程](../src-openharmony/AppScope/app.json5) 将连字符改成下划线，使用 `com.asarua.hw_share`。签名配置需要匹配这个包名。应用版本取自 `AppScope/app.json5` 的 `versionName` 和 `versionCode`。`oh-package.json5` 中的 `1.0.0` 是本地模块版本，独立于应用发布版本。

### 原生接口的类型声明

[原生导出](../src-openharmony/native/src/napi.rs) 上的 `#[napi]` 通过项目已有的 [ohos-rs](https://ohos.rs/docs/cli/build) 宏生成函数签名。修改导出后运行 `pnpm run oh:types`，将更新的 [index.d.ts](../src-openharmony/entry/src/main/cpp/types/libhwshare/index.d.ts) 一并提交。命令默认使用 ARM64 Rust 目标，也可指定本机已安装的目标，例如 `pnpm run oh:types x86_64`。无需 DevEco、签名或前端构建。

`pnpm run oh:types:check` 只对照声明文件，添加 `all` 可核对五种架构。`oh:check`、`oh:prepare` 和 `oh:build` 也会检查所选架构，接口声明不同步时会停止。每个架构的 CI 打包任务都执行相同检查。

`call` 和 `drain` 传递的 JSON 内容仍由 Rust 的[共享契约](development.md#前后端通信契约)定义。修改消息字段后请一并更新共享绑定。

### 前台事件

本地页面订阅后，[WebBridge](../src-openharmony/entry/src/main/ets/platform/WebBridge.ets) 通过 [N-API](../src-openharmony/native/src/napi.rs) 注册零参数回调。Rust 在会话状态变化或有通知时唤醒 ArkTS，连续更新合并到同一批，每批读取最新状态和最多 16 条通知。空闲时桥接层不再每 200 毫秒调用原生端。共享开启后，附近设备列表仍按各平台共用的 2.2 秒周期刷新。

切到后台、页面跳转或销毁时会注销回调。回到前台时重新订阅并同步当前状态，共享保持关闭。可用 `pnpm run check` 验证页面切换、延迟投递和系统选择器返回等场景。耗电与接收提示延迟仍需在签名真机上测试。

## 按架构构建

每个安装包只含对应架构的 `libhwshare.so`。请按设备支持的应用 ABI 选择，特别是仅提供 32 位用户空间的 ARM 设备。

| 设备架构 | ABI 与构建命令 | 原生工具链 |
| --- | --- | --- |
| ARM64 | `pnpm run oh:build arm64-v8a` | 公开 SDK，Rust stable |
| ARMv7（32 位） | `pnpm run oh:build armeabi-v7a` | 公开 SDK，Rust stable |
| x86-64 | `pnpm run oh:build x86_64` | 公开 SDK，Rust stable |
| RISC-V 64（实验性） | `pnpm run oh:build riscv64` | 进迭时空 API 12，RV64GC / LP64D，Rust nightly 和 rust-src |
| LoongArch64（实验性） | `pnpm run oh:build loongarch64` | API 12，LP64D，Rust nightly 和 rust-src |

`pnpm run oh:build` 依次构建前三项，`pnpm run oh:build all` 依次构建五项。每个架构都使用独立工程目录。在 `out/openharmony/` 生成 `HW-Share_<版本>_<ABI>-unsigned.hap`。本地打包和发布使用[同一套校验](../scripts/openharmony-abi.mjs)，检查 HAP 内的包名、版本号与 `versionCode`、库数量、ELF 位数和架构、ArkTS 字节码、页面及许可文件。打包时还会核对 N-API 注册。构建过程中若缺少目标组件，会报告失败，已经验证通过的其他包会保留。

[公开 SDK 支持的 ABI](https://github.com/openharmony/docs/blob/master/zh-cn/application-dev/napi/ohos-abi.md) 中，x86 系列只提供 `x86_64`。本工程没有 32 位 x86 或 RV32 包。

## 环境准备

使用稳定版 Rust、Node.js 22.12 或更高版本及 pnpm 12.31.0。在仓库根目录安装依赖和所需的 [Rust OpenHarmony 目标](https://doc.rust-lang.org/rustc/platform-support/openharmony.html)。

```sh
pnpm install --frozen-lockfile
rustup target add aarch64-unknown-linux-ohos armv7-unknown-linux-ohos x86_64-unknown-linux-ohos
```

打包时安装 [OpenHarmony 5.0 官方 SDK](https://github.com/openharmony/docs/blob/master/en/release-notes/OpenHarmony-v5.0.0-release.md) 的 Native、ETS、JS、Toolchains、Previewer 组件。需要 JDK 17（包含 `jar`）、ohpm 和 Hvigor。将 `ohpm` 和 `hvigorw` 加入 PATH。如果命令行工具只提供 Hvigor 的 Node 入口，可将 `HVIGOR_JS` 设为其 `bin/hvigor.js` 的绝对路径。

以下为 Windows PowerShell 配置示例。`OHOS_BASE_SDK_HOME` 指向含 `12` 的 SDK 根目录，`OHOS_NDK_HOME` 指向含 `llvm` 和 `sysroot` 的 Native 组件。

```powershell
$env:OHOS_BASE_SDK_HOME = 'D:\OpenHarmony\Sdk'
$env:OHOS_NDK_HOME = Join-Path $env:OHOS_BASE_SDK_HOME '12\native'
pnpm run oh:build arm64-v8a
```

### RISC-V 64 的附加步骤

从 [进迭时空 SDK 12](https://archive.spacemit.com/tools/openharmony/sdk/12/windows/) 解压 `windows-native-5.0.0.71.zip` 到单独目录。`OHOS_RISCV64_NDK_HOME` 需包含 `sysroot/usr/lib/riscv64-linux-ohos` 下的 `libc.so` 和 `libace_napi.z.so`，以及 `llvm/lib/riscv64-linux-ohos/libunwind.a`。编译器和链接器仍取自 `OHOS_NDK_HOME`。如果同一个 Native SDK 已包含这些库，可省略 `OHOS_RISCV64_NDK_HOME`。

```powershell
$env:OHOS_RISCV64_NDK_HOME = 'D:\OpenHarmony\SpacemiT\12\native'
$targets = Get-Content -Raw ./config/build-targets.json | ConvertFrom-Json
$nightly = ($targets.openharmony | Where-Object abi -eq 'riscv64').nightly
rustup toolchain install $nightly --profile minimal --component rust-src
pnpm run oh:build riscv64
```

RISC-V 使用[自定义 Rust 目标](../src-openharmony/targets/riscv64-unknown-linux-ohos.json)和 `-Zbuild-std` 编译适配 OpenHarmony 的标准库。本地和 CI 默认都使用[构建清单](../config/build-targets.json)中固定的 nightly 版本。需要在本地测试其他工具链时，可通过 `OHOS_RUST_NIGHTLY` 覆盖。目标设备须具备 RV64 原生应用、ArkWeb 和 N-API 运行环境，参见 [K1 平台开发说明](https://docs.bit-brick.com/docs/k1/openharmony/oh_application_dev)。

### LoongArch64 的附加步骤

目标设备需要提供 [loongarch64 应用 ABI](https://www.archermind.com/docs/chenghongos-developer-documents/environment-configuration/part5)、[LP64D 调用约定](https://loongson.github.io/LoongArch-Documentation/LoongArch-ELF-ABI-EN.html)、ArkWeb 和 N-API。优先将 `OHOS_LOONGARCH64_NDK_HOME` 指向包含 `sysroot/usr/lib/loongarch64-linux-ohos/` 和 `llvm/lib/loongarch64-linux-ohos/` 的专用 Native SDK。显式设置后，缺少目标库会停止构建。

```powershell
$targets = Get-Content -Raw ./config/build-targets.json | ConvertFrom-Json
$nightly = ($targets.openharmony | Where-Object abi -eq 'loongarch64').nightly
rustup toolchain install $nightly --profile minimal --component rust-src
pnpm run oh:check loongarch64
pnpm run oh:build loongarch64
```

Rust 内置的 `loongarch64-unknown-linux-ohos` 目标默认启用 LSX。为了兼容没有 LSX 的处理器，构建时使用 `-Ctarget-feature=-lsx` 重新编译 Rust 标准库、依赖和应用。打包前后都会检查 `libhwshare.so` 的可执行节，若发现 LSX 或 LASX 指令，构建会失败。

API 12 的旧链接器不支持新的重定位，因此使用同一套 Rust nightly 附带的 LLD。当前 [rustix 适配](../scripts/openharmony-rustix.mjs) 仅在该目标的构建目录内修正 1.1.7 的 musl 文件系统条件，不改 Cargo 缓存及锁文件。升级此依赖时请复核是否还需适配。

如果未指定专用 SDK 且公共 SDK 缺少龙架构系统库目录，[构建脚本](../scripts/openharmony-loongarch.mjs) 取 API 12 中 ARM64 和 x86_64 同名同类型的公共导出符号，生成仅供链接的 `libc.so` 和 `libace_napi.z.so` 导入表。编译器运行库仍使用 SDK 自带的 LoongArch64 版本。HAP 只包含本架构的 `libhwshare.so`，运行时需要设备系统提供上述接口。此构建方式只能检查链接和包结构，签名后仍需在目标设备上核对原生模块加载和实际收发。

### DevEco Studio 和签名

`pnpm run oh:prepare <ABI>` 只为手动打开的 [Stage 工程](../src-openharmony/) 准备一个架构，省略参数时选择 `arm64-v8a`。切换架构时会替换上次生成的同名库。修改前端或 Rust 后请重新准备。打开工程，同步依赖并构建 `entry`。

命令行打包不附带证书。请在安装前用目标设备允许的开发签名进行签名。请勿提交私钥、证书或签名口令。

## 检查源码

```sh
pnpm run check
cargo test --workspace --locked
pnpm run oh:check
pnpm run oh:check riscv64
pnpm run oh:check loongarch64
```

前两项检查页面、ArkTS 桥接、构建脚本和 Rust 业务。`oh:check` 构建离线页面并检查三个标准目标，`oh:check riscv64` 与 `oh:check loongarch64` 需要上面的 nightly 和 rust-src。单独检查时无需配置原生 SDK 或签名。[GitHub Actions](#github-actions) 会为每种架构执行完整打包。

## GitHub Actions

[构建与发布工作流](../.github/workflows/tauri-desktop.yml) 使用 GitHub 托管的 `ubuntu-24.04` 运行器。[OpenHarmony 任务](../.github/workflows/openharmony.yml) 读取[统一清单](../config/build-targets.json)生成的矩阵，复用公共任务生成的 ArkWeb 页面，分别执行 `node scripts/openharmony.mjs build <ABI>`。五个任务互不取消，成功的安装包可在该次运行的 Artifacts 中按 Rust 目标下载。

[工具安装脚本](../.github/scripts/setup_openharmony.py) 校验下载和缓存文件的 SHA-256，再安装 Linux 版 OpenHarmony API 12、Hvigor 5.19.8 和 ohpm。只有 RISC-V 任务会额外安装 [进迭时空 Linux SDK](https://archive.spacemit.com/tools/openharmony/sdk/12/linux/) 的 RV64 链接库。RISC-V 与 LoongArch64 任务都会安装清单中指定的 Rust nightly 和 rust-src。工作流无需设备、签名密钥或模拟器。

PR 和手动运行只构建。推送到 `main` 后，所有平台构建成功且版本尚未发布时，发布任务会核对 HAP 的包名、版本、`versionCode`、原生库与 ELF 架构，再将 `hw-share-<版本>-openharmony-<ABI>-unsigned.hap` 和其他平台的产物一起列入 `SHA256SUMS.txt` 并发布。安装与传输仍需在已签名的设备上验证。

## 真机验收

使用可信的同一局域网、两台测试设备和不含个人信息的小文件。先确认设备可正常互访，热点隔离、VPN 或组播限制可能影响发现。

- **首次启动**　断开外网后界面仍可打开。确认默认关闭分享，手机和平板均可操作，移动界面不显示托盘和登录启动。
- **发送**　从系统选择器选文件，手动选择唯一的接收设备。核对文件名和大小后发送。测试取消、拒绝、重新选择目标和接收端离线。系统选择器若让应用进入后台，请返回后重新开启分享。
- **接收**　另一端发起传输，分别验证拒绝、超时和接受。未经确认不应写入文件。接受后在应用收件箱查看并通过系统选择器另存，核对导出内容。
- **生命周期**　在有待确认邀请或传输时切换到后台。分享应关闭，旧邀请应失效，返回后不得自动重新广播。检查重新开启后可以重新发现设备。

应用仅声明 `ohos.permission.INTERNET`，当前仅支持前台分享。接收文件保存在应用私有 `filesDir/Inbox`，卸载前请自行另存。待发文件会复制到私有缓存，选择大文件时需留出足够空间。
