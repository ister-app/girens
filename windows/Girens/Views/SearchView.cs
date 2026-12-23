using Girens.Core;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Controls;

namespace Girens.Views;

/// <summary>What the server finds for what is typed in the field of the title bar, in all libraries or in one.</summary>
internal sealed class SearchView : Grid
{
    private readonly AppModel model;
    private readonly ComboBox where = new() { MinWidth = 200 };
    private readonly ContentPresenter body = new()
    {
        HorizontalContentAlignment = HorizontalAlignment.Stretch,
        VerticalContentAlignment = VerticalAlignment.Stretch,
    };
    private readonly ProgressBar asking = new() { IsIndeterminate = true, VerticalAlignment = VerticalAlignment.Top, Visibility = Visibility.Collapsed };
    private readonly TextBlock title = Ui.Text(Texts.Get("search"), "Title", wrap: false);
    private int asked;

    /// <summary>What is found, kind by kind, in the order and under the names the rows have.</summary>
    private static readonly (Kind Kind, string Name)[] Groups =
    [
        (Kind.Movie, "search_movies"),
        (Kind.Show, "shows"),
        (Kind.Episode, "episodes"),
        (Kind.Artist, "artists"),
        (Kind.Album, "albums"),
        (Kind.Track, "tracks"),
        (Kind.Playlist, "playlists"),
        (Kind.Clip, "search_videos"),
        (Kind.Season, "seasons"),
        (Kind.Photo, "photos"),
        (Kind.Other, "more"),
    ];

    public SearchView(AppModel model)
    {
        this.model = model;
        RowDefinitions.Add(new RowDefinition { Height = GridLength.Auto });
        RowDefinitions.Add(new RowDefinition());
        where.Items.Add(new ComboBoxItem { Content = Texts.Get("all_libraries"), Tag = null });
        foreach (var section in model.Sections) where.Items.Add(new ComboBoxItem { Content = section.Title, Tag = section });
        where.SelectedIndex = 0;
        where.SelectionChanged += (_, _) => Search();
        var head = Ui.Across(1, 16, title, new Border(), where);
        head.Margin = new Thickness(36, 8, 36, 12);
        Children.Add(head);
        SetRow(body, 1);
        Children.Add(body);
        SetRow(asking, 1);
        Children.Add(asking);
        IDisposable? watching = null;
        Loaded += (_, _) => watching ??= model.Watch(Search, nameof(AppModel.Query));
        Unloaded += (_, _) =>
        {
            watching?.Dispose();
            watching = null;
        };
    }

    private static TextBlock Said(string text)
    {
        var said = Ui.Text(text, dim: true);
        said.HorizontalAlignment = HorizontalAlignment.Center;
        said.VerticalAlignment = VerticalAlignment.Center;
        return said;
    }

    private async void Search()
    {
        var mine = ++asked;
        var text = model.Query.Trim();
        title.Text = text.Length > 0 ? Texts.Get("search_for", text) : Texts.Get("search");
        if (text.Length < 2)
        {
            asking.Visibility = Visibility.Collapsed;
            body.Content = Said(Texts.Get("search_about"));
            return;
        }
        asking.Visibility = Visibility.Visible;
        // Not for every letter that is typed.
        await Task.Delay(300);
        if (mine != asked) return;
        var section = ((where.SelectedItem as ComboBoxItem)?.Tag as Section)?.Id;
        var found = (await AppModel.Or(() => Hub.Bridge.SearchAll(text, section, 48), []))
            .DistinctBy(item => item.Id)
            .ToList();
        if (mine != asked) return;
        asking.Visibility = Visibility.Collapsed;
        if (found.Count == 0)
        {
            body.Content = Said(Texts.Get("nothing_found"));
            return;
        }
        // A row of cards for every kind that was found, as the home page has for every library.
        var rows = new StackPanel { Padding = new Thickness(30, 0, 24, 24) };
        void Open(Item item)
        {
            // A track has no page of its own: it plays.
            if (item.Kind == Kind.Track) model.Play(item); else model.Open(new Page.Details(item));
        }
        foreach (var (kind, name) in Groups)
        {
            var of = found.Where(item => item.Kind == kind).ToList();
            if (of.Count == 0) continue;
            var row = new ItemRow(Texts.Get(name));
            var wide = kind is Kind.Episode or Kind.Clip;
            row.Show(of, wide ? 130 : kind is Kind.Movie or Kind.Show or Kind.Season ? 200 : 150, Open, wide);
            rows.Children.Add(row);
        }
        body.Content = new ScrollViewer { Content = rows };
    }
}

