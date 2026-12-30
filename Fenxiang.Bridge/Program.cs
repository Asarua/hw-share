using System.Net.Sockets;
using System.Text;
using System.Text.Json;
using System.Text.Json.Serialization;
using Fenxiang.Core.Ipc;

namespace Fenxiang.Bridge;

// Only messages deliberately constructed here may cross the process boundary.
internal sealed class BridgeError(string message) : Exception(message);

internal sealed record Request(long Id, string Op, string? Name, string? SaveDir, string? IdentityDir,
    string? PeerId, string[]? Files, string? OfferId, bool? Accept);

internal static class Program
{
    private static readonly JsonSerializerOptions Json = new()
    {
        PropertyNamingPolicy = JsonNamingPolicy.CamelCase,
        UnmappedMemberHandling = JsonUnmappedMemberHandling.Disallow,
        MaxDepth = 8,
    };

    public static async Task<int> Main(string[] args)
    {
        if (args is ["--self-test"])
            return await SelfTest.RunAsync();
        if (args.Length != 0) return 2;

        using var input = new StreamReader(Console.OpenStandardInput(), new UTF8Encoding(false, true));
        using var output = new StreamWriter(Console.OpenStandardOutput(), new UTF8Encoding(false))
            { AutoFlush = true, NewLine = "\n" };
        var writerGate = new object();
        LanSession? session = null;
        void Write(object message)
        {
            var line = JsonSerializer.Serialize(message, Json);
            lock (writerGate) output.WriteLine(line);
        }

        void Emit(string kind, object data) => Write(new { @event = kind, data });
        LanSession Online() => session ?? throw new BridgeError("请先开启局域网分享。");

        async Task<object?> Execute(Request request)
        {
            switch (request.Op)
            {
                case "start":
                    if (session is not null)
                        throw new BridgeError("分享已开启，请先停止再修改设置。");
                    var name = TransferPrompt.Display(request.Name, 60);
                    if (string.IsNullOrEmpty(name) || !Absolute(request.SaveDir) || !Absolute(request.IdentityDir))
                        throw new BridgeError("请设置设备名和有效的本地目录。");
                    session = LanSession.Open(name, request.SaveDir!, request.IdentityDir!, Emit);
                    return new { port = session.Port };
                case "stop":
                    session?.Dispose();
                    session = null;
                    break;
                case "peers":
                    return Online().Peers();
                case "scan":
                    Online().Scan();
                    break;
                case "send":
                    return await Online().SendAsync(request.PeerId, request.Files);
                case "cancel":
                    Online().Cancel();
                    break;
                case "answer" when request.Accept.HasValue && request.OfferId is not null:
                    Online().Answer(request.OfferId, request.Accept.Value);
                    break;
                default:
                    throw new BridgeError("无法识别的操作或缺少必要参数。");
            }
            return null;
        }

        async Task Reply(string line)
        {
            long? id = null;
            try
            {
                using var doc = JsonDocument.Parse(line, new JsonDocumentOptions { MaxDepth = 8 });
                var root = doc.RootElement;
                if (root.ValueKind != JsonValueKind.Object || !root.TryGetProperty("id", out var number) ||
                    number.ValueKind != JsonValueKind.Number || !number.TryGetInt64(out var value))
                    throw new JsonException();
                id = value;
                var request = root.Deserialize<Request>(Json) ?? throw new JsonException();
                var data = await Execute(request);
                Write(new { id, ok = true, data });
            }
            catch (Exception ex)
            {
                // Never expose local paths, exception details, raw payloads or identity material.
                string error = ex switch
                {
                    BridgeError => ex.Message,
                    JsonException => "命令格式无效。",
                    SocketException { SocketErrorCode: SocketError.AddressAlreadyInUse or SocketError.AccessDenied }
                        => LanSession.PortUnavailable,
                    SocketException => "无法连接局域网设备，请检查两端网络和防火墙。",
                    OperationCanceledException => "发送已取消或对方拒绝了分享。",
                    TimeoutException => "等待对方响应超时。",
                    UnauthorizedAccessException => "没有访问指定文件或目录的权限。",
                    IOException => "文件读写或传输连接失败。",
                    _ => "操作失败，请检查设备状态后重试。",
                };
                Write(new { id, ok = false, error });
            }
        }

        try
        {
            // Commands begin in stdin order. Only sends await a worker, leaving
            // stdin available for answers and cancellation while data is flowing.
            while (input.ReadLine() is { } line)
                _ = Reply(line);
        }
        catch (Exception ex) when (ex is IOException or DecoderFallbackException)
        {
            return 1;
        }
        finally
        {
            session?.Dispose();
        }
        return 0;
    }

    private static bool Absolute(string? path) =>
        !string.IsNullOrWhiteSpace(path) && Path.IsPathFullyQualified(path);
}
