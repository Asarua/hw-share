using System.Globalization;
using System.Text;
using Fenxiang.Core.StarRiver;

namespace Fenxiang.Core.Ipc;

/// <summary>Only display data and a per-scan opaque selection ID cross the desktop bridge.</summary>
public sealed record TransferDevice(string Id, string Name, string Channel, string Detail);

public sealed record TransferPrompt(bool Incoming, string Peer, string Detail, int FileCount,
    long TotalBytes, string FirstFile, int TimeoutSeconds, TransferDevice[] Devices, string Hint)
{
    // A legacy service does not understand these commands and must never auto-send the files.
    public const string EnqueueCommand = "choose_and_enqueue";
    public const string SendCommand = "choose_and_send";
    public const string Accept = "accept";

    public static string Display(string? value, int limit = 80)
    {
        if (string.IsNullOrWhiteSpace(value)) return "";
        var text = new System.Text.StringBuilder();
        foreach (var rune in value.EnumerateRunes())
        {
            if (text.Length >= limit) { text.Append('…'); break; }
            if (System.Text.Rune.GetUnicodeCategory(rune) is UnicodeCategory.Control
                or UnicodeCategory.Format or UnicodeCategory.LineSeparator or UnicodeCategory.ParagraphSeparator)
                continue;
            text.Append(rune.ToString());
        }
        return text.ToString().Trim();
    }
}

/// <summary>Snapshot all fields instead of retaining a mutable discovery-cache entry.</summary>
public sealed record LanRecipient(string Id, string Host, int Port, string Name, string Kind)
{
    public static LanRecipient From(StarRiverPeer peer) =>
        new(peer.Id, peer.Host, peer.Port, peer.Name, peer.Kind);

    public bool StillAvailable(IEnumerable<StarRiverPeer> peers) =>
        peers.Any(p => p.Accepts && p.IsOnline && From(p) == this);
}

/// <summary>Each refresh replaces the entire list. A choice is usable once and only in its own scan.</summary>
public sealed class TransferChoices<T> where T : class
{
    private readonly Dictionary<string, T> _targets = new(StringComparer.Ordinal);
    private readonly List<TransferDevice> _devices = new();

    public TransferDevice[] Devices => _devices.ToArray();

    public void Clear()
    {
        _targets.Clear();
        _devices.Clear();
    }

    public void Add(T target, string? name, string channel, string detail)
    {
        string id = Guid.NewGuid().ToString("N");
        _targets.Add(id, target);
        var label = TransferPrompt.Display(name);
        _devices.Add(new(id, label.Length > 0 ? label : "未命名设备", channel, TransferPrompt.Display(detail)));
    }

    public T? Take(string? choice)
    {
        T? result = choice is null ? null : _targets.GetValueOrDefault(choice);
        Clear();
        return result;
    }
}

/// <summary>Reject unattended or overlapping offers. A decision never authorizes a later batch.</summary>
public sealed class IncomingConsent
{
    private int _busy;

    public async Task<bool> ConfirmAsync(TransferPrompt offer,
        Func<TransferPrompt, CancellationToken, Task<string?>> ask, CancellationToken ct)
    {
        if (!offer.Incoming || ct.IsCancellationRequested ||
            Interlocked.CompareExchange(ref _busy, 1, 0) != 0)
            return false;

        try
        {
            using var deadline = CancellationTokenSource.CreateLinkedTokenSource(ct);
            deadline.CancelAfter(TimeSpan.FromSeconds(offer.TimeoutSeconds));
            string? result = await ask(offer, deadline.Token).WaitAsync(deadline.Token).ConfigureAwait(false);
            return !deadline.IsCancellationRequested && result == TransferPrompt.Accept;
        }
        catch (Exception)
        {
            return false;
        }
        finally
        {
            Volatile.Write(ref _busy, 0);
        }
    }
}
