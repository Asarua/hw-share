using System.Text.Json;
using System.Text.Json.Serialization;

namespace Fenxiang.Core.Config;

/// <summary>Each Windows user chooses independently whether to show the tray icon.</summary>
public sealed class TrayPreferences(string? dataDir = null)
{
    private readonly string _directory = dataDir ?? SharedDataPaths.DefaultUserDataDir();
    private sealed record Settings([property: JsonPropertyName("enabled")] bool? Enabled);

    /// <summary>Keep the tray accessible when the file is absent or unreadable.</summary>
    public bool Load()
    {
        try
        {
            var path = Path.Combine(_directory, "tray.json");
            if (!File.Exists(path))
                return true;

            return JsonSerializer.Deserialize<Settings>(File.ReadAllText(path))?.Enabled ?? true;
        }
        catch (Exception ex) when (ex is JsonException or IOException or UnauthorizedAccessException
                                        or System.Security.SecurityException or ArgumentException or NotSupportedException)
        {
            return true;
        }
    }

    /// <summary>Replace the preference file atomically and report write errors to the caller.</summary>
    public void Save(bool enabled)
    {
        Directory.CreateDirectory(_directory);
        var path = Path.Combine(_directory, "tray.json");
        var temp = path + ".tmp-" + Guid.NewGuid().ToString("N");
        try
        {
            File.WriteAllText(temp, JsonSerializer.Serialize(new Settings(enabled)));
            File.Move(temp, path, overwrite: true);
        }
        catch
        {
            try { File.Delete(temp); }
            catch { /* Preserve the original write error. */ }
            throw;
        }
    }
}
