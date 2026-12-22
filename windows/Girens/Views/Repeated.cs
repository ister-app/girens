using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Controls;

namespace Girens.Views;

/// <summary>Makes the element of each thing a list or grid shows, when it comes into view.</summary>
internal sealed class Made<T>(Func<T, int, UIElement> make) : IElementFactory
{
    public UIElement GetElement(ElementFactoryGetArgs args)
    {
        // Something that is not there yet has a place already.
        return args.Data is Placed<T> placed ? make(placed.Value, placed.Index) : new Border();
    }

    public void RecycleElement(ElementFactoryRecycleArgs args)
    {
    }
}

/// <summary>One of a list, and where in it.</summary>
internal sealed record Placed<T>(T Value, int Index);

internal static class Repeated
{
    /// <summary>A grid of cards of one size that fills the width, made as they scroll into view.</summary>
    public static ItemsRepeater Grid<T>(double width, double height, Func<T, int, UIElement> make) => Ui.Keys(new ItemsRepeater
    {
        Layout = new UniformGridLayout
        {
            MinItemWidth = width,
            MinItemHeight = height,
            MinColumnSpacing = 8,
            MinRowSpacing = 8,
            ItemsJustification = UniformGridLayoutItemsJustification.Start,
        },
        ItemTemplate = new Made<T>(make),
    });

    /// <summary>Lines under each other, made as they scroll into view.</summary>
    public static ItemsRepeater List<T>(Func<T, int, UIElement> make) => Ui.Keys(new ItemsRepeater
    {
        Layout = new StackLayout { Spacing = 2 },
        ItemTemplate = new Made<T>(make),
    });

    public static List<Placed<T>> Places<T>(IEnumerable<T> things) => things.Select((thing, index) => new Placed<T>(thing, index)).ToList();
}
