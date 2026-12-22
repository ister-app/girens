using Girens.Core;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Controls;
using Microsoft.UI.Xaml.Media;
using Microsoft.UI.Xaml.Media.Imaging;

namespace Girens;

/// <summary>The pictures of items, which the core fetches into files.</summary>
internal static class Pictures
{
    /// <summary>The file each picture was last found in, by what was asked: to show it at once the next time.</summary>
    private static readonly Dictionary<string, string> Files = new();

    /// <summary>What another server answered is not what this one has.</summary>
    public static void Forget() => Files.Clear();

    /// <summary>
    /// The picture <paramref name="key"/> of whatever the server knows as
    /// <paramref name="id"/>, to paint so many pixels wide and high.
    /// </summary>
    public static async Task<ImageSource?> Fetch(string id, string key, int width, int height)
    {
        var asked = $"{id}|{key}|{width}x{height}";
        if (!Files.TryGetValue(asked, out var file))
        {
            var found = await AppModel.Or(() => Hub.Bridge.Cover(id, key, (uint)width, (uint)height), null);
            if (found == null) return null;
            Files[asked] = file = found;
        }
        return new BitmapImage(new Uri(file)) { DecodePixelWidth = width, DecodePixelType = DecodePixelType.Logical };
    }
}

/// <summary>
/// The picture of an item, or of someone of a cast: asked of the server
/// when it comes into view, at the size it is painted.
/// </summary>
internal sealed class Cover : Grid
{
    private readonly Image image = new() { Stretch = Stretch.UniformToFill, Opacity = 0 };
    private string? id;
    private string? key;
    private string? shown;

    public Cover()
    {
        Background = Ui.Brush("ControlAltFillColorSecondaryBrush");
        Children.Add(image);
        image.ImageOpened += (_, _) => image.Opacity = 1;
        Loaded += (_, _) => Load();
        SizeChanged += (_, _) => Load();
    }

    /// <summary>Shows the picture <paramref name="key"/> of <paramref name="id"/>; nothing without a key.</summary>
    public void Show(string? id, string? key)
    {
        this.id = id;
        this.key = key;
        Load();
    }

    /// <summary>The cover of an item; with <paramref name="still"/> the picture of an episode itself, with <paramref name="art"/> the wide one behind it.</summary>
    public void Show(Item item, bool still = false, bool art = false)
    {
        Show(item.Id, art && item.Art != null ? item.Art : still && item.Still != null ? item.Still : item.Cover);
    }

    private async void Load()
    {
        if (id == null || key == null)
        {
            shown = null;
            image.Source = null;
            image.Opacity = 0;
            return;
        }
        if (!IsLoaded || ActualWidth < 1 || ActualHeight < 1) return;
        // In steps: a window that is dragged wider does not ask for every width.
        var width = (int)Math.Ceiling(ActualWidth / 40) * 40;
        var height = (int)Math.Ceiling(ActualHeight / 40) * 40;
        var asked = $"{id}|{key}|{width}x{height}";
        if (asked == shown) return;
        shown = asked;
        var source = await Pictures.Fetch(id, key, width, height);
        // Another picture was asked for while this one was fetched.
        if (shown != asked || source == null) return;
        image.Source = source;
    }
}
