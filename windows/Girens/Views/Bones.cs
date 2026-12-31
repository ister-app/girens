using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Controls;
using Microsoft.UI.Xaml.Media.Animation;

namespace Girens.Views;

/// <summary>
/// The places of what is being loaded, in the shape and the size of what
/// comes. They breathe, unless the user turned animations off.
/// </summary>
internal static class Bones
{
    private static readonly Windows.UI.ViewManagement.UISettings Settings = new();

    private static Border Block(double width, double height, double corner = 4) => new()
    {
        Width = width,
        Height = height,
        CornerRadius = new CornerRadius(corner),
        Background = Ui.Brush("ControlAltFillColorTertiaryBrush"),
        HorizontalAlignment = HorizontalAlignment.Left,
    };

    /// <summary>A card as <see cref="ItemTile"/> makes it, with a cover so large.</summary>
    public static FrameworkElement Tile(double width, double height)
    {
        var first = Block(Math.Round(width * 0.8), 12);
        var second = Block(Math.Round(width * 0.5), 10);
        first.Margin = new Thickness(0, 10, 0, 0);
        second.Margin = new Thickness(0, 8, 0, 0);
        var tile = Ui.Column(0, Block(width, height, 6), first, second);
        tile.Padding = new Thickness(6);
        // The two lines of text of a card are as high together.
        tile.Height = height + 54;
        tile.Width = width + 12;
        tile.VerticalAlignment = VerticalAlignment.Top;
        return Breathing(tile);
    }

    /// <summary>A line as <see cref="ItemLine"/> makes it, with a cover so wide before it, or a number.</summary>
    public static FrameworkElement Line(int index, double cover = 48)
    {
        // Names are not equally long.
        var texts = Ui.Column(8, Block(140 + index * 53 % 160, 12), Block(90 + index * 31 % 60, 10));
        texts.VerticalAlignment = VerticalAlignment.Center;
        var line = Ui.Row(14, cover > 0 ? Block(cover, 48) : new Border { Width = 28 }, texts);
        line.Padding = new Thickness(10, 6, 4, 6);
        line.Height = cover > 0 ? 60 : 50;
        return Breathing(line);
    }

    /// <summary>So many lines under each other.</summary>
    public static StackPanel Lines(int count, double cover = 48)
    {
        var lines = new StackPanel { Spacing = 2 };
        for (var index = 0; index < count; index++) lines.Children.Add(Line(index, cover));
        return lines;
    }

    /// <summary>A heading with a row of cards under it, as <see cref="ItemRow"/>.</summary>
    public static StackPanel Row(double height, double ratio, int count = 12)
    {
        var heading = Breathing(Block(160, 18));
        heading.Margin = new Thickness(6, 28, 0, 14);
        var cards = Ui.Row(4);
        for (var index = 0; index < count; index++) cards.Children.Add(Tile(Math.Round(height * ratio), height));
        // What does not fit is cut off, not scrolled to.
        var view = new ScrollViewer
        {
            Content = cards,
            HorizontalScrollMode = ScrollMode.Disabled,
            HorizontalScrollBarVisibility = ScrollBarVisibility.Hidden,
            VerticalScrollMode = ScrollMode.Disabled,
            VerticalScrollBarVisibility = ScrollBarVisibility.Disabled,
            IsTabStop = false,
        };
        return Ui.Column(0, heading, view);
    }

    public static T Breathing<T>(T element) where T : FrameworkElement
    {
        // Nothing of it is to be read out: what comes is.
        Microsoft.UI.Xaml.Automation.AutomationProperties.SetAccessibilityView(element, Microsoft.UI.Xaml.Automation.Peers.AccessibilityView.Raw);
        if (!Settings.AnimationsEnabled) return element;
        var breath = new DoubleAnimation
        {
            From = 1,
            To = 0.5,
            Duration = TimeSpan.FromMilliseconds(800),
            AutoReverse = true,
            RepeatBehavior = RepeatBehavior.Forever,
            EasingFunction = new SineEase { EasingMode = EasingMode.EaseInOut },
        };
        Storyboard.SetTarget(breath, element);
        Storyboard.SetTargetProperty(breath, "Opacity");
        var story = new Storyboard();
        story.Children.Add(breath);
        element.Loaded += (_, _) => story.Begin();
        element.Unloaded += (_, _) => story.Stop();
        return element;
    }
}
