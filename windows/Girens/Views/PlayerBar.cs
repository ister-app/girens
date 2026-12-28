using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Controls;

namespace Girens.Views;

/// <summary>
/// What plays, in a bar under the pages: to pause, skip and seek without
/// leaving the page, and to open the player from.
/// </summary>
internal sealed class PlayerBar : Grid
{
    private readonly AppModel model;
    private readonly Cover cover = new() { Width = 48, Height = 48, CornerRadius = new CornerRadius(4) };
    private readonly TextBlock title = Ui.Text("", "BodyStrong", wrap: false);
    private readonly TextBlock under = Ui.Text("", "Caption", dim: true, wrap: false);
    private readonly Button playPause;
    private readonly Button previous;
    private readonly Button next;
    private string? showing;

    public PlayerBar(AppModel model)
    {
        this.model = model;
        Padding = new Thickness(12, 8, 12, 8);
        ColumnSpacing = 12;
        BorderThickness = new Thickness(0, 1, 0, 0);
        BorderBrush = Ui.Brush("CardStrokeColorDefaultBrush");
        Background = Ui.Brush("LayerOnMicaBaseAltFillColorDefaultBrush");
        ColumnDefinitions.Add(new ColumnDefinition { Width = new GridLength(1, GridUnitType.Star), MaxWidth = 300 });
        ColumnDefinitions.Add(new ColumnDefinition { Width = GridLength.Auto });
        ColumnDefinitions.Add(new ColumnDefinition { Width = new GridLength(2, GridUnitType.Star) });
        ColumnDefinitions.Add(new ColumnDefinition { Width = GridLength.Auto });

        // The picture and the names open the player.
        var open = new Button
        {
            Content = Ui.Across(1, 12, cover, Ui.Column(0, title, under)),
            HorizontalAlignment = HorizontalAlignment.Stretch,
            HorizontalContentAlignment = HorizontalAlignment.Stretch,
            Background = Ui.Brush("SubtleFillColorTransparentBrush"),
            BorderThickness = new Thickness(0),
            Padding = new Thickness(4),
        };
        Ui.Name(open, Texts.Get("now_playing"));
        open.Click += (_, _) => model.PlayerOpen = true;
        Children.Add(open);

        var bridge = Hub.Bridge;
        previous = PlayerParts.IconButton(Glyph.Previous, Texts.Get("previous"), () => model.Act(() => bridge.Previous()));
        playPause = PlayerParts.IconButton(Glyph.Pause, Texts.Get("pause"), () => model.Act(() => bridge.PlayPause()), 20);
        next = PlayerParts.IconButton(Glyph.Next, Texts.Get("next"), () => model.Act(() => bridge.Next()));
        var buttons = Ui.Row(2, previous, playPause, next);
        buttons.VerticalAlignment = VerticalAlignment.Center;
        SetColumn(buttons, 1);
        Children.Add(buttons);

        var seek = new SeekBar(model) { VerticalAlignment = VerticalAlignment.Center };
        SetColumn(seek, 2);
        Children.Add(seek);

        var queue = PlayerParts.IconButton(Glyph.Playlist, Texts.Get("show_queue"), () => { });
        queue.Flyout = QueueFlyout.For(model);
        var options = PlayerParts.IconButton(Glyph.More, Texts.Get("playback_options"), () => { });
        options.Flyout = PlaybackMenu.For(model);
        var volume = PlayerParts.IconButton("\uE767", Texts.Get("volume"), () => { });
        volume.Flyout = VolumeFlyout.For(model);
        var stop = PlayerParts.IconButton(Glyph.Stop, Texts.Get("stop"), model.Stop);
        var right = Ui.Row(2, CastButton.For(model), volume, queue, options, stop);
        right.VerticalAlignment = VerticalAlignment.Center;
        SetColumn(right, 3);
        Children.Add(right);

        IDisposable? watching = null;
        Loaded += (_, _) => watching ??= model.Watch(Show, nameof(AppModel.Playing), nameof(AppModel.Player), nameof(AppModel.PlayerOpen));
        Unloaded += (_, _) =>
        {
            watching?.Dispose();
            watching = null;
        };
    }

    private void Show()
    {
        var playing = model.Playing;
        Visibility = playing != null && !model.PlayerOpen ? Visibility.Visible : Visibility.Collapsed;
        if (playing == null)
        {
            showing = null;
            return;
        }
        if (showing != playing.Item.Id)
        {
            showing = playing.Item.Id;
            cover.Show(playing.Item);
            var parts = playing.Item.CardParts();
            Ui.Links(title, parts.Title, model.OpenItem);
            Ui.Links(under, parts.Under, model.OpenItem);
        }
        PlayerParts.SetGlyph(playPause, playing.Paused ? Glyph.Play : Glyph.Pause, Texts.Get(playing.Paused ? "play" : "pause"));
        previous.IsEnabled = model.Player?.HasPrevious == true;
        next.IsEnabled = model.Player?.HasNext == true;
    }
}
