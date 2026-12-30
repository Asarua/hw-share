using System.Net;
using System.Net.Sockets;
using System.Text.Json;
using Fenxiang.Core.Config;
using Fenxiang.Core.Ipc;
using Fenxiang.Core.Protocol;
using Fenxiang.Core.StarRiver;

namespace Fenxiang.Tests;

internal sealed class TransferConsentTests
{
    private static TransferPrompt Offer() =>
        new(true, "Phone", "LAN", 1, 123, "example.txt", 3, [], "");

    [Test]
    public static void OnlyChosenDuplicateNameIsRoutedOnce()
    {
        var targets = new TransferChoices<string>();
        targets.Add("lan-A", "Phone", "LAN", "test address");
        targets.Add("ble-B", "Phone", "BLE", "test label");
        var displayed = targets.Devices;
        Check.Equal(2, displayed.Length, "distinct rows");
        Check.False(displayed[0].Id == displayed[1].Id, "opaque ids must differ");
        Check.Equal("ble-B", targets.Take(displayed[1].Id), "must select exact route");
        Check.Null(targets.Take(displayed[0].Id), "consumed choices cannot be reused");
    }

    [Test]
    public static void RefreshCancellationAndNoSelectionNeverAutoPick()
    {
        var targets = new TransferChoices<string>();
        targets.Add("A", "A", "LAN", "");
        var stale = targets.Devices.Single().Id;
        targets.Clear();
        targets.Add("B", "A", "LAN", "");
        Check.Null(targets.Take(stale), "stale id must not resolve to a replacement");
        targets.Add("A", "A", "LAN", "");
        Check.Null(targets.Take(null), "sole target is not automatically accepted");
        targets.Add("A", "A", "LAN", "");
        Check.Null(targets.Take("A"), "display name is not a choice");
        Check.Null(targets.Take(""), "empty list never selects");
    }

    [Test]
    public static void OfflineMovedOrReplacedPeerStopsSend()
    {
        var row = new StarRiverPeer { Id = "id", Name = "Phone", Host = "192.0.2.2", Port = 1234 };
        var picked = LanRecipient.From(row);
        Check.True(picked.StillAvailable([row]), "same live peer");
        Check.False(picked.StillAvailable([]), "disconnected");
        row.Host = "192.0.2.3";
        Check.False(picked.StillAvailable([row]), "changed endpoint");
        row.Host = picked.Host;
        row.Id = "different";
        Check.False(picked.StillAvailable([row]), "different device on same endpoint");
        row.Id = picked.Id;
        row.Accepts = false;
        Check.False(picked.StillAvailable([row]), "no longer accepting");
        row.Accepts = true;
        row.LastSeenUtc = DateTime.UtcNow.AddMinutes(-1);
        Check.False(picked.StillAvailable([row]), "expired");
    }

    [Test]
    public static void NoImplicitConsentEvenWithLegacyConfiguration()
    {
        using var temp = new TempDir();
        var store = new AppConfigStore(temp.Path);
        File.WriteAllText(store.ConfigPath, """{"autoAcceptInbound":true}""");
        Check.False(store.Load().AutoAcceptInbound, "old setting cannot bypass the prompt");
        Check.False(TransferPrompt.EnqueueCommand == "enqueue_send", "old service cannot auto-send");
        Check.False(TransferPrompt.SendCommand == "send", "no legacy CLI route");
    }

    [Test]
    public static void IncomingMustBeExplicitAndPerBatch()
    {
        var gate = new IncomingConsent();
        bool Test(string? result) => gate.ConfirmAsync(Offer(),
            (_, _) => Task.FromResult(result), default).GetAwaiter().GetResult();
        Check.True(Test("accept"), "explicit permission");
        Check.False(Test(null), "closing cannot reuse previous approval");
        Check.False(Test("yes"), "unknown response");
        Check.False(gate.ConfirmAsync(Offer(), (_, _) => throw new IOException(), default)
            .GetAwaiter().GetResult(), "missing desktop");
        Check.False(gate.ConfirmAsync(Offer(), (_, _) => Task.FromResult<string?>("accept"),
            new CancellationToken(true)).GetAwaiter().GetResult(), "shutdown");
    }

