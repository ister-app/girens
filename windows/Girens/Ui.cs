using Microsoft.UI.Text;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Controls;
using Microsoft.UI.Xaml.Media;

namespace Girens;

/// <summary>Short ways to the parts the views are built from.</summary>
internal static class Ui
{
    public static T Resource<T>(string name) => (T)Application.Current.Resources[name];

    public static Brush Brush(string name) => Resource<Brush>(name);

    /// <summary>A text in one of the styles of Windows: <c>Title</c>, <c>Subtitle</c>, <c>BodyStrong</c>, <c>Body</c>, <c>Caption</c>.</summary>
    public static TextBlock Text(string text, string style = "Body", bool dim = false, bool wrap = true)
    {
        var block = new TextBlock
        {
            Text = text,
            Style = Resource<Style>($"{style}TextBlockStyle"),
            TextWrapping = wrap ? TextWrapping.Wrap : TextWrapping.NoWrap,
            TextTrimming = wrap ? TextTrimming.None : TextTrimming.CharacterEllipsis,
        };
        if (dim) block.Foreground = Brush("TextFillColorSecondaryBrush");
        return block;
    }

    /// <summary>A symbol of the icon font of Windows, by its code.</summary>
    public static FontIcon Icon(string glyph, double size = 16) => new() { Glyph = glyph, FontSize = size };

    public static StackPanel Column(double spacing, params UIElement?[] children)
    {
        var panel = new StackPanel { Spacing = spacing };
        foreach (var child in children) if (child != null) panel.Children.Add(child);
        return panel;
    }

    public static StackPanel Row(double spacing, params UIElement?[] children)
    {
        var panel = new StackPanel { Spacing = spacing, Orientation = Orientation.Horizontal };
        foreach (var child in children) if (child != null) panel.Children.Add(child);
        return panel;
    }

    /// <summary>A grid of one row: each child in a column of its own, the one at <paramref name="wide"/> taking what is left.</summary>
    public static Grid Across(int wide, double spacing, params FrameworkElement[] children)
    {
        var grid = new Grid { ColumnSpacing = spacing };
        for (var at = 0; at < children.Length; at++)
        {
            grid.ColumnDefinitions.Add(new ColumnDefinition
            {
                Width = at == wide ? new GridLength(1, GridUnitType.Star) : GridLength.Auto,
            });
            Grid.SetColumn(children[at], at);
            children[at].VerticalAlignment = VerticalAlignment.Center;
            grid.Children.Add(children[at]);
        }
        return grid;
    }

    /// <summary>The surface settings and choices lie on.</summary>
    public static Border Card(UIElement content, Thickness? padding = null) => new()
    {
        Child = content,
        Padding = padding ?? new Thickness(16),
        CornerRadius = new CornerRadius(8),
        BorderThickness = new Thickness(1),
        Background = Brush("CardBackgroundFillColorDefaultBrush"),
        BorderBrush = Brush("CardStrokeColorDefaultBrush"),
    };

    /// <summary>A card that is pressed as a whole.</summary>
    public static Button CardButton(UIElement content, Action pressed)
    {
        var button = new Button
        {
            Content = content,
            Padding = new Thickness(16),
            CornerRadius = new CornerRadius(8),
            HorizontalAlignment = HorizontalAlignment.Stretch,
            HorizontalContentAlignment = HorizontalAlignment.Stretch,
        };
        button.Click += (_, _) => pressed();
        return button;
    }

    public static Button Button(string text, Action pressed, bool accent = false)
    {
        var button = new Button { Content = text };
        if (accent) button.Style = Resource<Style>("AccentButtonStyle");
        button.Click += (_, _) => pressed();
        return button;
    }

