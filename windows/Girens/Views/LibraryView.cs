using Girens.Core;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Controls;

namespace Girens.Views;

/// <summary>
/// A library: what there is to discover in it, or all it holds by one of
/// the kinds it can be browsed by, in an order to choose.
/// </summary>
internal sealed class LibraryView : Grid
{
    /// <summary>How many items a row of what there is to discover asks for.</summary>
    private const uint Row = 16;

    /// <summary>How many items of the library are asked for at a time.</summary>
    private const uint PageSize = 60;

    private readonly AppModel model;
    private readonly Section section;
    private readonly SelectorBar tabs = new();
    private readonly CommandBar commands = new() { DefaultLabelPosition = CommandBarDefaultLabelPosition.Right, Background = null };
    private readonly AppBarButton sortButton = new() { Label = Texts.Get("sort"), Icon = new SymbolIcon(Symbol.Sort) };
    private readonly ContentPresenter body = new()
    {
        HorizontalContentAlignment = HorizontalAlignment.Stretch,
        VerticalContentAlignment = VerticalAlignment.Stretch,
    };
    /// <summary>What the page shows or holds the places of: the discover page or the views, so that only another one starts with empty places.</summary>
    private string? holds;
    /// <summary>What shows: null for what there is to discover, else the kind browsed by.</summary>
    private Kind? browsing;
    /// <summary>Whether the views the user keeps show, rather than the library.</summary>
    private bool views;
    /// <summary>For trying without a hand on the mouse: the next library opens on its views.</summary>
    public static bool OpenOnViews;
    /// <summary>The same for one of its tabs, by its place.</summary>
    public static int? OpenOnTab;
    private bool recalled;
    private int shown;
    /// <summary>What was browsed last, and how it shows.</summary>
    private (Kind? Of, string? Sort, Pages<Item> Pages, ScrollViewer View)? browsed;

    public LibraryView(AppModel model, Section section)
    {
        this.model = model;
        this.section = section;
        RowDefinitions.Add(new RowDefinition { Height = GridLength.Auto });
        RowDefinitions.Add(new RowDefinition());

        var title = Ui.Text(section.Title, "Title", wrap: false);
        title.Margin = new Thickness(36, 8, 0, 0);
        tabs.Margin = new Thickness(28, 0, 0, 0);
        var head = Ui.Across(1, 8, tabs, new Border(), commands);
        var top = Ui.Column(4, title, head);
        Children.Add(top);
        SetRow(body, 1);
        Children.Add(body);

        // One row chooses what shows below it: what the library suggests,
        // or the library itself by one of the kinds it can be browsed by.
        tabs.Items.Add(new SelectorBarItem { Text = Texts.Get("discover"), Tag = null, IsSelected = true });
        var kinds = section.Kinds.Length > 0 ? section.Kinds : [section.Kind];
        foreach (var kind in kinds)
        {
            tabs.Items.Add(new SelectorBarItem
            {
                Text = section.Kinds.Length == 0 ? Texts.Get("all_of") : KindTitle(kind),
                Tag = kind,
            });
        }
        // A library of an Ister server that can have views has them here.
        if (model.Account?.Kind == AccountKind.Ister && Hub.Bridge.ViewKinds(section.Id).Length > 0)
        {
            tabs.Items.Add(new SelectorBarItem { Text = Texts.Get("mng_views"), Tag = "views" });
        }
        tabs.SelectionChanged += async (_, _) =>
        {
            views = tabs.SelectedItem?.Tag is "views";
            browsing = tabs.SelectedItem?.Tag as Kind?;
            if (browsing is { } kind)
            {
                if (model.BrowsedBy(section) != (kind == section.Kind ? null : kind)) model.BrowseBy(section, kind);
                await model.RecallView(section);
            }
            Show();
        };

        var shuffle = new AppBarButton { Label = Texts.Get("shuffle"), Icon = Ui.Icon(Glyph.Shuffle) };
        shuffle.Click += (_, _) => model.Shuffle(section);
        var refresh = new AppBarButton { Label = Texts.Get("refresh"), Icon = new SymbolIcon(Symbol.Refresh) };
        refresh.Click += (_, _) => model.RefreshLibrary();
        Ui.Name(shuffle, Texts.Get("shuffle_library"));
        if (section.Id.StartsWith("podcast-"))
        {
            // Who runs the server may have it follow another podcast.
            var add = new AppBarButton { Icon = new SymbolIcon(Symbol.Add), Label = Texts.Get("add_podcast"), Visibility = Visibility.Collapsed };
            add.Click += (_, _) => PodcastDialog.Show(model, this);
            commands.PrimaryCommands.Add(add);
            ShowWhenAdmin(add);
        }
        commands.PrimaryCommands.Add(shuffle);
        commands.PrimaryCommands.Add(sortButton);
        commands.PrimaryCommands.Add(refresh);

        IDisposable? watching = null;
        Loaded += async (_, _) =>
        {
            if (OpenOnViews && tabs.Items[^1].Tag is "views")
            {
                OpenOnViews = false;
                tabs.SelectedItem = tabs.Items[^1];
            }
            if (OpenOnTab is { } tab && tab < tabs.Items.Count)
            {
                OpenOnTab = null;
                tabs.SelectedItem = tabs.Items[tab];
            }
            if (!recalled)
            {
                recalled = true;
                await model.RecallView(section);
            }
            watching ??= model.Watch(Show, nameof(AppModel.LibraryVersion), nameof(AppModel.HomeVersion));
        };
        Unloaded += (_, _) =>
        {
            watching?.Dispose();
            watching = null;
        };
    }

