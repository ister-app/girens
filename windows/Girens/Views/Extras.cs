using Girens.Core;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Controls;
using Microsoft.UI.Xaml.Media;
using Microsoft.UI.Xaml.Media.Imaging;

namespace Girens.Views;

/// <summary>When something was played, each time: to forget a time, or to say it was played just now.</summary>
internal static class HistoryDialog
{
    public static bool Keeps(AppModel model, Item item) =>
        model.Account?.Kind == AccountKind.Ister && Hub.Bridge.HasPlayHistory(item.Id);

    public static async void Show(AppModel model, FrameworkElement on, Item item)
    {
        var bridge = Hub.Bridge;
        var list = new StackPanel { Spacing = 4, MinWidth = 400 };
        var single = (item.Kind != Kind.Album && item.Kind != Kind.Artist) || item.IsBook();
        async Task Fill()
        {
            var plays = await AppModel.Or(() => bridge.PlayHistory(item.Id), []);
            list.Children.Clear();
            if (plays.Length == 0) list.Children.Add(Ui.Text(Texts.Get("never_played"), dim: true));
            foreach (var play in plays)
            {
                var when = play.At is { } at ? DateTimeOffset.FromUnixTimeSeconds(at).LocalDateTime.ToString("g") : null;
                var what = play.Track ?? (play.Chapter is { } chapter ? Texts.Get("chapter_number", (int)chapter + 1) : null);
                var about = string.Join(" · ", new[] { play.Album, what != null ? when : null, play.Finished ? null : Texts.Get("not_finished") }
                    .Where(one => one != null));
                var lines = Ui.Column(0, Ui.Text(what ?? when ?? "", wrap: false));
                if (about.Length > 0) lines.Children.Add(Ui.Text(about, "Caption", dim: true, wrap: false));
                var forget = PlayerParts.IconButton(Glyph.Delete, Texts.Get("forget_play"), async () =>
                {
                    await model.Guarded(() => bridge.DeletePlay(play.Id));
                    model.ServerChanged();
                    await Fill();
                }, 14);
                list.Children.Add(Ui.Across(0, 8, lines, forget));
            }
        }
        await Fill();
        var dialog = new ContentDialog
        {
            RequestedTheme = Ui.Theme,
            XamlRoot = on.XamlRoot,
            Title = item.Title,
            Content = new ScrollViewer { Content = list, MaxHeight = 420 },
            CloseButtonText = Texts.Get("close"),
        };
        if (single && !item.IsBook())
        {
            dialog.PrimaryButtonText = Texts.Get("played_now");
            dialog.PrimaryButtonClick += async (_, pressed) =>
            {
                // The dialog stays, to show the time that was added.
                pressed.Cancel = true;
                await model.Guarded(() => bridge.MarkWatched(item.Id));
                model.ServerChanged();
                await Fill();
            };
        }
        await dialog.ShowAsync();
    }
}

/// <summary>The pictures the server knows for an item, for who runs it to choose the cover and the background from.</summary>
internal static class ArtworkDialog
{
    /// <summary>For trying without a hand on the mouse: a picture the next dialog sends as it opens.</summary>
    public static string? SendNow;

    /// <summary><c>1:02:03</c>, <c>2:03</c> or <c>45</c> in milliseconds; nothing when it is not a moment.</summary>
    private static ulong? Moment(string text)
    {
        var parts = text.Trim().Split(':');
        if (parts.Length is < 1 or > 3) return null;
        ulong seconds = 0;
        foreach (var part in parts)
        {
            if (!ulong.TryParse(part, out var number) || (parts.Length > 1 && part != parts[0] && number > 59)) return null;
            seconds = seconds * 60 + number;
        }
        return seconds * 1000;
    }

