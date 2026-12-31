using Girens.Core;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Controls;
using Microsoft.UI.Xaml.Controls.Primitives;
using Microsoft.UI.Xaml.Input;

namespace Girens.Views;

/// <summary>The parts the small and the large player have in common.</summary>
internal static class PlayerParts
{
    /// <summary>A round button with only a symbol, named for who cannot see it.</summary>
    public static Button IconButton(string glyph, string name, Action pressed, double size = 16)
    {
        var button = new Button
        {
            Content = Ui.Icon(glyph, size),
            Background = Ui.Brush("SubtleFillColorTransparentBrush"),
            BorderThickness = new Thickness(0),
            Padding = new Thickness(10),
            CornerRadius = new CornerRadius(6),
        };
        Ui.Name(button, name);
        button.Click += (_, _) => pressed();
        return button;
    }

    public static void SetGlyph(Button button, string glyph, string name)
    {
        if (button.Content is FontIcon icon) icon.Glyph = glyph;
        Ui.Name(button, name);
    }
}

/// <summary>
/// The line that shows how far playback is, to drag to another moment.
/// While it is held it does not follow playback; let go, it seeks.
/// </summary>
internal sealed class SeekBar : Grid
{
    private readonly AppModel model;
    private readonly Slider slider = new() { Minimum = 0, Maximum = 1, IsThumbToolTipEnabled = false, VerticalAlignment = VerticalAlignment.Center };
    private readonly TextBlock at = Ui.Text("0:00", "Caption", dim: true);
    private readonly TextBlock length = Ui.Text("0:00", "Caption", dim: true);
    private bool following;
    private bool held;

    /// <summary>With <paramref name="onDark"/> the bar lies over a video or the dark of the player, whatever the theme.</summary>
    public SeekBar(AppModel model, bool onDark = false)
    {
        this.model = model;
        if (onDark) at.Foreground = length.Foreground = new Microsoft.UI.Xaml.Media.SolidColorBrush(Microsoft.UI.Colors.White) { Opacity = 0.8 };
        ColumnSpacing = 12;
        ColumnDefinitions.Add(new ColumnDefinition { Width = GridLength.Auto });
        ColumnDefinitions.Add(new ColumnDefinition());
        ColumnDefinitions.Add(new ColumnDefinition { Width = GridLength.Auto });
        at.VerticalAlignment = length.VerticalAlignment = VerticalAlignment.Center;
        at.MinWidth = length.MinWidth = 36;
        at.TextAlignment = TextAlignment.Right;
        Children.Add(at);
        SetColumn(slider, 1);
        Children.Add(slider);
        SetColumn(length, 2);
        Children.Add(length);

        // The slider handles the pointer itself, so these are heard anyway.
        slider.AddHandler(PointerPressedEvent, new PointerEventHandler((_, _) => held = true), true);
        slider.AddHandler(PointerReleasedEvent, new PointerEventHandler((_, _) => Let()), true);
        slider.AddHandler(PointerCaptureLostEvent, new PointerEventHandler((_, _) => Let()), true);
        slider.ValueChanged += (_, changed) =>
        {
            if (following) return;
            at.Text = Format.Clock((long)changed.NewValue);
            // The keyboard moves it without holding it.
            if (!held) Seek();
        };
        IDisposable? watching = null;
        Loaded += (_, _) => watching ??= model.Watch(Follow, nameof(AppModel.Playing));
        Unloaded += (_, _) =>
        {
            watching?.Dispose();
            watching = null;
        };
    }

    private void Let()
    {
        if (!held) return;
        held = false;
        Seek();
    }

    private void Seek()
    {
        var to = (ulong)slider.Value;
        model.Act(() => Hub.Bridge.SeekTo(to));
    }

    private void Follow()
    {
        if (model.Playing is not { } playing || held) return;
        following = true;
        var total = (double)(playing.Item.DurationMs ?? 0);
        slider.Maximum = Math.Max(total, 1);
        slider.Value = Math.Min(playing.PositionMs, slider.Maximum);
        slider.StepFrequency = 1000;
        slider.SmallChange = 10_000;
        slider.LargeChange = 60_000;
        slider.IsEnabled = total > 0 && !playing.Loading;
        at.Text = Format.Clock(playing.PositionMs);
        length.Text = Format.Clock((long)total);
        following = false;
    }
}

