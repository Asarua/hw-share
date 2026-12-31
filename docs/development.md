# HW Share 开发指南

[项目首页](../README.md) · [安全与隐私](../SECURITY.md) · [许可范围](../LICENSE) · [第三方声明](../THIRD_PARTY_NOTICES.md)

仓库根目录包含前端和 Rust 工作区。`src-tauri/` 保留独立的 Cargo 工程和锁文件，`src-openharmony/` 是 OpenHarmony Stage 工程。React 与 TypeScript 负责展示，Rust 在应用进程内完成设备发现、握手、收发和用户确认。桌面端与移动端使用同一个业务核心和局域网传输实现。StarRiver 模块的许可范围见[项目许可](../LICENSE)。

## 项目标识

| 用途 | 名称 |
| --- | --- |
| 应用显示名 | HW Share |
| 前端包、Cargo 包和可执行文件 | `hw-share` |
| Rust 库 | `hw_share_lib` |
| Tauri 应用标识 | `com.asarua.hw-share` |
| Android 应用 ID | `com.asarua.hw_share` |
| OpenHarmony 包名 | `com.asarua.hw_share` |

Tauri 事件名由 Rust 的 `TAURI_EVENT` 定义，生成的 TypeScript 绑定使用同一个值。应用显示名由 [Tauri 配置](../src-tauri/tauri.conf.json) 提供，用于界面、托盘、默认设备名和默认下载子目录。

## 桌面开发

