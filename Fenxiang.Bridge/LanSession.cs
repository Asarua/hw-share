using System.Net;
using Fenxiang.Core.Ipc;
using Fenxiang.Core.StarRiver;

namespace Fenxiang.Bridge;

internal sealed record Peer(string Id, string Name, string Host, int Port, string Kind);
internal sealed record Offer(string OfferId, string Name, string Host, int Count, long Bytes, long ExpiresAt);
internal sealed record TransferResult(int Count, long Bytes);

/// <summary>One opt-in LAN session. Only the parent pipe can supply files and consent.</summary>
internal sealed class LanSession : IDisposable
{
    internal const string PortUnavailable = "无法独占局域网端口 5684，请先停止旧版 Fenxiang 服务或其他占用程序。";
    private static readonly TimeSpan DecisionWindow = TimeSpan.FromSeconds(30);

    private readonly StarRiverIdentity _identity;
    private readonly StarRiverEngine _engine;
    private readonly StarRiverDiscovery? _discovery;
    private readonly Func<IReadOnlyList<StarRiverPeer>> _online;
    private readonly Action<string, object> _emit;
    private readonly object _gate = new();
    private readonly Dictionary<LanRecipient, string> _choices = new();
    private readonly Dictionary<string, long> _lastProgress = new();
    private bool _closed;
    private CancellationTokenSource? _send;
    private Pending? _pending;
    private sealed record Pending(string Id, TaskCompletionSource<bool> Decision);

    public int Port => _engine.ListenPort;

    private LanSession(StarRiverIdentity identity, string name, string saveDir, Action<string, object> emit,
        Func<IReadOnlyList<StarRiverPeer>>? loopbackPeers)
    {
        _identity = identity;
        _emit = emit;
        if (loopbackPeers is null)
        {
            _discovery = new StarRiverDiscovery(identity, name);
            _online = _discovery.GetOnlinePeers;
        }
        else _online = loopbackPeers;
        _engine = new StarRiverEngine(identity, name, () => saveDir, ip => _discovery?.GetPeerNameByHost(ip), _ => { });
        _engine.OnIncomingOfferAsync = ConfirmAsync;
        _engine.CancelOffersOnDisconnect = true;
        _engine.ProgressChanged += Progress;
        _engine.ReceiveCompleted += (sender, _, result) =>
        {
            lock (_gate)
            {
                if (!_closed)
                    _emit("received", new { name = Label(sender), count = result.SavedFiles.Count, bytes = result.TotalBytes });
            }
        };
    }

    public static LanSession Open(string name, string saveDir, string identityDir, Action<string, object> emit,
        Func<IReadOnlyList<StarRiverPeer>>? loopbackPeers = null)
    {
        // The test hook is never selected through IPC. It runs without UDP or LAN listeners.
        string keyDir = Path.Combine(identityDir, "star-river");
        if (OperatingSystem.IsWindows()) Directory.CreateDirectory(keyDir);
        else Directory.CreateDirectory(keyDir, UnixFileMode.UserRead | UnixFileMode.UserWrite | UnixFileMode.UserExecute);
        var keyPath = Path.Combine(keyDir, "identity.pem");
        var identity = StarRiverIdentity.LoadOrCreate(keyPath);
        var session = new LanSession(identity, name, saveDir, emit, loopbackPeers);
        try
        {
            if (!File.Exists(keyPath)) throw new BridgeError("无法保存本机设备身份，请检查应用目录权限。");
            if (!OperatingSystem.IsWindows())
                File.SetUnixFileMode(keyPath, UnixFileMode.UserRead | UnixFileMode.UserWrite);

            if (session._discovery is null)
                session._engine.StartServer(0, IPAddress.Loopback, exclusive: true);
            else
            {
                session._engine.StartServer(StarRiverDiscovery.Port, exclusive: true);
                if (!session._discovery.Start(exclusive: true)) throw new BridgeError(PortUnavailable);
            }
            return session;
        }
        catch
        {
            session.Dispose();
            throw;
        }
    }

    private static string Label(string value) =>
        TransferPrompt.Display(value) is { Length: > 0 } name ? name : "未命名设备";

    public void Scan()
    {
        lock (_gate) _choices.Clear();
        _discovery?.RefreshNetworkBindings();
    }

    private IEnumerable<LanRecipient> Available()
    {
        // Do not bind a choice to a name, IP or discovery identifier alone.
        var peers = _online().Where(p => p.Accepts && p.IsOnline && !string.IsNullOrWhiteSpace(p.Id))
            .Select(LanRecipient.From).ToArray();
        var identities = peers.ToLookup(p => p.Id, StringComparer.OrdinalIgnoreCase);
        var addresses = peers.ToLookup(p => (p.Host, p.Port));
        return peers.Where(p => identities[p.Id].Count() == 1 && addresses[(p.Host, p.Port)].Count() == 1);
    }

