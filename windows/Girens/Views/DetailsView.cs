using Girens.Core;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Controls;
using Microsoft.UI.Xaml.Media;

namespace Girens.Views;

/// <summary>
/// The page of an item: its picture, what is known about it and what can
/// be done with it, and under that what it holds (the episodes of a
/// season, the tracks of an album) or what goes with it.
/// </summary>
internal sealed class DetailsView : Grid
{
    private readonly AppModel model;
    private Item item;
    private readonly StackPanel column = new() { Padding = new Thickness(36, 24, 36, 36), Spacing = 16, MaxWidth = 1100 };
    private readonly Cover backdrop = new() { Height = 320, VerticalAlignment = VerticalAlignment.Top, Opacity = 0.22 };
    /// <summary>The season whose episodes show.</summary>
    private string? chosenSeason;
    private int shown;

    public DetailsView(AppModel model, Item opened)
    {
        this.model = model;
        item = opened;
        backdrop.Background = null;
        // The picture behind the page fades out towards its text.
        backdrop.OpacityTransition = new ScalarTransition();
        // In high contrast nothing lies behind the text.
        if (!Ui.HighContrast) Children.Add(backdrop);
        Children.Add(new ScrollViewer { Content = column });
        IDisposable? watching = null;
        Loaded += (_, _) => watching ??= model.Watch(Fill, nameof(AppModel.HomeVersion));
        Unloaded += (_, _) =>
        {
            watching?.Dispose();
            watching = null;
        };
    }

    private static bool Rates(Item item) => item.Kind is Kind.Movie or Kind.Show or Kind.Episode or Kind.Album or Kind.Track;

    private static bool IsMusic(Item item) => item.Kind is Kind.Artist or Kind.Album or Kind.Playlist or Kind.Track;

    private void Open(Item other) => model.Open(new Page.Details(other));

    private async void Fill()
    {
        var mine = ++shown;
        var bridge = Hub.Bridge;
        // What a list told of the item is shown at once; the server knows more.
        if (column.Children.Count == 0) Head();
        var whole = await AppModel.Or<Item?>(async () => await bridge.Item(item.Id), null);
        if (mine != shown) return;
        if (whole != null) item = whole;
        Head();

        if (IsMusic(item))
        {
            var children = await AppModel.Or(async () => item.Kind == Kind.Playlist
                ? (await bridge.PlaylistItems(item.Id, 0, 500)).Items
                : await bridge.Children(item.Id), []);
            if (mine != shown) return;
            Music(children);
            return;
        }

        var holds = item.Kind is Kind.Show or Kind.Season;
        var held = holds ? AppModel.Or(() => bridge.Children(item.Id), []) : Task.FromResult<Item[]>([]);
        var cast = AppModel.Or(() => bridge.Cast(item.Id), []);
        var related = item.Kind is Kind.Show or Kind.Movie
            ? AppModel.Or(() => bridge.Related(item.Id, 12), [])
            : Task.FromResult<Item[]>([]);
        var children2 = await held;
        if (mine != shown) return;
        if (item.Kind == Kind.Show && children2.Length > 0) await Seasons(children2, mine);
        else if (item.Kind == Kind.Season) Episodes(children2);
        if (mine != shown) return;

        var members = await cast;
        if (mine != shown) return;
        if (members.Length > 0)
        {
            column.Children.Add(Ui.Text(Texts.Get("cast"), "Subtitle"));
            var people = new StackPanel { Orientation = Orientation.Horizontal, Spacing = 4 };
            foreach (var member in members) people.Children.Add(CastCard(member));
            column.Children.Add(Ui.Sideways(people));
        }
        var alike = await related;
        if (mine != shown) return;
        var row = new ItemRow(Texts.Get("related"));
        row.Show(alike, 170, Open);
        column.Children.Add(row);
    }

