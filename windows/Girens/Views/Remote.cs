using Girens.Core;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Controls;
using Microsoft.UI.Xaml.Controls.Primitives;

namespace Girens.Views;

/// <summary>What the page and the button of playback elsewhere have in common.</summary>
internal static class Remotes
{
    public static string About(this RemoteSession session) =>
        string.Join(" · ", new[] { session.UserName, session.DeviceName }.Where(part => !string.IsNullOrEmpty(part)));

    /// <summary>The symbol of a player, by what it runs on.</summary>
    public static string Glyph(string platform)
    {
        var known = platform.ToLowerInvariant();
        if (known.Contains("android") || known.Contains("ios") || known.Contains("phone")) return "\uE8EA";
        if (known.Contains("tv")) return "\uE7F4";
        if (known.Contains("web") || known.Contains("browser")) return "\uE774";
        return "\uE7F8";
    }

    /// <summary>What a session plays: its player tells its queue, the one that plays is in it.</summary>
    public static async Task<(SessionQueue? Queue, Item? Playing)> Queue(string session)
    {
        var queue = await AppModel.Or<SessionQueue?>(async () => await Hub.Bridge.SessionQueue(session), null);
        var playing = queue?.Playing is { } at && at < queue.Items.Length ? queue.Items[at] : null;
        return (queue, playing);
    }

    /// <summary>What plays in place of this device now, if anything does: a Chromecast or another player.</summary>
    public static RemoteTarget? Target(this AppModel model) => model.Remote?.Targets.FirstOrDefault(target => target.Chosen);

    /// <summary>
    /// The name of where what the player shows plays, when that is not here: what
    /// was chosen to play on, or the player of a session whose controls were taken.
    /// </summary>
    public static string? Elsewhere(this AppModel model)
    {
        if (model.Remote is not { } state) return null;
        if (model.Target() is { } target) return target.Name;
        if (state.Steered is not { } steered) return null;
        return state.Sessions.FirstOrDefault(session => session.Id == steered) is { } session ? session.DeviceName ?? session.UserName : null;
    }

    /// <summary>What a player runs on, as it is written.</summary>
    private static string PlatformName(string platform) => platform.ToLowerInvariant() switch
    {
        "" => "",
        "ios" => "iOS",
        "ipados" => "iPadOS",
        "macos" => "macOS",
        "tvos" => "tvOS",
        var lower => char.ToUpperInvariant(lower[0]) + lower[1..],
    };

    /// <summary>What kind of thing a target is: a Chromecast by its model, a player by what it runs on.</summary>
    private static string KindOf(RemoteTarget target) => target.Kind == TargetKind.Receiver
        ? target.Detail.Length > 0 ? target.Detail : "Chromecast"
        : string.Join(" · ", new[] { "Girens", PlatformName(target.Detail) }.Where(part => part.Length > 0));

    private static readonly CastFinder Finder = new();
    private static int looking;

    /// <summary>Has the Chromecasts on the network looked for, until what it gives is disposed of.</summary>
    public static IDisposable Look()
    {
        if (looking++ == 0) Finder.Start();
        return new Looking();
    }

    private sealed class Looking : IDisposable
    {
        private bool ended;

        public void Dispose()
        {
            if (ended) return;
            ended = true;
            if (--looking == 0) Finder.Stop();
        }
    }

    /// <summary>That what to play on is still looked for.</summary>
    public static FrameworkElement Searching() => Ui.Row(12,
        new ProgressRing { Width = 20, Height = 20, IsActive = true }, Ui.Text(Texts.Get("cast_searching"), dim: true));

