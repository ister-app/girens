using Girens.Core;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Controls;

namespace Girens.Views;

/// <summary>What can be done with an item, as the menu behind its dots or under the right mouse button.</summary>
internal static class ItemMenu
{
    private static MenuFlyoutItem Entry(string text, string? glyph, Action chosen)
    {
        var entry = new MenuFlyoutItem { Text = text };
        if (glyph != null) entry.Icon = Ui.Icon(glyph);
        entry.Click += (_, _) => chosen();
        return entry;
    }

    /// <summary>Whether the item is something to mark as played or not.</summary>
    private static bool Marks(Item item) =>
        item.Kind is Kind.Movie or Kind.Show or Kind.Season or Kind.Episode or Kind.Clip;

    /// <summary>
    /// The menu of <paramref name="item"/>. In a playlist that can be
    /// changed, <paramref name="playlist"/> is that list and the item can
    /// be taken out of it.
    /// </summary>
    public static MenuFlyout For(AppModel model, Item item, FrameworkElement on, Item? playlist = null, bool withPlay = true)
    {
        var bridge = Hub.Bridge;
        var menu = new MenuFlyout();
        if (withPlay && (item.Playable || item.Kind is not Kind.Artist))
        {
            menu.Items.Add(Entry(Texts.Get("play"), Glyph.Play, () => model.Play(item)));
            if (item.ViewOffsetMs > 0)
            {
                menu.Items.Add(Entry(Texts.Get("from_beginning"), null, () => model.Play(item, start: new Start.Beginning())));
            }
        }
        if (item.Kind is not (Kind.Playlist or Kind.Photo))
        {
            menu.Items.Add(Entry(Texts.Get("play_next"), null, () => model.Act(() => bridge.Enqueue(item.Id, true))));
            menu.Items.Add(Entry(Texts.Get("add_to_queue"), null, () => model.Act(() => bridge.Enqueue(item.Id, false))));
            menu.Items.Add(Entry(Texts.Get("add_to_playlist"), Glyph.Playlist, () => PlaylistPicker.Ask(model, item, on)));
        }
        if (Marks(item))
        {
            menu.Items.Add(new MenuFlyoutSeparator());
            menu.Items.Add(Entry(Texts.Get(item.Watched ? "mark_unwatched" : "mark_watched"), Glyph.Check, () => model.Change(
                () => item.Watched ? bridge.MarkUnwatched(item.Id) : bridge.MarkWatched(item.Id))));
        }
        if (model.CanDownload && item.Kind is not (Kind.Playlist or Kind.Photo or Kind.Artist))
        {
            var keep = Entry(Texts.Get("keep_offline"), Glyph.Download, () => { });
            menu.Items.Add(keep);
            var kept = false;
            keep.Click += (_, _) =>
            {
                // Of a series a few episodes are enough for most.
                if (!kept && item.Kind is Kind.Show or Kind.Season) KeepDialog.Ask(model, item, on);
                else if (!kept && item.Kind is Kind.Movie or Kind.Episode or Kind.Clip) KeepDialog.AskQuality(model, item, on, null);
                else model.Keep(item, !kept);
            };
            menu.Opening += async (_, _) =>
            {
                kept = (await AppModel.Or(() => bridge.Kept(), [])).Any(entry => entry.Id == item.Id);
                keep.Text = Texts.Get(kept ? "stop_keeping" : "keep_offline");
            };
        }
        if (playlist is { Smart: false } && item.PlaylistEntry is { } entry)
        {
            menu.Items.Add(new MenuFlyoutSeparator());
            menu.Items.Add(Entry(Texts.Get("remove_from_playlist"), Glyph.Delete,
                () => model.Change(() => bridge.RemoveFromPlaylist(playlist.Id, entry))));
        }
        if (HistoryDialog.Keeps(model, item))
        {
            menu.Items.Add(Entry(Texts.Get("play_history"), "\uE81C", () => HistoryDialog.Show(model, on, item)));
        }
        if (model.Account?.Kind == AccountKind.Ister && (bridge.HasArtwork(item.Id) || item.Id.StartsWith("podcast-")))
        {
            // Only who runs the server may; asked when the menu opens.
            var artwork = Entry(Texts.Get("choose_artwork"), "\uEB9F", () => ArtworkDialog.Show(model, on, item));
            var unfollow = Entry(Texts.Get("unfollow_podcast"), null, async () =>
            {
                var sure = await NameDialog.Confirm(on, Texts.Get("unfollow_podcast"), Texts.Get("unfollow_podcast_about", item.Title), Texts.Get("unfollow_podcast"));
                if (!sure) return;
                model.Change(() => bridge.UnfollowPodcast(item.Id));
                model.Back();
            });
            artwork.Visibility = unfollow.Visibility = Visibility.Collapsed;
            if (bridge.HasArtwork(item.Id)) menu.Items.Add(artwork);
            if (item.Id.StartsWith("podcast-")) menu.Items.Add(unfollow);
            menu.Opening += async (_, _) =>
            {
                if (await AppModel.Or(() => bridge.IsAdmin(), false)) artwork.Visibility = unfollow.Visibility = Visibility.Visible;
            };
        }
        if (model.Account?.Kind == AccountKind.Ister && bridge.HasServerFiles(item.Id))
        {
            // Only for who runs a server that tells; asked when the menu opens.
            var file = Entry(Texts.Get("diag_file_of_item"), "\uE9D9", () => model.Open(new Page.Diagnostics(item.Id)));
            file.Visibility = Visibility.Collapsed;
            menu.Items.Add(file);
            menu.Opening += async (_, _) =>
            {
                if (await AppModel.Or(async () => await bridge.IsAdmin() && await bridge.HasDiagnostics(), false)) file.Visibility = Visibility.Visible;
            };
        }
        if (model.Account?.Kind == AccountKind.Ister && bridge.HasRefresh(item.Id))
        {
            // Only who runs the server may; asked when the menu opens.
            var again = Entry(Texts.Get("mng_refresh_item"), "\uE72C", () => model.Act(async () =>
            {
                await bridge.RefreshItem(item.Id);
                model.Say(Texts.Get("admin_started"));
            }));
            again.Visibility = Visibility.Collapsed;
            menu.Items.Add(again);
            menu.Opening += async (_, _) =>
            {
                if (await AppModel.Or(() => bridge.IsAdmin(), false)) again.Visibility = Visibility.Visible;
            };
        }
        if (item.NewestFirst is { } newest)
        {
            // Only the page of a podcast knows the order; the server keeps the other one for the user.
            menu.Items.Add(Entry(Texts.Get(newest ? "oldest_episodes_first" : "newest_episodes_first"), "\uE8CB",
                () => model.Change(() => bridge.SetPodcastOrder(item.Id, !newest))));
        }
        if (model.Remote is { Available: true } remote && item.Kind is not (Kind.Photo or Kind.Playlist) && !item.Id.StartsWith("book-"))
        {
            if (remote.Devices.Any(device => device.Online && !device.Own))
            {
                menu.Items.Add(Entry(Texts.Get("play_on"), "\uEC15", async () =>
                {
                    if (await Remotes.PickDevice(model, on, Texts.Get("play_on")) is { } device) model.Act(() => bridge.PlayOn(device.Id, item.Id));
                }));
            }
            if (remote.Sessions.Any(session => session.Controllable && !session.Own))
            {
                menu.Items.Add(Entry(Texts.Get("add_to_session"), null, async () =>
                {
                    if (await Remotes.PickSession(model, on) is not { } session) return;
                    model.Act(async () =>
                    {
                        await bridge.AddToSession(session.Id, item.Id);
                        model.Say(Texts.Get("added_to_session"));
                    });
                }));
            }
        }
        return menu;
    }
}