    /// <summary>The picture of the item with, next to it, what it is and what to do with it.</summary>
    private void Head()
    {
        column.Children.Clear();
        backdrop.Show(item.Art != null ? item.Id : null, item.Art);

        var square = item.IsSquare();
        var still = item.Kind == Kind.Episode;
        var height = still ? 150.0 : square ? 220.0 : 300.0;
        var cover = new Cover
        {
            Height = height,
            Width = Math.Round(height * (still ? 16.0 / 9.0 : item.CoverRatio())),
            CornerRadius = new CornerRadius(8),
            VerticalAlignment = VerticalAlignment.Top,
        };
        cover.Show(item, still: still);

        var year = item.Year is { } made && item.Kind != Kind.Episode && !IsMusic(item) ? $" ({made})" : "";
        var about = Ui.Column(10, Ui.Text(item.Title + year, "Title"));
        // What it belongs to, each a link to its page: the series and
        // the season of an episode, the artist and the album of a track.
        var parents = new[] { (item.GrandparentTitle, item.GrandparentId), (item.ParentTitle, item.ParentId) }
            .Where(parent => !string.IsNullOrEmpty(parent.Item1) && parent.Item2 != null)
            .Select(parent => (parent.Item1!, parent.Item2))
            .ToArray();
        if (parents.Length > 0) about.Children.Add(Ui.Links(parents, model.OpenItem, "BodyStrong"));
        var facts = string.Join(" · ", new[]
        {
            item.Kind == Kind.Episode ? item.SeasonEpisode : null,
            IsMusic(item) ? item.OriginallyAvailableAt ?? item.Year?.ToString() : null,
            item.DurationMs is { } length && item.IsVideo() ? Format.Minutes((long)length) : null,
            item.ContentRating,
            // What people think of it, out of ten.
            item.AudienceRating is { } thought and > 0 ? "★ " + thought.ToString("0.0", System.Globalization.CultureInfo.CurrentCulture) : null,
            item.Genres.Length > 0 ? string.Join(", ", item.Genres.Take(3)) : null,
            item.Studio,
            item.Status,
            item.Watched && !IsMusic(item) ? Texts.Get("watched") : null,
        }.Where(fact => !string.IsNullOrEmpty(fact)));
        if (facts.Length > 0) about.Children.Add(Ui.Text(facts, dim: true));
        if (Rates(item)) about.Children.Add(Stars());
        // A book without chapters has nothing to play: it is read.
        if (!item.Id.StartsWith("book-") || (item.LeafCount ?? 1) > 0) about.Children.Add(Actions());
        if (!string.IsNullOrWhiteSpace(item.Summary))
        {
            var summary = Ui.Text(item.Summary!);
            summary.MaxLines = 6;
            summary.TextTrimming = TextTrimming.CharacterEllipsis;
            summary.IsTextSelectionEnabled = true;
            about.Children.Add(summary);
            // Folded while it is long; the whole of it when asked.
            var more = Ui.Link(Texts.Get("more"), () => { });
            more.Padding = new Thickness(0);
            more.Visibility = Visibility.Collapsed;
            summary.IsTextTrimmedChanged += (_, _) =>
            {
                if (summary.IsTextTrimmed) more.Visibility = Visibility.Visible;
            };
            more.Click += (_, _) =>
            {
                var whole = summary.MaxLines == 0;
                summary.MaxLines = whole ? 6 : 0;
                more.Content = Texts.Get(whole ? "more" : "less");
            };
            about.Children.Add(more);
        }
        column.Children.Add(Ui.Across(1, 28, cover, about));
        ((FrameworkElement)about).VerticalAlignment = VerticalAlignment.Top;
    }

    /// <summary>The stars the user gave, to give others.</summary>
    private RatingControl Stars()
    {
        var stars = new RatingControl
        {
            Value = item.UserRating is { } rated and > 0 ? rated / 2.0 : -1,
            IsClearEnabled = true,
            HorizontalAlignment = HorizontalAlignment.Left,
        };
        stars.ValueChanged += (_, _) =>
        {
            var given = stars.Value < 0 ? 0f : (float)stars.Value * 2f;
            model.Act(async () =>
            {
                await Hub.Bridge.Rate(item.Id, given);
                item = item with { UserRating = given };
            });
        };
        return stars;
    }

