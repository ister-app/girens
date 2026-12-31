using Girens.Core;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Automation;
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
    /// <summary>What a video plays with: its file, its sound and its subtitles.</summary>
    private StackPanel? choices;
    /// <summary>What the player had chosen of this item when the choices were last asked.</summary>
    private string? playing;
    /// <summary>The season whose episodes show.</summary>
    private string? chosenSeason;
    private int shown;
    /// <summary>What a playlist or a podcast holds, which can be long.</summary>
    private Pages<Item>? pages;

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
        IDisposable? playerWatching = null;
        Loaded += (_, _) =>
        {
            watching ??= model.Watch(Fill, nameof(AppModel.HomeVersion));
            // What is chosen in the player while this item plays, shows here too.
            playerWatching ??= model.Watch(() =>
            {
                var now = Playing();
                if (now == playing) return;
                playing = now;
                FillChoices();
            }, nameof(AppModel.Player));
        };
        Unloaded += (_, _) =>
        {
            watching?.Dispose();
            watching = null;
            playerWatching?.Dispose();
            playerWatching = null;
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
        if (item.Kind == Kind.Playlist || item.Id.StartsWith("podcast-"))
        {
            await Long(mine);
            return;
        }
        Head();

        if (IsMusic(item))
        {
            // Of an artist also the tracks that were played, rated and
            // added, and the albums of others the artist is on. The page is
            // as good without those, so a failure of them is not told.
            var discover = item.Kind == Kind.Artist
                ? AppModel.Or<ArtistDiscover?>(async () => await bridge.ArtistDiscover(item.Id, 10), null)
                : Task.FromResult<ArtistDiscover?>(null);
            var children = await AppModel.Or(() => bridge.Children(item.Id), []);
            var found = await discover;
            if (mine != shown) return;
            if (found != null) ArtistTracks(found);
            Music(children);
            if (found is { AppearsOn.Length: > 0 })
            {
                // Each says whose it is.
                column.Children.Add(Ui.Text(Texts.Get("appears_on"), "Subtitle"));
                var others = Repeated.Grid<Item>(172, 216, (album, _) => new ItemTile(album, 160, Open));
                others.ItemsSource = Repeated.Places(found.AppearsOn);
                column.Children.Add(others);
            }
if (found is { Books.Length: > 0 })
            {
                // What the artist wrote.
                column.Children.Add(Ui.Text(Texts.Get("books"), "Subtitle"));
                var books = Repeated.Grid<Item>(172, 296, (book, _) => new ItemTile(book, 240, Open));
                books.ItemsSource = Repeated.Places(found.Books);
                column.Children.Add(books);
            }
            if (found is { Credits.Length: > 0 })
            {
                // The films and series the artist is in, each once: an
                // artist is a person, as someone of a cast is.
                column.Children.Add(Ui.Text(Texts.Get("appears_in"), "Subtitle"));
                var lines = new StackPanel { Spacing = 2 };
                foreach (var credit in found.Credits) lines.Children.Add(new CreditLine(credit, () => Open(credit.Item)));
                column.Children.Add(lines);
            }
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
        // A book without chapters has nothing to play: it is read. Someone
        // of a cast has the page of an artist, and without albums there is
        // nothing of them to play either.
        var nothing = item.Kind == Kind.Artist && item.ChildCount == 0;
        if ((!item.Id.StartsWith("book-") || (item.LeafCount ?? 1) > 0) && !nothing) about.Children.Add(Actions());
        if (item.Kind is Kind.Movie or Kind.Episode or Kind.Clip)
        {
            choices = Ui.Row(20);
            choices.Visibility = Visibility.Collapsed;
            about.Children.Add(choices);
            FillChoices();
        }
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

    /// <summary>What the player has chosen of this item, when it is what plays.</summary>
    private string? Playing() => model.Player is { } player && player.Current?.Id == item.Id
        ? string.Join(",", player.Versions.Take(1).Select(version => version.Id)
            .Concat(player.AudioStreams.Concat(player.SubtitleStreams).Where(stream => stream.Selected).Select(stream => stream.Id)))
        : null;

    /// <summary>
    /// Fills what a film or an episode plays with, to choose before it
    /// starts: a box to choose from for the file, the sound and the
    /// subtitles. One file or one sound is told too, so that the quality
    /// shows, as plain text under the same heading: nothing to press.
    /// </summary>
    private async void FillChoices()
    {
        if (choices is not { } panel) return;
        var bridge = Hub.Bridge;
        var id = item.Id;
        var versions = await AppModel.Or(async () => await bridge.PlayChoices(id), Array.Empty<PlayChoice>());
        if (panel != choices) return;
        var version = versions.FirstOrDefault(one => one.Selected) ?? versions.FirstOrDefault();
        panel.Children.Clear();
        panel.Visibility = version == null ? Visibility.Collapsed : Visibility.Visible;
        if (version == null) return;

        void Choose(Func<Task> change) => model.Act(async () =>
        {
            await change();
            FillChoices();
        });
        // `chosen` is the place in `titles` of what is in use; `choose` is told the place chosen.
        FrameworkElement One(string name, string[] titles, int chosen, Action<int>? choose)
        {
            var heading = Ui.Text(name, "Caption", dim: true, wrap: false);
            if (choose == null)
            {
                var told = Ui.Text(titles[chosen], dim: true, wrap: false);
                told.IsTextSelectionEnabled = true;
                // Where the words in a box stand, so that both read as one row.
                told.Margin = new Thickness(0, 6, 0, 0);
                var bare = Ui.Column(4, heading, told);
                bare.MaxWidth = 320;
                AutomationProperties.SetName(bare, $"{name}: {titles[chosen]}");
                return bare;
            }
            var box = new ComboBox { ItemsSource = titles, SelectedIndex = chosen, MinWidth = 180, MaxWidth = 320 };
            AutomationProperties.SetName(box, name);
            // As wide as what is chosen needs, also while its list is open:
            // it would narrow then, and move what stands beside it.
            box.Loaded += (_, _) => box.Width = box.ActualWidth;
            box.SelectionChanged += (_, _) =>
            {
                if (box.SelectedIndex >= 0 && box.SelectedIndex != chosen) choose(box.SelectedIndex);
            };
            return Ui.Column(4, heading, box);
        }

        panel.Children.Add(One(
            Texts.Get("video_version"),
            versions.Select(one => one.Title).ToArray(),
            Array.IndexOf(versions, version),
            versions.Length > 1 ? at => Choose(() => bridge.ChooseVersion(id, versions[at].Id)) : null));
        var audio = version.AudioStreams;
        if (audio.Length > 0)
        {
            panel.Children.Add(One(
                Texts.Get("audio"),
                audio.Select(stream => stream.Title).ToArray(),
                Math.Max(0, Array.FindIndex(audio, stream => stream.Selected)),
                audio.Length > 1 ? at => Choose(() => bridge.ChooseAudioStream(id, version.Id, audio[at].Id)) : null));
        }
        var subtitles = version.SubtitleStreams;
        if (subtitles.Length > 0)
        {
            // The first line is for none.
            panel.Children.Add(One(
                Texts.Get("subtitles"),
                subtitles.Select(stream => stream.Title).Prepend(Texts.Get("none")).ToArray(),
                Array.FindIndex(subtitles, stream => stream.Selected) + 1,
                at => Choose(() => bridge.ChooseSubtitleStream(id, version.Id, at == 0 ? null : subtitles[at - 1].Id))));
        }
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
            episodes.Children.Add(Bones.Lines((int)Math.Clamp(of.LeafCount ?? 6, 1, 12), 85));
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
        card.Click += (_, _) => model.Open(new Page.Details(member.Page));
        return card;
    }

    /// <summary>How many tracks of an artist show before more are asked for.</summary>
    private const int FewTracks = 5;

    /// <summary>
    /// The tracks of an artist the user played and rated and the newest
    /// ones: a tab for each list that has any, the first lines of the
    /// chosen one, and the rest when asked.
    /// </summary>
    private void ArtistTracks(ArtistDiscover found)
    {
        var lists = new (ArtistList Name, string Title, Item[] Tracks)[]
        {
            (ArtistList.MostPlayed, Texts.Get("most_played"), found.MostPlayed),
            (ArtistList.RecentlyPlayed, Texts.Get("recently_played"), found.RecentlyPlayed),
            (ArtistList.HighestRated, Texts.Get("highest_rated"), found.HighestRated),
            (ArtistList.RecentlyAdded, Texts.Get("recently_added"), found.RecentlyAdded),
        }.Where(list => list.Tracks.Length > 0).ToArray();
        if (lists.Length == 0) return;

        var artist = item.Id;
        // The bar has room of its own before its first tab.
        var tabs = new SelectorBar { Margin = new Thickness(-12, 0, 0, 0) };
        var lines = new StackPanel { Spacing = 2 };
        var whole = false;
        void Fill()
        {
            var list = lists[Math.Max(0, tabs.Items.IndexOf(tabs.SelectedItem))];
            lines.Children.Clear();
            var some = whole ? list.Tracks : list.Tracks.Take(FewTracks).ToArray();
            for (var at = 0; at < some.Length; at++)
            {
                var track = some[at];
                // A track plays its list: the rest of it follows.
                lines.Children.Add(new RankedLine(model, track, at + 1,
                    plays: list.Name == ArtistList.MostPlayed,
                    stars: list.Name == ArtistList.HighestRated,
                    () => model.PlayArtistList(artist, list.Name, track)));
            }
            if (list.Tracks.Length > FewTracks)
            {
                lines.Children.Add(Ui.Link(Texts.Get(whole ? "less" : "more"), () =>
                {
                    whole = !whole;
                    Fill();
                }));
            }
        }
        foreach (var list in lists) tabs.Items.Add(new SelectorBarItem { Text = list.Title });
        tabs.SelectedItem = tabs.Items[0];
        tabs.SelectionChanged += (_, _) =>
        {
            whole = false;
            Fill();
        };
        Fill();
        column.Children.Add(Ui.Column(4, tabs, lines));
    }

    /// <summary>What an artist, an album or a playlist holds.</summary>
    private void Music(Item[] children)
    {
        if (children.Length == 0) return;
        if (item.Kind == Kind.Artist)
        {
            column.Children.Add(Ui.Text(Texts.Get("albums"), "Subtitle"));
            // On the page of the artist an album says when it came out, not once more whose it is.
            var grid = Repeated.Grid<Item>(172, 216, (album, _) => new ItemTile(album with { ParentTitle = null }, 160, _ => Open(album)));
            grid.ItemsSource = Repeated.Places(children);
            column.Children.Add(grid);
            return;
        }
        ListHeading();
        var lines = Repeated.List<Item>((track, _) => Line(track));
        lines.ItemsSource = Repeated.Places(children);
        column.Children.Add(lines);
    }

    private bool Numbered => item.Kind == Kind.Album && !item.IsBook();

    private void ListHeading() => column.Children.Add(Ui.Text(Texts.Get(
        item.Id.StartsWith("book-") ? "chapters"
        : item.Id.StartsWith("podcast-") ? "podcast_episodes"
        : "tracks"), "Subtitle"));

    /// <summary>A track, a chapter or an episode of what the page is of.</summary>
    private ItemLine Line(Item track)
    {
        var playlist = item.Kind == Kind.Playlist ? item : null;
        return new ItemLine(model, track, Numbered, () =>
        {
            if (playlist != null) model.PlayFromPlaylist(playlist, track);
            else if (track.Playable) model.Play(track);
            else Open(track);
        }, playlist, albumArtist: item.ParentTitle);
    }

    /// <summary>
    /// What a playlist or a podcast holds: as long as it is from the start,
    /// with what is in view asked for. A new state of it takes the place of
    /// the one that shows at once, so that the page stays where it is.
    /// </summary>
    private async Task Long(int mine)
    {
        var id = item.Id;
        var of = item.Kind;
        var before = pages;
        var fresh = new Pages<Item>(100, async (offset, size) =>
        {
            var page = of == Kind.Playlist
                ? await Hub.Bridge.PlaylistItems(id, offset, size)
                : await Hub.Bridge.ChildrenPage(id, offset, size);
            return (page.Items, (int)page.Total);
        });
        void Put()
        {
            Head();
            ListHeading();
            column.Children.Add(LongList.Lines(fresh, index => Bones.Line(index, Numbered ? 0 : 48), (track, _) => Line(track)));
        }
        if (before == null) Put();
        try
        {
            await fresh.Start(before?.Asked);
        }
        catch (Exception failure)
        {
            if (mine != shown) return;
            Log.Write($"What {id} holds did not come: {failure.Message}");
            if (before == null) Head();
            return;
        }
        if (mine != shown) return;
        pages = fresh;
        if (fresh.Length == 0) Head();
        else if (before != null) Put();
    }
}

/// <summary>
/// A film or a series someone is in: its poster, its name, and under it
/// the year, in how many episodes they are and who they play.
/// </summary>
internal sealed class CreditLine : Button
{
    public CreditLine(Credit credit, Action pressed)
    {
        var poster = new Cover { Height = 66, Width = 44, CornerRadius = new CornerRadius(4) };
        poster.Show(credit.Item);
        var about = string.Join(" · ", new[]
        {
            credit.Item.Year?.ToString(),
            credit.Episodes > 0 ? Texts.Plural("episode_count", (int)credit.Episodes) : null,
            credit.Role,
        }.Where(part => !string.IsNullOrEmpty(part)));
        var texts = Ui.Column(2, Ui.Text(credit.Item.Title, wrap: false));
        if (about.Length > 0) texts.Children.Add(Ui.Text(about, "Caption", dim: true, wrap: false));

        Content = Ui.Across(1, 12, poster, texts);
        HorizontalAlignment = HorizontalAlignment.Stretch;
        HorizontalContentAlignment = HorizontalAlignment.Stretch;
        Padding = new Thickness(6, 5, 4, 5);
        Background = Ui.Brush("SubtleFillColorTransparentBrush");
        BorderThickness = new Thickness(0);
        Microsoft.UI.Xaml.Automation.AutomationProperties.SetName(this, about.Length > 0 ? $"{credit.Item.Title}, {about}" : credit.Item.Title);
        Click += (_, _) => pressed();
    }
}

/// <summary>
/// A track as one of a list of its artist: where it stands in the list,
/// its cover, its name over the album it is on, and how often it was
/// played or how long it is. With stars its rating stands before the album.
/// </summary>
internal sealed class RankedLine : Button
{
    public RankedLine(AppModel model, Item track, int rank, bool plays, bool stars, Action pressed)
    {
        var number = Ui.Text(rank.ToString(), dim: true, wrap: false);
        number.Width = 24;
        number.TextAlignment = TextAlignment.Right;
        var cover = new Cover { Height = 44, Width = 44, CornerRadius = new CornerRadius(4) };
        cover.Show(track, still: true);

        var under = Ui.Row(8);
        var full = Math.Clamp((int)Math.Round((track.UserRating ?? 0) / 2.0), 0, 5);
        if (stars && full > 0)
        {
            var rated = Ui.Text(new string('\u2605', full), "Caption", wrap: false);
            rated.Foreground = Ui.Brush("AccentTextFillColorPrimaryBrush");
            under.Children.Add(rated);
        }
        if (!string.IsNullOrEmpty(track.ParentTitle))
        {
            under.Children.Add(Ui.Links([(track.ParentTitle!, track.ParentId)], model.OpenItem, "Caption", dim: true));
        }
        var lines = Ui.Column(0, Ui.Text(track.Title, wrap: false), under);

        FrameworkElement trail = new Border();
        if (plays && track.ViewCount > 0)
        {
            var count = Ui.Text(track.ViewCount.ToString(), "Caption", dim: true, wrap: false);
            var mark = Ui.Icon(Glyph.Play, 10);
            mark.Foreground = Ui.Brush("TextFillColorSecondaryBrush");
            trail = Ui.Row(4, mark, count);
            ToolTipService.SetToolTip(trail, Texts.Get("most_played"));
        }
        else if (track.DurationMs is { } length)
        {
            trail = Ui.Text(Format.Clock((long)length), "Caption", dim: true, wrap: false);
        }

        var more = new Button
        {
            Content = Ui.Icon(Glyph.More, 14),
            Background = Ui.Brush("SubtleFillColorTransparentBrush"),
            BorderThickness = new Thickness(0),
            Padding = new Thickness(8),
        };
        Ui.Name(more, Texts.Get("more"));
        more.Flyout = ItemMenu.For(model, track, this);

        Content = Ui.Across(2, 12, number, cover, lines, trail, more);
        HorizontalAlignment = HorizontalAlignment.Stretch;
        HorizontalContentAlignment = HorizontalAlignment.Stretch;
        Padding = new Thickness(6, 5, 4, 5);
        Background = Ui.Brush("SubtleFillColorTransparentBrush");
        BorderThickness = new Thickness(0);
        ContextFlyout = ItemMenu.For(model, track, this);
        Microsoft.UI.Xaml.Automation.AutomationProperties.SetName(this, $"{rank}. {track.Title}, {track.ParentTitle}");
        Click += (_, _) => pressed();
    }
}
