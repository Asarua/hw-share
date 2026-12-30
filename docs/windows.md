# Windows 服务版 · 手动确认版

[返回项目首页](../README.md) · [Tauri 桌面版](../tauri-app/README.md) · [许可范围](../LICENSE)

版本 **v0.3.7-manual.2**，基于 [ahuaiab/fenxiang v0.3.7](https://github.com/ahuaiab/fenxiang/tree/fd4b706606dd5e3889398a71b9822197b93ca612)。适合 Windows 10/11 x64 上的后台收发、资源管理器右键发送，以及没有共同局域网时的 BLE + Wi-Fi Direct 传输。

## 安装与切换

1. 把 `fenxiang.exe` 放到准备长期使用的目录，首次运行时按提示授权安装 `FenxiangService`。服务以 `LocalSystem` 身份运行，默认随 Windows 启动。安装后请保留该文件。
2. 若已有服务，打开新版后核对提示中的程序路径，再确认是否切换。仅打开新界面不会更新原服务的收件策略。
3. Tauri 版与服务版都要使用 UDP/TCP `5684`。切换到 Tauri 前先停止 Windows 服务，切回服务版前先关闭 Tauri 共享。不要同时启动两个接收端。

## 手动收发

在资源管理器中右键选择「发送」，或在设置中点击「选文件并发送…」。即使只发现一台设备，也要手动选定并确认发送。同名设备请核对通道、IP 地址或蓝牙标识尾号。

- 选择窗口超过 120 秒后取消。重新搜索会清空选择，目标离线、拒绝或传输失败时不会改发其他设备。
- 来件必须逐批点击「接收」。点击「拒绝」、关闭确认窗口、30 秒未确认或没有可用的交互桌面时均拒收。旧配置中的自动接收不会生效。
- 「同局域网仅显示单个广播」可在物理局域网可用时暂停重复蓝牙广播。断开局域网后恢复蓝牙接收。
- 手动检查更新会连接上游 GitHub。安装上游版本可能覆盖本分支的手动收发功能。

## 托盘与后台服务

| 操作 | 结果 |
| --- | --- |
| 启用系统托盘 | 最小化或关闭设置窗口后隐藏到托盘。左键或再次双击 EXE 可恢复 |
| 关闭托盘并显示设置 | 保存关闭偏好，之后关闭窗口会退出设置程序 |
| 退出托盘 | 保留下次启动的托盘偏好，后台服务状态保持不变 |
| 停止后台服务 | 暂停收发，可能中断正在进行的传输。服务仍保留原来的启动类型 |
| 启动后台服务 | 恢复已安装的服务，Windows 可能要求管理员授权 |

托盘偏好位于 `%LOCALAPPDATA%\Fenxiang\tray.json`。手动停止后再次打开设置不会自动重启服务。如果服务设置为自动启动，重启电脑后仍会运行。

## 可选的外部密钥

同局域网传输无需外部密钥。BLE + Wi-Fi Direct 通道需要兼容的无线网卡、驱动和你有权使用的外部密钥。设备、系统和网络环境会影响速度与会话时长，大文件建议使用局域网通道。

可在设置中导入已有的 `.key` 文件，也可以拖入有权使用的本地安装包或解压目录。支持 `.exe`、`.zip` 和 `.7z`。缺少 7-Zip 时，程序会询问是否通过 winget 安装。也可以使用 `fenxiang.exe --import-dir <目录>`。

下方仅展示格式。请勿把实际密钥提交到仓库或问题反馈中。

```ini
[Nearby]
Auth3=<outer-hex-encoded-ascii-hex-of-16-byte-seed>
Seed1=<32-hex-chars-16-bytes>
Seed2=<32-hex-chars-16-bytes>
BaseKey=<32-hex-chars-16-bytes>
```

导入结果保存在 `%PROGRAMDATA%\Fenxiang\auth\share.key`。共享电脑还应检查本机目录权限、活动桌面和接收路径。

## 构建与测试

在 Windows x64 上安装 [.NET 8 SDK](https://dotnet.microsoft.com/download/dotnet/8.0)，从仓库根目录运行以下 PowerShell 命令。

```powershell
dotnet build Fenxiang.sln -c Release
dotnet run --project Fenxiang.Tests -c Release --no-build

# 依赖本机 .NET 8 Desktop Runtime
dotnet publish Fenxiang.App\Fenxiang.App.csproj -c Release -r win-x64 --self-contained false `
  -p:PublishSingleFile=true -o dist\win-x64-fdd

# 自包含单文件
dotnet publish Fenxiang.App\Fenxiang.App.csproj -c Release -r win-x64 --self-contained true `
  -p:PublishSingleFile=true -p:IncludeNativeLibrariesForSelfExtract=true `
  -p:EnableCompressionInSingleFile=true -o dist\win-x64
```

本机编译文件未签名时，Windows 可能显示安全提示。分发时应一并提供 [许可证](../LICENSE)、[第三方声明](../THIRD_PARTY_NOTICES.md) 及 [许可原文](../LICENSES/)。

## 故障反馈

在设置中清理日志后，用不敏感的文件复现一次。服务日志为 `%PROGRAMDATA%\Fenxiang\service.log`，界面和右键启动日志为 `%LOCALAPPDATA%\Fenxiang\startup.log`。先检查并脱敏，再提供必要片段、版本、系统、网卡型号和所用传输通道。发现安全问题请按照 [安全说明](../SECURITY.md) 私下反馈。