    /// <summary>
    /// Something to play on, with the button that connects to it; the one that
    /// is connected has the two ways out. <paramref name="again"/> is done
    /// when what was asked is over, also when it failed.
    /// </summary>
    public static Border TargetLine(AppModel model, RemoteTarget target, Action again)
    {
        var bridge = Hub.Bridge;
        var about = Ui.Text(target.Chosen ? Texts.Get("cast_connected") : KindOf(target), "Caption", dim: true, wrap: false);
        var icon = Ui.Icon(target.Kind == TargetKind.Receiver ? Girens.Glyph.Cast : Glyph(target.Detail), 18);
        if (target.Chosen) about.Foreground = icon.Foreground = Ui.Brush("AccentTextFillColorPrimaryBrush");
        var buttons = Ui.Row(8);
        // Connecting takes a moment: the line tells so, and nothing can be pressed twice.
        async void Go(Func<Task> work, bool connects = false)
        {
            foreach (var button in buttons.Children.OfType<Button>()) button.IsEnabled = false;
            if (connects) about.Text = Texts.Get("cast_connecting");
            await model.Guarded(work);
            again();
        }
        if (target.Chosen)
        {
            // Two ways out: it goes on here, or it plays on there.
            if (model.Playing != null) buttons.Children.Add(Ui.Button(Texts.Get("bring_here"), () => Go(() => bridge.PlayHere())));
            buttons.Children.Add(Ui.Button(Texts.Get("cast_disconnect"), () => Go(() => bridge.LeaveThere())));
        }
        else
        {
            buttons.Children.Add(Ui.Button(Texts.Get("cast_connect"), () => Go(() => bridge.PlayOnTarget(target.Id), connects: true), accent: true));
        }
        return Ui.Card(Ui.Across(1, 16, icon, Ui.Column(2, Ui.Text(target.Name, wrap: false), about), buttons), new Thickness(16, 12, 16, 12));
    }

    /// <summary>Who may control this session: as the settings say, everyone, nobody but the user, or the people that are ticked.</summary>
    public static async void Share(AppModel model, FrameworkElement on, string id)
    {
        var bridge = Hub.Bridge;
        var known = await AppModel.Or<SharingSettings?>(async () => await bridge.SharingSettings(), null);
        var choices = new RadioButtons();
        var scopes = new (ControlScope? Scope, string Name)[]
        {
            (null, "session_sharing_default"), (ControlScope.Everyone, "session_sharing_everyone"),
            (ControlScope.Nobody, "session_sharing_nobody"), (ControlScope.People, "session_sharing_people"),
        };
        foreach (var (_, name) in scopes) choices.Items.Add(new RadioButton { Content = Texts.Get(name) });
        choices.SelectedIndex = 0;
        var people = new StackPanel { Margin = new Thickness(28, 0, 0, 0), Visibility = Visibility.Collapsed };
        foreach (var person in known?.People ?? []) people.Children.Add(new CheckBox { Content = person.Name, Tag = person.Id });
        choices.SelectionChanged += (_, _) => people.Visibility = choices.SelectedIndex == 3 ? Visibility.Visible : Visibility.Collapsed;
        var dialog = new ContentDialog
        {
            RequestedTheme = Ui.Theme,
            XamlRoot = on.XamlRoot,
            Title = Texts.Get("session_sharing"),
            Content = Ui.Column(4, choices, people),
            PrimaryButtonText = Texts.Get("save"),
            CloseButtonText = Texts.Get("cancel"),
            DefaultButton = ContentDialogButton.Primary,
        };
        if (await dialog.ShowAsync() != ContentDialogResult.Primary || choices.SelectedIndex < 0) return;
        var scope = scopes[choices.SelectedIndex].Scope;
        var ticked = people.Children.OfType<CheckBox>().Where(box => box.IsChecked == true).Select(box => (string)box.Tag).ToArray();
        model.Act(() => bridge.SetSessionSharing(id, scope, scope == ControlScope.People ? ticked : []));
    }

    private static async Task<T?> Pick<T>(FrameworkElement on, string title, IEnumerable<(T Value, string Name, string? About, string Glyph)> among) where T : class
    {
        var list = new ListView { SelectionMode = ListViewSelectionMode.Single, MaxHeight = 360, MinWidth = 320 };
        foreach (var (value, name, about, glyph) in among)
        {
            list.Items.Add(new ListViewItem
            {
                Content = Ui.Across(1, 12, Ui.Icon(glyph), Ui.Column(0, Ui.Text(name), about is { Length: > 0 } ? Ui.Text(about, "Caption", dim: true) : null)),
                Tag = value,
                Padding = new Thickness(8),
            });
        }
        if (list.Items.Count == 0) return null;
        list.SelectedIndex = 0;
        var dialog = new ContentDialog
        {
            RequestedTheme = Ui.Theme,
            XamlRoot = on.XamlRoot,
            Title = title,
            Content = list,
            PrimaryButtonText = Texts.Get("ok"),
            CloseButtonText = Texts.Get("cancel"),
            DefaultButton = ContentDialogButton.Primary,
        };
        return await dialog.ShowAsync() == ContentDialogResult.Primary ? (list.SelectedItem as ListViewItem)?.Tag as T : null;
    }