安装稳定版 Rust（生成 Tauri 绑定需要 Rust 1.95 或更新版本）、Node.js 22.12 或更高版本及 pnpm 12.31.0。按 [Tauri 环境准备指南](https://v2.tauri.app/start/prerequisites/) 安装目标平台的编译工具和系统库。Windows 需要 Microsoft C++ Build Tools 和 WebView2，macOS 需要 Xcode 开发工具，Linux 需要 WebKitGTK 4.1 等开发库。

项目在 [package.json](../package.json) 中指定 pnpm 版本。已安装 Corepack 的开发环境可通过 `corepack enable pnpm` 启用。前端依赖以 [pnpm-lock.yaml](../pnpm-lock.yaml) 为准，Rust 依赖由 Cargo 管理。

在仓库根目录安装锁定的前端依赖并启动开发窗口。

```sh
pnpm install --frozen-lockfile
pnpm run desktop
```

`pnpm run desktop` 会启动 Vite 和 Tauri 开发窗口。仅预览界面可运行 `pnpm run dev`。浏览器预览无法验证原生选文件、系统托盘、局域网发现或文件传输。

### 桌面登录启动

主窗口通过共享客户端的 `autostart()` 读取系统登录项，传入布尔值时切换登录启动。设置页打开或窗口重新获得焦点时会回读状态。`preferences.json` 不保存这项设置。移动端不提供这项能力，原生端也会拒绝该请求。

[登录启动适配器](../src-tauri/src/desktop/login.rs) 使用 [Tauri 自启动插件](https://v2.tauri.app/plugin/autostart/)。Windows 写入时使用插件底层的 `auto-launch` 并指定 `CurrentUser`，关闭时也只移除当前用户的启动项。启动参数 `--autostart` 由原生端固定，界面只能传入布尔值。

手动开启共享，再从托盘退出，确认 TCP 和 UDP `5684` 已释放。分别用普通方式和 `--autostart` 再次启动，确认应用在用户主动开启共享前不会监听这两个端口。`--autostart` 可模拟登录启动，不会注册启动项。启用托盘时应只显示托盘图标，关闭托盘时应打开主窗口。

### 检查与打包

退出开发窗口，再按需运行以下命令。

```sh
pnpm run contracts:check
pnpm run check
pnpm run build
cargo test --workspace --locked
cargo test --manifest-path src-tauri/Cargo.toml --locked
pnpm run package
```

| 命令 | 范围 |
| --- | --- |
| `pnpm run contracts:generate` | 用 Specta 导出 Tauri 绑定和共享类型，再生成运行时校验、客户端方法与 ArkTS 绑定 |
| `pnpm run contracts:check` | 核对所有页面绑定，不覆盖已提交的生成文件 |
| `pnpm run oh:types` | 从 OpenHarmony Rust 导出生成 [N-API 声明](openharmony.md#原生接口的类型声明)，需要对应的 Rust 目标 |
| `pnpm run oh:types:check` | 检查原生函数签名是否同步，不更新声明文件 |
| `pnpm run check` | TypeScript 类型检查和 Vitest 测试 |
| `pnpm run build` | 类型检查及生产页面构建，输出到 `dist/web/` |
| `cargo test --workspace --locked` | 测试共享业务、协议和 OpenHarmony 适配层 |
| `cargo test --manifest-path src-tauri/Cargo.toml --locked` | 测试 Tauri 宿主 |
| `pnpm run oh:check` | 构建离线页面并检查 ARM64、ARMv7 和 x86_64，使用 `pnpm run oh:check all` 还会检查 RISC-V 64 和 LoongArch64 |
| `pnpm run package` | Tauri 自动构建前端和当前平台的原生应用 |

桌面安装包默认位于 `src-tauri/target/release/bundle/`。平台配置分别指定 [Windows NSIS](../src-tauri/tauri.windows.conf.json)、[macOS APP 与 DMG](../src-tauri/tauri.macos.conf.json) 和 [Linux DEB 与 AppImage](../src-tauri/tauri.linux.conf.json)。请在对应平台验证安装、权限、托盘和实际收发。对外分发前检查签名及随包的 [LICENSE](../LICENSE)、[THIRD_PARTY_NOTICES.md](../THIRD_PARTY_NOTICES.md) 和 [LICENSES](../LICENSES/)。

更新前端依赖时，使用 `pnpm add` 或 `pnpm remove`，将更新后的依赖声明和锁文件一起提交。依赖的安装脚本在 [pnpm-workspace.yaml](../pnpm-workspace.yaml) 中按需授权。

### 依赖许可与分发检查

项目采用[分模块许可](../LICENSE)。共享核心中 StarRiver 的非商业限制适用于包含它的完整应用。依赖升级、移植代码或调整打包方式时，请同时检查适用范围和署名。

1. 在根目录执行 `pnpm install --frozen-lockfile`，然后运行 `pnpm run notices:check`。需要 Python 3.11+、Node.js、pnpm 和 Cargo。首次执行时 Cargo 会获取两个锁文件中其他平台的依赖，无需交叉编译或安装全部平台 SDK。
2. 更新依赖后，运行 `pnpm run notices:generate` 并审核 [LICENSES/dependencies.txt](../LICENSES/dependencies.txt) 的变更。只有 `python3` 时可直接运行 `python3 -B scripts/dependency_notices.py --write`，省略 `--write` 即为检查。应用升版无需手动改许可清单的版本头。
3. 生成器读取两个宿主的 `cargo tree --locked --target all --edges normal` 和 `pnpm list --prod --depth Infinity`。它合并不同平台的条款和署名，包含过程宏与备选依赖。它不判断某段代码是否最终进入二进制，也不替代对原生运行库、安装器和工具链的核查。
4. 遇到未附许可原文的 crate，先查看其 `.cargo_vcs_info.json`，从对应提交核对原文。已审核的补充文本保存在 [scripts/license-sources](../scripts/license-sources/)，由[生成器](../scripts/dependency_notices.py)按上游提交或精确包版本匹配。缺少原文会导致检查失败。另请复核打包时注入的前端代码、WebView2 Loader、NSIS 插件和 OpenHarmony 的 rustix 修改。
5. 许可文件由 [Tauri 资源清单](../src-tauri/tauri.conf.json)统一指定。运行 `node scripts/package-notices.mjs --files` 可查看应随包分发的文件。Linux 构建会解包 DEB 与 AppImage 核对声明。发布前还会比对 Windows 便携 ZIP、macOS 应用 ZIP、Android APK 和 OpenHarmony HAP 内的声明内容。其他格式请另外检查。

**公开仓库前**，检查 Git 历史中的作者邮箱、截图、日志、旧 Release 和仍可下载的 Actions 产物。修改工作流不会替换历史附件。授权范围不明的代码或素材应先核清来源。参见 [GitHub 可见性说明](https://docs.github.com/en/repositories/managing-your-repositorys-settings-and-features/managing-repository-settings/setting-repository-visibility)。

**分发原生安装包时**，在实际目标系统上解包核对随附依赖。例如 [AppImage](https://v2.tauri.app/distribute/appimage/) 会打包原生库，可对自己构建的镜像运行 `--appimage-extract`，检查其中 GTK、WebKit 等文件的版本及来源。若随包提供 [LGPL 库](https://spdx.org/licenses/LGPL-2.1-only.html)，需按适用版本一并处理库的许可、对应源码获取方式和用户替换库的条件。仅依赖操作系统已有库时，记录实际链接方式。

### 自动发布

[构建与发布工作流](../.github/workflows/tauri-desktop.yml) 在推送到 `main`、打开或更新 PR 以及手动运行时构建 15 个目标。只有推送到 `main` 会尝试发布。

1. 在仓库根目录运行 `pnpm run version:bump <新版本>`，例如 `pnpm run version:bump 0.1.3`。需要 Python 3.11 或更高版本。仅提供 `python3` 的系统可运行 `python3 -B .github/scripts/app_version.py 0.1.3`。省略版本号只做检查。[升版脚本](../.github/scripts/app_version.py) 仅接受更高的稳定版本，一次更新 [package.json](../package.json)、[Tauri 配置](../src-tauri/tauri.conf.json)、[Cargo.toml](../src-tauri/Cargo.toml)、[Cargo.lock](../src-tauri/Cargo.lock) 和 [OpenHarmony 应用版本](../src-openharmony/AppScope/app.json5)，并将 `versionCode` 加一。核对改动后一起提交并推送到 `main`，无需手动创建标签或 Release。
2. 公共任务校验版本、依赖许可和构建清单，运行 Rust 工作空间、前端及发布测试，并各构建一次 Tauri 页面和 ArkWeb 页面。三个可复用工作流从同一次运行下载这些页面，随后完成原生编译和打包。六个桌面目标还会分别测试 Tauri 宿主。Android 生成 ARM64、x86、x86_64 的 APK，iOS 生成 ARM64 的 IPA。五个 [OpenHarmony 任务](openharmony.md#github-actions) 分别在 Ubuntu 24.04 上编译一个 ABI 的 HAP。15 个构建任务全部成功后，发布任务检查本次提交是否仍是 `main` 最新提交，以及版本是否已经发布。已经发布过的版本会保留原文件，普通推送仍可在 Actions 下载本轮构建。
3. 发布时会读取已发布的最高稳定版本标签。若该版本已有 OpenHarmony 应用，新的 `versionCode` 必须更大。发布任务按平台及架构收集 21 个文件，完成[三个 Android APK 的签名和验签](#android-签名与更新)后，按最终文件生成 `SHA256SUMS.txt`。工作流使用本次提交创建 `v<版本号>` 标签，上传完成后发布到 [GitHub Releases](https://github.com/Asarua/hw-share/releases)。仅发布任务有 `contents: write` 权限，使用 GitHub 自动提供的令牌，无需另存个人令牌。

Windows x64 和 ARM64 分别在 `windows-2022` 和 `windows-11-arm` 上原生构建，均生成 NSIS 安装程序和便携 ZIP。工作流校验 `hw-share.exe` 的 PE 架构。[Tauri 的 ARM64 版 NSIS 安装器](https://v2.tauri.app/distribute/windows-installer/#building-for-different-architectures) 自身仍是 x86 程序，安装的应用为原生 ARM64。

Linux x64 和 ARM64 分别在 `ubuntu-22.04` 和 `ubuntu-22.04-arm` 上[原生构建 AppImage](https://v2.tauri.app/distribute/appimage/#appimages-for-arm-based-devices)。上传前会检查 DEB 的架构和 AppImage 的 ELF 头。下载时根据 `uname -m` 的结果选择 `linux-x64`（`x86_64`）或 `linux-arm64`（`aarch64`），运行 AppImage 前请先授予文件执行权限。

macOS 的 Intel 和 Apple 芯片构建均通过 [Tauri 平台配置](../src-tauri/tauri.macos.conf.json)设置 `bundle.macOS.signingIdentity` 为 `"-"`，由 Tauri 在生成 DMG 前对完整应用包进行 [Ad-Hoc 签名](https://v2.tauri.app/distribute/sign/macos/#ad-hoc-signing)。上传前，工作流分别检查原始应用、解压 ZIP 和只读挂载 DMG 中的 `.app`，确认包含资源签名并通过 `codesign --verify --deep --strict`。该检查只验证签名完整性，无法证明开发者身份或保证通过 Gatekeeper。当前未配置 Developer ID 和 Apple 公证。

若发布前已有同名草稿或孤立标签，任务会停止，避免覆盖。若上传中断，请先核对草稿、标签与目标提交，再决定是否重试原任务。Windows 安装包未配置开发者签名。iOS IPA 和 OpenHarmony HAP 仍需开发者签名并配置平台权限后才能真机验证。Windows 便携包和 OpenHarmony HAP 复用 [Tauri 的打包配置](../src-tauri/tauri.conf.json) 中的许可文件清单。

[构建清单](../config/build-targets.json) 统一记录运行器、Rust target、ABI、原生库架构及产物命名。[桌面](../.github/workflows/desktop.yml)、[移动](../.github/workflows/mobile.yml)和 [OpenHarmony](../.github/workflows/openharmony.yml) 分别使用清单生成的矩阵。本地 OpenHarmony 打包和发布校验也读取这份清单。增加架构时更新对应项和独立测试样例，并确认 SDK 与工具链可用。

用 Python 3.11 及以上版本和 Node.js 在本地预览矩阵、检查发布规则，无需访问 GitHub。升版测试只在临时目录中改动配置副本。

```sh
python -B .github/scripts/build_matrix.py
python -B -m unittest discover -s .github/scripts -p "test_*.py"
```

## 共用业务与平台接口

| 位置 | 职责 |
| --- | --- |
| [hw-share-contracts](../crates/hw-share-contracts/src/lib.rs) | 共享状态、传输事件、`Transport` 接口和 IPC 操作。`State` 只描述会话，`Snapshot` 补充平台、可用能力与托盘状态 |
| [hw-share-core](../crates/hw-share-core/src/core.rs) | 管理共享开关、任务互斥、设备与文件复核、接收决策、进度与会话记录 |
| [hw-share-protocol](../crates/hw-share-protocol/src/lan/) | 实现 `Transport`，负责局域网发现、握手、会话和 DFile 文件收发，沿用[上游许可](../LICENSES/HiShare-LICENSE.md) |
| [hw-share-platform](../crates/hw-share-platform/src/lib.rs) | 将 `Action` 分派给业务核心和已注册的能力，管理文件授权、收件箱、偏好保存和移动端路径隐藏 |
| [Tauri](../src-tauri/src/platform.rs) | 应用启动时按平台注册文件选择、目录、窗口、收件箱、导出和托盘能力。登录启动仅在桌面端分发 |
| [OpenHarmony](../src-openharmony/native/) | 管理前后台状态和 N-API，使用 [ArkTS](../src-openharmony/entry/src/main/ets/) 的系统文档选择器和临时文件描述符 |
| [React](../src/) | 通过 [SharePort](../src/platform/port.ts) 调用本地功能，桌面和移动端复用状态与交互逻辑 |

原生宿主通过 `Snapshot.capabilities` 声明登录启动、收件箱、目录选择、拖放和自绘窗口按钮。系统托盘沿用 `traySupported` 和 `tray`，分别表示能否使用和是否启用。[前端适配器](../src/platform/port.ts) 只向界面提供宿主声明且桥接层已实现的服务。`mobile` 用于选择布局。各宿主仍需在原生端校验命令及文件授权，隐藏入口不能代替权限检查。

新增系统能力时，先检查 Tauri 和已有插件能否提供。将平台实现注册到 `Capabilities`，未注册的操作由分派层拒绝。文件选择器只向核心交付授权资源，前端按标识选择文件。

Windows 安装版通过 [NSIS 钩子](../src-tauri/nsis/explorer.nsh) 为当前用户添加文件右键菜单。卸载时只移除仍指向本安装目录的命令。资源管理器按文件调用 `hw-share.exe --send "D:\文件.txt"`，采用 [Document 模式](https://learn.microsoft.com/en-us/windows/win32/shell/how-to-employ-the-verb-selection-model)，默认最多选 15 个文件。更多文件可通过窗口拖放或选择器加入。

[Windows 启动入口](../src-tauri/src/desktop/launch.rs) 统一处理冷启动和单实例转交，等页面订阅并请求快照后，合并短时间内收到的文件、去重、校验本地路径，再复用桌面文件授权。已移动、不可读或不受支持的文件会跳过，提示只显示跳过的数量。不会自动打开共享、选择接收方或发送文件。

文件选择器、拖放和资源管理器在读取文件前调用 `Core::begin_import()`。`pendingImports` 记录进行中的导入数量，最后一次导入结束前禁止发送、移除和清空待发文件。导入期间可以手动开关共享，切换共享也不会丢弃导入结果。移动端另存为由会话记录正在处理的文件，切换页面不会重新开放保存按钮。

主窗口和托盘通过 `setSharing(enabled)` 明确指定目标状态。界面收到目标状态后立即结束对应请求的去重，避免延迟响应拦截随后同方向的操作。重复收到关闭命令时，共享保持关闭。Tauri 的 `RunEvent::Exit` 会调用 `Core::shutdown()`，先拒绝后续开启请求，再等待已进入传输层的启动操作结束并停止监听。OpenHarmony 切后台使用 `Core::suspend()`，回到前台后可以手动重新开启。

[共享规则](../crates/hw-share-contracts/src/rules.rs) 统一设备名称、待发文件名、数量上限、邀请时限和平台分类。核心在修改状态时重新判断允许的操作，界面和托盘读取同一套判断。发送期间无法手动关闭共享，退出或进入需要停止共享的后台状态仍会撤销传输。前端只补充设备选择、搜索动画等本地条件。

[文件授权](../crates/hw-share-platform/src/files.rs) 将读取方式绑定到每个原生 `FileGrant`。桌面端选择和拖放共用分块校验，移动端读取私有缓存副本。传输层通过 `FileGrant::open()` 取得独立的读取器，重试时从头验证。前端只接收标识、文件名和大小。

移动端另存时，Rust 在打开系统选择器前固定已核验的源文件。刷新收件箱会更换列表标识，已开始的另存操作仍能继续。OpenHarmony 通过私有接口完成或取消本次授权，写入前会再次检查源文件。

### 前端目录

[入口](../src/main.tsx) 在启动时创建平台适配器，传给 [App](../src/app/App.tsx)。应用只建立一次共享会话。切换页面会保留已选设备和传输状态，设备离线或身份变化时清除选择。

| 修改内容 | 对应目录 |
| --- | --- |
| 顶部栏、移动导航和页面切换 | [app](../src/app/) |
| 附近设备、手动选择、待发文件和发送 | [features/share](../src/features/share/) |
| 收件确认、传输进度和历史记录 | [features/transfers](../src/features/transfers/) |
| 设备名、托盘、自启动和移动收件箱 | [features/settings](../src/features/settings/) |
| 状态订阅、快照更新、请求去重和操作参数 | [session](../src/session/) |
| 宿主接口、IPC 客户端、Tauri 和 ArkWeb 适配 | [platform](../src/platform/) |
| 多个页面使用的组件和格式化函数 | [shared](../src/shared/) |
| 基础、通用、移动端、桌面端和深色样式 | [styles](../src/styles/index.css) |

页面通过会话提供的操作访问原生能力。协议类型从 [生成的契约](../src/generated/contracts.ts) 导入，具体 Tauri API 留在 [Tauri 适配器](../src/platform/tauri.ts)。调整样式时沿用入口文件中的导入顺序，避免覆盖移动端或深色主题规则。

[会话连接](../src/session/useConnection.ts) 先订阅事件，再读取快照。OpenHarmony 恢复前台时若订阅失败，页面会清除旧邀请、锁定操作并显示「重试连接」。重试只恢复订阅和快照。邀请按 `offerId` 分开处理，答复失败需要用户重新确认。

Rust 在快照中提供 `sendId`，发送和取消命令都要带上它。每次发送结束或中止时，核心分配下一个编号，迟到的答复和取消命令不能影响下一批文件。等待对方接收期间 `sending` 为真，`sendProgress` 为空。对方同意且数据通道就绪后才开始测速。接收进度由 `receiveProgress` 单独记录。

接收记录只统计成功保存的文件。批次中断后，已经保存的文件仍可使用，移动收件箱会刷新。若文件已全部保存但未收到最后确认，记录仍标为未完成，并注明实际保存数量。

### 前端测试

前端测试集中在 [tests](../tests/)，目录与 `src/` 对应。例如 [设备选择测试](../tests/features/share/selection.test.ts) 覆盖 [设备选择逻辑](../src/features/share/selection.ts)。跨模块共用的模拟宿主和测试数据放在 [fixtures](../tests/fixtures/)。OpenHarmony 的 ArkTS 桥接、原生类型和打包测试保留在 [src-openharmony/tests](../src-openharmony/tests/)。

- `pnpm run check` 使用 [测试配置](../tests/tsconfig.json) 检查 Tauri 入口和测试，再用 `pnpm run oh:typecheck` 检查 OpenHarmony 入口，最后运行全部 Vitest 用例。涉及订阅、点击、焦点或定时器的测试在文件首行用 `// @vitest-environment jsdom` 启用 DOM 环境。
- `pnpm exec vitest run tests/features/share` 只运行分享模块测试。
- `pnpm run build` 和 `pnpm run oh:web` 分别使用 [Tauri 配置](../tsconfig.json) 和 [OpenHarmony 配置](../tsconfig.openharmony.json)，只检查业务源码。Vite 读取同一份目标配置中的 `@hw-share/host` 路径。

### 前后端通信契约

[共享模型](../crates/hw-share-contracts/src/lib.rs) 定义状态、设备、传输方向和业务操作。[IPC 契约](../crates/hw-share-contracts/src/ipc.rs) 定义方法、参数、结果、错误码和事件。修改时先编辑 Rust，运行 `pnpm run contracts:generate`，再运行 `pnpm run contracts:check` 和 `pnpm run check`。把改动的生成文件与 Rust 契约一起提交。CI 会检查生成文件是否同步。

在 `methods!` 中按返回类型声明公共方法，Rust 会据此生成分发入口和回调签名。添加方法后，编译器会要求 [宿主](../src-tauri/src/commands.rs) 补齐对应回调。Tauri 的运行时命令注册与导出共用 `app_commands!`。设备名字符数和 OpenHarmony 单次选择数量由 Rust 导出，ArkWeb 桥名称由 [生成器](../scripts/contracts.mjs) 同步到两端。

完整生成需要本机的 Tauri 桌面开发环境。生成器只读取 Rust 命令和类型，不启动应用。Specta 及其导出工具只参与开发构建。两条检查路径可独立运行。

- `pnpm run contracts:check --tauri` 在桌面 CI 安装系统依赖后运行。[导出程序](../src-tauri/examples/bindings.rs) 使用 [tauri-specta](https://github.com/specta-rs/tauri-specta) 读取实际的 [ipc 命令](../src-tauri/src/commands.rs)，生成 [TypeScript 类型、命令和事件](../src/generated/tauri.ts)。原生窗口由 Tauri 注入，页面只传入 `message`。事件仍定向发送给主窗口。
- `pnpm run contracts:check --shared` 在共享 CI 中运行，只需仓库内的 Tauri 绑定和 Rust 共享工作区。[校验器和客户端](../src/generated/contracts.ts) 仅引用 Specta 的类型。请求使用 Rust 反序列化类型，响应和事件使用序列化类型。[共用客户端](../src/platform/ipc.ts) 核对请求 ID、每个方法的返回值和错误码。JSON 内的整数必须落在 JavaScript 安全整数范围内。
- [Vite](../vite.config.ts) 按构建目标选择宿主。Tauri 页面使用生成的 `commands.ipc` 和 `events.hwShare.listen`。ArkWeb 页面只加载 OpenHarmony 的实现，构建时检查是否误引入 Tauri 运行时。
- OpenHarmony 的 [ArkWeb 桥](../src-openharmony/entry/src/main/ets/platform/WebBridge.ets) 使用 [页面绑定](../src-openharmony/entry/src/main/ets/platform/Action.ets) 检查请求，再核对前台状态与操作白名单。文件描述符只通过 [原生绑定](../src-openharmony/entry/src/main/ets/platform/Native.ets) 在系统选择器和 Rust 之间传递。

新增操作时，分别检查宿主权限和移动端白名单。生成协议不会自动授予平台权限。变更消息格式时，页面和原生宿主应配套打包。

根工作空间共用一份 Cargo.lock。Tauri 工程保留独立的锁文件和输出目录，便于移动端工具和安装包脚本沿用原有路径。调整共享 Rust 依赖时同时检查两个锁文件。

## 移动端开发

OpenHarmony 请按[单独的构建与真机测试指南](openharmony.md)准备原生库、ArkWeb 页面和 HAP。下面的命令适用于 Android 和 iOS。

先在根目录执行 `pnpm install --frozen-lockfile`。按 [Tauri 开发指南](https://v2.tauri.app/develop/) 配置目标平台，仅在首次生成对应的原生工程时运行 `init`。初始化后核对权限、签名和应用标识，再选择开发运行或构建。

### Android

Tauri 配置保留 `com.asarua.hw-share`。由于 [Android 的应用 ID 规则](https://developer.android.com/build/configure-app-module#application-id) 不允许使用连字符，[Tauri 构建工具](https://docs.rs/tauri-build/latest/src/tauri_build/lib.rs.html#706-718) 会将 Android 原生绑定中的末段转换为 `hw_share`。

安装 Android Studio、JDK、Android SDK、NDK 和目标架构的 Rust 工具链。仓库仅保留 Android 宿主入口 [MainActivity.kt](../src-tauri/gen/android/app/src/main/java/com/asarua/hw_share/MainActivity.kt)。首次检出时，若 `src-tauri/gen/android/gradlew` 尚不存在，仍需执行下方的 `init`。

```sh
pnpm tauri android init
pnpm tauri android dev
pnpm tauri android build
```

Android 宿主按[系统栏和屏幕开孔的实际边距](https://developer.android.com/develop/ui/views/layout/webapps/understand-window-insets)调整 WebView 容器，仅将已处理的边距清零后传给网页。回归测试时分别切换三键导航与手势导航，旋转屏幕，确认底部三个标签和收件弹窗按钮可点击。编辑设备名后收起键盘，检查底部没有多余空白。

如需只构建一种架构，运行 `pnpm tauri android build --apk --split-per-abi --target i686`，将 `i686` 替换为下表对应的目标。工作流逐个构建并核对 APK 内原生库的 ABI。

| Android ABI | Rust 目标 | Tauri `--target` | 发布文件后缀 |
| --- | --- | --- | --- |
| `arm64-v8a` | `aarch64-linux-android` | `aarch64` | `android-arm64.apk` |
| `x86` | `i686-linux-android` | `i686` | `android-x86.apk` |
| `x86_64` | `x86_64-linux-android` | `x86_64` | `android-x86_64.apk` |

在本机检查多个 Android 架构时，每次执行 `cargo check` 只传一个 `--target`，等本次完成再检查下一项。多个目标共用 Cargo 缓存并行编译时，Tauri 文件插件可能同时创建同一份 Android API 目录。GitHub 工作流已将各架构分配给独立的运行器。

检查生成的 `AndroidManifest.xml` 是否声明 `android.permission.INTERNET`。若生成项目的 `targetSdk` 为 37 或更高，按 [Android 局域网权限说明](https://developer.android.com/privacy-and-security/local-network-permission) 补充 `ACCESS_LOCAL_NETWORK` 声明和运行时授权，并验证拒绝和撤销权限时的行为。选择文档后，平台层负责读取系统授予的资源，不能把 `content://` 地址当作文件系统路径。

#### Android 签名与更新

从 v0.2.3 起，GitHub Releases 中的三个 APK 使用同一张固定证书签名。手机优先选择 ARM64。v0.2.2 的 Release 保留原来的未签名 APK。无论由 PR、手动运行还是推送触发，Actions 构建任务上传的 APK 均未签名。

只有推送到 `main` 且需要发布新版本时，`release` 任务才会读取 GitHub Actions Secrets。构建任务不接收密钥。`ANDROID_KEYSTORE_BASE64` 保存经过 Base64 编码的 PKCS#12 密钥库，库中只有一个密钥别名 `hw-share`。`ANDROID_KEYSTORE_PASSWORD` 保存密钥库密码。请离线妥善备份密钥库和密码，勿提交到仓库或写入构建日志。

可用 Android SDK Build Tools 的 `apksigner` 验签，例如检查 v0.2.3 的 ARM64 包。

```sh
apksigner verify --verbose --print-certs hw-share-0.2.3-android-arm64.apk
```

确认验签成功，再将输出中的签名证书 SHA-256 指纹与[签名脚本](../.github/scripts/android_signing.py)中固定的公开指纹核对。`SHA256SUMS.txt` 中的是每个下载文件的散列值，各架构和版本的文件散列值可以不同。

覆盖更新需保持应用 ID 和签名证书一致。若已安装的调试版或自行签名版与发布包签名冲突，请先在旧版「偏好设置 → 收件箱」通过「另存为」导出所需文件，确认备份可用后再决定是否卸载。卸载会删除应用私有目录中的文件。自行构建和分发时，请使用自己的应用 ID、密钥库和证书指纹，勿复用本项目的发布身份。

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

1. 输入新设备名但不保存，开启共享后检查对端看到的名称与设置页标明的已保存名称一致。刷新列表或切换网络后，旧选择应失效。
2. 发送一个小文件和一个跨多个数据块的大文件，逐批确认并核对收发双方的文件大小和摘要。双向传输时检查两条进度，取消本机发送后，对方发来的文件应继续接收。
3. 分别执行拒收、30 秒不操作、发送方取消和关闭共享，检查旧邀请无法继续授权。
4. 在移动端测试切换后台、网络授权被撤销、文档访问失效和剩余空间不足。在桌面端测试托盘开关、隐藏窗口和退出后的端口释放。
