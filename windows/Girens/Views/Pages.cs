using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Controls;

namespace Girens.Views;

/// <summary>
/// A long list that comes in pages: it is as long as it is from the start,
/// and what is on a place is asked for once that place comes in view.
/// </summary>
internal sealed class Pages<T>(uint size, Func<uint, uint, Task<(T[] Items, int Total)>> ask) where T : class
{
    private T?[] held = [];
    private readonly HashSet<int> asked = [];

    /// <summary>Whether it is known how long the list is.</summary>
    public bool Known { get; private set; }

    /// <summary>How long the list is.</summary>
    public int Length => held.Length;

    /// <summary>The pages that were asked for.</summary>
    public int[] Asked => [.. asked];

    /// <summary>Something came on its place.</summary>
    public event Action? Arrived;

    /// <summary>The list turned out to be longer or shorter than it was.</summary>
    public event Action? Resized;

    public T? At(int index) => index < held.Length ? held[index] : null;

    /// <summary>
    /// Asks for the first page, which tells how long the list is, and for
    /// <paramref name="also"/>: the pages that were there of an older state
    /// of the list. Throws when the server does not give the first.
    /// </summary>
    public async Task Start(IEnumerable<int>? also = null)
    {
        asked.Add(0);
        var first = await ask(0, size);
        Put(0, first.Items, first.Total);
        var others = (also ?? []).Where(page => page > 0 && page * size < held.Length && asked.Add(page)).ToArray();
        await Task.WhenAll(others.Select(Fetch));
        Known = true;
        Resized?.Invoke();
    }

    /// <summary>Asks for what is on this place, unless that was done.</summary>
    public async void Want(int index)
    {
        var page = index / (int)size;
        if (!Known || index >= held.Length || !asked.Add(page)) return;
        var length = held.Length;
        await Fetch(page);
        if (held.Length != length) Resized?.Invoke();
        else Arrived?.Invoke();
    }

    private async Task Fetch(int page)
    {
        try
        {
            var (items, total) = await ask((uint)page * size, size);
            Put(page * (int)size, items, total);
        }
        catch (Exception failure)
        {
            Log.Write($"A part of a list did not come: {failure.Message}");
            // Asked again once it comes in view again.
            asked.Remove(page);
        }
    }

    private void Put(int offset, T[] items, int total)
    {
        var end = offset + items.Length;
        // A page that is not full is the last, whatever the server counted.
        var length = items.Length < size ? (offset == 0 ? end : Math.Min(end, held.Length)) : Math.Max(total, end);
        if (length != held.Length) Array.Resize(ref held, length);
        Array.Copy(items, 0, held, offset, Math.Min(items.Length, Math.Max(0, length - offset)));
    }
}

/// <summary>A place in a long list: what is on it once that is there, and until then the shape of it.</summary>
internal sealed class Spot : Grid
{
    /// <summary>How long a place stays in view before what is on it is asked for.</summary>
    private const int FlyBy = 120;

    private readonly Func<UIElement?> make;
    private bool filled;
    private bool here;

    public Spot(UIElement bone, Func<UIElement?> make)
    {
        this.make = make;
        // The keyboard can go over it, or it would stop at the edge of what is there.
        IsTabStop = true;
        UseSystemFocusVisuals = true;
        Children.Add(bone);
        Fill();
    }

    public void Fill()
    {
        if (filled || make() is not { } made) return;
        filled = true;
        var focused = FocusState;
        Children.Clear();
        Children.Add(made);
        IsTabStop = false;
        if (focused == FocusState.Unfocused) return;
        UpdateLayout();
        made.Focus(focused);
    }

    public async void Come(Action want)
    {
        here = true;
        Fill();
        if (filled) return;
        await Task.Delay(FlyBy);
        if (here && !filled) want();
    }

    public void Leave() => here = false;
}

internal static class LongList
{
    /// <summary>A grid of cards, as <see cref="Repeated.Grid"/>, of a list that comes in pages.</summary>
    public static ItemsRepeater Grid<T>(Pages<T> pages, double width, double height, Func<UIElement> bone, Func<T, int, UIElement> make) where T : class =>
        Follow(Repeated.Grid<int>(width, height, (index, _) => At(pages, index, bone(), make)), pages);

    /// <summary>Lines under each other, as <see cref="Repeated.List"/>, of a list that comes in pages.</summary>
    public static ItemsRepeater Lines<T>(Pages<T> pages, Func<int, UIElement> bone, Func<T, int, UIElement> make) where T : class =>
        Follow(Repeated.List<int>((index, _) => At(pages, index, bone(index), make)), pages);

    private static Spot At<T>(Pages<T> pages, int index, UIElement bone, Func<T, int, UIElement> make) where T : class =>
        new(bone, () => pages.At(index) is { } item ? make(item, index) : null);

    private static ItemsRepeater Follow<T>(ItemsRepeater repeater, Pages<T> pages) where T : class
    {
        // As many as fill a window, for as long as it is not known how many there are.
        void Measure() => repeater.ItemsSource = Repeated.Places(Enumerable.Range(0, pages.Known ? pages.Length : 24));
        var shown = new HashSet<Spot>();
        repeater.ElementPrepared += (_, prepared) =>
        {
            if (prepared.Element is not Spot spot) return;
            shown.Add(spot);
            var index = prepared.Index;
            spot.Come(() => pages.Want(index));
        };
        repeater.ElementClearing += (_, cleared) =>
        {
            if (cleared.Element is not Spot spot) return;
            shown.Remove(spot);
            spot.Leave();
        };
        pages.Arrived += () =>
        {
            foreach (var spot in shown.ToArray()) spot.Fill();
        };
        pages.Resized += Measure;
        Measure();
        return repeater;
    }
}
