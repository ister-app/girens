using Girens.Core;
using Microsoft.UI;
using Microsoft.UI.Windowing;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Controls;
using Microsoft.UI.Xaml.Input;
using Microsoft.UI.Xaml.Media;
using Windows.System;

namespace Girens.Views;

/// <summary>
/// The player, over the whole window: the video, or for music its sleeve,
/// with the controls over it. Over a video the controls hide when the
/// mouse rests.
/// </summary>
internal sealed class PlayerView : Grid
{
    private readonly AppModel model;
    private readonly MainWindow window;
    private readonly Grid stage = new() { Background = new SolidColorBrush(Colors.Black) };
    private readonly Grid controls = new() { RequestedTheme = ElementTheme.Dark };
    private readonly Cover sleeve = new() { Width = 300, Height = 300, CornerRadius = new CornerRadius(8) };
    private readonly StackPanel music = new() { Spacing = 20, HorizontalAlignment = HorizontalAlignment.Center, VerticalAlignment = VerticalAlignment.Center };
    private readonly TextBlock title = Ui.Text("", "Subtitle", wrap: false);
    private readonly TextBlock under = Ui.Text("", "Body", dim: true, wrap: false);
    private readonly ProgressRing loading = new() { Width = 48, Height = 48, IsActive = false };
    // Where the picture went, when a Chromecast or another player shows it: said in the place of the picture, which stays black here.
    private readonly TextBlock castingOn = Ui.Text("", "Subtitle");
    // The same under the sleeve, for what is only heard.
    private readonly TextBlock soundOn = Ui.Text("", "Body", wrap: false);
    private readonly StackPanel casting = new()
    {
        Spacing = 12,
        Visibility = Visibility.Collapsed,
        IsHitTestVisible = false,
        HorizontalAlignment = HorizontalAlignment.Center,
        VerticalAlignment = VerticalAlignment.Center,
    };
    private readonly Button playPause;
    private readonly Button previous;
    private readonly Button next;
    private readonly Button skip;
    private readonly Button full;
    private readonly DispatcherTimer hiding = new() { Interval = TimeSpan.FromSeconds(3) };
    private VideoSurface? video;
    private string? showing;