    public static async void Show(AppModel model, FrameworkElement on, Item item)
    {
        var bridge = Hub.Bridge;
        var background = false;
        var choices = new VariableSizedWrapGrid { Orientation = Orientation.Horizontal };
        var note = Ui.Text("", dim: true);
        var busy = false;
        Flyout? flyout = null;
        async void Paint(Image image, string key, int width, int height) => image.Source = await Pictures.Fetch(item.Id, key, width, height);
        async Task Fill()
        {
            // A cover is as tall as its kind has it; a background is wide.
            var shape = background ? 16.0 / 9 : item.Kind is Kind.Album or Kind.Artist || item.Id.StartsWith("podcast-") ? 1.0 : 2.0 / 3;
            var height = 150.0;
            var width = height * shape;
            choices.ItemWidth = width + 12;
            choices.ItemHeight = height + 36;
            var found = await AppModel.Or(() => bridge.Artwork(item.Id, background), []);
            choices.Children.Clear();
            note.Text = found.Length == 0 ? Texts.Get("artwork_none") : "";
            foreach (var choice in found)
            {
                // A picture the server has is fetched as a cover is; another is on the web.
                var shown = new Image { Stretch = Stretch.UniformToFill };
                if (choice.Stored) Paint(shown, choice.Url, (int)width, (int)height);
                else shown.Source = new BitmapImage(new Uri(choice.Url));
                var picture = new Border
                {
                    Width = width,
                    Height = height,
                    CornerRadius = new CornerRadius(4),
                    BorderThickness = new Thickness(choice.Selected ? 3 : 0),
                    BorderBrush = Ui.Brush("AccentFillColorDefaultBrush"),
                    Background = Ui.Brush("ControlAltFillColorSecondaryBrush"),
                    Child = shown,
                };
                var under = choice.Selected ? Texts.Get("artwork_chosen") : choice.Stored ? Texts.Get("artwork_on_server")
                    : choice.Width != null && choice.Height != null ? $"{choice.Width}×{choice.Height}" : choice.Language ?? "";
                var button = new Button
                {
                    Content = Ui.Column(4, picture, Ui.Text(under, "Caption", dim: true, wrap: false)),
                    Padding = new Thickness(4),
                    Background = Ui.Brush("SubtleFillColorTransparentBrush"),
                    BorderThickness = new Thickness(0),
                };
                button.Click += async (_, _) =>
                {
                    if (busy) return;
                    busy = true;
                    await model.Guarded(() => bridge.ChooseArtwork(item.Id, background, choice.Key));
                    model.ServerChanged();
                    Pictures.Forget();
                    busy = false;
                    await Fill();
                };
                if (!choice.Added)
                {
                    choices.Children.Add(button);
                    continue;
                }
                // A picture somebody put there can be taken away again; a dialog cannot ask in another one, so the question hangs on the button.
                var sure = Ui.Button(Texts.Get("delete"), () => { });
                var asking = new Flyout { Content = Ui.Column(12, Ui.Text(Texts.Get("mng_artwork_delete_about")), sure) };
                sure.Click += async (_, _) =>
                {
                    asking.Hide();
                    await Change(() => bridge.DeleteArtwork(choice.Key));
                };
                var delete = PlayerParts.IconButton(Glyph.Delete, Texts.Get("mng_artwork_delete"), () => { });
                delete.Flyout = asking;
                delete.HorizontalAlignment = HorizontalAlignment.Right;
                delete.VerticalAlignment = VerticalAlignment.Top;
                delete.Margin = new Thickness(0, 8, 12, 0);
                delete.Background = Ui.Brush("AcrylicInAppFillColorDefaultBrush");
                choices.Children.Add(new Grid { Children = { button, delete } });
            }
        }
        // Something that changes the pictures: one at a time, and the list is asked again after it.
        async Task<bool> Change(Func<Task> work)
        {
            if (busy) return false;
            busy = true;
            var done = await model.Guarded(work);
            model.ServerChanged();
            Pictures.Forget();
            busy = false;
            await Fill();
            return done;
        }
        var upload = Ui.Button(Texts.Get("mng_artwork_upload"), async () =>
        {
            var picker = new Windows.Storage.Pickers.FileOpenPicker
            {
                SuggestedStartLocation = Windows.Storage.Pickers.PickerLocationId.PicturesLibrary,
                ViewMode = Windows.Storage.Pickers.PickerViewMode.Thumbnail,
            };
            foreach (var kind in new[] { ".jpg", ".jpeg", ".png", ".webp" }) picker.FileTypeFilter.Add(kind);
            WinRT.Interop.InitializeWithWindow.Initialize(picker, WinRT.Interop.WindowNative.GetWindowHandle(App.Window));
            if (await picker.PickSingleFileAsync() is not { } file) return;
            await Send(file.Path);
        });
        async Task Send(string path)
        {
            if (new FileInfo(path).Length > 20 * 1024 * 1024)
            {
                note.Text = Texts.Get("mng_artwork_too_large");
                return;
            }
            var mime = Path.GetExtension(path).ToLowerInvariant() switch
            {
                ".png" => "image/png",
                ".webp" => "image/webp",
                _ => "image/jpeg",
            };
            var bytes = await File.ReadAllBytesAsync(path);
            await Change(() => bridge.UploadArtwork(item.Id, background, mime, bytes));
        }
        if (SendNow is { } now)
        {
            SendNow = null;
            await Send(now);
        }
        var actions = Ui.Row(8, upload);
        if (bridge.HasFrameArtwork(item.Id))
        {
            // Where in the video, as a clock shows it.
            var position = new TextBox { PlaceholderText = "0:05:00", Width = 110 };
            Ui.Name(position, Texts.Get("mng_artwork_position"));
            var take = Ui.Button(Texts.Get("mng_artwork_take"), async () =>
            {
                if (Moment(position.Text) is not { } at)
                {
                    note.Text = Texts.Get("mng_artwork_position_wrong");
                    return;
                }
                if (await Change(() => bridge.FrameArtwork(item.Id, background, at))) flyout?.Hide();
            });
            flyout = new Flyout { Content = Ui.Column(12, Ui.Text(Texts.Get("mng_artwork_position")), Ui.Row(8, position, take)) };
            var frame = Ui.Button(Texts.Get("mng_artwork_frame"), () => { });
            frame.Flyout = flyout;
            actions.Children.Add(frame);
        }
        var tabs = new SelectorBar();
        tabs.Items.Add(new SelectorBarItem { Text = Texts.Get("artwork_cover"), IsSelected = true });
        tabs.Items.Add(new SelectorBarItem { Text = Texts.Get("artwork_background") });
        tabs.SelectionChanged += async (_, _) =>
        {
            background = tabs.SelectedItem == tabs.Items[1];
            await Fill();
        };
        await Fill();
        var dialog = new ContentDialog
        {
            RequestedTheme = Ui.Theme,
            XamlRoot = on.XamlRoot,
            Title = $"{Texts.Get("choose_artwork")}: {item.Title}",
            Content = Ui.Column(8, tabs, actions, note, new ScrollViewer { Content = choices, MaxHeight = 400, MinWidth = 460 }),
            PrimaryButtonText = Texts.Get("artwork_automatic"),
            CloseButtonText = Texts.Get("close"),
        };
        dialog.PrimaryButtonClick += async (_, pressed) =>
        {
            pressed.Cancel = true;
            await model.Guarded(() => bridge.ResetArtwork(item.Id, background));
            model.ServerChanged();
            Pictures.Forget();
            await Fill();
        };
        await dialog.ShowAsync();
    }
}