    private StackPanel Actions()
    {
        var bridge = Hub.Bridge;
        var resumes = item.ViewOffsetMs > 0 && item.Kind is not (Kind.Show or Kind.Season);
        var play = new Button
        {
            Style = Ui.Resource<Style>("AccentButtonStyle"),
            Content = Ui.Row(8, Ui.Icon(Glyph.Play, 14), Ui.Text(
                resumes ? Texts.Get("resume_from", Format.Clock((long)item.ViewOffsetMs)) : Texts.Get("play"), wrap: false)),
            Padding = new Thickness(16, 7, 18, 8),
        };
        play.Click += (_, _) => model.Play(item, start: resumes ? new Start.Resume() : new Start.Ask());
        var row = Ui.Row(8, play);
        if (item.Id.StartsWith("book-")) Books.AddReading(model, item, row);
        if (item.Kind is Kind.Show or Kind.Season or Kind.Artist or Kind.Album or Kind.Playlist)
        {
            var shuffle = new Button { Content = Ui.Row(8, Ui.Icon(Glyph.Shuffle, 14), Ui.Text(Texts.Get("shuffle"), wrap: false)) };
            shuffle.Click += (_, _) => model.Play(item, shuffle: true);
            row.Children.Add(shuffle);
        }

        var menu = ItemMenu.For(model, item, this, withPlay: false);
        if (resumes)
        {
            var again = new MenuFlyoutItem { Text = Texts.Get("from_beginning") };
            again.Click += (_, _) => model.Play(item, start: new Start.Beginning());
            menu.Items.Insert(0, again);
        }
        if (item.Kind == Kind.Playlist && !item.Smart)
        {
            var rename = new MenuFlyoutItem { Text = Texts.Get("rename") };
            rename.Click += async (_, _) =>
            {
                var name = await NameDialog.Ask(this, Texts.Get("rename"), Texts.Get("playlist_name"), Texts.Get("rename"), item.Title);
                if (name == null) return;
                model.Change(async () =>
                {
                    await bridge.RenamePlaylist(item.Id, name);
                    model.Renamed(item, name);
                });
            };
            var delete = new MenuFlyoutItem { Text = Texts.Get("delete_playlist"), Icon = Ui.Icon(Glyph.Delete) };
            delete.Click += async (_, _) =>
            {
                var sure = await NameDialog.Confirm(this, Texts.Get("delete_playlist"),
                    Texts.Get("delete_playlist_confirm", item.Title), Texts.Get("delete"));
                if (!sure) return;
                model.Change(() => bridge.DeletePlaylist(item.Id));
                model.Back();
            };
            menu.Items.Add(rename);
            menu.Items.Add(delete);
        }
        if (item.Kind == Kind.Playlist && item.Smart && model.CanSmartPlaylists)
        {
            var edit = new MenuFlyoutItem { Text = Texts.Get("smart_edit") };
            edit.Click += (_, _) => SmartPlaylistDialog.Edit(model, this, item);
            var delete = new MenuFlyoutItem { Text = Texts.Get("delete_playlist"), Icon = Ui.Icon(Glyph.Delete) };
            delete.Click += async (_, _) =>
            {
                var sure = await NameDialog.Confirm(this, Texts.Get("delete_playlist"),
                    Texts.Get("delete_playlist_confirm", item.Title), Texts.Get("delete"));
                if (!sure) return;
                model.Change(() => bridge.DeletePlaylist(item.Id));
                model.Back();
            };
            if (menu.Items.Count > 0) menu.Items.Add(new MenuFlyoutSeparator());
            menu.Items.Add(edit);
            menu.Items.Add(delete);
        }
        if (menu.Items.Count > 0)
        {
            var more = new Button { Content = Ui.Icon(Glyph.More), Flyout = menu, VerticalAlignment = VerticalAlignment.Stretch };
            Ui.Name(more, Texts.Get("more"));
            row.Children.Add(more);
        }
        return row;
    }

