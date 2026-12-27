using Girens.Core;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Controls;
using Microsoft.UI.Xaml.Input;

namespace Girens.Views;

/// <summary>What the pages of playback elsewhere have in common.</summary>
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
/// What plays on the server now, to take over the controls of, and the
/// other players of the user.
/// </summary>
internal sealed class NowPlayingView : Grid
{
    private readonly AppModel model;
    private readonly StackPanel column = new() { Padding = new Thickness(36, 8, 36, 24), Spacing = 8 };

    public NowPlayingView(AppModel model)
    {
        this.model = model;
        Children.Add(new ScrollViewer { Content = column });
        IDisposable? watching = null;
        // The Chromecasts on the network are looked for while this is shown.
        var finder = new CastFinder();
        Loaded += (_, _) =>
        {
            watching ??= model.Watch(Fill, nameof(AppModel.Remote));
            finder.Start();
        };
        Unloaded += (_, _) =>
        {
            finder.Stop();
            watching?.Dispose();
            watching = null;
        };
    }

    private void Fill()
    {
        column.Children.Clear();
        column.Children.Add(Ui.Text(Texts.Get("now_playing"), "Title"));
        if (model.Remote is not { Available: true } state)
        {
            column.Children.Add(Ui.Text(Texts.Get("no_remote"), dim: true));
            return;
        }
        var sessions = state.Sessions.Where(session => !session.Own).ToList();
        if (sessions.Count == 0) column.Children.Add(Ui.Text(Texts.Get("nothing_playing"), dim: true));
        foreach (var session in sessions) column.Children.Add(SessionCard(session, state.Following == session.Id));
        var others = state.Devices.Where(device => device.Online && !device.Own).ToList();
        if (state.CanMove && others.Count > 0)
        {
            var moving = Ui.Text(Texts.Get("move_here_to"), "BodyStrong");
            moving.Margin = new Thickness(2, 18, 0, 4);
            column.Children.Add(moving);
            var to = new VariableSizedWrapGrid { Orientation = Orientation.Horizontal };
            foreach (var device in others)
            {
                var button = Ui.Button(device.Name, () => model.Act(() => Hub.Bridge.MoveTo(device.Id)));
                button.Margin = new Thickness(0, 0, 8, 8);
                to.Children.Add(button);
            }
            column.Children.Add(to);
        }
        if (state.Devices.Length > 0)
        {
            var heading = Ui.Text(Texts.Get("devices"), "BodyStrong");
            heading.Margin = new Thickness(2, 18, 0, 4);
            column.Children.Add(heading);
            foreach (var device in state.Devices)
            {
                var about = device.Own ? Texts.Get("this_device") : Texts.Get(device.Online ? "online" : "offline");
                column.Children.Add(SettingsView.Line(Remotes.Glyph(device.Platform), device.Name,
                    string.Join(" · ", new[] { device.Platform, about }.Where(part => part.Length > 0)), null));
            }
        }
        // The Chromecasts on the network: they play in place of this device, whatever the server.
        if (state.Receivers.Length == 0) return;
        var casts = Ui.Text("Chromecast", "BodyStrong");
        casts.Margin = new Thickness(2, 18, 0, 4);
        column.Children.Add(casts);
        foreach (var receiver in state.Receivers)
        {
            // Connecting takes a moment: the button tells so, and cannot be pressed twice.
            Button? button = null;
            void Go(Func<Task> work)
            {
                button!.IsEnabled = false;
                if (!receiver.Chosen) button.Content = Texts.Get("cast_connecting");
                model.Act(work);
            }
            button = receiver.Chosen
                ? Ui.Button(Texts.Get("cast_disconnect"), () => Go(() => Hub.Bridge.LeaveReceiver()))
                : Ui.Button(Texts.Get("cast_connect"), () => Go(() => Hub.Bridge.PlayOnReceiver(receiver.Id)), accent: true);
            // Which one plays in place of this device is said under its name.
            var about = receiver.Chosen ? Texts.Get("cast_connected") : receiver.Model.Length > 0 ? receiver.Model : null;
            column.Children.Add(SettingsView.Line("\uE7F4", receiver.Name, about, button));
        }
    }

