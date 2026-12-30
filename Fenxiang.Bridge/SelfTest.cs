using System.Net;
using System.Net.Sockets;
using System.Threading.Channels;
using Fenxiang.Core.StarRiver;

namespace Fenxiang.Bridge;

// No native dialogs, fixed ports, registry writes, external devices or UDP broadcasts.
internal static class SelfTest
{
    private static void Check(bool condition, string label)
    {
        if (!condition) throw new InvalidOperationException(label);
        Console.WriteLine("PASS " + label);
    }

    private static async Task RejectAsync(Func<Task> action, string label)
    {
        bool rejected = false;
        try { await action(); }
        catch (BridgeError) { rejected = true; }
        Check(rejected, label);
    }

    public static async Task<int> RunAsync()
    {
        var temp = Directory.CreateTempSubdirectory("fenxiang-bridge-");
        try
        {
            using var timeout = new CancellationTokenSource(TimeSpan.FromSeconds(50));
            var token = timeout.Token;
            var offers = Channel.CreateUnbounded<Offer>();
            var received = new TaskCompletionSource(TaskCreationOptions.RunContinuationsAsynchronously);
            int closed = 0;
            void OnEvent(string kind, object data)
            {
                if (kind == "offer") offers.Writer.TryWrite((Offer)data);
                if (kind == "received") received.TrySetResult();
                if (kind == "offerClosed") Interlocked.Increment(ref closed);
            }

            var inbox = Path.Combine(temp.FullName, "inbox");
            var file = Path.Combine(temp.FullName, "文档.txt");
            var bytes = new byte[256 * 1024 + 37];
            Random.Shared.NextBytes(bytes);
            await File.WriteAllBytesAsync(file, bytes, token);
            using var receiver = LanSession.Open("接收端", inbox, Path.Combine(temp.FullName, "receiver"),
                OnEvent, () => []);
            var device = new StarRiverPeer
            {
                Id = "recipient", Host = IPAddress.Loopback.ToString(), Port = receiver.Port,
                Name = "接收端", Kind = "computer",
            };
            using var sender = LanSession.Open("发送端", inbox, Path.Combine(temp.FullName, "sender"),
                (_, _) => { }, () => [device]);

            using (var identity = StarRiverIdentity.LoadOrCreate(Path.Combine(temp.FullName, "other.pem")))
            using (var duplicate = new StarRiverEngine(identity, "other", () => inbox, _ => null, _ => { }))
            {
                bool blocked = false;
                try { duplicate.StartServer(receiver.Port, IPAddress.Loopback, exclusive: true); }
                catch (SocketException) { blocked = true; }
                Check(blocked, "exclusive bind rejects duplicate listeners");
            }

            string Choose() => sender.Peers().Single().Id;
            Task<TransferResult> Send(string? target) => sender.SendAsync(target, [file]).WaitAsync(token);
            await RejectAsync(() => Send(null), "no implicit selection");
            await RejectAsync(() => Send(device.Host), "raw addresses cannot route a batch");
            string stale = Choose();
            Check(Choose() == stale && stale != device.Id, "opaque ids survive polling");
            sender.Scan();
            await RejectAsync(() => Send(stale), "rescan invalidates a previous selection");
            stale = Choose();
            device.Port++;
            await RejectAsync(() => Send(stale), "changed endpoint invalidates selection");
            device.Port--;
            stale = Choose();
            device.Id = "replacement";
            await RejectAsync(() => Send(stale), "replacement invalidates selection");
            stale = Choose();
            device.LastSeenUtc = DateTime.UtcNow.AddMinutes(-1);
            await RejectAsync(() => Send(stale), "offline device invalidates selection");
            device.LastSeenUtc = DateTime.UtcNow;

            var sending = Send(Choose());
            var preview = await offers.Reader.ReadAsync(token);
            Check(preview.Count == 1 && preview.Bytes == bytes.Length && !Directory.Exists(inbox),
                "no writes before consent");
            await RejectAsync(() => { receiver.Answer("wrong-id", true); return Task.CompletedTask; },
                "unrelated answer ignored");
            receiver.Answer(preview.OfferId, false);
            bool refused = false;
            try { await sending; }
            catch (OperationCanceledException) when (!token.IsCancellationRequested) { refused = true; }
            Check(refused && !Directory.Exists(inbox), "explicit rejection leaves no files");

            sending = Send(Choose());
            var next = await offers.Reader.ReadAsync(token);
            await RejectAsync(() => { receiver.Answer(preview.OfferId, true); return Task.CompletedTask; },
                "old answer cannot authorize next batch");
            receiver.Answer(next.OfferId, true);
            var result = await sending;
            await received.Task.WaitAsync(token);
            Check(result.Count == 1 && result.Bytes == bytes.Length && closed == 2, "accepted loopback transfer");
            Check(File.ReadAllBytes(Path.Combine(inbox, Path.GetFileName(file))).SequenceEqual(bytes),
                "received file bytes match");

            device.LastSeenUtc = DateTime.UtcNow;
            sending = Send(Choose());
            var cancelled = await offers.Reader.ReadAsync(token);
            sender.Cancel();
            bool interrupted = false;
            try { await sending; }
            catch (OperationCanceledException) when (!token.IsCancellationRequested) { interrupted = true; }
            for (int i = 0; i < 100 && Volatile.Read(ref closed) < 3; i++)
                await Task.Delay(50, token);
            Check(interrupted && closed == 3 && Directory.GetFiles(inbox).Length == 1,
                "sender cancellation closes pending prompt without another file");
            await RejectAsync(() => { receiver.Answer(cancelled.OfferId, true); return Task.CompletedTask; },
                "disconnected sender cannot be approved");
            return 0;
        }
        catch (Exception ex)
        {
            Console.Error.WriteLine("FAIL " + ex.GetType().Name + ": " + ex.Message);
            return 1;
        }
        finally
        {
            temp.Delete(recursive: true);
        }
    }
}
