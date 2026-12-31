using Girens.Core;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Controls;

namespace Girens.Views;

/// <summary>
/// An item as a card: its picture so many pixels high, as wide as what it
/// shows asks for, with its title under it.
/// </summary>
internal sealed class ItemTile : Button
{
    public ItemTile(Item item, double height, Action<Item> pressed, bool wide = false)
    {
        var still = wide && item.IsVideo() || wide && item.Kind is Kind.Show or Kind.Season && item.Art != null;
        var ratio = still ? 16.0 / 9.0 : item.CoverRatio();
        var width = Math.Round(height * ratio);

        var cover = new Cover { Width = width, Height = height, CornerRadius = new CornerRadius(6) };
        cover.Show(item, still: still, art: still && item.Still == null);
        if (item.Watched)
        {
            cover.Children.Add(new Border
            {
                Width = 22,
                Height = 22,
                CornerRadius = new CornerRadius(11),
                Margin = new Thickness(6),
                HorizontalAlignment = HorizontalAlignment.Right,
                VerticalAlignment = VerticalAlignment.Top,
                Background = Ui.Brush("AccentFillColorDefaultBrush"),
                Child = new FontIcon
                {
                    Glyph = Glyph.Check,
                    FontSize = 12,
                    Foreground = Ui.Brush("TextOnAccentFillColorPrimaryBrush"),
                },
            });
        }
        if (item.Progress() is { } progress)
        {
            cover.Children.Add(new ProgressBar
            {
                Value = progress * 100,
                VerticalAlignment = VerticalAlignment.Bottom,
                Margin = new Thickness(6),
            });
        }

        // As on a web page: over the picture a button that plays it and
        // one for what else can be done, while the mouse is on the card.
        var play = new Button
        {
            Content = Ui.Icon(Glyph.Play, 16),
            Width = 40,
            Height = 40,
            Padding = new Thickness(0),
            CornerRadius = new CornerRadius(20),
            HorizontalAlignment = HorizontalAlignment.Left,
            VerticalAlignment = VerticalAlignment.Bottom,
            Margin = new Thickness(8, 8, 8, item.Progress() == null ? 8 : 16),
            Style = Ui.Resource<Style>("AccentButtonStyle"),
            Visibility = Visibility.Collapsed,
        };
        Ui.Name(play, Texts.Get("play"));
        play.Click += (_, _) => App.Model.Play(item);
        var menu = ItemMenu.For(App.Model, item, this);
        var more = new Button
        {
            Content = Ui.Icon(Glyph.More, 14),
            Width = 30,
            Height = 30,
            Padding = new Thickness(0),
            CornerRadius = new CornerRadius(15),
            HorizontalAlignment = HorizontalAlignment.Right,
            VerticalAlignment = VerticalAlignment.Bottom,
            Margin = play.Margin,
            // Solid, as it lies over a picture of any colour.
            Background = Ui.Brush("SolidBackgroundFillColorBaseBrush"),
            Visibility = Visibility.Collapsed,
            Flyout = menu,
        };
        Ui.Name(more, Texts.Get("more"));
        if (item.Kind != Kind.Photo) cover.Children.Add(play);
        cover.Children.Add(more);
        var over = false;
        var open = false;
        var keyed = false;
        void Buttons() => play.Visibility = more.Visibility = over || open || keyed ? Visibility.Visible : Visibility.Collapsed;
        // With the keyboard on the card they show too, to be the next stops.
        GotFocus += (_, focused) =>
        {
            keyed = (focused.OriginalSource as Control)?.FocusState == FocusState.Keyboard
                || focused.OriginalSource is Microsoft.UI.Xaml.Documents.Hyperlink && keyed;
            Buttons();
        };
        LostFocus += (_, _) =>
        {
            // Focus that goes on to one of the buttons stays in the card.
            var to = Microsoft.UI.Xaml.Input.FocusManager.GetFocusedElement(XamlRoot);
            if (ReferenceEquals(to, play) || ReferenceEquals(to, more) || ReferenceEquals(to, this)) return;
            keyed = false;
            Buttons();
        };
        PointerEntered += (_, entered) =>
        {
            over = entered.Pointer.PointerDeviceType != Microsoft.UI.Input.PointerDeviceType.Touch;
            Buttons();
        };
        PointerExited += (_, _) =>
        {
            over = false;
            Buttons();
        };
        menu.Opened += (_, _) =>
        {
            open = true;
            Buttons();
        };
        menu.Closed += (_, _) =>
        {
            open = false;
            Buttons();
        };

        var (title, under) = item.CardLines();
        var parts = item.CardParts();
        Content = Ui.Column(2,
            cover,
            new Border { Height = 4 },
            Ui.Links(parts.Title, App.Model.OpenItem),
            Ui.Links(parts.Under, App.Model.OpenItem, "Caption", dim: true));
        Width = width + 12;
        Padding = new Thickness(6);
        Background = Ui.Brush("SubtleFillColorTransparentBrush");
        BorderThickness = new Thickness(0);
        HorizontalContentAlignment = HorizontalAlignment.Left;
        VerticalAlignment = VerticalAlignment.Top;
        ToolTipService.SetToolTip(this, under == null ? title : $"{title}\n{under}");
        Microsoft.UI.Xaml.Automation.AutomationProperties.SetName(this, under == null ? title : $"{title}, {under}");
        ContextFlyout = ItemMenu.For(App.Model, item, this);
        Click += (_, _) => pressed(item);
    }
}