    /// <summary>The seasons of a series to choose from, and the episodes of the one that is chosen.</summary>
    private async Task Seasons(Item[] seasons, int mine)
    {
        // The first that is not watched through, until another is chosen.
        var season = seasons.FirstOrDefault(one => one.Id == chosenSeason)
            ?? seasons.FirstOrDefault(one => (one.ViewedLeafCount ?? 0) < (one.LeafCount ?? 1))
            ?? seasons[0];
        var current = season;
        var setting = false;
        var episodes = Ui.Keys(new StackPanel { Spacing = 2 });

        // A few seasons stand side by side; when they do not fit they make
        // way for a list to pick from, with an arrow to the one before and
        // after, so that nothing has to be scrolled sideways.
        var chips = new StackPanel { Orientation = Orientation.Horizontal, Spacing = 4 };
        var picker = new ComboBox { MinWidth = 200 };
        var before = new Button { Content = Ui.Icon("\uE76B", 12), VerticalAlignment = VerticalAlignment.Stretch };
        var after = new Button { Content = Ui.Icon("\uE76C", 12), VerticalAlignment = VerticalAlignment.Stretch };
        Ui.Name(before, Texts.Get("previous_season"));
        Ui.Name(after, Texts.Get("next_season"));
        var list = Ui.Row(4, before, picker, after);
        list.Visibility = Visibility.Collapsed;
        var holder = new Grid { Children = { chips, list } };

        async Task Show(Item of)
        {
            episodes.Children.Clear();
            episodes.Children.Add(new ProgressBar { IsIndeterminate = true });
            var held = await AppModel.Or(() => Hub.Bridge.Children(of.Id), []);
            if (mine != shown || !ReferenceEquals(current, of)) return;
            episodes.Children.Clear();
            foreach (var episode in held) episodes.Children.Add(new ItemLine(model, episode, numbered: false, () => Open(episode)));
        }
        void Mark()
        {
            setting = true;
            var at = Array.IndexOf(seasons, current);
            picker.SelectedIndex = at;
            foreach (var chip in chips.Children.OfType<Microsoft.UI.Xaml.Controls.Primitives.ToggleButton>())
            {
                chip.IsChecked = ReferenceEquals(chip.Tag, current);
            }
            before.IsEnabled = at > 0;
            after.IsEnabled = at < seasons.Length - 1;
            setting = false;
        }
        async void Choose(Item of)
        {
            var same = ReferenceEquals(current, of);
            current = of;
            chosenSeason = of.Id;
            Mark();
            if (!same) await Show(of);
        }
        foreach (var one in seasons)
        {
            picker.Items.Add(new ComboBoxItem { Content = one.Title, Tag = one });
            var seen = one.LeafCount is > 0 && one.ViewedLeafCount == one.LeafCount;
            var chip = new Microsoft.UI.Xaml.Controls.Primitives.ToggleButton
            {
                Content = seen ? Ui.Row(6, Ui.Text(one.Title, wrap: false), Ui.Icon(Glyph.Check, 12)) : one.Title,
                Tag = one,
            };
            chip.Click += (_, _) => Choose(one);
            chips.Children.Add(chip);
        }
        picker.SelectionChanged += (_, _) =>
        {
            if (!setting && (picker.SelectedItem as ComboBoxItem)?.Tag is Item other) Choose(other);
        };
        before.Click += (_, _) => Choose(seasons[Math.Max(0, Array.IndexOf(seasons, current) - 1)]);
        after.Click += (_, _) => Choose(seasons[Math.Min(seasons.Length - 1, Array.IndexOf(seasons, current) + 1)]);
        holder.SizeChanged += (_, _) =>
        {
            // Measured as if it showed, so that the answer does not depend
            // on which of the two is showing.
            chips.Visibility = Visibility.Visible;
            chips.Measure(new Windows.Foundation.Size(double.PositiveInfinity, double.PositiveInfinity));
            var fits = chips.DesiredSize.Width <= holder.ActualWidth;
            chips.Visibility = fits ? Visibility.Visible : Visibility.Collapsed;
            list.Visibility = fits ? Visibility.Collapsed : Visibility.Visible;
        };

        var open = Ui.Link(Texts.Get("open_season"), () => Open(current));
        open.Padding = new Thickness(0);
        column.Children.Add(Ui.Across(0, 12, Ui.Text(Texts.Get("seasons"), "Subtitle"), open));
        column.Children.Add(holder);
        column.Children.Add(episodes);
        Mark();
        await Show(season);
    }

