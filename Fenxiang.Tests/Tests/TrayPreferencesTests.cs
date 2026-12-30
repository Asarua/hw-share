using Fenxiang.Core.Config;

namespace Fenxiang.Tests;

internal sealed class TrayPreferencesTests
{
    [Test]
    public static void TrayPreferences_DefaultsToEnabledWithoutCreatingFiles()
    {
        using var temp = new TempDir();
        var user = temp.Combine("new-user");
        Check.True(new TrayPreferences(user).Load(), "first launch shows the tray");
        Check.False(Directory.Exists(user), "reading defaults leaves the profile untouched");
    }

    [Test]
    public static void TrayPreferences_ReloadsBothValuesAndKeepsUsersSeparate()
    {
        using var temp = new TempDir();
        var first = temp.Combine("first");
        var second = temp.Combine("second");
        new TrayPreferences(first).Save(false);
        Check.False(new TrayPreferences(first).Load(), "disabled setting survives restart");
        Check.True(new TrayPreferences(second).Load(), "second user retains default");
        new TrayPreferences(second).Save(false);
        new TrayPreferences(first).Save(true);
        Check.True(new TrayPreferences(first).Load(), "updated setting survives restart");
        Check.False(new TrayPreferences(second).Load(), "second user's preference stays independent");
        Check.True(File.Exists(temp.Combine("first", "tray.json")), "uses a separate tray file");
        Check.Equal(1, Directory.GetFiles(first).Length, "successful replacement leaves no temporary files");
    }

    [Test]
    public static void TrayPreferences_CorruptOrIncompleteSettingsFallBackToEnabled()
    {
        using var temp = new TempDir();
        var preferences = new TrayPreferences(temp.Path);
        var path = temp.Combine("tray.json");
        foreach (var text in new[] { "", "{", "null", "{}", "{\"enabled\":\"no\"}", "{\"enabled\":null}" })
        {
            File.WriteAllText(path, text);
            Check.True(preferences.Load(), "invalid settings keep the tray accessible");
            Check.Equal(text, File.ReadAllText(path), "loading must not overwrite invalid settings");
        }
        preferences.Save(false);
        Check.False(preferences.Load(), "explicit save repairs a damaged preference file");
    }

    [Test]
    public static void TrayPreferences_UnavailableDirectoryFallsBackOnLoadAndReportsSaveFailure()
    {
        using var temp = new TempDir();
        var path = temp.Combine("file");
        File.WriteAllText(path, "existing");
        var preferences = new TrayPreferences(path);
        Check.True(preferences.Load(), "unavailable directory keeps the tray accessible");
        Check.Throws<IOException>(() => preferences.Save(false), "save reports directory creation errors");
        Check.Equal("existing", File.ReadAllText(path), "existing file remains intact");
    }
}