    /// <summary>Something that plays elsewhere: its cover, what and where it is, how far it is, and a button to pause it without opening it.</summary>
    private Button SessionCard(RemoteSession session, bool following)
    {
        var cover = new Cover { Width = 56, Height = 56, CornerRadius = new CornerRadius(4) };
        ShowCover(cover, session.Id);
        var lines = Ui.Column(2, Ui.Text(session.Title ?? Texts.Get("nothing_playing"), "BodyStrong", wrap: false),
            Ui.Text(following ? Texts.Get("watching_along_here") : session.About(), "Caption", dim: true, wrap: false));
        if (session.DurationMs is { } length and > 0)
        {
            lines.Children.Add(new ProgressBar { Maximum = length, Value = Math.Min(session.PositionMs, length), Margin = new Thickness(0, 4, 0, 0) });
        }
        var parts = new List<FrameworkElement> { cover, lines };
        if (session.Controllable)
        {
            var pause = PlayerParts.IconButton(session.Paused ? Glyph.Play : Glyph.Pause, Texts.Get(session.Paused ? "play" : "pause"),
                () => model.Act(() => Hub.Bridge.RemoteControl(session.Id, session.Paused ? new RemoteControl.Play() : new RemoteControl.Pause())), 18);
            parts.Add(pause);
        }
        return Ui.CardButton(Ui.Across(1, 14, parts.ToArray()), () => model.Open(new Page.Remote(session.Id)));
    }

    private static async void ShowCover(Cover cover, string session)
    {
        if ((await Remotes.Queue(session)).Playing is { } item) cover.Show(item);
    }
}

/// <summary>
/// The controls of what plays elsewhere: the sound stays where it plays,
/// what is pressed here is done there. The cover, what it is, how far, the
/// buttons, then the queue.
/// </summary>
internal sealed class RemoteView : Grid
{
    private readonly AppModel model;
    private readonly string id;
    private readonly StackPanel column = new() { Padding = new Thickness(36, 8, 36, 24), Spacing = 14, MaxWidth = 760 };
    private readonly Cover cover = new() { Width = 220, Height = 220, CornerRadius = new CornerRadius(8), HorizontalAlignment = HorizontalAlignment.Left };
    private readonly StackPanel queueList = new() { Spacing = 2 };
    private string? queueOf;
    private bool held;

    public RemoteView(AppModel model, string id)
    {
        this.model = model;
        this.id = id;
        Children.Add(new ScrollViewer { Content = column });
        IDisposable? watching = null;
        Loaded += (_, _) => watching ??= model.Watch(Fill, nameof(AppModel.Remote));
        Unloaded += (_, _) =>
        {
            watching?.Dispose();
            watching = null;
        };
    }

    private void Send(RemoteControl control) => model.Act(() => Hub.Bridge.RemoteControl(id, control));

    /// <summary>A slider that shows a value until it is dragged, and tells where it was let go.</summary>
    private Slider Dragged(double value, double max, bool enabled, Action<double> done)
    {
        var slider = new Slider { Minimum = 0, Maximum = Math.Max(1, max), Value = Math.Min(value, max), IsEnabled = enabled, IsThumbToolTipEnabled = false };
        slider.AddHandler(PointerPressedEvent, new PointerEventHandler((_, _) => held = true), true);
        void Let()
        {
            if (!held) return;
            held = false;
            done(slider.Value);
        }
        slider.AddHandler(PointerReleasedEvent, new PointerEventHandler((_, _) => Let()), true);
        slider.AddHandler(PointerCaptureLostEvent, new PointerEventHandler((_, _) => Let()), true);
        slider.KeyUp += (_, _) => done(slider.Value);
        return slider;
    }

