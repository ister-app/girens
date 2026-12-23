using Girens.Core;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Controls;

namespace Girens.Views;

/// <summary>
/// A server: the side bar with its libraries, and next to it the page
/// that was asked for. The bar folds to icons in a narrow window, and
/// away in a very narrow one.
/// </summary>
internal sealed class Shell : Grid
{
    private readonly AppModel model;
    private readonly MainWindow window;
    private readonly NavigationView navigation = new()
    {
        IsBackButtonVisible = NavigationViewBackButtonVisible.Collapsed,
        IsSettingsVisible = true,
        PaneDisplayMode = NavigationViewPaneDisplayMode.Auto,
        OpenPaneLength = 260,
        IsTitleBarAutoPaddingEnabled = false,
    };
    /// <summary>Puts the keyboard in the search field.</summary>
    public void FocusSearch() => search.Focus(FocusState.Keyboard);

    private readonly AutoSuggestBox search = new()
    {
        PlaceholderText = Texts.Get("search_hint"),
        QueryIcon = new SymbolIcon(Symbol.Find),
        MinWidth = 280,
        MaxWidth = 480,
        VerticalAlignment = VerticalAlignment.Center,
    };
    /// <summary>The views that were made, by what they show: going back finds a page as it was left.</summary>
    private readonly Dictionary<object, FrameworkElement> views = new();
    private bool selecting;

    public ServerInfo Server { get; }

    public Shell(AppModel model, ServerInfo server, MainWindow window)
    {
        this.model = model;
        this.window = window;
        Server = server;
        RowDefinitions.Add(new RowDefinition());
        RowDefinitions.Add(new RowDefinition { Height = GridLength.Auto });
        navigation.DisplayModeChanged += (_, _) => Clear();
        Children.Add(navigation);
        var bar = new PlayerBar(model);
        SetRow(bar, 1);
        Children.Add(bar);
        var ended = new QueueEnded(model);
        SetRow(ended, 1);
        Children.Add(ended);

        navigation.SelectionChanged += (_, chosen) =>
        {
            if (selecting) return;
            if (chosen.IsSettingsSelected) model.Go(new Place.Settings());
            else if (chosen.SelectedItem is NavigationViewItem { Tag: Place place }) model.Go(place);
        };
        // The place that shows already, pressed again: back to its first page.
        navigation.ItemInvoked += (_, pressed) =>
        {
            if (model.Pages.Count == 0) return;
            if (pressed.IsSettingsInvoked)
            {
                if (model.Place is Place.Settings) model.Go(new Place.Settings());
            }
            else if (pressed.InvokedItemContainer is NavigationViewItem { Tag: Place place } && Equals(place, model.Place))
            {
                model.Go(place);
            }
        };
        search.TextChanged += (_, change) =>
        {
            if (change.Reason != AutoSuggestionBoxTextChangeReason.UserInput) return;
            model.Query = search.Text;
            // Nothing to look for any more: back to where every visit begins.
            if (search.Text.Length == 0)
            {
                if (model.Place is Place.Search) model.Go(new Place.Home());
            }
            else if (model.Place is not Place.Search || model.Pages.Count > 0) model.Go(new Place.Search());
        };
        // Escape empties the field and leaves the search.
        search.PreviewKeyDown += (_, pressed) =>
        {
            if (pressed.Key != Windows.System.VirtualKey.Escape || search.Text.Length == 0) return;
            search.Text = "";
            model.Query = "";
            if (model.Place is Place.Search) model.Go(new Place.Home());
            pressed.Handled = true;
        };
        search.QuerySubmitted += (_, _) =>
        {
            model.Query = search.Text;
            if (model.Place is not Place.Search || model.Pages.Count > 0) model.Go(new Place.Search());
        };

        var watching = new List<IDisposable>();
        Loaded += (_, _) =>
        {
            window.TitleContent = search;
            if (watching.Count > 0) return;
            watching.Add(model.Watch(FillPane,
                nameof(AppModel.Sections), nameof(AppModel.PhotoConfig), nameof(AppModel.ComicLibraries), nameof(AppModel.Accounts)));
            watching.Add(model.Watch(() =>
            {
                if (search.Text != model.Query) search.Text = model.Query;
            }, nameof(AppModel.Query)));
            model.Navigated += Show;
            Show();
        };
        Unloaded += (_, _) =>
        {
            foreach (var watch in watching) watch.Dispose();
            watching.Clear();
            model.Navigated -= Show;
        };
    }

    private static NavigationViewItem Entry(string title, string glyph, Place place) => new()
    {
        Content = title,
        Icon = Ui.Icon(glyph),
        Tag = place,
    };

    private static string GlyphOf(Section section) => section.Id.StartsWith("book-") ? Glyph.Book
        : section.Id.StartsWith("podcast-") ? Glyph.Podcast
        : section.Kind switch
    {
        Kind.Movie => Glyph.Movie,
        Kind.Show => Glyph.Tv,
        Kind.Artist or Kind.Album or Kind.Track => Glyph.Music,
        Kind.Photo => Glyph.Photo,
        _ => Glyph.Library,
    };