/// <summary>Asks for a name: of a new playlist, or the new one of an old.</summary>
internal static class NameDialog
{
    public static async Task<string?> Ask(FrameworkElement on, string title, string label, string done, string initial = "")
    {
        var name = new TextBox { Header = label, Text = initial };
        name.SelectAll();
        var dialog = new ContentDialog
        {
            RequestedTheme = Ui.Theme,
            XamlRoot = on.XamlRoot,
            Title = title,
            Content = name,
            PrimaryButtonText = done,
            CloseButtonText = Texts.Get("cancel"),
            DefaultButton = ContentDialogButton.Primary,
            IsPrimaryButtonEnabled = initial.Trim().Length > 0,
        };
        name.TextChanged += (_, _) => dialog.IsPrimaryButtonEnabled = name.Text.Trim().Length > 0;
        return await dialog.ShowAsync() == ContentDialogResult.Primary ? name.Text.Trim() : null;
    }

    /// <summary>Asks whether to go on with something that cannot be undone.</summary>
    public static async Task<bool> Confirm(FrameworkElement on, string title, string text, string done)
    {
        var dialog = new ContentDialog
        {
            RequestedTheme = Ui.Theme,
            XamlRoot = on.XamlRoot,
            Title = title,
            Content = new TextBlock { Text = text, TextWrapping = TextWrapping.Wrap },
            PrimaryButtonText = done,
            CloseButtonText = Texts.Get("cancel"),
            DefaultButton = ContentDialogButton.Close,
        };
        return await dialog.ShowAsync() == ContentDialogResult.Primary;
    }
}

/// <summary>Asks how many episodes of a series to keep on this computer.</summary>
internal static class KeepDialog
{
    /// <summary>How many episodes the user may ask for.</summary>
    private static readonly uint[] Counts = [1, 2, 3, 5, 10];

