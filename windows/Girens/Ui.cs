using Microsoft.UI.Text;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Controls;
using Microsoft.UI.Xaml.Media;

namespace Girens;

/// <summary>Short ways to the parts the views are built from.</summary>
internal static class Ui
{
    public static T Resource<T>(string name) => (T)Application.Current.Resources[name];

    /// <summary>
    /// The theme the window shows. A colour looked up in code is that of
    /// the theme the app started in; when the user chose the other one
    /// since, it is taken from that theme instead.
    /// </summary>
    public static ElementTheme Theme { get; set; } = ElementTheme.Default;

    private static readonly Windows.UI.ViewManagement.AccessibilitySettings Seeing = new();
    private static readonly Dictionary<(ElementTheme, string), Brush> Found = [];

    /// <summary>Whether Windows shows in a theme of high contrast, with the few colours the user chose.</summary>
    public static bool HighContrast => Seeing.HighContrast;

    public static Brush Brush(string name)
    {
        var started = Application.Current.RequestedTheme == ApplicationTheme.Dark ? ElementTheme.Dark : ElementTheme.Light;
        // In high contrast every theme has the colours of Windows.
        if (Theme == ElementTheme.Default || Theme == started || HighContrast) return Resource<Brush>(name);
        if (Found.TryGetValue((Theme, name), out var known)) return known;
        string[] keys = Theme == ElementTheme.Dark ? ["Dark", "Default"] : ["Light"];
        var brush = Themed(Application.Current.Resources, keys, name) as Brush ?? Resource<Brush>(name);
        Found[(Theme, name)] = brush;
        return brush;
    }

    private static object? Themed(ResourceDictionary resources, string[] keys, string name)
    {
        foreach (var key in keys)
        {
            if (resources.ThemeDictionaries.TryGetValue(key, out var theme) && theme is ResourceDictionary themed
                && themed.TryGetValue(name, out var found))
            {
                return found;
            }
        }
        foreach (var merged in resources.MergedDictionaries)
        {
            if (Themed(merged, keys, name) is { } found) return found;
        }
        return null;
    }

    /// <summary>
    /// How a page comes in, as in Windows: up a little from below. Windows
    /// leaves it out when the user turned animations off.
    /// </summary>
    public static Microsoft.UI.Xaml.Media.Animation.Transition Entrance() =>
        new Microsoft.UI.Xaml.Media.Animation.EntranceThemeTransition { FromHorizontalOffset = 0, FromVerticalOffset = 40 };

    /// <summary>Has what lies over the window come in out of nothing, unless the user turned animations off.</summary>
    public static void FadeIn(UIElement element)
    {
        if (!new Windows.UI.ViewManagement.UISettings().AnimationsEnabled) return;
        var fade = new Microsoft.UI.Xaml.Media.Animation.DoubleAnimation
        {
            From = 0,
            To = 1,
            Duration = TimeSpan.FromMilliseconds(167),
        };
        Microsoft.UI.Xaml.Media.Animation.Storyboard.SetTarget(fade, element);
        Microsoft.UI.Xaml.Media.Animation.Storyboard.SetTargetProperty(fade, "Opacity");
        var story = new Microsoft.UI.Xaml.Media.Animation.Storyboard();
        story.Children.Add(fade);
        story.Begin();
    }

    /// <summary>
    /// Names something that shows only a symbol: for who points at it, and
    /// for who has the screen read out.
    /// </summary>
    public static void Name(DependencyObject element, string name)
    {
        ToolTipService.SetToolTip(element, name);
        Microsoft.UI.Xaml.Automation.AutomationProperties.SetName(element, name);
    }