    /// <summary>
    /// Writes a line of parts in the block, as on a web page: a part that
    /// names an item is a link to it, in the colour of the line.
    /// </summary>
    public static void Links(TextBlock block, (string Text, string? Id)[] parts, Action<string> go)
    {
        block.Inlines.Clear();
        var first = true;
        foreach (var (text, id) in parts)
        {
            if (!first) block.Inlines.Add(new Microsoft.UI.Xaml.Documents.Run { Text = " · " });
            first = false;
            var run = new Microsoft.UI.Xaml.Documents.Run { Text = text };
            if (id == null)
            {
                block.Inlines.Add(run);
                continue;
            }
            var link = new Microsoft.UI.Xaml.Documents.Hyperlink
            {
                Foreground = block.Foreground,
                UnderlineStyle = Microsoft.UI.Xaml.Documents.UnderlineStyle.None,
                IsTabStop = false,
            };
            link.Inlines.Add(run);
            link.Click += (_, _) => go(id);
            block.Inlines.Add(link);
        }
    }

    /// <summary>A text of one line whose parts lead to the items they name.</summary>
    public static TextBlock Links((string Text, string? Id)[] parts, Action<string> go, string style = "Body", bool dim = false)
    {
        var block = Text("", style, dim, wrap: false);
        Links(block, parts, go);
        return block;
    }

    public static HyperlinkButton Link(string text, Action pressed)
    {
        var button = new HyperlinkButton { Content = text };
        button.Click += (_, _) => pressed();
        return button;
    }

    /// <summary>The first letter of a name in a circle, where there is no picture.</summary>
    public static Border Initial(string name, double size = 44)
    {
        return new Border
        {
            Width = size,
            Height = size,
            CornerRadius = new CornerRadius(size / 2),
            Background = Brush("AccentFillColorDefaultBrush"),
            Child = new TextBlock
            {
                Text = name.Length > 0 ? name[..1] : "",
                FontSize = size * 0.42,
                FontWeight = FontWeights.SemiBold,
                Foreground = Brush("TextOnAccentFillColorPrimaryBrush"),
                HorizontalAlignment = HorizontalAlignment.Center,
                VerticalAlignment = VerticalAlignment.Center,
            },
        };
    }

    /// <summary>Content in the middle of the window, no wider than reads well, scrolling when it does not fit.</summary>
    public static ScrollViewer Centered(UIElement content, double width = 480, bool middle = true)
    {
        var holder = new Border
        {
            Child = content,
            MaxWidth = width,
            Padding = new Thickness(24),
            VerticalAlignment = middle ? VerticalAlignment.Center : VerticalAlignment.Top,
        };
        return new ScrollViewer { Content = holder, VerticalScrollBarVisibility = ScrollBarVisibility.Auto };
    }