/// <summary>Has the server follow another podcast: by the address of its feed, or found by its name.</summary>
internal static class PodcastDialog
{
    private static bool IsFeed(string text) => text.StartsWith("http://") || text.StartsWith("https://");

    public static async void Show(AppModel model, FrameworkElement on)
    {
        var bridge = Hub.Bridge;
        var field = new TextBox { PlaceholderText = Texts.Get("add_podcast_hint"), MinWidth = 420 };
        var found = new StackPanel { Spacing = 2 };
        var note = Ui.Text("", dim: true);
        var dialog = new ContentDialog
        {
            RequestedTheme = Ui.Theme,
            XamlRoot = on.XamlRoot,
            Title = Texts.Get("add_podcast"),
            Content = Ui.Column(10, field, note, new ScrollViewer { Content = found, MaxHeight = 340 }),
            PrimaryButtonText = Texts.Get("search"),
            CloseButtonText = Texts.Get("cancel"),
            DefaultButton = ContentDialogButton.Primary,
        };
        async Task Follow(string feed)
        {
            dialog.IsPrimaryButtonEnabled = false;
            Item? podcast = null;
            var done = await model.Guarded(async () => podcast = await bridge.Item(await bridge.FollowPodcast(feed)));
            dialog.IsPrimaryButtonEnabled = true;
            if (!done) return;
            dialog.Hide();
            model.ServerChanged();
            if (podcast != null) model.Open(new Page.Details(podcast));
        }
        dialog.PrimaryButtonClick += async (_, pressed) =>
        {
            pressed.Cancel = true;
            var asked = field.Text.Trim();
            if (asked.Length == 0) return;
            if (IsFeed(asked))
            {
                await Follow(asked);
                return;
            }
            var podcasts = await AppModel.Or(() => bridge.FindPodcasts(asked), []);
            found.Children.Clear();
            note.Text = podcasts.Length == 0 ? Texts.Get("no_podcasts_found") : "";
            foreach (var podcast in podcasts)
            {
                var picture = new Border
                {
                    Width = 48,
                    Height = 48,
                    CornerRadius = new CornerRadius(4),
                    Background = Ui.Brush("ControlAltFillColorSecondaryBrush"),
                    Child = podcast.ArtworkUrl is { } url ? new Image { Source = new BitmapImage(new Uri(url)) { DecodePixelWidth = 96 } } : null,
                };
                var line = new Button
                {
                    Content = Ui.Across(1, 12, picture, Ui.Column(0, Ui.Text(podcast.Name ?? podcast.FeedUrl, wrap: false),
                        Ui.Text(podcast.Author ?? "", "Caption", dim: true, wrap: false))),
                    HorizontalAlignment = HorizontalAlignment.Stretch,
                    HorizontalContentAlignment = HorizontalAlignment.Stretch,
                    Background = Ui.Brush("SubtleFillColorTransparentBrush"),
                    BorderThickness = new Thickness(0),
                    Padding = new Thickness(6),
                };
                line.Click += async (_, _) => await Follow(podcast.FeedUrl);
                found.Children.Add(line);
            }
        };
        await dialog.ShowAsync();
    }
}

