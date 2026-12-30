using Fenxiang.Core.Config;
using Fenxiang.Core.Ipc;
using Fenxiang.Core.StarRiver;
using Fenxiang.Radio;

namespace Fenxiang.App.Services;

/// <summary>One batch, one choice. Routing data never comes from the desktop.</summary>
internal sealed class OutgoingSelection
{
    private readonly TransferChoices<object> _targets = new();
    private readonly AppConfig _config;
    private readonly StarRiverDiscovery? _lan;
    private readonly ShareSendEngine _bluetooth;

    public TransferPrompt Initial { get; }

    public OutgoingSelection(IReadOnlyList<string> paths, AppConfig config,
        StarRiverDiscovery? lan, ShareSendEngine bluetooth)
    {
        _config = config;
        _lan = lan;
        _bluetooth = bluetooth;
        long total = paths.Sum(path => new FileInfo(path).Length);
        Initial = new(false, "", "", paths.Count, total,
            TransferPrompt.Display(Path.GetFileName(paths[0]), 160), 120, [], "");
    }

    public async Task<TransferPrompt> RefreshAsync(CancellationToken ct)
    {
        _targets.Clear();
        _lan?.TriggerScan();
        Task waitForLan = _lan is null ? Task.CompletedTask : Task.Delay(1500, ct);
        IReadOnlyList<DiscoveredShareDevice> devices = [];
        string hint = "";
        if (string.IsNullOrWhiteSpace(_config.Auth3KeyPath) || !File.Exists(_config.Auth3KeyPath))
        {
            hint = "未配置蓝牙密钥，仅搜索局域网。请确认对方已开启分享。";
        }
        else
        {
            try
            {
                devices = await _bluetooth.DiscoverAsync(_config, TimeSpan.FromSeconds(3), ct)
                    .ConfigureAwait(false);
            }
            catch (Exception ex) when (!ct.IsCancellationRequested)
            {
                StartupLog.Write("picker_scan:" + ex.GetType().Name);
                hint = "蓝牙搜索不可用。请检查蓝牙、密钥和接收设备的分享设置。";
            }
        }

        await waitForLan.ConfigureAwait(false);
        ct.ThrowIfCancellationRequested();
        if (_lan is not null)
        {
            foreach (var peer in _lan.GetOnlinePeers().Where(p => p.Accepts).Take(128))
            {
                var target = LanRecipient.From(peer);
                _targets.Add(target, target.Name, "局域网", $"{peer.KindLabel}  ·  {target.Host}");
            }
        }

        foreach (var device in devices.Take(128))
        {
            var suffix = device.SummaryHex.Length > 6 ? device.SummaryHex[^6..] : device.SummaryHex;
            _targets.Add(device, device.DeviceName, "蓝牙直连",
                $"标识尾号 {suffix}  ·  信号 {device.BestRssiDbm} dBm");
        }

        return Initial with { Devices = _targets.Devices, Hint = hint };
    }

    public object? Take(string? choice) => _targets.Take(choice);
}
