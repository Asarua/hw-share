using System.Buffers.Binary;
using System.IO.Pipes;
using System.Runtime.InteropServices;
using System.Security.AccessControl;
using System.Security.Principal;
using System.Text.Json;
using System.Threading.Channels;
using Fenxiang.App.UI;
using Fenxiang.Core.Ipc;
using Microsoft.Win32.SafeHandles;

namespace Fenxiang.App.Service;

/// <summary>
/// One interactive decision per service request. The shell command carries only
/// an opaque pipe name. File and device information never goes through the public
/// status endpoint, a temporary file, or the task scheduler.
/// </summary>
internal static class DesktopTransferPrompt
{
    private const string PipePrefix = "Fenxiang-Consent-";
    private const int MaxPromptBytes = 256 * 1024;
    private const int MaxReplyBytes = 1024;
    private sealed record Reply(bool Refresh, string? Choice);

    internal static async Task<string?> AskAsync(
        TransferPrompt prompt,
        Func<CancellationToken, Task<TransferPrompt>>? refresh,
        CancellationToken ct)
    {
        try
        {
            using var lifetime = CancellationTokenSource.CreateLinkedTokenSource(ct);
            lifetime.CancelAfter(TimeSpan.FromSeconds(prompt.TimeoutSeconds));
            var token = lifetime.Token;
            token.ThrowIfCancellationRequested();

            var session = UserSessionNotifier.ActiveSession;
            using var user = UserSessionNotifier.OpenInteractiveIdentity(session);
            if (user?.User is not { } sid || user.IsSystem)
                return null;

            string name = PipePrefix + Guid.NewGuid().ToString("N");
            using var pipe = CreateServer(name, sid);
            // Hold the process handle until the decision, including PID verification.
            using var child = UserSessionNotifier.StartDesktopProcess(
                user, "--transfer-prompt " + name, activate: true, out var pid);
            if (child is null)
                return null;

            using (var startup = CancellationTokenSource.CreateLinkedTokenSource(token))
            {
                startup.CancelAfter(TimeSpan.FromSeconds(12));
                await pipe.WaitForConnectionAsync(startup.Token).ConfigureAwait(false);
            }

            if (!GetNamedPipeClientProcessId(pipe.SafePipeHandle, out var connectedPid) ||
                connectedPid != pid)
                return null;

            var current = prompt;
            while (session == UserSessionNotifier.ActiveSession)
            {
                await WriteAsync(pipe, current, MaxPromptBytes, token).ConfigureAwait(false);
                var reply = await ReadAsync<Reply>(pipe, MaxReplyBytes, token).ConfigureAwait(false);
                if (token.IsCancellationRequested || session != UserSessionNotifier.ActiveSession)
                    return null;

                if (!reply.Refresh)
                {
                    if (prompt.Incoming)
                        return reply.Choice == "accept" ? "accept" : null;
                    return !string.IsNullOrEmpty(reply.Choice) &&
                        current.Devices.Any(d => d.Id == reply.Choice) ? reply.Choice : null;
                }
                if (refresh is null || prompt.Incoming)
                    return null;
                current = await refresh(token).ConfigureAwait(false);
            }
        }
        catch (Exception ex) when (ex is OperationCanceledException or EndOfStreamException)
        {
            // Timeout, window close, and service shutdown all mean no consent.
        }
        catch (Exception ex)
        {
            StartupLog.Write("desktop_prompt_err:" + ex.GetType().Name);
        }

        return null;
    }

    private static NamedPipeServerStream CreateServer(string name, SecurityIdentifier user)
    {
        var system = new SecurityIdentifier(WellKnownSidType.LocalSystemSid, null);
        var network = new SecurityIdentifier(WellKnownSidType.NetworkSid, null);
        var acl = new PipeSecurity();
        acl.SetAccessRuleProtection(isProtected: true, preserveInheritance: false);
        acl.SetOwner(system);
        acl.AddAccessRule(new PipeAccessRule(network, PipeAccessRights.FullControl, AccessControlType.Deny));
        acl.AddAccessRule(new PipeAccessRule(system, PipeAccessRights.FullControl, AccessControlType.Allow));
        // NamedPipeClientStream requests GENERIC_WRITE, including FILE_APPEND_DATA
        // (CreateNewInstance). A single live instance is enforced by the kernel.
        acl.AddAccessRule(new PipeAccessRule(user, PipeAccessRights.ReadWrite |
            PipeAccessRights.CreateNewInstance | PipeAccessRights.Synchronize, AccessControlType.Allow));
        return NamedPipeServerStreamAcl.Create(name, PipeDirection.InOut, 1,
            PipeTransmissionMode.Byte, PipeOptions.Asynchronous, 4096, 16384, acl);
    }