    private void Episodes(Item[] episodes)
    {
        var lines = Ui.Keys(new StackPanel { Spacing = 2 });
        foreach (var episode in episodes) lines.Children.Add(new ItemLine(model, episode, numbered: false, () => Open(episode)));
        column.Children.Add(lines);
    }

    /// <summary>Someone of the cast: their picture in a circle, their name and their part.</summary>
    private Button CastCard(CastMember member)
    {
        var picture = new Cover { Width = 88, Height = 88, CornerRadius = new CornerRadius(44), HorizontalAlignment = HorizontalAlignment.Center };
        picture.Show(member.Id, member.Thumb);
        if (member.Thumb == null) picture.Children.Add(Ui.Icon(Glyph.Person, 32));
        var name = Ui.Text(member.Name, "Caption", wrap: false);
        name.HorizontalAlignment = HorizontalAlignment.Center;
        var role = Ui.Text(member.Role ?? "", "Caption", dim: true, wrap: false);
        role.HorizontalAlignment = HorizontalAlignment.Center;
        var card = new Button
        {
            Content = Ui.Column(4, picture, name, role),
            Width = 116,
            Padding = new Thickness(6),
            Background = Ui.Brush("SubtleFillColorTransparentBrush"),
            BorderThickness = new Thickness(0),
        };
        card.Click += (_, _) => model.Open(new Page.Person(member));
        return card;
    }

    /// <summary>What an artist, an album or a playlist holds.</summary>
    private void Music(Item[] children)
    {
        if (children.Length == 0) return;
        if (item.Kind == Kind.Artist)
        {
            column.Children.Add(Ui.Text(Texts.Get("albums"), "Subtitle"));
            var grid = Repeated.Grid<Item>(172, 216, (album, _) => new ItemTile(album, 160, Open));
            grid.ItemsSource = Repeated.Places(children);
            column.Children.Add(grid);
            return;
        }
        column.Children.Add(Ui.Text(Texts.Get(
            item.Id.StartsWith("book-") ? "chapters"
            : item.Id.StartsWith("podcast-") ? "podcast_episodes"
            : "tracks"), "Subtitle"));
        var playlist = item.Kind == Kind.Playlist ? item : null;
        var lines = Repeated.List<Item>((track, _) => new ItemLine(model, track, numbered: item.Kind == Kind.Album && !item.IsBook(), () =>
        {
            if (playlist != null) model.PlayFromPlaylist(playlist, track);
            else if (track.Playable) model.Play(track);
            else Open(track);
        }, playlist));
        lines.ItemsSource = Repeated.Places(children);
        column.Children.Add(lines);
    }
}

/// <summary>Someone of a cast: who they are, and what they are in.</summary>
internal sealed class PersonView : Grid
{
    public PersonView(AppModel model, CastMember member)
    {
        var column = new StackPanel { Padding = new Thickness(36, 24, 36, 36), Spacing = 16 };
        var picture = new Cover { Width = 140, Height = 140, CornerRadius = new CornerRadius(70) };
        picture.Show(member.Id, member.Thumb);
        var about = Ui.Column(8, Ui.Text(member.Name, "Title"));
        column.Children.Add(Ui.Across(1, 24, picture, about));
        Children.Add(new ScrollViewer { Content = column });
        Loaded += async (_, _) =>
        {
            if (column.Children.Count > 1) return;
            var known = await AppModel.Or<Item?>(async () => await Hub.Bridge.Item(member.Id), null);
            if (!string.IsNullOrWhiteSpace(known?.Summary))
            {
                var summary = Ui.Text(known!.Summary!);
                summary.MaxLines = 8;
                summary.TextTrimming = TextTrimming.CharacterEllipsis;
                about.Children.Add(summary);
            }
            var credits = await AppModel.Or(() => Hub.Bridge.PersonCredits(member.Id), []);
            if (credits.Length == 0) return;
            column.Children.Add(Ui.Text(Texts.Get("appears_in"), "Subtitle"));
            var grid = Repeated.Grid<Item>(172, 296, (item, _) => new ItemTile(item, 240, one => model.Open(new Page.Details(one))));
            grid.ItemsSource = Repeated.Places(credits);
            column.Children.Add(grid);
        };
    }
}