    public PlayerView(AppModel model, MainWindow window)
    {
        this.model = model;
        this.window = window;
        RequestedTheme = ElementTheme.Dark;
        title.Foreground = new SolidColorBrush(Colors.White);
        under.Foreground = new SolidColorBrush(Colors.White) { Opacity = 0.75 };
        Children.Add(stage);
        music.Children.Add(sleeve);
        soundOn.HorizontalAlignment = HorizontalAlignment.Center;
        soundOn.Foreground = new SolidColorBrush(Colors.White) { Opacity = 0.75 };
        music.Children.Add(soundOn);
        stage.Children.Add(music);
        stage.Children.Add(loading);
        var screen = Ui.Icon("\uE7F4");
        screen.FontSize = 72;
        screen.HorizontalAlignment = HorizontalAlignment.Center;
        castingOn.HorizontalAlignment = HorizontalAlignment.Center;
        var steer = Ui.Text(Texts.Get("cast_steer_here"), dim: true);
        steer.HorizontalAlignment = HorizontalAlignment.Center;
        casting.Children.Add(screen);
        casting.Children.Add(castingOn);
        casting.Children.Add(steer);
        stage.Children.Add(casting);

        var bridge = Hub.Bridge;
        // On top: back to the pages, and what plays.
        var close = PlayerParts.IconButton("\uE72B", Texts.Get("back"), () => model.PlayerOpen = false);
        var top = Ui.Across(1, 12, close, Ui.Column(0, title, under));
        top.Padding = new Thickness(12, 40, 148, 24);
        top.VerticalAlignment = VerticalAlignment.Top;
        top.Background = Shade(fromTop: true);
        controls.Children.Add(top);

        previous = PlayerParts.IconButton(Glyph.Previous, Texts.Get("previous"), () => model.Act(() => bridge.Previous()), 18);
        var back = PlayerParts.IconButton("\uED3C", Texts.Get("back_10"), () => model.Act(() => bridge.SeekBy(-10)), 18);
        playPause = PlayerParts.IconButton(Glyph.Pause, Texts.Get("pause"), () => model.Act(() => bridge.PlayPause()), 26);
        var forward = PlayerParts.IconButton("\uED3D", Texts.Get("forward_30"), () => model.Act(() => bridge.SeekBy(30)), 18);
        next = PlayerParts.IconButton(Glyph.Next, Texts.Get("next"), () => model.Act(() => bridge.Next()), 18);
        var middle = Ui.Row(6, previous, back, playPause, forward, next);
        middle.HorizontalAlignment = HorizontalAlignment.Center;

        var volume = PlayerParts.IconButton("\uE767", Texts.Get("volume"), () => { });
        volume.Flyout = VolumeFlyout.For(model);
        var queue = PlayerParts.IconButton(Glyph.Playlist, Texts.Get("show_queue"), () => { });
        queue.Flyout = QueueFlyout.For(model);
        var options = PlayerParts.IconButton(Glyph.More, Texts.Get("playback_options"), () => { });
        options.Flyout = PlaybackMenu.For(model);
        var stop = PlayerParts.IconButton(Glyph.Stop, Texts.Get("stop"), model.Stop);
        full = PlayerParts.IconButton("\uE740", Texts.Get("fullscreen"), ToggleFullScreen);
        var right = Ui.Row(2, CastButton.For(model, onDark: true), volume, queue, options, stop, full);
        right.HorizontalAlignment = HorizontalAlignment.Right;

        var buttons = new Grid { Children = { middle, right } };
        var bottom = Ui.Column(4, new SeekBar(model, onDark: true), buttons);
        bottom.Padding = new Thickness(24, 32, 24, 16);
        bottom.VerticalAlignment = VerticalAlignment.Bottom;
        bottom.Background = Shade(fromTop: false);
        controls.Children.Add(bottom);

        // Over the intro or the credits: the way past them.
        skip = new Button
        {
            Style = Ui.Resource<Style>("AccentButtonStyle"),
            HorizontalAlignment = HorizontalAlignment.Right,
            VerticalAlignment = VerticalAlignment.Bottom,
            Margin = new Thickness(0, 0, 24, 132),
            Visibility = Visibility.Collapsed,
        };
        skip.Click += (_, _) => model.Act(() => bridge.SkipPart());
        Children.Add(controls);
        Children.Add(skip);

        hiding.Tick += (_, _) => Rest();
        changed.Tick += (_, _) =>
        {
            changed.Stop();
            window.DarkenButtons(false);
            window.KeepsSize = false;
        };
        PointerMoved += (_, _) => Wake();
        PointerPressed += (_, _) => Wake();
        // A click pauses only once it is sure no second one follows: the
        // first click of a double one is not to pause what goes full screen.
        var single = new DispatcherTimer { Interval = TimeSpan.FromMilliseconds(GetDoubleClickTime()) };
        single.Tick += (_, _) =>
        {
            single.Stop();
            if (model.Playing?.Video == true) model.Act(() => bridge.PlayPause());
        };
        stage.DoubleTapped += (_, _) =>
        {
            single.Stop();
            ToggleFullScreen();
        };
        stage.Tapped += (_, _) =>
        {
            single.Stop();
            single.Start();
        };
        IsTabStop = false;
        KeyDown += Keys;

        IDisposable? watching = null;
        Loaded += (_, _) =>
        {
            watching ??= model.Watch(Show, nameof(AppModel.Playing), nameof(AppModel.Player), nameof(AppModel.Remote));
            Wake();
            playPause.Focus(FocusState.Programmatic);
        };
        Unloaded += (_, _) =>
        {
            watching?.Dispose();
            watching = null;
            hiding.Stop();
            Pointer(shown: true);
            LeaveFullScreen();
        };
    }

    /// <summary>Darkens the video behind the controls, towards the edge they are at.</summary>
    private static LinearGradientBrush Shade(bool fromTop)
    {
        var brush = new LinearGradientBrush
        {
            StartPoint = new Windows.Foundation.Point(0, fromTop ? 0 : 1),
            EndPoint = new Windows.Foundation.Point(0, fromTop ? 1 : 0),
        };
        brush.GradientStops.Add(new GradientStop { Color = ColorHelper.FromArgb(200, 0, 0, 0), Offset = 0 });
        brush.GradientStops.Add(new GradientStop { Color = ColorHelper.FromArgb(0, 0, 0, 0), Offset = 1 });
        return brush;
    }

    private void Show()
    {
        if (model.Playing is not { } playing) return;
        var isVideo = playing.Video || playing.Item.IsVideo();
        if (isVideo && video == null)
        {
            video = new VideoSurface(model);
            stage.Children.Insert(0, video);
        }
        else if (!isVideo && video != null)
        {
            stage.Children.Remove(video);
            video = null;
        }
        music.Visibility = isVideo ? Visibility.Collapsed : Visibility.Visible;
        loading.IsActive = playing.Loading;
        var elsewhere = model.Elsewhere();
        if (elsewhere != null) castingOn.Text = soundOn.Text = Texts.Get("cast_playing_on", elsewhere);
        casting.Visibility = elsewhere != null && isVideo && !playing.Loading ? Visibility.Visible : Visibility.Collapsed;
        soundOn.Visibility = elsewhere != null ? Visibility.Visible : Visibility.Collapsed;
        if (showing != playing.Item.Id)
        {
            showing = playing.Item.Id;
            var parts = playing.Item.CardParts();
            Ui.Links(title, parts.Title, model.OpenItem);
            Ui.Links(under, parts.Under, model.OpenItem);
            if (!isVideo) sleeve.Show(playing.Item);
        }
        PlayerParts.SetGlyph(playPause, playing.Paused ? Glyph.Play : Glyph.Pause, Texts.Get(playing.Paused ? "play" : "pause"));
        previous.IsEnabled = model.Player?.HasPrevious == true;
        next.IsEnabled = model.Player?.HasNext == true;
        skip.Visibility = playing.Skippable != null ? Visibility.Visible : Visibility.Collapsed;
        skip.Content = Texts.Get(playing.Skippable == Skippable.Credits ? "skip_credits" : "skip_intro");
        // Paused, or music: the controls stay.
        if (playing.Paused || !isVideo) Wake();
        // A video that began to play: the controls go when the mouse rests.
        else if (!hiding.IsEnabled && controls.Visibility == Visibility.Visible) hiding.Start();
    }

