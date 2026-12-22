using System.Security.Cryptography;
using System.Text;
using System.Text.Json;
using Girens.Core;

namespace Girens;

/// <summary>Texts by name in a file, written anew at every change.</summary>
internal sealed class TextFile
{
    private readonly string path;
    private readonly Dictionary<string, string> values;
    private readonly object turn = new();

    public TextFile(string path)
    {
        this.path = path;
        try
        {
            values = JsonSerializer.Deserialize<Dictionary<string, string>>(File.ReadAllText(path)) ?? new();
        }
        catch (Exception err) when (err is IOException or JsonException)
        {
            values = new();
        }
    }

    public string? Read(string key)
    {
        lock (turn) return values.GetValueOrDefault(key);
    }

    public void Write(string key, string? value)
    {
        lock (turn)
        {
            if (value == null) values.Remove(key); else values[key] = value;
            Directory.CreateDirectory(Path.GetDirectoryName(path)!);
            // Whole or not at all: the old file stays until the new one is there.
            var written = path + ".new";
            File.WriteAllText(written, JsonSerializer.Serialize(values, new JsonSerializerOptions { WriteIndented = true }));
            File.Move(written, path, overwrite: true);
        }
    }
}

/// <summary>The settings of the core, in a file of the user.</summary>
internal sealed class FileSettings(string path) : SettingsStore
{
    private readonly TextFile file = new(path);

    public string? Read(string key) => file.Read(key);

    public void Write(string key, string value) => file.Write(key, value);
}

/// <summary>
/// The tokens of the servers: in a file of the user, encrypted by Windows
/// with a key that only this user on this computer has. The Credential
/// Manager would show them to the user, but holds no more than 2560 bytes
/// each, which a token of an Ister server can exceed.
/// </summary>
internal sealed class ProtectedKeys(string path) : KeyStore
{
    private readonly TextFile file = new(path);

    private static T Guarded<T>(Func<T> work)
    {
        try
        {
            return work();
        }
        catch (Exception err) when (err is CryptographicException or IOException or FormatException or UnauthorizedAccessException)
        {
            throw new HostException.Failed(err.Message);
        }
    }

    public string? Lookup(string key) => Guarded(() =>
    {
        var stored = file.Read(key);
        if (stored == null) return null;
        var token = ProtectedData.Unprotect(Convert.FromBase64String(stored), null, DataProtectionScope.CurrentUser);
        return Encoding.UTF8.GetString(token);
    });

    public void Store(string key, string label, string token) => Guarded(() =>
    {
        var secret = ProtectedData.Protect(Encoding.UTF8.GetBytes(token), null, DataProtectionScope.CurrentUser);
        file.Write(key, Convert.ToBase64String(secret));
        return true;
    });

    public void Clear(string key) => Guarded(() =>
    {
        file.Write(key, null);
        return true;
    });
}

internal sealed class Storage : Device
{
    public ulong? FreeSpace(string path)
    {
        try
        {
            var root = Path.GetPathRoot(Path.GetFullPath(path));
            return root == null ? null : (ulong)new DriveInfo(root).AvailableFreeSpace;
        }
        catch (Exception err) when (err is IOException or ArgumentException or UnauthorizedAccessException)
        {
            return null;
        }
    }
}