    /// <summary>The side bar: the start page, the libraries of the server, and what goes with them.</summary>
    private void FillPane()
    {
        selecting = true;
        var items = navigation.MenuItems;
        items.Clear();
        items.Add(Entry(Texts.Get("home"), Glyph.Home, new Place.Home()));
        if (model.Sections.Count > 0) items.Add(new NavigationViewItemHeader { Content = Texts.Get("libraries") });
        foreach (var section in model.Sections) items.Add(Entry(section.Title, GlyphOf(section), new Place.Library(section)));
        foreach (var comics in model.ComicLibraries) items.Add(Entry(comics.Title, Glyph.Book, new Place.Comics(comics)));
        if (model.PhotoConfig?.Available == true) items.Add(Entry(Texts.Get("photos"), Glyph.Photo, new Place.Photos()));
        items.Add(new NavigationViewItemSeparator());
        items.Add(Entry(Texts.Get("playlists"), Glyph.Playlist, new Place.Playlists()));
        if (model.CanDownload) items.Add(Entry(Texts.Get("downloads"), Glyph.Download, new Place.Downloads()));
        if (Server.CanRemote) items.Add(Entry(Texts.Get("now_playing"), "\uEC15", new Place.NowPlaying()));

        navigation.FooterMenuItems.Clear();
        var servers = new NavigationViewItem
        {
            Content = Server.Name ?? model.Account?.ShownName() ?? Texts.Get("servers"),
            Icon = Ui.Icon(Glyph.Server),
            SelectsOnInvoked = false,
        };
        servers.Tapped += (_, _) => model.ToOverview();
        navigation.FooterMenuItems.Add(servers);
        selecting = false;
        Select();
    }

    /// <summary>Marks the place that shows in the side bar.</summary>
    private void Select()
    {
        selecting = true;
        navigation.SelectedItem = model.Place switch
        {
            Place.Settings => navigation.SettingsItem,
            Place.Search => null,
            var place => navigation.MenuItems.OfType<NavigationViewItem>().FirstOrDefault(item => Equals(item.Tag, place)),
        };
        selecting = false;
    }

    /// <summary>Shows the page that is on top, or the first one of the place.</summary>
    private void Show()
    {
        // Elsewhere than in the search the field is empty again.
        if (model.Place is not Place.Search && model.Query.Length > 0) model.Query = "";
        Select();
        // What is no longer under the page on top is forgotten, so that
        // opening it again starts it anew.
        var kept = new HashSet<object>(model.Pages.Cast<object>()) { model.Place };
        foreach (var gone in views.Keys.Where(key => !kept.Contains(key)).ToList()) views.Remove(gone);
        object showing = model.Pages.Count > 0 ? model.Pages[^1] : model.Place;
        if (!views.TryGetValue(showing, out var view)) views[showing] = view = Make(showing);
        // A page comes in as pages do in Windows.
        if (!ReferenceEquals(navigation.Content, view)) view.Transitions = [Ui.Entrance()];
        // The arrow keys go from one thing on the page to the next, also
        // from one row of cards to the row under it.
        view.XYFocusKeyboardNavigation = Microsoft.UI.Xaml.Input.XYFocusKeyboardNavigationMode.Enabled;
        navigation.Content = view;
        Clear();
    }

    /// <summary>In a narrow window the button of the side bar lies over the page: the page begins under it.</summary>
    private void Clear()
    {
        if (navigation.Content is FrameworkElement view)
        {
            view.Margin = new Thickness(0, navigation.DisplayMode == NavigationViewDisplayMode.Minimal ? 40 : 0, 0, 0);
        }
    }

    private FrameworkElement Make(object showing) => showing switch
    {
        Place.Home => new HomeView(model),
        Place.Library library => new LibraryView(model, library.Section),
        Place.Search => new SearchView(model),
        Place.NowPlaying => new NowPlayingView(model),
        Place.Admin admin => new AdminView(model, admin.Part),
        Page.SavedView saved => new SavedViewPage(model, saved.Section, saved.View),
        Page.Diagnostics diagnostics => new DiagnosticsView(model, diagnostics.Item, diagnostics.Part),
        Page.Remote remote => new RemoteView(model, remote.Session),
        Place.Photos => new PhotosView(model),
        Page.Photos photos => new PhotosView(model, photos),
        Place.Comics comics => new ComicsView(model, comics.Shelf),
        Page.Series series => new SeriesView(model, series.Comic),
        Place.Playlists => new PlaylistsView(model),
        Place.Downloads => new DownloadsView(model),
        Place.Settings => new SettingsView(model, Server),
        Page.Settings settings => new SettingsView(model, Server, settings.Part),
        // A Plex server calls an album of photos a photo too.
        Page.Details { Item: { Kind: Kind.Photo, PhotoAlbum: true } album } => new PlexAlbumView(model, album),
        Page.Details { Item.Kind: Kind.Photo } photo => new PlexPhotoView(photo.Item),
        Page.Details details => new DetailsView(model, details.Item),
        Page.Person person => new PersonView(model, person.Member),
        _ => new Grid
        {
            Children =
            {
                new TextBlock
                {
                    Text = showing.GetType().Name,
                    HorizontalAlignment = HorizontalAlignment.Center,
                    VerticalAlignment = VerticalAlignment.Center,
                    Foreground = Ui.Brush("TextFillColorTertiaryBrush"),
                },
            },
        },
    };
}