    /// <summary>Whether the controls may hide: over a video that plays.</summary>
    private bool Hides => model.Playing is { Paused: false, Loading: false } playing && (playing.Video || playing.Item.IsVideo());

    /// <summary>Shows the controls and the pointer, for a while over a video that plays.</summary>
    private void Wake()
    {
        controls.Visibility = Visibility.Visible;
        Pointer(shown: true);
        hiding.Stop();
        if (Hides) hiding.Start();
    }

    private void Rest()
    {
        hiding.Stop();
        if (!Hides) return;
        // Not while a menu of the controls is open.
        if (VisualTreeHelper.GetOpenPopupsForXamlRoot(XamlRoot).Count > 0)
        {
            hiding.Start();
            return;
        }
        controls.Visibility = Visibility.Collapsed;
        Pointer(shown: false);
    }

    [System.Runtime.InteropServices.DllImport("user32.dll")]
    private static extern uint GetDoubleClickTime();

    [System.Runtime.InteropServices.DllImport("user32.dll")]
    private static extern int ShowCursor(bool show);

    private bool pointerHidden;

    /// <summary>Hides the pointer over a video that plays, and brings it back.</summary>
    private void Pointer(bool shown)
    {
        if (shown != pointerHidden) return;
        pointerHidden = !shown;
        ShowCursor(shown);
    }

    private bool IsFullScreen => window.AppWindow.Presenter.Kind == AppWindowPresenterKind.FullScreen;

    private void ToggleFullScreen()
    {
        if (IsFullScreen) LeaveFullScreen();
        else
        {
            // A window that draws its own title bar keeps a line of it
            // above the picture when full screen, so full screen it does
            // not draw one. The title bar of Windows would show for a
            // moment in its place: it is black for that moment.
            Changing();
            window.ExtendsContentIntoTitleBar = false;
            window.AppWindow.SetPresenter(AppWindowPresenterKind.FullScreen);
            PlayerParts.SetGlyph(full, "\uE73F", Texts.Get("leave_fullscreen"));
        }
    }

    private readonly DispatcherTimer changed = new() { Interval = TimeSpan.FromMilliseconds(400) };

    /// <summary>Has the buttons of the window black while it changes to or from full screen.</summary>
    private void Changing()
    {
        window.DarkenButtons(true);
        window.KeepsSize = true;
        changed.Stop();
        changed.Start();
    }

    private void LeaveFullScreen()
    {
        if (!IsFullScreen) return;
        Changing();
        window.AppWindow.SetPresenter(AppWindowPresenterKind.Default);
        window.ExtendsContentIntoTitleBar = true;
        PlayerParts.SetGlyph(full, "\uE740", Texts.Get("fullscreen"));
    }

    private void Keys(object sender, KeyRoutedEventArgs pressed)
    {
        var bridge = Hub.Bridge;
        // A slider or a menu that has the keyboard keeps its own keys.
        if (pressed.OriginalSource is Slider or MenuFlyoutItem) return;
        switch (pressed.Key)
        {
            case VirtualKey.Space when pressed.OriginalSource is not Button:
            case VirtualKey.K:
                model.Act(() => bridge.PlayPause());
                break;
            case VirtualKey.Left:
                model.Act(() => bridge.SeekBy(-10));
                break;
            case VirtualKey.Right:
                model.Act(() => bridge.SeekBy(30));
                break;
            case VirtualKey.F or VirtualKey.F11:
                ToggleFullScreen();
                break;
            case VirtualKey.Escape:
                if (IsFullScreen) LeaveFullScreen(); else model.PlayerOpen = false;
                break;
            case VirtualKey.N:
                model.Act(() => bridge.Next());
                break;
            case VirtualKey.P:
                model.Act(() => bridge.Previous());
                break;
            case VirtualKey.M:
                model.Act(() => bridge.SetMuted(model.Player?.Muted != true));
                break;
            default:
                return;
        }
        pressed.Handled = true;
        Wake();
    }
}