    /// <summary>
    /// A row that scrolls sideways. The wheel of the mouse scrolls the page
    /// it is on and not the row; with shift, or tilted, it scrolls the row,
    /// and so do the arrows that show at its ends while the mouse is over it.
    /// </summary>
    public static Grid Sideways(Panel content, Thickness? padding = null)
    {
        // All of the row hears the wheel before the row itself would
        // scroll: also between its cards and in the room under them.
        var all = new Border
        {
            Child = content,
            Padding = padding ?? new Thickness(0, 0, 0, 12),
            Background = new SolidColorBrush(Microsoft.UI.Colors.Transparent),
        };
        var row = new ScrollViewer
        {
            Content = all,
            HorizontalScrollMode = ScrollMode.Enabled,
            HorizontalScrollBarVisibility = ScrollBarVisibility.Hidden,
            VerticalScrollMode = ScrollMode.Disabled,
            VerticalScrollBarVisibility = ScrollBarVisibility.Disabled,
        };
        void By(double pixels) => row.ChangeView(Math.Clamp(row.HorizontalOffset + pixels, 0, row.ScrollableWidth), null, null);
        // A touchpad sends many small steps: each is taken at once and from
        // where the last one led, or one would undo the other.
        var wanted = 0.0;
        var asked = DateTime.MinValue;
        void Step(double pixels)
        {
            var now = DateTime.UtcNow;
            if ((now - asked).TotalMilliseconds > 250) wanted = row.HorizontalOffset;
            asked = now;
            wanted = Math.Clamp(wanted + pixels, 0, row.ScrollableWidth);
            row.ChangeView(wanted, null, null, true);
        }
        all.PointerWheelChanged += (_, turned) =>
        {
            var wheel = turned.GetCurrentPoint(all).Properties;
            var shift = turned.KeyModifiers.HasFlag(Windows.System.VirtualKeyModifiers.Shift);
            turned.Handled = true;
            if (wheel.IsHorizontalMouseWheel)
            {
                Step(wheel.MouseWheelDelta);
                return;
            }
            if (shift)
            {
                Step(-wheel.MouseWheelDelta);
                return;
            }
            DependencyObject? at = VisualTreeHelper.GetParent(row);
            // The first above it that scrolls up and down.
            while (at != null && !(at is ScrollViewer { VerticalScrollMode: not ScrollMode.Disabled, ScrollableHeight: > 0 }))
            {
                at = VisualTreeHelper.GetParent(at);
            }
            if (at is ScrollViewer page) page.ChangeView(null, page.VerticalOffset - wheel.MouseWheelDelta, null, true);
            else turned.Handled = false;
        };

        Button Arrow(string glyph, HorizontalAlignment side, int direction)
        {
            var arrow = new Button
            {
                Content = Icon(glyph, 12),
                Width = 32,
                Height = 32,
                Padding = new Thickness(0),
                CornerRadius = new CornerRadius(16),
                HorizontalAlignment = side,
                VerticalAlignment = VerticalAlignment.Center,
                Margin = new Thickness(4, 0, 4, 12),
                Background = Brush("AcrylicInAppFillColorDefaultBrush"),
                Visibility = Visibility.Collapsed,
                IsTabStop = false,
            };
            // Most of what shows, so that the eye keeps its place.
            arrow.Click += (_, _) => By(direction * Math.Max(160, row.ViewportWidth * 0.8));
            return arrow;
        }
        var back = Arrow("\uE76B", HorizontalAlignment.Left, -1);
        var on = Arrow("\uE76C", HorizontalAlignment.Right, 1);
        var holder = new Grid { Children = { row, back, on } };
        var over = false;
        void Show()
        {
            back.Visibility = over && row.HorizontalOffset > 1 ? Visibility.Visible : Visibility.Collapsed;
            on.Visibility = over && row.HorizontalOffset < row.ScrollableWidth - 1 ? Visibility.Visible : Visibility.Collapsed;
        }
        holder.PointerEntered += (_, entered) =>
        {
            // A finger pans the row itself.
            over = entered.Pointer.PointerDeviceType != Microsoft.UI.Input.PointerDeviceType.Touch;
            Show();
        };
        holder.PointerExited += (_, _) =>
        {
            over = false;
            Show();
        };
        row.ViewChanged += (_, _) => Show();
        row.SizeChanged += (_, _) => Show();
        all.SizeChanged += (_, _) => Show();
        return holder;
    }
}

/// <summary>Symbols of Segoe Fluent Icons.</summary>
internal static class Glyph
{
    public const string Home = "\uE80F";
    public const string Search = "\uE721";
    public const string Library = "\uE8F1";
    public const string Movie = "\uE8B2";
    public const string Tv = "\uE7F4";
    public const string Music = "\uE8D6";
    public const string Photo = "\uEB9F";
    public const string Book = "\uE82D";
    public const string Playlist = "\uE90B";
    public const string Download = "\uE896";
    public const string Settings = "\uE713";
    public const string Person = "\uE77B";
    public const string Server = "\uE968";
    public const string Add = "\uE710";
    public const string More = "\uE712";
    public const string Check = "\uE73E";
    public const string ChevronRight = "\uE76C";
    public const string Play = "\uE768";
    public const string Pause = "\uE769";
    public const string Next = "\uE893";
    public const string Previous = "\uE892";
    public const string Stop = "\uE71A";
    public const string Shuffle = "\uE8B1";
    public const string Delete = "\uE74D";
    public const string Cloud = "\uE753";
    public const string Offline = "\uEB5E";
    public const string Devices = "\uE772";
    public const string Podcast = "\uEFA9";
}