    /// <summary>The dialog to choose one of the other players of the user that are on.</summary>
    public static Task<RemoteDevice?> PickDevice(AppModel model, FrameworkElement on, string title) => Pick(on, title,
        (model.Remote?.Devices ?? []).Where(device => device.Online && !device.Own)
            .Select(device => (device, device.Name, (string?)device.Platform, Glyph(device.Platform))));

    /// <summary>The dialog to choose something that plays elsewhere and can be controlled, to add to its queue.</summary>
    public static Task<RemoteSession?> PickSession(AppModel model, FrameworkElement on) => Pick(on, Texts.Get("add_to_session"),
        (model.Remote?.Sessions ?? []).Where(session => session.Controllable && !session.Own)
            .Select(session => (session, session.Title ?? Texts.Get("nothing_playing"), (string?)session.About(), "\uEC15")));
}

/// <summary>
/// What plays on the server now, to take over the controls of, and under it
/// what there is to play on: the Chromecasts and the other players of the
/// user that are on. Players that are off are with the devices in the
/// settings.
/// </summary>
internal sealed class NowPlayingView : Grid
{
    private readonly AppModel model;
    private readonly StackPanel column = new() { Padding = new Thickness(36, 8, 36, 24), Spacing = 8 };
    /// <summary>What each session plays, by the session and its title: asked once, not at every change.</summary>
    private readonly Dictionary<string, Item?> playing = [];

    public NowPlayingView(AppModel model)
    {
        this.model = model;
        Children.Add(new ScrollViewer { Content = column });
        IDisposable? watching = null;
        IDisposable? looking = null;
        Loaded += (_, _) =>
        {
            looking ??= Remotes.Look();
            watching ??= model.Watch(Fill, nameof(AppModel.Remote));
        };
        Unloaded += (_, _) =>
        {
            looking?.Dispose();
            looking = null;
            watching?.Dispose();
            watching = null;
        };
    }

    private void Fill()
    {
        column.Children.Clear();
        column.Children.Add(Ui.Text(Texts.Get("now_playing"), "Title"));
        if (model.Remote is not { } state)
        {
            column.Children.Add(Ui.Text(Texts.Get("no_remote"), dim: true));
            return;
        }
        // A server that tells nothing of what plays elsewhere still has Chromecasts to play on.
        var sessions = state.Sessions.Where(session => !session.Own).ToList();
        if (!state.Available) column.Children.Add(Ui.Text(Texts.Get("no_remote"), dim: true));
        else if (sessions.Count == 0) column.Children.Add(Ui.Text(Texts.Get("nothing_playing"), dim: true));
        foreach (var session in sessions) column.Children.Add(SessionCard(state, session));

        var heading = Ui.Text(Texts.Get("play_on_heading"), "BodyStrong");
        heading.Margin = new Thickness(2, 18, 0, 4);
        column.Children.Add(heading);
        if (state.Targets.Length == 0) column.Children.Add(Remotes.Searching());
        foreach (var target in state.Targets) column.Children.Add(Remotes.TargetLine(model, target, Fill));
    }

