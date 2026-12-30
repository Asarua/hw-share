# <img src="tauri-app/brand.svg" width="36" alt=""> Fenxiang · 文件互传

在同一局域网内发现附近设备，选好接收方再发送。每一批来件都需要你确认，30 秒内未确认会自动拒收。

本项目是 [ahuaiab/fenxiang](https://github.com/ahuaiab/fenxiang) 的独立衍生版本。仓库保留 Windows 服务版，并新增基于 Tauri 2、Rust 和 React 的跨平台客户端。项目与设备厂商无隶属或背书关系。

**[快速上手](#快速上手) · [平台支持](#平台支持) · [构建指南](tauri-app/README.md) · [参考项目](#参考项目) · [许可范围](#许可范围)**

> [!IMPORTANT]
> 主体代码按 MIT 许可开源。两个桌面版本都包含 StarRiver 模块，**完整版本仅限非商业用途**。使用或分发前请阅读 [LICENSE](LICENSE) 和 [第三方声明](THIRD_PARTY_NOTICES.md)。

<p align="center">
  <img src="docs/images/desktop.png" width="74%" alt="桌面端在左右两栏中选择接收设备和待发文件">
  <img src="docs/images/mobile.png" width="23%" alt="移动端将接收方和文件列表纵向排列，底部提供页面导航">
</p>

<p align="center"><sub>桌面与移动布局预览。图中设备和文件为模拟数据，移动端尚未接入实际收发。</sub></p>

## 快速上手

使用 **Tauri 桌面版 0.4.0** 时，两端需要在同一局域网内，并使用兼容的分享协议。局域网传输无需导入外部密钥。

1. **打开客户端。** Windows 便携包请完整解压，运行 `fenxiang-tauri.exe`，保留同目录的 `fenxiang-bridge.exe`。也可以[从源码构建](#从源码构建)。
2. **开启共享。** 默认关闭。可以先在「偏好设置」修改设备名称和接收文件夹，再打开右上角的「局域网共享」。
3. **发送文件。** 从「附近设备」点选一台设备，拖入或选择文件，核对接收方后点击「发送文件」。刷新后需重新选择。设备离线或地址变化时不会改发给其他设备。
4. **接收文件。** 核对发送方、文件数量和大小后选择「接收」或「拒绝」。局域网邀请可能不含文件名。收到的文件默认保存在下载目录下的 `Fenxiang` 文件夹。

**找不到设备？** 先确认双方已开启共享、路由器没有启用客户端隔离，并检查可信网络上的 UDP 和 TCP `5684` 通信。若端口已被 Windows 服务版占用，请先在服务版中选择「停止服务」。仅关闭托盘不会释放服务占用的端口。

## 平台支持

| 平台 | 当前进度 |
| --- | --- |
| Windows x64 | 已构建 Tauri 安装包与便携包，验证了窗口、托盘和协议回环收发 |
| macOS Intel / Apple Silicon | 已配置 APP 与 DMG 构建，待实机验证 |
| Linux x64 | 已配置 DEB 与 AppImage 构建，待实机验证 |
| Android | 移动界面已适配，ARM64 Rust 库编译检查通过，原生传输待接入 |
| iOS | 已提供移动界面和平台接口，原生传输待接入，构建待验证 |

### 选择哪个桌面版本

| 对比项 | [Tauri 桌面版](tauri-app/README.md) | [Windows 服务版](docs/windows.md) |
| --- | --- | --- |
| 程序入口 | `fenxiang-tauri` | `fenxiang.exe` |
| 传输方式 | 局域网 StarRiver / DFile | 局域网，另支持配置密钥后使用 BLE + Wi-Fi Direct |
| 后台行为 | 手动开启共享，退出应用后停止 | `FenxiangService` 独立运行，退出设置窗口后服务可继续收发 |
| 适用场景 | 按需分享、拖放文件、查看本次传输记录 | 资源管理器右键发送、后台常驻、无局域网传输 |

两个版本分别保存设置和设备身份。启用系统托盘时，关闭窗口会隐藏界面。要暂停收发，请关闭共享或停止对应服务。

## 隐私与反馈

开启发现后，附近设备可能看到本机名称、地址和协议标识。设备名称可以重复，请通过其他方式核对对方身份，只在可信网络开启共享。Tauri 版的传输记录仅保存在本次会话中，最多 100 条。

反馈问题时请注明客户端版本、操作系统和复现步骤。不要提交未脱敏的日志、真实文件名、设备地址、`share.key`、`ipc.json` 或私钥。安全问题请参阅 [安全与隐私说明](SECURITY.md)。

## 从源码构建

安装当前稳定版 Rust、Node.js 22.12 或更高版本、.NET 8 SDK 及 [Tauri 平台依赖](https://v2.tauri.app/start/prerequisites/)。从仓库根目录执行以下命令。

```sh
cd tauri-app
npm ci
npm run desktop
```

退出开发程序后，运行 `npm run package` 生成本机安装包。构建脚本会准备配套的协议组件。测试命令、目录结构和平台接口见 [Tauri 开发指南](tauri-app/README.md)，Windows 服务版的构建与配置见 [服务版指南](docs/windows.md)。

## 参考项目

| 项目 | 与本仓库的关系 |
| --- | --- |
| [ahuaiab/fenxiang](https://github.com/ahuaiab/fenxiang/tree/fd4b706606dd5e3889398a71b9822197b93ca612) | 直接上游，基于 v0.3.7 的 `fd4b706` 继续开发。沿用其 C# 协议核心、Windows 服务、无线电适配和测试 |
| [SoulLinkIly/HiShare](https://github.com/SoulLinkIly/HiShare) | StarRiver 局域网互操作协议参考。作者 LCH，采用 PolyForm Noncommercial 1.0.0 |
| [NaiDao233/Flow-PCManager-1.1](https://github.com/NaiDao233/Flow-PCManager-1.1/tree/main/src/starriver-share) | 上游列出的 C# / .NET 8 协议移植参考，具体为 `src/starriver-share` 模块 |

本分支增加了手动选择设备、逐批确认收件、可选托盘和跨平台界面。感谢上述项目的作者与贡献者。协议规范、版权原文和依赖许可见 [THIRD_PARTY_NOTICES.md](THIRD_PARTY_NOTICES.md)。

## 许可范围

- **MIT 部分**　除下述模块和另有声明的第三方内容外，项目代码采用 [MIT License](LICENSE)。复制或分发全部或实质性部分时，应保留版权与许可声明。
- **StarRiver 模块**　[`Fenxiang.Core/StarRiver/`](Fenxiang.Core/StarRiver/) 沿用上游的 [PolyForm Noncommercial 1.0.0](LICENSES/HiShare-LICENSE.md) 非商业使用限制。
- **完整版本**　当前两个桌面版本都包含该模块。按上游声明，完整版本仅限个人学习和开源非商业用途使用与分发。商业使用前需移除或独立替换受限模块，或取得相关权利人的商业授权。仅在界面中关闭共享不会移除该模块。

分发时请随附 [LICENSE](LICENSE)、[第三方声明](THIRD_PARTY_NOTICES.md) 和 [LICENSES](LICENSES/) 中的相关原文。