/// <summary>
/// The queue of the player: what played, what plays and what comes. A line
/// plays at a click. Any line is dragged to another place, also
/// the one that plays, the lines it passes making room; a line is taken out by its cross under
/// the mouse, by sliding it aside with a finger, with Delete, or from its
/// menu, which also moves it a place. A change shows at once; the player
/// follows, and what it then tells is what shows.
/// </summary>
internal static class QueueFlyout
{
    public static Flyout For(AppModel model)
    {
        var lines = new System.Collections.ObjectModel.ObservableCollection<FrameworkElement>();
        var list = new ListView
        {
            ItemsSource = lines,
            SelectionMode = ListViewSelectionMode.None,
            IsItemClickEnabled = true,
            CanReorderItems = true,
            CanDragItems = true,
            AllowDrop = true,
            MinWidth = 360,
            MaxHeight = 440,
        };
        Ui.Name(list, Texts.Get("queue"));
        ToolTipService.SetToolTip(list, null);
        var flyout = new Flyout
        {
            Content = Ui.Column(6, Ui.Text(Texts.Get("up_next"), "BodyStrong"), list),
            Placement = FlyoutPlacementMode.Top,
        };

        // What the lines show: the queue as it was last told, or as it was changed here since.
        var shown = new List<string>();
        var playing = -1;
        var editable = false;

        bool Changes(int at) => editable && at >= 0 && at != playing;
        bool Moves(int at) => editable && at >= 0 && at < lines.Count;

        // What plays keeps being what plays, wherever it or another line comes.
        void Follow(int was, int now)
        {
            if (was == playing) playing = now;
            else if (was < playing && now >= playing) playing--;
            else if (was > playing && now <= playing) playing++;
        }

        void Remove(FrameworkElement line)
        {
            var at = lines.IndexOf(line);
            if (!Changes(at)) return;
            lines.RemoveAt(at);
            shown.RemoveAt(at);
            if (at < playing) playing--;
            model.Act(() => Hub.Bridge.RemoveQueued((uint)at));
        }

        // Puts a line a place up or down, and keeps the keys on it.
        void Step(FrameworkElement line, int by)
        {
            var at = lines.IndexOf(line);
            var to = at + by;
            if (!Moves(at) || !Moves(to)) return;
            lines.Move(at, to);
            (shown[at], shown[to]) = (shown[to], shown[at]);
            Follow(at, to);
            model.Act(() => Hub.Bridge.MoveQueued((uint)at, (uint)to));
            list.UpdateLayout();
            (list.ContainerFromIndex(to) as Control)?.Focus(FocusState.Keyboard);
        }

        MenuFlyout Menu(FrameworkElement line, bool changes)
        {
            var menu = new MenuFlyout();
            menu.Opening += (_, _) =>
            {
                menu.Items.Clear();
                var at = lines.IndexOf(line);
                if (Moves(at) && Moves(at - 1)) menu.Items.Add(Entry(Texts.Get("move_up"), "\uE70E", () => Step(line, -1)));
                if (Moves(at) && Moves(at + 1)) menu.Items.Add(Entry(Texts.Get("move_down"), "\uE70D", () => Step(line, 1)));
                if (changes) menu.Items.Add(Entry(Texts.Get("remove_from_queue"), Glyph.Delete, () => Remove(line)));
            };
            return menu;
        }

        FrameworkElement Line(Item item, bool plays, bool changes)
        {
            var cover = new Cover { Width = 40, Height = 40, CornerRadius = new CornerRadius(4) };
            cover.Show(item);
            var (title, under) = item.CardLines();
            var names = Ui.Column(0,
                Ui.Text(title, plays ? "BodyStrong" : "Body", wrap: false),
                Ui.Text(under ?? "", "Caption", dim: true, wrap: false));
            names.VerticalAlignment = VerticalAlignment.Center;
            var row = Ui.Across(1, 12, cover, names);
            row.Padding = new Thickness(0, 6, 0, 6);
            row.Background = Ui.Brush("SubtleFillColorTransparentBrush");
            if (!changes)
            {
                // What plays is moved, but not taken out.
                if (editable) row.ContextFlyout = Menu(row, false);
                return row;
            }

            // Under a finger the line is slid aside; the lists of Windows know how.
            var swipe = new SwipeControl { Content = row };
            var away = new SwipeItem
            {
                Text = Texts.Get("remove_from_queue"),
                IconSource = new SymbolIconSource { Symbol = Symbol.Delete },
                Background = Ui.Brush("SystemFillColorCriticalBackgroundBrush"),
                BehaviorOnInvoked = SwipeBehaviorOnInvoked.Close,
            };
            away.Invoked += (_, _) => Remove(swipe);
            swipe.RightItems = new SwipeItems { Mode = SwipeMode.Execute };
            swipe.RightItems.Add(away);

            // Under the mouse it has a cross.
            var remove = PlayerParts.IconButton(Glyph.Delete, Texts.Get("remove_from_queue"), () => Remove(swipe), 12);
            remove.Opacity = 0;
            remove.IsTabStop = false;
            row.ColumnDefinitions.Add(new ColumnDefinition { Width = GridLength.Auto });
            Grid.SetColumn(remove, row.ColumnDefinitions.Count - 1);
            row.Children.Add(remove);
            swipe.PointerEntered += (_, _) => remove.Opacity = 1;
            swipe.PointerExited += (_, _) => remove.Opacity = 0;
            swipe.PointerCanceled += (_, _) => remove.Opacity = 0;

            swipe.ContextFlyout = Menu(swipe, true);
            return swipe;
        }

        void Fill()
        {
            if (model.Player is not { } player)
            {
                lines.Clear();
                shown.Clear();
                playing = -1;
                return;
            }
            // As it shows here already: after a change that was made here, nothing has to move.
            var ids = player.Queue.Select(item => item.Id).ToList();
            if (ids.SequenceEqual(shown) && playing == (int)player.QueueIndex && editable == player.QueueEditable) return;
            shown = ids;
            playing = (int)player.QueueIndex;
            editable = player.QueueEditable;
            lines.Clear();
            for (var at = 0; at < player.Queue.Length; at++)
            {
                lines.Add(Line(player.Queue[at], at == playing, Changes(at)));
            }
        }

        list.ItemClick += (_, clicked) =>
        {
            var at = clicked.ClickedItem is FrameworkElement line ? lines.IndexOf(line) : -1;
            if (at >= 0) model.Act(() => Hub.Bridge.PlayIndex((uint)at));
        };

        // Dragged to another place.
        FrameworkElement? dragged = null;
        var from = -1;
        list.DragItemsStarting += (_, starting) =>
        {
            dragged = starting.Items.FirstOrDefault() as FrameworkElement;
            from = dragged == null ? -1 : lines.IndexOf(dragged);
            if (!Moves(from)) starting.Cancel = true;
        };
        list.DragItemsCompleted += (_, _) =>
        {
            var to = dragged == null ? -1 : lines.IndexOf(dragged);
            dragged = null;
            if (to < 0 || from < 0 || to == from) return;
            var id = shown[from];
            shown.RemoveAt(from);
            shown.Insert(to, id);
            Follow(from, to);
            var (was, now) = ((uint)from, (uint)to);
            model.Act(() => Hub.Bridge.MoveQueued(was, now));
        };

        // With the keys: Delete takes the line out, Alt with an arrow moves it.
        list.KeyDown += (_, pressed) =>
        {
            var on = FocusManager.GetFocusedElement(list.XamlRoot) as DependencyObject;
            if (on == null || list.ItemFromContainer(on) is not FrameworkElement line) return;
            var alt = Microsoft.UI.Input.InputKeyboardSource.GetKeyStateForCurrentThread(Windows.System.VirtualKey.Menu)
                .HasFlag(Windows.UI.Core.CoreVirtualKeyStates.Down);
            switch (pressed.Key)
            {
                case Windows.System.VirtualKey.Delete:
                    var at = lines.IndexOf(line);
                    Remove(line);
                    list.UpdateLayout();
                    (list.ContainerFromIndex(Math.Min(at, lines.Count - 1)) as Control)?.Focus(FocusState.Keyboard);
                    pressed.Handled = true;
                    break;
                case Windows.System.VirtualKey.Up when alt:
                    Step(line, -1);
                    pressed.Handled = true;
                    break;
                case Windows.System.VirtualKey.Down when alt:
                    Step(line, 1);
                    pressed.Handled = true;
                    break;
            }
        };

        IDisposable? watching = null;
        flyout.Opening += (_, _) =>
        {
            watching = model.Watch(Fill, nameof(AppModel.Player));
            if (playing >= 0 && playing < lines.Count) list.ScrollIntoView(lines[playing]);
        };
        flyout.Closed += (_, _) => watching?.Dispose();
        return flyout;
    }