/// <summary>
/// Where the small player was, once the queue ran out: what could play
/// next. More of the artist after an album, the episodes not heard yet
/// after a podcast, and else what the server finds alike. Shows nothing
/// when there is nothing to suggest.
/// </summary>
internal sealed class QueueEnded : Grid
{
    private const int Most = 12;
    private readonly AppModel model;
    private readonly TextBlock title = Ui.Text("", "BodyStrong", wrap: false);
    private readonly StackPanel row = new() { Orientation = Orientation.Horizontal, Spacing = 8 };
    private string? showing;

    public QueueEnded(AppModel model)
    {
        this.model = model;
        Visibility = Visibility.Collapsed;
        Padding = new Thickness(16, 8, 8, 10);
        BorderThickness = new Thickness(0, 1, 0, 0);
        BorderBrush = Ui.Brush("CardStrokeColorDefaultBrush");
        Background = Ui.Brush("LayerOnMicaBaseAltFillColorDefaultBrush");
        var close = PlayerParts.IconButton("\uE711", Texts.Get("close"), () => model.Ended = null, 12);
        var head = Ui.Across(1, 8, Ui.Text(Texts.Get("queue_ended"), "Caption", dim: true), title, close);
        ((FrameworkElement)head.Children[0]).VerticalAlignment = VerticalAlignment.Center;
        title.VerticalAlignment = VerticalAlignment.Center;
        Children.Add(Ui.Column(6, head, Ui.Sideways(row, new Thickness(0))));
        IDisposable? watching = null;
        Loaded += (_, _) => watching ??= model.Watch(Show, nameof(AppModel.Ended), nameof(AppModel.Playing));
        Unloaded += (_, _) =>
        {
            watching?.Dispose();
            watching = null;
        };
    }