/// <summary>The playlists of the user.</summary>
internal sealed class PlaylistsView : Grid
{
    public PlaylistsView(AppModel model)
    {
        var grid = Repeated.Grid<Item>(172, 216, (item, _) => new ItemTile(item, 160, one => model.Open(new Page.Details(one))));
        var title = Ui.Text(Texts.Get("playlists"), "Title");
        var nothing = Ui.Text(Texts.Get("empty"), dim: true);
        nothing.Visibility = Visibility.Collapsed;
        // A server that keeps playlists made by rules gets a button to make one.
        var make = new Button
        {
            Content = Ui.Row(8, Ui.Icon(Glyph.Add, 14), Ui.Text(Texts.Get("smart_new"), wrap: false)),
            Visibility = Visibility.Collapsed,
        };
        make.Click += (_, _) => SmartPlaylistDialog.Make(model, this);
        var column = Ui.Column(16, Ui.Across(0, 12, title, make), nothing, grid);
        column.Padding = new Thickness(36, 8, 24, 24);
        Children.Add(new ScrollViewer { Content = column });
        IDisposable? watching = null;
        Loaded += (_, _) => watching ??= model.Watch(async () =>
        {
            make.Visibility = model.CanSmartPlaylists ? Visibility.Visible : Visibility.Collapsed;
            var playlists = await AppModel.Or(() => Hub.Bridge.Playlists(), []);
            grid.ItemsSource = Repeated.Places(playlists);
            nothing.Visibility = playlists.Length == 0 ? Visibility.Visible : Visibility.Collapsed;
        }, nameof(AppModel.HomeVersion));
        Unloaded += (_, _) =>
        {
            watching?.Dispose();
            watching = null;
        };
    }
}

/// <summary>
/// What is kept on this computer to play without the server: what the
/// user chose to keep, and the copies that are there of it.
/// </summary>
internal sealed class DownloadsView : Grid
{
    private readonly AppModel model;
    private readonly bool offline;
    private readonly StackPanel column = new() { Padding = new Thickness(36, 8, 36, 24), Spacing = 12 };
    private int asked;

    /// <summary>With <paramref name="offline"/> no server is connected: only what is here shows, to play.</summary>
    public DownloadsView(AppModel model, bool offline = false)
    {
        this.model = model;
        this.offline = offline;
        Children.Add(new ScrollViewer { Content = column });
        IDisposable? watching = null;
        Loaded += (_, _) => watching ??= model.Watch(Fill, nameof(AppModel.DownloadsVersion), nameof(AppModel.Downloading));
        Unloaded += (_, _) =>
        {
            watching?.Dispose();
            watching = null;
        };
    }

    private async void Fill()
    {
        var mine = ++asked;
        var bridge = Hub.Bridge;
        // What was chosen is kept by its number; the server tells what it is.
        var chosen = new List<Item>();
        if (!offline)
        {
            foreach (var entry in await AppModel.Or(() => bridge.Kept(), []))
            {
                if (await AppModel.Or<Item?>(async () => await bridge.Item(entry.Id), null) is { } item) chosen.Add(item);
            }
        }
        var copies = await AppModel.Or(() => bridge.OfflineItems(), []);
        MusicCache? cache = null;
        CacheUsage? usage = null;
        if (!offline)
        {
            cache = await AppModel.Or<MusicCache?>(async () => await bridge.MusicCache(), null);
            usage = await AppModel.Or<CacheUsage?>(async () => await bridge.MusicCacheUsage(), null);
            // What the cache holds comes and goes by itself: not in the lists.
            var cached = (usage?.Ids ?? []).ToHashSet();
            copies = copies.Where(copy => !cached.Contains(copy.Id)).ToArray();
        }
        if (mine != asked) return;

        column.Children.Clear();
        var head = Ui.Across(0, 12, Ui.Text(Texts.Get(offline ? "available_offline" : "downloads"), "Title"));
        if (offline) head = Ui.Across(0, 12, Ui.Text(Texts.Get("available_offline"), "Title"), Ui.Button(Texts.Get("to_servers"), model.ToOverview));
        column.Children.Add(head);
        if (cache != null) column.Children.Add(CacheSettings(cache, usage));
        if (chosen.Count == 0 && copies.Length == 0)
        {
            column.Children.Add(Ui.Text(Texts.Get("nothing_kept_here"), dim: true));
            return;
        }
        if (!offline)
        {
            column.Children.Add(model.Downloading
                ? Ui.Across(1, 12, new ProgressRing { IsActive = true, Width = 20, Height = 20 }, Ui.Text(Texts.Get("downloading"), dim: true),
                    Ui.Button(Texts.Get("cancel"), () => model.Act(() => bridge.CancelDownloads())))
                : Ui.Across(1, 12, Ui.Button(Texts.Get("download_now"), () => model.Act(() => bridge.RunDownloads()), accent: true), new Border(),
                    Ui.Button(Texts.Get("remove_all_downloads"), RemoveAll)));
        }
        if (chosen.Count > 0)
        {
            column.Children.Add(Ui.Text(Texts.Get("kept_here"), "Subtitle"));
            foreach (var item in chosen)
            {
                column.Children.Add(new ItemLine(model, item, numbered: false, () => model.Open(new Page.Details(item))));
            }
        }
        if (copies.Length > 0)
        {
            column.Children.Add(Ui.Text(Texts.Get("to_play"), "Subtitle"));
            foreach (var copy in copies)
            {
                column.Children.Add(new ItemLine(model, copy, numbered: false, () => model.Act(() => bridge.PlayOffline(copy.Id))));
            }
        }
    }