    [Test]
    public static void BusyOrExpiredOfferIsRejected()
    {
        var gate = new IncomingConsent();
        var pending = new TaskCompletionSource<string?>(TaskCreationOptions.RunContinuationsAsynchronously);
        using var stop = new CancellationTokenSource();
        var first = gate.ConfirmAsync(Offer(), (_, _) => pending.Task, stop.Token);
        var second = gate.ConfirmAsync(Offer(), (_, _) => Task.FromResult<string?>("accept"), default);
        Check.False(second.GetAwaiter().GetResult(), "second offer must not share a decision");
        stop.Cancel();
        Check.False(first.GetAwaiter().GetResult(), "cancelled while visible");
        var expired = gate.ConfirmAsync(Offer() with { TimeoutSeconds = 1 }, (_, _) => pending.Task, default);
        Check.False(expired.WaitAsync(TimeSpan.FromSeconds(4)).GetAwaiter().GetResult(), "timeout");
        pending.SetResult("accept");
        Check.False(expired.Result, "a late click cannot change the result");
    }

    [Test]
    public static void DialogContentIsBoundedAndSingleLine()
    {
        Check.Equal("AB", TransferPrompt.Display(" A\r\n\u202eB "), "strip direction and control characters");
        Check.Equal("abc…", TransferPrompt.Display("abcdef", 3), "long names");
        var restored = JsonSerializer.Deserialize<TransferPrompt>(JsonSerializer.Serialize(Offer()));
        Check.Equal("example.txt", restored!.FirstFile, "prompt payload");
    }

    [Test]
    public static void Lan_Loopback_NoWriteBeforeDecisionOrAfterRejection()
    {
        using var temp = new TempDir();
        using var idA = StarRiverIdentity.LoadOrCreate(temp.Combine("a.pem"));
        using var idB = StarRiverIdentity.LoadOrCreate(temp.Combine("b.pem"));
        var output = temp.Combine("inbox");
        var file = temp.Combine("test.txt");
        File.WriteAllText(file, "example");
        using var sender = new StarRiverEngine(idA, "sender", () => output, _ => null, _ => { });
        using var receiver = new StarRiverEngine(idB, "receiver", () => output, _ => null, _ => { });
        using var timeout = new CancellationTokenSource(TimeSpan.FromSeconds(12));
        var offerSeen = new TaskCompletionSource<StarRiverIncomingOffer>(TaskCreationOptions.RunContinuationsAsynchronously);
        var decision = new TaskCompletionSource<bool>(TaskCreationOptions.RunContinuationsAsynchronously);
        receiver.OnIncomingOfferAsync = (offer, token) =>
        {
            offerSeen.TrySetResult(offer);
            return decision.Task.WaitAsync(token);
        };
        var port = receiver.StartServer(0, IPAddress.Loopback);
        Task Send() => sender.SendFilesAsync("127.0.0.1", port, "receiver", [file], timeout.Token);
        // Local socket connects can complete synchronously. Run the sender on its own
        // worker so a synchronous socket poll cannot block the simulated user.
        var sending = Task.Run(Send);
        var preview = offerSeen.Task.WaitAsync(timeout.Token).GetAwaiter().GetResult();
        Check.Equal(1, preview.FileCount, "one incoming file");
        Check.Equal(7L, preview.TotalBytes, "correct advertised size");
        Check.False(sending.IsCompleted, "sender must wait for consent");
        Check.False(Directory.Exists(output), "nothing may be written before consent");
        decision.SetResult(false);
        Check.Throws<OperationCanceledException>(() => sending.GetAwaiter().GetResult(), "explicit rejection");
        receiver.OnIncomingOfferAsync = null;
        Check.Throws<OperationCanceledException>(() => Send().GetAwaiter().GetResult(), "absent prompt");
        Check.False(timeout.IsCancellationRequested, "both refusals must reach the sender");
        Check.False(Directory.Exists(output), "rejected files never touch disk");
    }

    [Test]
    public static void Dtcp_Loopback_RejectAfterPreviewNeverConfirms()
    {
        using var listener = new TcpListener(IPAddress.Loopback, 0);
        listener.Start();
        using var client = new TcpClient();
        client.Connect((IPEndPoint)listener.LocalEndpoint);
        using var server = listener.AcceptTcpClient();
        var reply = Task.Run(() =>
        {
            using var rx = new DtcpCommandReceiver(server.Client, 3000);
            rx.RespondVersion(DtcpProtocol.DtcpVersion600Line);
            rx.SendSession();
            rx.SendPreviewOk();
            rx.RejectPreview();
        });
        using var sender = new DtcpCommandSender(client.Client, readTimeoutMs: 3000);
        sender.ExchangeVersion();
        sender.ReceiveSession();
        sender.ReceivePreviewOk();
        Check.Throws<DtcpPeerRejectedException>(() => sender.ReceiveConfirm(), "explicit rejection");
        reply.GetAwaiter().GetResult();
    }
}