    private static MenuFlyoutItem Entry(string text, string glyph, Action pressed)
    {
        var entry = new MenuFlyoutItem { Text = text, Icon = new FontIcon { Glyph = glyph } };
        entry.Click += (_, _) => pressed();
        return entry;
    }
}

/// <summary>What the player can be set to: the sound, the subtitles, the version and the speed.</summary>
internal static class PlaybackMenu
{
    private static readonly double[] Speeds = [0.5, 0.75, 1.0, 1.25, 1.5, 1.75, 2.0];

    public static MenuFlyout For(AppModel model)
    {
        var menu = new MenuFlyout { Placement = FlyoutPlacementMode.Top };
        menu.Opening += (_, _) =>
        {
            menu.Items.Clear();
            var bridge = Hub.Bridge;
            if (model.Player is not { } player) return;
            if (player.AudioStreams.Length > 1)
            {
                var audio = new MenuFlyoutSubItem { Text = Texts.Get("audio") };
                foreach (var stream in player.AudioStreams)
                {
                    var entry = new RadioMenuFlyoutItem { Text = stream.Title, IsChecked = stream.Selected, GroupName = "audio" };
                    entry.Click += (_, _) => model.Act(() => bridge.SetAudioStream(stream.Id));
                    audio.Items.Add(entry);
                }
                menu.Items.Add(audio);
            }
            if (player.SubtitleStreams.Length > 0)
            {
                var subtitles = new MenuFlyoutSubItem { Text = Texts.Get("subtitles") };
                var none = new RadioMenuFlyoutItem
                {
                    Text = Texts.Get("none"),
                    IsChecked = !player.SubtitleStreams.Any(stream => stream.Selected),
                    GroupName = "subtitles",
                };
                none.Click += (_, _) => model.Act(() => bridge.SetSubtitleStream(null));
                subtitles.Items.Add(none);
                foreach (var stream in player.SubtitleStreams)
                {
                    var entry = new RadioMenuFlyoutItem { Text = stream.Title, IsChecked = stream.Selected, GroupName = "subtitles" };
                    entry.Click += (_, _) => model.Act(() => bridge.SetSubtitleStream(stream.Id));
                    subtitles.Items.Add(entry);
                }
                menu.Items.Add(subtitles);
            }
            if (player.Versions.Length > 1)
            {
                var versions = new MenuFlyoutSubItem { Text = Texts.Get("video_version") };
                foreach (var version in player.Versions)
                {
                    var entry = new MenuFlyoutItem { Text = version.Title };
                    entry.Click += (_, _) => model.Act(() => bridge.SetVersion(version.Id));
                    versions.Items.Add(entry);
                }
                menu.Items.Add(versions);
            }
            if (player.Chapters.Length > 1)
            {
                var chapters = new MenuFlyoutSubItem { Text = Texts.Get("chapters") };
                for (var at = 0; at < player.Chapters.Length; at++)
                {
                    var chapter = player.Chapters[at];
                    var entry = new MenuFlyoutItem
                    {
                        Text = $"{Format.Clock((long)chapter.StartMs)}  {chapter.Title ?? (at + 1).ToString()}",
                    };
                    entry.Click += (_, _) => model.Act(() => bridge.SeekTo(chapter.StartMs));
                    chapters.Items.Add(entry);
                }
                menu.Items.Add(chapters);
            }
            var speed = new MenuFlyoutSubItem { Text = Texts.Get("speed") };
            foreach (var one in Speeds)
            {
                var entry = new RadioMenuFlyoutItem
                {
                    Text = one == 1.0 ? Texts.Get("normal_speed") : $"{one:0.##}×",
                    IsChecked = Math.Abs(model.Speed - one) < 0.01,
                    GroupName = "speed",
                };
                entry.Click += (_, _) => model.Act(() => bridge.SetSpeed(one));
                speed.Items.Add(entry);
            }
            menu.Items.Add(speed);
            var sleep = new MenuFlyoutSubItem
            {
                Text = model.SleepAt is { } pauses ? Texts.Get("sleep_left", Format.Clock((long)Math.Max(0, (pauses - DateTime.Now).TotalMilliseconds)))
                    : model.SleepItems is { } left ? Texts.Plural("sleep_items_left", left)
                    : Texts.Get("sleep_timer"),
            };
            if (model.Sleeps)
            {
                var off = new MenuFlyoutItem { Text = Texts.Get("sleep_off") };
                off.Click += (_, _) => model.SleepIn(null);
                sleep.Items.Add(off);
                sleep.Items.Add(new MenuFlyoutSeparator());
            }
            foreach (var minutes in AppModel.SleepMinutes)
            {
                var entry = new MenuFlyoutItem { Text = Texts.Get("sleep_minutes", minutes) };
                entry.Click += (_, _) => model.SleepIn(minutes);
                sleep.Items.Add(entry);
            }
            foreach (var items in AppModel.SleepCounts)
            {
                var entry = new MenuFlyoutItem { Text = Texts.Plural("sleep_after_items", items) };
                entry.Click += (_, _) => model.SleepAfter(items);
                sleep.Items.Add(entry);
            }
            menu.Items.Add(sleep);
            var repeat = new ToggleMenuFlyoutItem { Text = Texts.Get("repeat"), IsChecked = model.Repeat };
            repeat.Click += (_, _) => model.Act(() => bridge.SetRepeat(!model.Repeat));
            menu.Items.Add(repeat);
            var shuffle = new ToggleMenuFlyoutItem { Text = Texts.Get("shuffle"), IsChecked = player.Shuffled };
            shuffle.Click += (_, _) => model.Act(() => bridge.SetShuffle(!player.Shuffled));
            menu.Items.Add(shuffle);
            if (model.Playing is { } now && (now.Video || now.Item.IsVideo()))
            {
                var fill = new ToggleMenuFlyoutItem { Text = Texts.Get("fill_screen"), IsChecked = model.Fill };
                fill.Click += (_, _) => model.ToggleFill();
                menu.Items.Add(fill);
            }
        };
        return menu;
    }
}