    private async void Show()
    {
        var last = model.Playing == null ? model.Ended : null;
        if (last == null)
        {
            showing = null;
            Visibility = Visibility.Collapsed;
            return;
        }
        if (showing == last.Id) return;
        showing = last.Id;
        var bridge = Hub.Bridge;
        var podcast = last.Id.StartsWith("podcastepisode-") ? last.ParentId : null;
        var artist = last.Kind == Kind.Track && podcast == null ? last.GrandparentId : null;
        string name;
        Item[] items;
        if (podcast != null)
        {
            // The episodes of the podcast that were not heard yet.
            name = Texts.Get("next_unplayed_episode");
            items = (await AppModel.Or(() => bridge.Children(podcast), [])).Where(one => !one.Watched && one.Id != last.Id).ToArray();
        }
        else if (artist != null)
        {
            // The other albums of who made the one that ended.
            name = Texts.Get("more_from", last.GrandparentTitle ?? "");
            items = (await AppModel.Or(() => bridge.Children(artist), [])).Where(one => one.Id != last.ParentId).ToArray();
        }
        else
        {
            name = Texts.Get("you_might_also_like");
            items = await AppModel.Or(() => bridge.Related(last.Id, Most), []);
        }
        if (showing != last.Id) return;
        if (items.Length == 0)
        {
            model.Ended = null;
            return;
        }
        title.Text = name;
        row.Children.Clear();
        foreach (var item in items.Take(Most))
        {
            var cover = new Cover { Width = 44, Height = 44, CornerRadius = new CornerRadius(4) };
            cover.Show(item);
            var (first, second) = item.CardLines();
            var lines = Ui.Column(0, Ui.Text(first, wrap: false), Ui.Text(second ?? "", "Caption", dim: true, wrap: false));
            lines.MaxWidth = 180;
            var button = new Button
            {
                Content = Ui.Row(10, cover, lines),
                Padding = new Thickness(6, 6, 12, 6),
                Background = Ui.Brush("SubtleFillColorTransparentBrush"),
            };
            button.Click += (_, _) =>
            {
                if (item.Playable && item.Kind is Kind.Track or Kind.Episode) model.Play(item); else model.Open(new Page.Details(item));
            };
            row.Children.Add(button);
        }
        Visibility = Visibility.Visible;
    }
}

/// <summary>The profiles of a Plex Home, to go on as another one of them.</summary>
internal static class ProfileDialog
{
    public static async void Show(AppModel model, FrameworkElement on)
    {
        var profiles = await AppModel.Or(() => Hub.Bridge.Profiles(), []);
        Profile? chosen = null;
        var faces = new VariableSizedWrapGrid { Orientation = Orientation.Horizontal, ItemWidth = 116 };
        var dialog = new ContentDialog
        {
            RequestedTheme = Ui.Theme,
            XamlRoot = on.XamlRoot,
            Title = Texts.Get("who_is_watching"),
            Content = profiles.Length > 0 ? faces : Ui.Text(Texts.Get("empty"), dim: true),
            CloseButtonText = Texts.Get("close"),
        };
        foreach (var profile in profiles)
        {
            var face = new PersonPicture { Width = 72, Height = 72, DisplayName = profile.Title };
            if (profile.Thumb is { } thumb && Uri.TryCreate(thumb, UriKind.Absolute, out var address))
            {
                face.ProfilePicture = new BitmapImage(address) { DecodePixelWidth = 144 };
            }
            var name = Ui.Text(profile.Title, "BodyStrong", wrap: false);
            name.HorizontalAlignment = HorizontalAlignment.Center;
            var under = Ui.Row(4, name);
            under.HorizontalAlignment = HorizontalAlignment.Center;
            if (profile.Protected) under.Children.Add(Ui.Icon("\uE72E", 12));
            var card = new Button
            {
                Content = Ui.Column(8, face, under),
                Width = 108,
                Padding = new Thickness(6, 10, 6, 10),
                Background = Ui.Brush("SubtleFillColorTransparentBrush"),
                BorderThickness = new Thickness(0),
            };
            card.Click += (_, _) =>
            {
                chosen = profile;
                dialog.Hide();
            };
            faces.Children.Add(card);
        }
        await dialog.ShowAsync();
        if (chosen == null) return;

        string? pin = null;
        if (chosen.Protected)
        {
            // One dialog at a time: the PIN is asked once the faces are gone.
            var box = new PasswordBox { Header = Texts.Get("pin_of", chosen.Title), MaxLength = 4 };
            var asking = new ContentDialog
            {
                RequestedTheme = Ui.Theme,
                XamlRoot = on.XamlRoot,
                Title = Texts.Get("who_is_watching"),
                Content = box,
                PrimaryButtonText = Texts.Get("ok"),
                CloseButtonText = Texts.Get("cancel"),
                DefaultButton = ContentDialogButton.Primary,
                IsPrimaryButtonEnabled = false,
            };
            box.PasswordChanged += (_, _) => asking.IsPrimaryButtonEnabled = box.Password.Length == 4;
            if (await asking.ShowAsync() != ContentDialogResult.Primary) return;
            pin = box.Password;
        }
        await model.SwitchProfile(chosen.Id, pin);
    }
}
