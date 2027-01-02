using System.Globalization;
using System.Reflection;
using Girens.Core;

namespace Girens;

/// <summary>The core, which lives as long as the process.</summary>
internal static class Hub
{
    public static Bridge Bridge { get; private set; } = null!;

    /// <summary>Whether the core was started: it is not when the app ends before its window came.</summary>
    public static bool Started => Bridge != null;

    /// <summary>What the core reports; raised on the thread of the core.</summary>
    public static event Action<Event>? Heard;

    /// <summary>The settings as they are kept on this computer; the core reads and writes the same.</summary>
    public static FileSettings Settings { get; private set; } = null!;

    /// <summary>
    /// Where Girens keeps what belongs to this user. Installed as a package,
    /// as from the Store, that is the folder Windows gave the package, which
    /// goes when the app is removed.
    /// </summary>
    public static string DataDir { get; } =
        Environment.GetEnvironmentVariable("GIRENS_DATA_DIR")
        ?? PackageDir()
        ?? Path.Combine(Environment.GetFolderPath(Environment.SpecialFolder.LocalApplicationData), "Girens");

    private static string? PackageDir()
    {
        try
        {
            return Windows.Storage.ApplicationData.Current.LocalFolder.Path;
        }
        catch (Exception)
        {
            // Not installed as a package: Windows has no folder for it.
            return null;
        }
    }

    public static string Version { get; } =
        Assembly.GetExecutingAssembly().GetName().Version?.ToString(3) ?? "0";

    private sealed class Hears : Listener
    {
        public void Event(Event @event) => Heard?.Invoke(@event);
    }

    public static void Start()
    {
        var languages = new List<string>();
        for (var culture = CultureInfo.CurrentUICulture; culture.Name.Length > 0; culture = culture.Parent)
        {
            languages.Add(culture.Name);
        }
        if (Environment.GetEnvironmentVariable("GIRENS_LANGUAGE") is { } wanted) languages.Insert(0, wanted);
        Directory.CreateDirectory(DataDir);
        Settings = new FileSettings(Path.Combine(DataDir, "settings.json"));
        Bridge = Bridge.Start(
            new Config(
                ConfigDir: Path.Combine(DataDir, "config"),
                CacheDir: Path.Combine(DataDir, "cache"),
                Version: Version,
                DeviceName: Environment.MachineName,
                Languages: languages.ToArray()),
            Settings,
            new ProtectedKeys(Path.Combine(DataDir, "keys.json")),
            new Storage(),
            new Hears());
    }
}