    private void Fill()
    {
        // Not while a slider is held: it would be taken from under the pointer.
        if (held) return;
        var state = model.Remote;
        var session = state?.Sessions.FirstOrDefault(one => one.Id == id);
        column.Children.Clear();
        if (state == null || session == null)
        {
            column.Children.Add(Ui.Text(Texts.Get("nothing_playing"), dim: true));
            return;
        }
        var bridge = Hub.Bridge;
        var following = state.Following == id;
        column.Children.Add(cover);
        column.Children.Add(Ui.Column(2, Ui.Text(session.Title ?? Texts.Get("nothing_playing"), "Subtitle"),
            Ui.Text(following ? Texts.Get("watching_along") : session.About(), dim: true)));

        var length = (double)(session.DurationMs ?? 0);
        var seek = Dragged(session.PositionMs, length, session.Controllable && length > 0, to => Send(new RemoteControl.Seek((ulong)to)));
        var at = Ui.Text(Format.Clock((long)session.PositionMs), "Caption", dim: true);
        var end = Ui.Text(Format.Clock((long)length), "Caption", dim: true);
        at.VerticalAlignment = end.VerticalAlignment = VerticalAlignment.Center;
        column.Children.Add(Ui.Across(1, 12, at, seek, end));

        var buttons = Ui.Row(6,
            PlayerParts.IconButton(Glyph.Previous, Texts.Get("previous"), () => Send(new RemoteControl.Previous()), 18),
            PlayerParts.IconButton(session.Paused ? Glyph.Play : Glyph.Pause, Texts.Get(session.Paused ? "play" : "pause"),
                () => Send(session.Paused ? new RemoteControl.Play() : new RemoteControl.Pause()), 26),
            PlayerParts.IconButton(Glyph.Next, Texts.Get("next"), () => Send(new RemoteControl.Next()), 18),
            PlayerParts.IconButton(Glyph.Stop, Texts.Get("stop"), () => Send(new RemoteControl.Stop()), 18));
        buttons.HorizontalAlignment = HorizontalAlignment.Center;
        foreach (var button in buttons.Children.OfType<Button>()) button.IsEnabled = session.Controllable;
        column.Children.Add(buttons);

        if (session.Volume is { } volume)
        {
            var loud = Dragged(volume, 100, session.Controllable, to => Send(new RemoteControl.Volume((int)to)));
            column.Children.Add(Ui.Across(1, 12, Ui.Icon("\uE767"), loud));
        }

        var actions = Ui.Row(8);
        if (state.CanFollow && !session.Own)
        {
            actions.Children.Add(following
                ? Ui.Button(Texts.Get("stop_watching_along"), () => model.Act(() => bridge.StopFollowing()))
                : Ui.Button(Texts.Get("watch_along"), () => model.Act(() => bridge.Follow(id))));
        }
        if (session.CanFetch)
        {
            actions.Children.Add(Ui.Button(Texts.Get("bring_here"), () => model.Act(() => bridge.Fetch(id)), accent: true));
        }
        if (session.OwnUser) actions.Children.Add(Ui.Button(Texts.Get("session_sharing"), Share));
        column.Children.Add(actions);

        column.Children.Add(queueList);
        // The queue is asked again when something else began there.
        if (queueOf != session.Title)
        {
            queueOf = session.Title;
            ShowQueue(session);
        }
    }

    private async void ShowQueue(RemoteSession session)
    {
        var (queue, playing) = await Remotes.Queue(id);
        if (playing != null) cover.Show(playing);
        queueList.Children.Clear();
        if (queue == null || queue.Items.Length < 2) return;
        var heading = Ui.Text(Texts.Get("queue"), "BodyStrong");
        heading.Margin = new Thickness(0, 12, 0, 4);
        queueList.Children.Add(heading);
        for (var at = 0; at < queue.Items.Length; at++)
        {
            var index = (uint)at;
            var item = queue.Items[at];
            var small = new Cover { Width = 40, Height = 40, CornerRadius = new CornerRadius(4) };
            small.Show(item);
            var (title, under) = item.CardLines();
            var line = new Button
            {
                Content = Ui.Across(1, 12, small, Ui.Column(0, Ui.Text(title, queue.Playing == index ? "BodyStrong" : "Body", wrap: false),
                    Ui.Text(under ?? "", "Caption", dim: true, wrap: false))),
                HorizontalAlignment = HorizontalAlignment.Stretch,
                HorizontalContentAlignment = HorizontalAlignment.Stretch,
                Background = Ui.Brush(queue.Playing == index ? "SubtleFillColorSecondaryBrush" : "SubtleFillColorTransparentBrush"),
                BorderThickness = new Thickness(0),
                Padding = new Thickness(6),
                IsEnabled = session.Controllable,
            };
            line.Click += (_, _) => model.Act(() => Hub.Bridge.SessionSkipTo(id, index));
            queueList.Children.Add(line);
        }
    }

    /// <summary>Who may control this session: as the settings say, everyone, nobody but the user, or the people that are ticked.</summary>
    private async void Share()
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
            XamlRoot = XamlRoot,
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
}
