## 下载说明

| 系统 | 文件 |
| --- | --- |
| Windows | Intel 或 AMD 设备选 `windows-x64`，ARM64 设备选 `windows-arm64`。均提供安装程序和便携 ZIP。安装版支持右键「用 HW Share 发送」 |
| Linux | `uname -m` 显示 `x86_64` 选 `linux-x64`，显示 `aarch64` 选 `linux-arm64`。两种架构均提供 DEB 和 AppImage |
| macOS | Intel 选择 `macos-x64`，Apple 芯片选择 `macos-arm64`。提供 DMG 和应用 ZIP |
| Android | 按设备或模拟器架构选择 `android-arm64`、`android-x86`（32 位）或 `android-x86_64`（64 位）。APK 需签名后安装。面向 Android 17 的构建仍需适配局域网权限 |
| iOS ARM64 | `ios-arm64-unsigned.ipa`，需开发者签名和描述文件。设备发现还需要组播权限 |
| OpenHarmony API 12（实验性） | 按设备 ABI 选择 `openharmony-arm64-v8a`、`openharmony-armeabi-v7a`、`openharmony-x86_64`、`openharmony-riscv64` 或 `openharmony-loongarch64`。HAP 需开发者签名，RISC-V 64 适用于 RV64GC / LP64D，龙架构需要支持 LoongArch64 / LP64D 的系统，尚待真机验证 |

macOS 应用使用 Ad-Hoc 签名，未经 Apple Developer ID 签名或公证，首次打开时仍可能被系统拦截。Windows 安装包未配置开发者签名。移动端包供开发者测试。请用 `SHA256SUMS.txt` 校验下载的文件。

仅在可信局域网内开启共享，发送前核对接收设备。完整版本仅限非商业用途，请阅读随包许可和第三方声明。