/// <summary>A row of cards that scrolls sideways, under a heading that leads on when it is given where to.</summary>
internal sealed class ItemRow : StackPanel
{
    private readonly StackPanel cards = new() { Orientation = Orientation.Horizontal, Spacing = 4 };

    public ItemRow(string title, Action? onTitle = null)
    {
        Visibility = Visibility.Collapsed;
        FrameworkElement heading = Ui.Text(title, "Subtitle");
        if (onTitle != null)
        {
            var button = new HyperlinkButton
            {
                Content = Ui.Row(8, Ui.Text(title, "Subtitle"), Ui.Icon(Glyph.ChevronRight, 12)),
                Padding = new Thickness(6, 4, 6, 4),
                Margin = new Thickness(-6, 0, 0, 0),
                Foreground = Ui.Brush("TextFillColorPrimaryBrush"),
            };
            button.Click += (_, _) => onTitle();
            heading = button;
        }
        heading.Margin = new Thickness(heading.Margin.Left + 6, 20, 0, 6);
        Children.Add(heading);
        Children.Add(Ui.Sideways(cards));
    }

    /// <summary>Shows these items; a row without any is left out.</summary>
    public void Show(IReadOnlyList<Item> items, double height, Action<Item> pressed, bool wide = false)
    {
        cards.Children.Clear();
        foreach (var item in items) cards.Children.Add(new ItemTile(item, height, pressed, wide));
        Visibility = items.Count > 0 ? Visibility.Visible : Visibility.Collapsed;
    }
}

