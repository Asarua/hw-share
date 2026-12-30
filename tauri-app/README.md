# Fenxiang 0.4.0 · Tauri 2

[项目首页](../README.md) · [Windows 服务版](../docs/windows.md) · [许可范围](../LICENSE) · [第三方声明](../THIRD_PARTY_NOTICES.md)

此目录包含共享的 Rust 业务核心和 React 界面。桌面版调用现有 StarRiver 协议组件。包含该组件的完整版本受非商业限制，详见 [HiShare 原始许可](../LICENSES/HiShare-LICENSE.md)。

## 使用

1. Windows 便携包请整包解压，保持 `fenxiang-tauri.exe` 与 `fenxiang-bridge.exe` 同目录，双击前者。安装包已包含这两个文件。无需另装 .NET 运行时。Windows 需要 WebView2。
2. 首次打开时局域网共享为关闭。可以在「偏好设置」修改设备名称和接收文件夹。开启共享后，本机将通过网络通告名称、局域网地址、端口和协议标识，请仅在可信的局域网开启。
3. 若 Windows 服务版已在运行，请用原版的「停止服务」先释放 TCP 和 UDP 5684。原服务若设置为随系统启动，重启后仍会按原设置运行。新版不会自动关闭、替换或卸载原服务。
4. 开启右上角的「局域网共享」，手动选择接收设备，添加或拖放普通文件，再点击「发送文件」。同名设备请核对地址。刷新、设备变化或离线后需要重新选择。名称和地址均无法证明对端身份。
5. 收件邀请逐批确认。发起方取消、服务停止、会话过期或 30 秒内无人确认时拒收。接收目录默认为下载目录下的 Fenxiang。
6. 桌面默认启用托盘。托盘菜单支持恢复窗口、选文件、打开接收文件夹、启停共享和退出。关闭托盘后关闭窗口会退出应用。退出 Tauri 应用会结束它自己的传输进程，停止收发。它不注册开机启动或系统服务。Linux 桌面需要支持系统托盘 / AppIndicator。
7. 传输记录只保留本次运行最近 100 条，可手动清空。偏好和设备身份保存在当前用户的应用配置目录和本地数据目录，应用标识为 `io.fenxiang.transfer`。不要分享私钥和配置目录。

## 功能边界

| 能力 | 桌面版 | Android / iOS |
| --- | --- | --- |
| 业务规则、状态、操作契约 | 共用 Rust 核心 | 共用 Rust 核心 |
| 界面 | 侧栏、双栏工作区、拖放、托盘 | 小屏底部导航、紧凑设备选择、收件底部弹窗和安全区 |
| 局域网传输 | 内置 StarRiver / DFile 适配器 | 原生传输未接入，显式禁用共享 |
| 系统文件 | 受控选择和本地目录 | 已预留 Tauri 文件选择器和 URI 资源句柄，需对接原生授权及存储 |

Tauri 版目前只包含局域网通道。Windows 专用的蓝牙、Wi-Fi Direct、密钥提取、资源管理器右键菜单和 Windows 服务管理仍由 Windows 服务版提供。移动截图和界面自动测试使用模拟数据，仅用于检查布局和交互。

## 构建桌面客户端

安装当前稳定 Rust、Node.js 22.12+、npm、.NET 8 SDK 和 [Tauri 平台构建依赖](https://v2.tauri.app/start/prerequisites/)。在目标系统上原生构建。Linux 需要 GTK、WebKitGTK 4.1、AppIndicator 等依赖，完整包名见 [桌面构建工作流](../.github/workflows/tauri-desktop.yml)。

```sh
cd tauri-app
npm ci
npm run desktop
```

`npm run desktop` 先准备当前 Rust host 对应的协议组件，再启动 Tauri 开发窗口。仅运行 `npm run dev` 可预览网页，普通浏览器没有本机能力。生产页面不加载网络字体、外部脚本或远程 UI。

```sh
npm run bridge -- --self-test
npm run check
cargo test --manifest-path src-tauri/Cargo.toml --locked --lib
npm run package
```

输出在 `src-tauri/target/release/bundle`。Windows 生成 NSIS，macOS 生成 APP 和 DMG，Linux 生成 DEB 和 AppImage。便携运行时请把主程序和同级协议组件一起交付。macOS 分发还需要开发者签名和公证。仓库工作流配置了 Windows x64、macOS Intel / Apple Silicon 和 Linux x64 各自构建，只有实际在对应主机运行后才能证明产物可用。

## 平台能力与业务边界

- `src-tauri/src/model.rs` 定义 Action、Snapshot、TransferEvent 和两个 Rust 接口。Host 提供文件选择、授权、目录、持久化和界面通知。Transport 提供发现、发送、取消与接收决策。
- `src-tauri/src/core.rs` 管理服务生命周期、任务互斥、设备重新核对、文件授权、单次接收决策、限时、历史和状态版本。它不引用 Win32、Tauri 窗口、平台 API、子进程或具体协议。
- `src-tauri/src/lib.rs` 在编译期装配平台实现。桌面模块处理系统窗口、托盘、原生文件选择、拖放和打开目录。只有 Rust 能把本地授权映射成发送资源。网页无法提交任意文件路径或启动指定程序。
- `src-tauri/src/bridge.rs` 是现有协议的适配器。仅在用户开启共享时启动应用旁的固定程序，通过私有标准输入输出管道并发传递请求和事件。桌面二进制由 [Tauri externalBin](https://v2.tauri.app/develop/sidecar/) 按目标平台打包。已有 C# 握手、加密和文件分帧逻辑复用 Fenxiang.Core，未把 Windows 窗体或系统服务引入客户端。
- `src/port.ts` 是界面调用 Tauri 的边界。服务状态由 Rust 发布，界面丢弃晚到的旧版本。布局依据视口和安全区，业务规则不依赖屏幕宽度。
- Rust 单元测试中同一个 Core 使用模拟移动文件句柄与测试传输实现，覆盖失效选择、授权隔离和拒收行为。协议自检只使用回环临时端口，适合没有附近设备的 CI 环境。

## 移动端后续接入

移动目标不引入桌面辅助进程和系统托盘。当前移动入口与界面可供接入开发，尚无可用的手机互传成品。生成原生项目需要相应平台工具链。

```sh
npm run tauri -- android init
npm run tauri -- ios init
```

iOS 需要在 macOS 上配合 Xcode，Android 需要 Android Studio、JDK、SDK 和 NDK。按平台分别执行上述命令。后续在 `mobile.rs` 装配同一 Transport 接口的原生实现，或通过 [Tauri 移动插件](https://v2.tauri.app/develop/plugins/develop-mobile/) 接入 Kotlin / Swift。Android 需要处理内容 URI 授权、局域网发现权限和前台生命周期。iOS 需要处理系统文档授权、局域网访问及组播限制。失去所需权限、切换后台或无法弹出确认时应拒绝新邀请。原生能力验证通过前保持 available=false。