/// <summary>The volume, in a flyout behind the speaker.</summary>
internal static class VolumeFlyout
{
    public static Flyout For(AppModel model)
    {
        var slider = new Slider { Minimum = 0, Maximum = 100, Width = 180, VerticalAlignment = VerticalAlignment.Center };
        var mute = PlayerParts.IconButton("\uE767", Texts.Get("mute"), () => { });
        var following = false;
        mute.Click += (_, _) => model.Act(async () =>
        {
            await Hub.Bridge.SetMuted(model.Player?.Muted != true);
        });
        slider.ValueChanged += (_, changed) =>
        {
            if (!following) model.Act(() => Hub.Bridge.SetVolume((int)changed.NewValue));
        };
        var flyout = new Flyout { Content = Ui.Row(8, mute, slider), Placement = FlyoutPlacementMode.Top };
        IDisposable? watching = null;
        flyout.Opening += (_, _) => watching = model.Watch(() =>
        {
            if (model.Player is not { } player) return;
            following = true;
            slider.Value = player.Volume;
            following = false;
            PlayerParts.SetGlyph(mute, player.Muted ? "\uE74F" : "\uE767", Texts.Get(player.Muted ? "unmute" : "mute"));
        }, nameof(AppModel.Player));
        flyout.Closed += (_, _) => watching?.Dispose();
        return flyout;
    }
}