    // Invoked on the STA main thread, outside the settings window's single-instance mutex.
    internal static int RunClient(string pipeName)
    {
        if (!pipeName.StartsWith(PipePrefix, StringComparison.Ordinal) ||
            pipeName.Length != PipePrefix.Length + 32 ||
            !Guid.TryParseExact(pipeName.AsSpan(PipePrefix.Length), "N", out _))
            return 2;

        try
        {
            using var pipe = new NamedPipeClientStream(".", pipeName, PipeDirection.InOut,
                PipeOptions.Asynchronous, TokenImpersonationLevel.Identification);
            pipe.Connect(5000);
            if (pipe.GetAccessControl().GetOwner(typeof(SecurityIdentifier)) is not SecurityIdentifier owner ||
                !owner.IsWellKnown(WellKnownSidType.LocalSystemSid) ||
                !GetNamedPipeServerSessionId(pipe.SafePipeHandle, out var session) || session != 0)
                return 2;

            using var lifetime = new CancellationTokenSource(TimeSpan.FromSeconds(12));
            var prompt = ReadAsync<TransferPrompt>(pipe, MaxPromptBytes, lifetime.Token)
                .GetAwaiter().GetResult();
            lifetime.CancelAfter(TimeSpan.FromSeconds(prompt.TimeoutSeconds));

            // Always keep a read pending. Even an idle dialog closes promptly if
            // the service stops, the peer cancels, or the server deadline expires.
            var updates = Channel.CreateBounded<TransferPrompt>(1);
            var monitor = ReadUpdatesAsync(pipe, updates.Writer, lifetime);
            try
            {
                async Task<TransferPrompt> RefreshAsync(CancellationToken ct)
                {
                    using var request = CancellationTokenSource.CreateLinkedTokenSource(ct, lifetime.Token);
                    await WriteAsync(pipe, new Reply(true, null), MaxReplyBytes, request.Token)
                        .ConfigureAwait(false);
                    return await updates.Reader.ReadAsync(request.Token).ConfigureAwait(false);
                }

                Application.SetHighDpiMode(HighDpiMode.PerMonitorV2);
                Application.SetUnhandledExceptionMode(UnhandledExceptionMode.ThrowException);
                Application.EnableVisualStyles();
                Application.SetCompatibleTextRenderingDefault(false);
                using var form = new TransferPromptForm(prompt, RefreshAsync, lifetime.Token);
                Application.Run(form);

                if (!lifetime.IsCancellationRequested && !string.IsNullOrEmpty(form.Choice))
                {
                    WriteAsync(pipe, new Reply(false, form.Choice), MaxReplyBytes, lifetime.Token)
                        .GetAwaiter().GetResult();
                }
                return 0;
            }
            finally
            {
                lifetime.Cancel();
                monitor.GetAwaiter().GetResult();
            }
        }
        catch (Exception ex)
        {
            StartupLog.Write("desktop_client_err:" + ex.GetType().Name);
            return 1;
        }
    }

    private static async Task ReadUpdatesAsync(
        PipeStream pipe, ChannelWriter<TransferPrompt> writer, CancellationTokenSource lifetime)
    {
        try
        {
            while (!lifetime.IsCancellationRequested)
            {
                var prompt = await ReadAsync<TransferPrompt>(pipe, MaxPromptBytes, lifetime.Token)
                    .ConfigureAwait(false);
                if (!writer.TryWrite(prompt))
                    break;
            }
        }
        catch (Exception ex) when (ex is IOException or OperationCanceledException or JsonException or InvalidDataException)
        {
            // Lost or invalid messages always cancel the dialog.
        }
        finally
        {
            writer.TryComplete();
            lifetime.Cancel();
        }
    }

    private static async Task<T> ReadAsync<T>(PipeStream pipe, int limit, CancellationToken ct)
        where T : class
    {
        var header = new byte[4];
        await pipe.ReadExactlyAsync(header, ct).ConfigureAwait(false);
        int length = BinaryPrimitives.ReadInt32LittleEndian(header);
        if (length <= 0 || length > limit)
            throw new InvalidDataException();
        var body = new byte[length];
        await pipe.ReadExactlyAsync(body, ct).ConfigureAwait(false);
        return JsonSerializer.Deserialize<T>(body) ?? throw new InvalidDataException();
    }

    private static async Task WriteAsync<T>(
        PipeStream pipe, T message, int limit, CancellationToken ct)
    {
        var body = JsonSerializer.SerializeToUtf8Bytes(message);
        if (body.Length > limit)
            throw new InvalidDataException();
        var header = new byte[4];
        BinaryPrimitives.WriteInt32LittleEndian(header, body.Length);
        await pipe.WriteAsync(header, ct).ConfigureAwait(false);
        await pipe.WriteAsync(body, ct).ConfigureAwait(false);
    }

    [DllImport("kernel32.dll")]
    [return: MarshalAs(UnmanagedType.Bool)]
    private static extern bool GetNamedPipeClientProcessId(SafePipeHandle pipe, out int pid);

    [DllImport("kernel32.dll")]
    [return: MarshalAs(UnmanagedType.Bool)]
    private static extern bool GetNamedPipeServerSessionId(SafePipeHandle pipe, out uint session);
}