    public static async void Ask(AppModel model, Item item, FrameworkElement on)
    {
        var list = new ListView { SelectionMode = ListViewSelectionMode.None, IsItemClickEnabled = true };
        foreach (var count in Counts)
        {
            list.Items.Add(new ListViewItem { Content = Ui.Text(Texts.Plural("keep_next_episodes", (int)count)), Tag = count });
        }
        list.Items.Add(new ListViewItem { Content = Ui.Text(Texts.Get("keep_all_episodes")), Tag = null });
        var about = Ui.Text(Texts.Get("keep_how_many_about"), dim: true);
        about.TextWrapping = TextWrapping.Wrap;
        about.MaxWidth = 380;
        var dialog = new ContentDialog
        {
            RequestedTheme = Ui.Theme,
            XamlRoot = on.XamlRoot,
            Title = Texts.Get("keep_how_many"),
            Content = Ui.Column(8, about, list),
            CloseButtonText = Texts.Get("cancel"),
        };
        var chose = false;
        uint? next = null;
        list.ItemClick += (_, clicked) =>
        {
            // The click is on the content; its line knows the number.
            var line = list.Items.OfType<ListViewItem>().FirstOrDefault(one => ReferenceEquals(one.Content, clicked.ClickedItem));
            if (line == null) return;
            chose = true;
            next = line.Tag as uint?;
            dialog.Hide();
        };
        await dialog.ShowAsync();
        if (chose) AskQuality(model, item, on, next);
    }

    /// <summary>Asks how good the copy of a video is to be, and keeps it so.</summary>
    public static async void AskQuality(AppModel model, Item item, FrameworkElement on, uint? next)
    {
        var list = new ListView { SelectionMode = ListViewSelectionMode.None, IsItemClickEnabled = true };
        list.Items.Add(new ListViewItem { Content = Ui.Text(Texts.Get("quality_original")), Tag = null });
        foreach (var height in new uint[] { 720, 480 })
        {
            list.Items.Add(new ListViewItem { Content = Ui.Text(Texts.Get("quality_height", (int)height)), Tag = height });
        }
        var about = Ui.Text(Texts.Get("keep_quality_about"), dim: true);
        about.TextWrapping = TextWrapping.Wrap;
        about.MaxWidth = 380;
        var dialog = new ContentDialog
        {
            RequestedTheme = Ui.Theme,
            XamlRoot = on.XamlRoot,
            Title = Texts.Get("keep_quality"),
            Content = Ui.Column(8, about, list),
            CloseButtonText = Texts.Get("cancel"),
        };
        var chose = false;
        uint? chosen = null;
        list.ItemClick += (_, clicked) =>
        {
            var line = list.Items.OfType<ListViewItem>().FirstOrDefault(one => ReferenceEquals(one.Content, clicked.ClickedItem));
            if (line == null) return;
            chose = true;
            chosen = line.Tag as uint?;
            dialog.Hide();
        };
        await dialog.ShowAsync();
        if (chose) model.Keep(item, true, next, chosen);
    }
}

/// <summary>The playlists an item can be added to, and a new one.</summary>
internal static class PlaylistPicker
{
    public static async void Ask(AppModel model, Item item, FrameworkElement on)
    {
        var bridge = Hub.Bridge;
        // A list of music takes no films, and the other way around.
        var sound = item.Kind is Kind.Artist or Kind.Album or Kind.Track;
        var playlists = (await AppModel.Or(() => bridge.Playlists(), []))
            .Where(list => !list.Smart && (list.PlaylistKind == null || (list.PlaylistKind == "audio") == sound))
            .ToList();
        var list = new ListView { SelectionMode = ListViewSelectionMode.None, IsItemClickEnabled = true, MaxHeight = 320 };
        list.Items.Add(new ListViewItem { Content = Ui.Row(12, Ui.Icon(Glyph.Add), Ui.Text(Texts.Get("new_playlist"))), Tag = null });
        foreach (var playlist in playlists)
        {
            list.Items.Add(new ListViewItem { Content = Ui.Row(12, Ui.Icon(Glyph.Playlist), Ui.Text(playlist.Title)), Tag = playlist });
        }
        var dialog = new ContentDialog
        {
            RequestedTheme = Ui.Theme,
            XamlRoot = on.XamlRoot,
            Title = Texts.Get("add_to_playlist"),
            Content = list,
            CloseButtonText = Texts.Get("cancel"),
        };
        Item? chosen = null;
        var create = false;
        list.ItemClick += (_, clicked) =>
        {
            // The click is on the content; its line knows the playlist.
            var line = list.Items.OfType<ListViewItem>().FirstOrDefault(one => ReferenceEquals(one.Content, clicked.ClickedItem));
            chosen = line?.Tag as Item;
            create = chosen == null;
            dialog.Hide();
        };
        await dialog.ShowAsync();
        if (create)
        {
            var name = await NameDialog.Ask(on, Texts.Get("new_playlist"), Texts.Get("playlist_name"), Texts.Get("create"));
            if (name == null) return;
            model.Change(async () =>
            {
                await bridge.CreatePlaylist(name, item.Id);
                model.Say(Texts.Get("added_to_playlist"));
            });
        }
        else if (chosen != null)
        {
            model.Change(async () =>
            {
                await bridge.AddToPlaylist(chosen.Id, item.Id);
                model.Say(Texts.Get("added_to_playlist"));
            });
        }
    }
}
