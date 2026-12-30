# Security Policy & Privacy Disclosure

本仓库包含两个客户端。以下 Windows 服务权限、回环端口和日志路径适用于 [Windows 服务版](docs/windows.md)。[Tauri 桌面版](tauri-app/README.md) 默认关闭共享，开启后通过本地管道控制配套的协议进程，退出应用时停止该进程。两个版本的完整发行包均包含 StarRiver，使用和分发范围见 [LICENSE](LICENSE)。

## 1. 漏洞反馈 / Reporting a Vulnerability

如果你在 `Fenxiang` 中发现安全漏洞（例如本地 IPC 越权、路径穿越、服务提权风险或协议解析异常），请不要直接提交公开 Issue，建议通过仓库的 **GitHub Security Advisories**（私密漏洞报告）联系维护者。我们将在确认后尽快修复并发布说明。

## 2. 系统权限说明 / Privileges & Architecture

- **Windows Service (`FenxiangService`, `LocalSystem`)**：
  - 蓝牙低功耗（BLE）底层广播控制与 Wi-Fi Direct 热点托管在 Windows 上需要系统级无线电访问权限。采用单一 `LocalSystem` 后台服务可避免每次文件传输弹出 UAC 提权提示，同时将桌面交互保持在非提权（`asInvoker`）上下文中。
- **本地回环 IPC (`127.0.0.1`)**：
  - 服务仅监听本机回环地址 `127.0.0.1` 的临时端口，并在每次启动时生成高熵随机令牌（写入 `%PROGRAMDATA%\Fenxiang\ipc.json`）。
  - 所有非本机网络接口均不可访问该控制通道；请求必须携带匹配的当前会话令牌，否则立即拒绝。
- **一次性通知进程 (`--notify`)**：
  - 传输完成时，后台服务通过 `WTSQueryUserToken` + `CreateProcessAsUserW` 在当前登录用户会话（非 `SYSTEM`）中启动短暂的桌面浮窗，4.5 秒后自动退出。

- **一次性传输确认窗口**　服务为每一次选择或确认创建独立的本机命名管道，验证活动会话和窗口进程。设备和文件摘要通过管道传递。过期选择、断连与未确认请求不会触发传输。

## 3. 隐私与数据声明 / Privacy

- **网络访问**　局域网及蓝牙发现可能暴露设备名、地址和稳定标识。手动查更新时会访问 GitHub，并在请求头中包含版本。用户同意后可调用 winget 安装 7-Zip。
- **纯本地存储**：配置、自动生成的本机 RSA 密钥对、用户自行导入的外部 `.key` 文件及运行日志仅保存在本机 `%PROGRAMDATA%\Fenxiang\`（或 `%LOCALAPPDATA%\Fenxiang\`）目录中。
- **本机隔离**　共享目录中的部分文件对本机普通用户可读。使用共享电脑时注意来件、桌面提示和接收路径的可见性。提交日志前请人工检查并脱敏。
- **本地构建**　手动确认版由本机编译，未使用下述上游签名流程。

## 4. 代码签名策略 / Code Signing Policy

Windows 服务版沿用上游的[可选签名流程](.github/workflows/release.yml)，其中包含 [SignPath](https://signpath.io/) 与 [SignPath Foundation](https://signpath.org/) 的配置。需要另行获批并启用该流程。当前本地构建和 [Tauri 构建工作流](.github/workflows/tauri-desktop.yml) 生成的包未签名。使用前请核对实际文件的数字签名和发布来源。