    /// <summary>
    /// Something that plays elsewhere: its cover, what and where it is, how
    /// far it is, and a button to pause it without opening it. Pressing it
    /// takes its controls: the player here then shows it, and what is
    /// pressed there is done where it plays. Under it what else can be done
    /// with it.
    /// </summary>
    private Border SessionCard(RemoteState state, RemoteSession session)
    {
        var bridge = Hub.Bridge;
        var following = state.Following == session.Id;
        var steered = state.Steered == session.Id;
        var cover = new Cover { Width = 56, Height = 56, CornerRadius = new CornerRadius(4) };
        ShowCover(cover, session);
        var lines = Ui.Column(2, Ui.Text(session.Title ?? "", "BodyStrong", wrap: false), Ui.Text(session.About(), "Caption", dim: true, wrap: false));
        if (following || steered)
        {
            var mark = Ui.Text(Texts.Get(following ? "watching_along_here" : "steered_here"), "Caption", wrap: false);
            mark.Foreground = Ui.Brush("AccentTextFillColorPrimaryBrush");
            lines.Children.Add(mark);
        }
        if (session.DurationMs is { } length and > 0)
        {
            lines.Children.Add(new ProgressBar { Maximum = length, Value = Math.Min(session.PositionMs, length), Margin = new Thickness(0, 4, 0, 0) });
        }
        var parts = new List<FrameworkElement> { cover, lines };
        if (session.Controllable)
        {
            parts.Add(PlayerParts.IconButton(session.Paused ? Glyph.Play : Glyph.Pause, Texts.Get(session.Paused ? "play" : "pause"),
                () => model.Act(() => bridge.RemoteControl(session.Id, session.Paused ? new RemoteControl.Play() : new RemoteControl.Pause())), 18));
        }
        FrameworkElement top = Ui.Across(1, 14, parts.ToArray());
        if (session.Controllable)
        {
            var take = new Button
            {
                Content = top,
                HorizontalAlignment = HorizontalAlignment.Stretch,
                HorizontalContentAlignment = HorizontalAlignment.Stretch,
                Background = Ui.Brush("SubtleFillColorTransparentBrush"),
                BorderThickness = new Thickness(0),
                Padding = new Thickness(8),
            };
            Ui.Name(take, session.Title ?? session.About());
            take.Click += (_, _) => model.Act(async () =>
            {
                if (!steered) await bridge.Steer(session.Id);
                model.PlayerOpen = true;
            });
            top = take;
        }
        else top.Margin = new Thickness(8);

        // What a server cannot do is not there, rather than greyed out.
        var actions = new Wrapped { Margin = new Thickness(8, 0, 0, 0) };
        void Offer(string text, Func<Task> work)
        {
            var button = Ui.Button(Texts.Get(text), () => model.Act(work));
            button.Margin = new Thickness(0, 0, 8, 8);
            actions.Children.Add(button);
        }
        if (state.CanFollow)
        {
            if (following) Offer("stop_watching_along", () => bridge.StopFollowing());
            else Offer("watch_along", () => bridge.Follow(session.Id));
        }
        // The two ways out of what is steered: it goes on here, or it plays on there.
        if (session.CanFetch) Offer("bring_here", () => steered ? bridge.PlayHere() : bridge.Fetch(session.Id));
        if (steered) Offer("cast_disconnect", () => bridge.LeaveThere());
        // Who may control this session of the user, whatever goes for the others.
        if (session.OwnUser && model.Account?.Kind == AccountKind.Ister)
        {
            var share = Ui.Button(Texts.Get("session_sharing"), () => Remotes.Share(model, this, session.Id));
            share.Margin = new Thickness(0, 0, 8, 8);
            actions.Children.Add(share);
        }
        if (session.Controllable) Offer("stop", () => bridge.RemoteControl(session.Id, new RemoteControl.Stop()));
        return Ui.Card(Ui.Column(8, top, actions.Children.Count > 0 ? actions : null), new Thickness(8, 8, 8, 0));
    }

    private async void ShowCover(Cover cover, RemoteSession session)
    {
        var key = $"{session.Id}\n{session.Title}";
        if (!playing.TryGetValue(key, out var item)) playing[key] = item = (await Remotes.Queue(session.Id)).Playing;
        if (item != null) cover.Show(item);
    }
}

/// <summary>Buttons side by side, each as wide as its text, on a next line where the page is too narrow.</summary>
internal sealed class Wrapped : Panel
{
    private Windows.Foundation.Size Lay(double width, bool place)
    {
        double x = 0, y = 0, line = 0, widest = 0;
        foreach (var child in Children)
        {
            var size = child.DesiredSize;
            if (x > 0 && x + size.Width > width)
            {
                x = 0;
                y += line;
                line = 0;
            }
            if (place) child.Arrange(new Windows.Foundation.Rect(x, y, size.Width, size.Height));
            x += size.Width;
            line = Math.Max(line, size.Height);
            widest = Math.Max(widest, x);
        }
        return new Windows.Foundation.Size(widest, y + line);
    }