/// <summary>
/// An item as a line of a list: an episode of a season, a track of an album.
/// On the page of an album, <c>albumArtist</c> is whose album it is: a track
/// of someone else, or with someone else, tells so.
/// </summary>
internal sealed class ItemLine : Button
{
    public ItemLine(AppModel model, Item item, bool numbered, Action pressed, Item? playlist = null, string? albumArtist = null)
    {
        FrameworkElement lead;
        if (numbered)
        {
            var number = Ui.Text(item.Index?.ToString() ?? "", dim: true, wrap: false);
            number.Width = 28;
            number.TextAlignment = TextAlignment.Right;
            lead = number;
        }
        else
        {
            var ratio = item.Kind == Kind.Episode ? 16.0 / 9.0 : item.CoverRatio();
            var cover = new Cover { Height = 48, Width = Math.Round(48 * ratio), CornerRadius = new CornerRadius(4) };
            cover.Show(item, still: true);
            lead = cover;
        }

        // What is followed shows how it stands: played, begun, or not on the server yet.
        var followed = item.IsFollowed();
        (string? stateGlyph, string? state) = !followed ? (null, null)
            : item.Pending ? (Glyph.Fetch, Texts.Get("not_on_server_yet"))
            : item.Watched ? (Glyph.Check, Texts.Get("played"))
            : item.ViewOffsetMs > 0 ? (Glyph.Pause, Texts.Get("begun"))
            : (null, null);
        FontIcon? mark = null;
        if (stateGlyph != null)
        {
            mark = new FontIcon
            {
                Glyph = stateGlyph,
                FontSize = 14,
                Foreground = Ui.Brush(item.Pending ? "TextFillColorSecondaryBrush" : "AccentTextFillColorPrimaryBrush"),
            };
            ToolTipService.SetToolTip(mark, state);
            // Where a song has its number.
            if (numbered)
            {
                mark.Width = 28;
                mark.HorizontalAlignment = HorizontalAlignment.Right;
                lead = mark;
            }
        }

        var title = item.Kind == Kind.Episode && item.Index != null ? $"{item.Index}. {item.Title}" : item.Title;
        var under = item.Kind switch
        {
            Kind.Episode => item.DurationMs is { } length ? Format.Minutes((long)length) : null,
            Kind.Track => !numbered ? item.Subtitle()
                : string.IsNullOrEmpty(item.GrandparentTitle) || item.GrandparentTitle == albumArtist ? null
                : item.GrandparentTitle,
            _ => item.Subtitle(),
        };
        var lines = Ui.Column(0, Ui.Text(title, dim: item.Pending, wrap: false));
        if (followed)
        {
            // When it came out, and how much is left of one that was begun.
            under = string.Join(" · ", new[]
            {
                item.Pending ? state : null,
                Format.Day(item.OriginallyAvailableAt),
                item.Watched ? null : item.TimeLeft(),
            }.Where(part => !string.IsNullOrEmpty(part)));
            if (under.Length == 0) under = null;
            if (under != null) lines.Children.Add(Ui.Text(under, "Caption", dim: true, wrap: false));
        }
        else if (item.Kind != Kind.Episode && under != null)
        {
            lines.Children.Add(Ui.Links(numbered ? [(under, item.GrandparentId)] : item.SubtitleParts(), model.OpenItem, "Caption", dim: true));
        }
        else if (under != null) lines.Children.Add(Ui.Text(under, "Caption", dim: true, wrap: false));
        // In a list of chapters each tells of itself, not of the whole book.
        if (!item.Watched && item.Progress(itself: true) is { } progress)
        {
            lines.Children.Add(new ProgressBar { Value = progress * 100, Margin = new Thickness(0, 4, 0, 0), MaxWidth = 240, HorizontalAlignment = HorizontalAlignment.Left });
        }

        FrameworkElement trail = new Border();
        if (item.Kind == Kind.Track && item.DurationMs is { } duration)
        {
            trail = Ui.Text(Format.Clock((long)duration), "Caption", dim: true);
            // Without a number to stand in for, the state goes before the length.
            if (mark != null && !numbered)
            {
                trail.VerticalAlignment = VerticalAlignment.Center;
                trail = Ui.Row(10, mark, trail);
            }
        }
        else if (mark != null && !numbered) trail = mark;
        else if (item.Watched && mark == null)
        {
            trail = new FontIcon { Glyph = Glyph.Check, FontSize = 14, Foreground = Ui.Brush("AccentTextFillColorPrimaryBrush") };
        }

        var more = new Button
        {
            Content = Ui.Icon(Glyph.More, 14),
            Background = Ui.Brush("SubtleFillColorTransparentBrush"),
            BorderThickness = new Thickness(0),
            Padding = new Thickness(8),
        };
        Ui.Name(more, Texts.Get("more"));
        more.Flyout = ItemMenu.For(model, item, this, playlist);

        Content = Ui.Across(1, 14, lead, lines, trail, more);
        HorizontalAlignment = HorizontalAlignment.Stretch;
        HorizontalContentAlignment = HorizontalAlignment.Stretch;
        Padding = new Thickness(10, 6, 4, 6);
        Background = Ui.Brush("SubtleFillColorTransparentBrush");
        BorderThickness = new Thickness(0);
        ContextFlyout = ItemMenu.For(model, item, this, playlist);
        var named = under == null ? title : $"{title}, {under}";
        Microsoft.UI.Xaml.Automation.AutomationProperties.SetName(this, state == null || item.Pending ? named : $"{named}, {state}");
        // What the server does not have yet is fetched first.
        Click += (_, _) =>
        {
            if (item.Pending) model.FetchPending(item);
            else pressed();
        };
    }
}
