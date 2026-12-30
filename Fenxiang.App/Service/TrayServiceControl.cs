using System.ComponentModel;
using System.Diagnostics;
using System.Security.Principal;

namespace Fenxiang.App.Service;

/// <summary>Explicit tray actions never install, remove, or reconfigure the service.</summary>
internal static class TrayServiceControl
{
    internal const string StartCommand = "--start-existing-service";
    internal const string StopCommand = "--stop-existing-service";

    private const int Failed = 1;
    private const int TimedOut = 1460;

    // Only a fixed verb crosses the elevation boundary. The child does not show its own UI.
    internal static int Run(string command)
    {
        try
        {
            switch (command)
            {
                case StartCommand:
                    ServiceInstaller.StartIfStopped();
                    break;
                case StopCommand:
                    ServiceInstaller.StopIfRunning();
                    if (ServiceInstaller.QueryState() is not (ServiceState.Stopped or ServiceState.NotInstalled))
                        return Failed;
                    break;
                default:
                    return Failed;
            }
            return 0;
        }
        catch (TimeoutException) { return TimedOut; }
        catch (Win32Exception ex) { return ex.NativeErrorCode == 0 ? Failed : ex.NativeErrorCode; }
        catch (Exception) { return Failed; }
    }

    // Both ShellExecute (including the UAC prompt) and SCM calls can block for seconds.
    internal static Task<string?> RequestAsync(bool start) => Task.Run(() =>
    {
        int result;
        try
        {
            string command = start ? StartCommand : StopCommand;
            using var identity = WindowsIdentity.GetCurrent();
            if (new WindowsPrincipal(identity).IsInRole(WindowsBuiltInRole.Administrator))
            {
                result = Run(command);
            }
            else
            {
                using var helper = Process.Start(new ProcessStartInfo
                {
                    FileName = Environment.ProcessPath ?? throw new InvalidOperationException(),
                    Arguments = command,
                    UseShellExecute = true,
                    Verb = "runas",
                    WindowStyle = ProcessWindowStyle.Hidden
                });

                if (helper is null)
                    return "无法启动服务控制程序，请重试。";
                result = helper.WaitForExit(45000) ? helper.ExitCode : TimedOut;
            }
        }
        catch (Win32Exception ex) { result = ex.NativeErrorCode == 0 ? Failed : ex.NativeErrorCode; }
        catch (Exception) { result = Failed; }

        string action = start ? "启动" : "停止";
        return result switch
        {
            0 => null,
            1223 => $"已取消{action}后台服务。",
            5 => $"需要管理员权限才能{action}后台服务。",
            1060 => "后台服务尚未安装，请先在设置中安装。",
            1058 => "Windows 已禁用该服务，请先在系统的“服务”中启用。",
            1053 or TimedOut => $"等待后台服务{action}超时，请稍后检查服务状态。",
            _ => $"后台服务{action}失败（错误码 {result}），请检查服务状态。"
        };
    });
}