    public Peer[] Peers()
    {
        lock (_gate)
        {
            var live = Available().OrderBy(p => p.Name, StringComparer.Ordinal)
                .ThenBy(p => p.Host, StringComparer.Ordinal).Take(128).ToArray();
            foreach (var removed in _choices.Keys.Except(live).ToArray()) _choices.Remove(removed);
            return live.Select(p =>
            {
                if (!_choices.TryGetValue(p, out string? id))
                    _choices[p] = id = Guid.NewGuid().ToString("N");
                return new Peer(id, Label(p.Name), p.Host, p.Port, p.Kind);
            }).ToArray();
        }
    }

    public async Task<TransferResult> SendAsync(string? peerId, string[]? files)
    {
        if (string.IsNullOrWhiteSpace(peerId)) throw new BridgeError("请先选择接收设备。");
        if (files is not { Length: > 0 and <= 4096 } ||
            files.Any(f => string.IsNullOrWhiteSpace(f) || !Path.IsPathFullyQualified(f) || !File.Exists(f)))
            throw new BridgeError("请重新选择可读取的文件。");

        using var cts = new CancellationTokenSource();
        LanRecipient target;
        lock (_gate)
        {
            if (_closed) throw new BridgeError("分享已关闭。");
            if (_send is not null) throw new BridgeError("已有发送任务，请稍后再试。");
            target = _choices.FirstOrDefault(pair => pair.Value == peerId).Key
                ?? throw new BridgeError("设备选择已失效，请重新选择。");
            if (!Available().Contains(target))
            {
                _choices.Remove(target);
                throw new BridgeError("设备已离线或地址发生变化，请重新选择。");
            }
            _send = cts;
        }

        try
        {
            // The transfer engine performs some synchronous socket polling. Never block stdin.
            var result = await Task.Run(() => _engine.SendFilesAsync(target.Host, target.Port,
                target.Name, files, cts.Token), cts.Token).ConfigureAwait(false);
            return new TransferResult(result.SentFiles.Count, result.TotalBytes);
        }
        catch (Exception) when (cts.IsCancellationRequested)
        {
            // Some protocol wait loops surface cancellation as a timeout or a closed socket.
            throw new OperationCanceledException(cts.Token);
        }
        finally
        {
            lock (_gate) _send = null;
        }
    }

    public void Cancel()
    {
        lock (_gate) _send?.Cancel();
    }

    private async Task<bool> ConfirmAsync(StarRiverIncomingOffer incoming, CancellationToken ct)
    {
        using var deadline = CancellationTokenSource.CreateLinkedTokenSource(ct);
        deadline.CancelAfter(DecisionWindow);
        var pending = new Pending(Guid.NewGuid().ToString("N"),
            new TaskCompletionSource<bool>(TaskCreationOptions.RunContinuationsAsynchronously));
        lock (_gate)
        {
            if (_closed || _pending is not null || ct.IsCancellationRequested) return false;
            _pending = pending;
        }

        try
        {
            _emit("offer", new Offer(pending.Id, Label(incoming.PeerName), incoming.PeerIp,
                incoming.FileCount, incoming.TotalBytes, DateTimeOffset.UtcNow.Add(DecisionWindow).ToUnixTimeMilliseconds()));
            var accepted = await pending.Decision.Task.WaitAsync(deadline.Token).ConfigureAwait(false);
            lock (_gate) return accepted && !_closed && !deadline.IsCancellationRequested;
        }
        catch (Exception) { return false; }
        finally
        {
            lock (_gate) _pending = null;
            _emit("offerClosed", new { offerId = pending.Id });
        }
    }

    public void Answer(string offerId, bool accept)
    {
        lock (_gate)
        {
            if (_pending is null || _pending.Id != offerId || !_pending.Decision.TrySetResult(accept))
                throw new BridgeError("这次分享已结束或确认已过期。");
        }
    }

    private void Progress(StarRiverTransferProgress progress)
    {
        lock (_gate)
        {
            if (_closed) return;
            string name = Label(progress.PeerName);
            if (progress.Completed && !progress.Success)
            {
                if (progress.Direction == "recv") _emit("receiveFailed", new { name, error = "接收失败，请检查网络和保存位置。" });
                return;
            }
            var now = Environment.TickCount64;
            if (!progress.Completed && progress.BytesTransferred > 0 &&
                _lastProgress.TryGetValue(progress.Direction, out var previous) && now - previous < 150)
                return;
            _lastProgress[progress.Direction] = now;
            _emit("progress", new
            {
                progress.Direction, name, file = TransferPrompt.Display(Path.GetFileName(progress.CurrentFile), 160),
                bytes = progress.BytesTransferred, total = progress.TotalBytes,
                speed = double.IsFinite(progress.SpeedMBps) ? progress.SpeedMBps : 0,
            });
        }
    }

    public void Dispose()
    {
        lock (_gate)
        {
            if (_closed) return;
            _closed = true;
            _pending?.Decision.TrySetResult(false);
            _send?.Cancel();
            _choices.Clear();
        }
        _discovery?.Dispose();
        _engine.Dispose();
        _identity.Dispose();
    }
}
