using System.Runtime.InteropServices;

namespace Girens;

/// <summary>
/// The few things the interface asks of mpv itself, by the handle the core
/// hands over when it made mpv: where to draw the video. All else goes
/// through the core.
/// </summary>
internal static partial class Mpv
{
    private const int FormatInt64 = 4;

    [LibraryImport("libmpv-2", StringMarshalling = StringMarshalling.Utf8)]
    private static partial int mpv_set_property_string(nint mpv, string name, string value);

    [LibraryImport("libmpv-2", StringMarshalling = StringMarshalling.Utf8)]
    private static partial int mpv_get_property(nint mpv, string name, int format, out long value);

    public static void Set(ulong mpv, string name, string value)
    {
        var code = mpv_set_property_string((nint)mpv, name, value);
        if (code < 0) Log.Write($"mpv did not take {name}={value}: error {code}");
    }

    /// <summary>A number mpv knows, or null when it does not (yet).</summary>
    public static long? Number(ulong mpv, string name)
    {
        return mpv_get_property((nint)mpv, name, FormatInt64, out var value) >= 0 ? value : null;
    }
}