    protected override Windows.Foundation.Size MeasureOverride(Windows.Foundation.Size available)
    {
        foreach (var child in Children) child.Measure(new Windows.Foundation.Size(available.Width, double.PositiveInfinity));
        return Lay(available.Width, place: false);
    }

    protected override Windows.Foundation.Size ArrangeOverride(Windows.Foundation.Size given)
    {
        Lay(given.Width, place: true);
        return given;
    }
}

/// <summary>
/// The cast button of the player: it stands out while a Chromecast or
/// another player plays in place of this device. Behind it what there is to
/// play on, or what is connected with the two ways out.
/// </summary>
internal static class CastButton
{
    public static Button For(AppModel model, bool onDark = false)
    {
        var bridge = Hub.Bridge;
        var button = PlayerParts.IconButton(Glyph.Cast, Texts.Get("cast_to"), () => { });
        var content = new StackPanel { Spacing = 8, Width = 360 };
        var flyout = new Flyout { Content = content, Placement = FlyoutPlacementMode.Top };
        button.Flyout = flyout;

        void Fill()
        {
            content.Children.Clear();
            if (model.Elsewhere() is { } name)
            {
                // Connected: which one, what it plays, and the ways out.
                var icon = Ui.Icon(Glyph.Cast, 18);
                icon.Foreground = Ui.Brush("AccentTextFillColorPrimaryBrush");
                content.Children.Add(Ui.Across(1, 12, icon, Ui.Text(name, "BodyStrong", wrap: false)));
                content.Children.Add(Ui.Text(model.Playing?.Item.Title ?? Texts.Get("cast_connected_idle")));
                content.Children.Add(Ui.Text(Texts.Get("cast_stop_explained"), "Caption", dim: true));
                var ways = Ui.Row(8, Ui.Button(Texts.Get("cast_disconnect"), () =>
                {
                    flyout.Hide();
                    model.Act(() => bridge.LeaveThere());
                }));
                if (model.Playing != null)
                {
                    ways.Children.Add(Ui.Button(Texts.Get("bring_here"), () =>
                    {
                        flyout.Hide();
                        model.Act(() => bridge.PlayHere());
                    }));
                }
                ways.Margin = new Thickness(0, 4, 0, 0);
                content.Children.Add(ways);
                return;
            }
            content.Children.Add(Ui.Text(Texts.Get("play_on_heading"), "BodyStrong"));
            var targets = model.Remote?.Targets ?? [];
            if (targets.Length == 0) content.Children.Add(Remotes.Searching());
            foreach (var target in targets) content.Children.Add(Remotes.TargetLine(model, target, Fill));
        }

        // The Chromecasts on the network are looked for while the list shows.
        IDisposable? shown = null;
        IDisposable? looking = null;
        flyout.Opening += (_, _) =>
        {
            looking = Remotes.Look();
            shown = model.Watch(Fill, nameof(AppModel.Remote));
        };
        flyout.Closed += (_, _) =>
        {
            shown?.Dispose();
            looking?.Dispose();
        };

        // Over the video the colour that stands out is the light one, whatever the theme.
        var standsOut = onDark
            ? new Microsoft.UI.Xaml.Media.SolidColorBrush(Ui.Resource<Windows.UI.Color>("SystemAccentColorLight2"))
            : Ui.Brush("AccentTextFillColorPrimaryBrush");
        IDisposable? watching = null;
        button.Loaded += (_, _) => watching ??= model.Watch(() =>
        {
            if (button.Content is not FontIcon icon) return;
            var elsewhere = model.Elsewhere();
            if (elsewhere != null) icon.Foreground = standsOut;
            else icon.ClearValue(IconElement.ForegroundProperty);
            Ui.Name(button, elsewhere != null ? Texts.Get("cast_playing_on", elsewhere) : Texts.Get("cast_to"));
        }, nameof(AppModel.Remote));
        button.Unloaded += (_, _) =>
        {
            watching?.Dispose();
            watching = null;
        };
        return button;
    }
}