    /// <summary>What the items of this kind are called together.</summary>
    private static string KindTitle(Kind kind) => Texts.Get(kind switch
    {
        Kind.Artist => "artists",
        Kind.Album => "albums",
        Kind.Track => "tracks",
        Kind.Episode => "episodes",
        Kind.Movie => "all_of",
        _ => "shows",
    });

    /// <summary>The name of an order to sort by: ours for the ones every server has.</summary>
    private static string SortTitle(Sort sort) => sort.Key switch
    {
        "titleSort" => Texts.Get("sort_title"),
        "originallyAvailableAt" or "year" => Texts.Get("sort_year"),
        "addedAt" => Texts.Get("sort_added"),
        _ => sort.Title,
    };

    private void Open(Item item) => model.Open(new Page.Details(item));

    private void Show()
    {
        var mine = ++shown;
        sortButton.Visibility = browsing == null ? Visibility.Collapsed : Visibility.Visible;
        if (views)
        {
            Views(mine);
        }
        else if (browsing is { } kind)
        {
            Kind? of = kind == section.Kind ? null : kind;
            FillSorts(of, mine);
            holds = null;
            Browse(of, model.SortOf(section));
        }
        else
        {
            Discover(mine);
        }
    }

    private async void Views(int mine)
    {
        if (holds != "views")
        {
            holds = "views";
            var places = Bones.Lines(4, 0);
            places.Margin = new Thickness(30, 8, 24, 24);
            body.Content = places;
        }
        var made = await ViewsPart.Make(model, section, this);
        if (mine != shown) return;
        body.Content = made;
    }

    private async void FillSorts(Kind? of, int mine)
    {
        var sorts = await AppModel.Or(() => Hub.Bridge.SectionSorts(section.Id, of), []);
        if (mine != shown) return;
        sortButton.IsEnabled = sorts.Length > 0;
        var menu = new MenuFlyout();
        var current = model.SortOf(section);
        foreach (var sort in sorts)
        {
            var chosen = current?.Split(':')[0] == sort.Key;
            var descending = chosen ? current!.EndsWith(":desc") : sort.DescendingByDefault;
            var entry = new MenuFlyoutItem { Text = SortTitle(sort) };
            if (chosen) entry.Icon = Ui.Icon(descending ? "\uE74B" : "\uE74A");
            // Choosing the order that is in use turns it around.
            entry.Click += (_, _) =>
            {
                var down = chosen ? !descending : sort.DescendingByDefault;
                model.Sort(section, $"{sort.Key}:{(down ? "desc" : "asc")}");
                Show();
            };
            menu.Items.Add(entry);
        }
        sortButton.Flyout = menu;
    }