    /// <summary>How many tracks, and how many gigabytes, the music cache may be set to.</summary>
    private static readonly uint[] CacheTracks = [100, 250, 500, 1000, 2500, 5000];
    private static readonly ulong[] CacheSizes = [1, 2, 5, 10, 20, 50];
    private const ulong Gigabyte = 1_000_000_000;

    /// <summary>The tracks played last, kept without being asked for.</summary>
    private FrameworkElement CacheSettings(MusicCache cache, CacheUsage? usage)
    {
        var bridge = Hub.Bridge;
        // Changes how the music is cached, and has the cache follow.
        void Change(MusicCache to) => model.Act(async () =>
        {
            await bridge.SetMusicCache(to);
            await bridge.RunDownloads();
            model.KeptChanged();
        });
        var on = new ToggleSwitch { IsOn = cache.Enabled, Header = Texts.Get("music_cache_enabled") };
        on.Toggled += (_, _) => { if (on.IsOn != cache.Enabled) Change(cache with { Enabled = on.IsOn }); };
        var about = Ui.Text(Texts.Get("music_cache_about"), dim: true);
        var parts = new List<FrameworkElement> { Ui.Text(Texts.Get("music_cache"), "Subtitle"), on, about };
        if (cache.Enabled)
        {
            var tracks = new ComboBox { Header = Texts.Get("music_cache_max_tracks"), MinWidth = 160 };
            foreach (var most in CacheTracks.Append(cache.MaxTracks).Distinct().Order())
            {
                tracks.Items.Add(new ComboBoxItem { Content = most.ToString(), Tag = most });
            }
            tracks.SelectedItem = tracks.Items.OfType<ComboBoxItem>().First(item => (uint)item.Tag == cache.MaxTracks);
            tracks.SelectionChanged += (_, _) =>
            {
                if (tracks.SelectedItem is ComboBoxItem { Tag: uint most } && most != cache.MaxTracks) Change(cache with { MaxTracks = most });
            };
            var sizes = new ComboBox { Header = Texts.Get("music_cache_max_size"), MinWidth = 160 };
            foreach (var most in CacheSizes.Select(size => size * Gigabyte).Append(cache.MaxBytes).Distinct().Order())
            {
                sizes.Items.Add(new ComboBoxItem { Content = Texts.Get("size_gb", (int)(most / Gigabyte)), Tag = most });
            }
            sizes.SelectedItem = sizes.Items.OfType<ComboBoxItem>().First(item => (ulong)item.Tag == cache.MaxBytes);
            sizes.SelectionChanged += (_, _) =>
            {
                if (sizes.SelectedItem is ComboBoxItem { Tag: ulong most } && most != cache.MaxBytes) Change(cache with { MaxBytes = most });
            };
            parts.Add(Ui.Row(12, tracks, sizes));
            if (usage is { Tracks: > 0 })
            {
                var size = $"{usage.Bytes / 1_000_000.0:N0} MB";
                parts.Add(Ui.Row(12,
                    Ui.Text(Texts.Get("music_cache_usage", (int)usage.Tracks, size), dim: true),
                    Ui.Button(Texts.Get("music_cache_clear"), () => model.Act(() => bridge.ClearMusicCache()))));
            }
        }
        return Ui.Column(8, parts.ToArray());
    }

    private async void RemoveAll()
    {
        var sure = await NameDialog.Confirm(this, Texts.Get("remove_all_downloads"), Texts.Get("remove_all_downloads_about"), Texts.Get("remove"));
        if (!sure) return;
        var bridge = Hub.Bridge;
        model.Act(async () =>
        {
            await bridge.CancelDownloads();
            foreach (var entry in await bridge.Kept()) await bridge.StopKeeping(entry.Id);
            await bridge.RunDownloads();
        });
    }
}