    /// <summary>
    /// Has the arrow keys go from one to the next of what the element
    /// holds, as in a list of Windows, and Home and End to its ends.
    /// </summary>
    public static T Keys<T>(T holder) where T : FrameworkElement
    {
        holder.XYFocusKeyboardNavigation = Microsoft.UI.Xaml.Input.XYFocusKeyboardNavigationMode.Enabled;
        holder.KeyDown += (_, pressed) =>
        {
            if (pressed.Key is not (Windows.System.VirtualKey.Home or Windows.System.VirtualKey.End)) return;
            if (pressed.OriginalSource is TextBox or PasswordBox or Slider) return;
            var last = pressed.Key == Windows.System.VirtualKey.End;
            UIElement? to = holder switch
            {
                ItemsRepeater { ItemsSourceView.Count: > 0 } repeated =>
                    repeated.GetOrCreateElement(last ? repeated.ItemsSourceView.Count - 1 : 0),
                Panel { Children.Count: > 0 } panel => last ? panel.Children[^1] : panel.Children[0],
                _ => null,
            };
            if (to == null) return;
            to.UpdateLayout();
            to.StartBringIntoView();
            var first = to is Control || to.IsTabStop ? to : Microsoft.UI.Xaml.Input.FocusManager.FindFirstFocusableElement(to) as UIElement;
            first?.Focus(FocusState.Keyboard);
            pressed.Handled = true;
        };
        return holder;
    }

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
        // A screen reader goes from heading to heading.
        if (style is "Title" or "Subtitle")
        {
            Microsoft.UI.Xaml.Automation.AutomationProperties.SetHeadingLevel(block, style == "Title"
                ? Microsoft.UI.Xaml.Automation.Peers.AutomationHeadingLevel.Level1
                : Microsoft.UI.Xaml.Automation.Peers.AutomationHeadingLevel.Level2);
        }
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
    /// Writes a line of parts in the block: a part that names an item is a
    /// link to it, as Windows shows a link.
    /// </summary>
    public static void Links(TextBlock block, (string Text, string? Id)[] parts, Action<string> go)
    {
        block.Inlines.Clear();
        var first = true;
        foreach (var (text, id) in parts)
        {
            // A guest on a track goes with the artist before it: "Kygo feat. Maan".
            var between = text.StartsWith(Format.Featuring, StringComparison.Ordinal) ? " " : " · ";
            if (!first) block.Inlines.Add(new Microsoft.UI.Xaml.Documents.Run { Text = between });
            first = false;
            var run = new Microsoft.UI.Xaml.Documents.Run { Text = text };
            if (id == null)
            {
                block.Inlines.Add(run);
                continue;
            }
            var link = new Microsoft.UI.Xaml.Documents.Hyperlink();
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
            };
            Name(arrow, Girens.Texts.Get(direction < 0 ? "previous" : "next"));
            // Most of what shows, so that the eye keeps its place.
            arrow.Click += (_, _) => By(direction * Math.Max(160, row.ViewportWidth * 0.8));
            return arrow;
        }
        var back = Arrow("\uE76B", HorizontalAlignment.Left, -1);
        var on = Arrow("\uE76C", HorizontalAlignment.Right, 1);
        var holder = new Grid { Children = { row, back, on } };
        var over = false;
        var keyed = false;
        void Show()
        {
            var shown = over || keyed;
            back.Visibility = shown && row.HorizontalOffset > 1 ? Visibility.Visible : Visibility.Collapsed;
            on.Visibility = shown && row.HorizontalOffset < row.ScrollableWidth - 1 ? Visibility.Visible : Visibility.Collapsed;
        }
        // With the keyboard in the row its arrows show as well.
        holder.GotFocus += (_, focused) =>
        {
            keyed = (focused.OriginalSource as Control)?.FocusState == FocusState.Keyboard;
            Show();
        };
        holder.LostFocus += (_, _) =>
        {
            keyed = false;
            Show();
        };
        Keys(content);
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
    /// <summary>A cloud with an arrow down: what the server has yet to fetch.</summary>
    public const string Fetch = "\uEBD3";
    public const string Offline = "\uEB5E";
    public const string Devices = "\uE772";
    public const string Cast = "\uEC15";
    public const string Podcast = "\uEFA9";
}