    /// <summary>
    /// What a library suggests: where the user can go on, what was added last
    /// and what the user played last, played most and rated highest.
    /// </summary>
    private async void Discover(int mine)
    {
        if (holds != "discover")
        {
            holds = "discover";
            // Books come as albums, with a cover that stands upright.
            var ratio = section.Id.StartsWith("book-") ? 2.0 / 3.0 : section.Kind switch
            {
                Kind.Artist or Kind.Album or Kind.Track or Kind.Photo => 1,
                Kind.Clip => 16.0 / 9.0,
                _ => 2.0 / 3.0,
            };
            var places = Ui.Column(0, Bones.Row(170, ratio), Bones.Row(170, ratio), Bones.Row(170, ratio));
            places.Padding = new Thickness(30, 0, 24, 24);
            body.Content = new ScrollViewer { Content = places };
        }
        var bridge = Hub.Bridge;
        var deck = AppModel.Or(() => bridge.SectionOnDeck(section.Id), []);
        var newest = AppModel.Or(() => bridge.SectionNewest(section.Id, section.Kind, Row), []);
        var own = await AppModel.Or(() => bridge.SectionDiscover(section.Id, section.Kind, Row), new Discover([], [], []));
        var rows = new (string Title, Item[] Items)[]
        {
            (Texts.Get("continue_watching"), await deck),
            (Texts.Get("recently_added"), await newest),
            (Texts.Get("recently_played"), own.RecentlyPlayed),
            (Texts.Get("most_played"), own.MostPlayed),
            (Texts.Get("highest_rated"), own.HighestRated),
        };
        if (mine != shown) return;
        if (rows.All(row => row.Items.Length == 0))
        {
            body.Content = Empty(Texts.Get("nothing_to_discover"));
            return;
        }
        var column = new StackPanel { Padding = new Thickness(30, 0, 24, 24) };
        foreach (var (title, items) in rows)
        {
            var row = new ItemRow(title);
            row.Show(items, 170, Open);
            column.Children.Add(row);
        }
        body.Content = new ScrollViewer { Content = column };
    }

    private static TextBlock Empty(string text)
    {
        var said = Ui.Text(text, dim: true);
        said.HorizontalAlignment = HorizontalAlignment.Center;
        said.VerticalAlignment = VerticalAlignment.Center;
        return said;
    }

    /// <summary>
    /// The library as a grid of covers, or as lines when it is browsed by
    /// its tracks: as long as it is from the start, with what is in view
    /// asked for. The same list in a new state stays where it was.
    /// </summary>
    private async void Browse(Kind? of, string? sort)
    {
        var mine = shown;
        // Tracks are told apart by their names: a line each.
        var lines = of == Kind.Track;
        var wide = section.Kind == Kind.Clip || of == Kind.Episode;
        var square = !section.Id.StartsWith("book-") && (of ?? section.Kind) is Kind.Artist or Kind.Album or Kind.Track or Kind.Photo;
        var height = wide ? 124.0 : square ? 160.0 : 220.0;
        var width = Math.Round(height * (wide ? 16.0 / 9.0 : square ? 1.0 : 2.0 / 3.0));
        var pages = new Pages<Item>(PageSize, async (offset, size) =>
        {
            var answer = await Hub.Bridge.SectionItems(section.Id, of, offset, size, sort);
            return (answer.Items, (int)answer.Total);
        });
        var before = browsed is { } was && was.Of == of && was.Sort == sort && ReferenceEquals(body.Content, was.View) ? browsed : null;
        var repeater = lines
            ? LongList.Lines(pages, index => Bones.Line(index), (item, _) => new ItemLine(model, item, numbered: false, () => model.Play(item)))
            : LongList.Grid(pages, width + 12, height + 56, () => Bones.Tile(width, height), (item, _) => new ItemTile(item, height, Open, wide: wide));
        repeater.Margin = new Thickness(30, 8, 24, 24);
        var view = new ScrollViewer { Content = repeater };
        if (before == null) body.Content = view;
        try
        {
            await pages.Start(before?.Pages.Asked);
        }
        catch (Exception failure)
        {
            if (mine != shown) return;
            model.Say(failure.Message);
            // What was there is better than nothing.
            if (before == null) body.Content = Empty(Texts.Get("empty"));
            return;
        }
        if (mine != shown) return;
        browsed = (of, sort, pages, view);
        if (pages.Length == 0)
        {
            body.Content = Empty(Texts.Get("empty"));
        }
        else if (before != null)
        {
            var at = before.Value.View.VerticalOffset;
            body.Content = view;
            view.UpdateLayout();
            view.ChangeView(null, at, null, disableAnimation: true);
        }
    }

    private static async void ShowWhenAdmin(UIElement element)
    {
        if (await AppModel.Or(() => Hub.Bridge.IsAdmin(), false)) element.Visibility = Visibility.Visible;
    }
}
