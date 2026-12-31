using System.Globalization;
using Girens.Core;
using Microsoft.UI;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Controls;
using Microsoft.UI.Xaml.Controls.Primitives;
using Microsoft.UI.Xaml.Input;
using Microsoft.UI.Xaml.Media;
using Microsoft.UI.Xaml.Media.Imaging;
using Windows.Storage.Pickers;
using Windows.System;

namespace Girens.Views;

internal static class Photos
{
    public static PhotoFilter Filter(PhotoScope scope = PhotoScope.Mine, string? album = null, string? directory = null,
        string? folder = null, bool favorite = false, string? place = null) => new(scope, album, directory, folder, favorite, place);

    /// <summary><c>2024-05</c> as the month it is, in the language of the app.</summary>
    public static string MonthName(string month) =>
        DateTime.TryParseExact(month, "yyyy-MM", CultureInfo.InvariantCulture, DateTimeStyles.None, out var date)
            ? date.ToString("MMMM yyyy", CultureInfo.GetCultureInfo(Texts.Language))
            : month;

    /// <summary>A photo as a picture so many pixels wide, in <paramref name="image"/> once it is there.</summary>
    public static async void Show(Image image, Photo photo, uint width)
    {
        image.Tag = photo.Id;
        var path = await AppModel.Or(() => Hub.Bridge.PhotoPicture(photo.Id, photo.NodeUrl, width), null);
        if (path != null && Equals(image.Tag, photo.Id)) image.Source = new BitmapImage(new Uri(path));
    }

    /// <summary>The dialog to choose one of the albums that can be added to; its id, or null.</summary>
    public static async Task<string?> PickAlbum(FrameworkElement on)
    {
        var albums = (await AppModel.Or(() => Hub.Bridge.PhotoAlbums(), [])).Where(album => album.IsOwner || album.CanContribute).ToList();
        var list = new ListView { SelectionMode = ListViewSelectionMode.Single, MaxHeight = 360 };
        foreach (var album in albums) list.Items.Add(new ListViewItem { Content = album.Name, Tag = album.Id });
        var name = new TextBox { PlaceholderText = Texts.Get("new_album") };
        var dialog = new ContentDialog
        {
            RequestedTheme = Ui.Theme,
            XamlRoot = on.XamlRoot,
            Title = Texts.Get("add_to_album"),
            Content = Ui.Column(12, list, name),
            PrimaryButtonText = Texts.Get("add_to_album"),
            CloseButtonText = Texts.Get("cancel"),
            DefaultButton = ContentDialogButton.Primary,
        };
        if (await dialog.ShowAsync() != ContentDialogResult.Primary) return null;
        if (name.Text.Trim() is { Length: > 0 } fresh)
        {
            return (await AppModel.Or<PhotoAlbum?>(async () => await Hub.Bridge.CreatePhotoAlbum(fresh), null))?.Id;
        }
        return (list.SelectedItem as ListViewItem)?.Tag as string;
    }

    /// <summary>Lets the user choose pictures and films of this computer and sends them to the server, into an album when one is given.</summary>
    public static async void Add(AppModel model, string? album)
    {
        var picker = new FileOpenPicker { SuggestedStartLocation = PickerLocationId.PicturesLibrary, ViewMode = PickerViewMode.Thumbnail };
        foreach (var kind in new[] { ".jpg", ".jpeg", ".png", ".heic", ".heif", ".webp", ".gif", ".tif", ".tiff", ".dng", ".mp4", ".mov", ".m4v", ".mkv", ".avi" })
        {
            picker.FileTypeFilter.Add(kind);
        }
        WinRT.Interop.InitializeWithWindow.Initialize(picker, WinRT.Interop.WindowNative.GetWindowHandle(App.Window));
        var files = await picker.PickMultipleFilesAsync();
        if (files.Count == 0) return;
        int added = 0, known = 0, failed = 0;
        model.Uploading = (0, files.Count);
        foreach (var file in files)
        {
            try
            {
                var taken = new DateTimeOffset(File.GetLastWriteTimeUtc(file.Path)).ToUnixTimeMilliseconds();
                var answer = await Hub.Bridge.UploadPhoto(file.Path, file.Name, taken, album);
                if (answer == PhotoUploaded.Added) added++; else known++;
            }
            catch (Exception failure)
            {
                failed++;
                Log.Write($"A photo did not arrive: {failure.Message}");
            }
            model.Uploading = (added + known + failed, files.Count);
        }
        model.Uploading = null;
        var told = new List<string>();
        if (added > 0) told.Add(Texts.Plural("photos_added", added));
        if (known > 0) told.Add(Texts.Plural("photos_known", known));
        if (failed > 0) told.Add(Texts.Plural("photos_failed", failed));
        model.Say(string.Join(", ", told));
        model.ChangePhotos(() => Task.CompletedTask);
    }
}

/// <summary>
/// The photos of the server: all of them by month with the albums,
/// folders and places next to them, or some of them on a page of their own.
/// </summary>
internal sealed class PhotosView : Grid
{
    private readonly AppModel model;
    private readonly Page.Photos? page;
    private readonly ContentPresenter body = new()
    {
        HorizontalContentAlignment = HorizontalAlignment.Stretch,
        VerticalContentAlignment = VerticalAlignment.Stretch,
    };

    public PhotosView(AppModel model, Page.Photos? page = null)
    {
        this.model = model;
        this.page = page;
        RowDefinitions.Add(new RowDefinition { Height = GridLength.Auto });
        RowDefinitions.Add(new RowDefinition());
        SetRow(body, 1);
        Children.Add(body);
        var head = new StackPanel { Spacing = 8, Margin = new Thickness(36, 8, 24, 8) };
        Children.Add(head);
        // How far sending photos is, while that goes on.
        var sending = new ProgressBar { VerticalAlignment = VerticalAlignment.Top, Visibility = Visibility.Collapsed };
        Children.Add(sending);
        IDisposable? watching = null;
        Loaded += (_, _) => watching ??= model.Watch(() =>
        {
            sending.Visibility = model.Uploading != null ? Visibility.Visible : Visibility.Collapsed;
            if (model.Uploading is { } far)
            {
                sending.Maximum = far.Of;
                sending.Value = far.Done;
            }
        }, nameof(AppModel.Uploading));
        Unloaded += (_, _) =>
        {
            watching?.Dispose();
            watching = null;
        };
        if (page != null)
        {
            head.Children.Add(Ui.Text(page.Title, "Title"));
            head.Children.Add(PageActions(page));
            body.Content = new PhotoGrid(model, page.Filter, page.Album);
            return;
        }
        var tabs = new SelectorBar();
        var names = new List<string> { "timeline", "albums", "folders" };
        if (model.PhotoConfig?.Places == true) names.Add("places");
        foreach (var name in names) tabs.Items.Add(new SelectorBarItem { Text = Texts.Get(name), Tag = name });
        var actions = Ui.Row(8);
        if (model.PhotoConfig?.CanUpload == true) actions.Children.Add(Ui.Button(Texts.Get("add_photos"), () => Photos.Add(model, null), accent: true));
        // What is not on a tab of its own.
        actions.Children.Add(Ui.Button(Texts.Get("favorites"), () => model.Open(new Page.Photos(Texts.Get("favorites"), Photos.Filter(favorite: true)))));
        actions.Children.Add(Ui.Button(Texts.Get("shared_photos"), () => model.Open(new Page.Photos(Texts.Get("shared_photos"), Photos.Filter(PhotoScope.Shared)))));
        actions.Children.Add(Ui.Button(Texts.Get("trash"), () => model.Open(new Page.Photos(Texts.Get("trash"), Photos.Filter(PhotoScope.Trash)))));
        head.Children.Add(Ui.Across(0, 16, tabs, actions));
        tabs.SelectionChanged += (_, _) => body.Content = (tabs.SelectedItem?.Tag as string) switch
        {
            "albums" => new PhotoHolders(model, PhotoHolders.Kind.Albums),
            "folders" => new PhotoHolders(model, PhotoHolders.Kind.Folders),
            "places" => new PhotoHolders(model, PhotoHolders.Kind.Places),
            _ => new PhotoGrid(model, Photos.Filter(), null),
        };
        tabs.SelectedItem = tabs.Items[0];
    }

    /// <summary>What can be done to all the photos of a page: of an album, or of the trash.</summary>
    private StackPanel PageActions(Page.Photos page)
    {
        var row = Ui.Row(8);
        var bridge = Hub.Bridge;
        if (page.Album is { } album)
        {
            var owner = Ui.Text(Texts.Get("by_owner", album.Owner), "Caption", dim: true);
            owner.VerticalAlignment = VerticalAlignment.Center;
            row.Children.Add(owner);
            if (model.PhotoConfig?.CanUpload == true && (album.IsOwner || album.CanContribute))
            {
                row.Children.Add(Ui.Button(Texts.Get("add_photos"), () => Photos.Add(model, album.Id)));
            }
            if (album.CanManage || album.IsOwner)
            {
                row.Children.Add(Ui.Button(Texts.Get("rename"), async () =>
                {
                    var name = await NameDialog.Ask(this, Texts.Get("rename"), Texts.Get("album_name"), Texts.Get("save"), album.Name);
                    if (name == null) return;
                    model.ChangePhotos(() => bridge.RenamePhotoAlbum(album.Id, name));
                    model.Back();
                }));
            }
            if (album.CanManage || album.IsOwner)
            {
                row.Children.Add(Ui.Button(Texts.Get("mng_members"), () => AlbumMembersDialog.Show(model, this, album)));
            }
            if (!album.IsOwner)
            {
                // Somebody else let the user into it.
                row.Children.Add(Ui.Button(Texts.Get("mng_leave_album"), async () =>
                {
                    if (!await NameDialog.Confirm(this, Texts.Get("mng_leave_album"), Texts.Get("mng_leave_album_about", album.Name), Texts.Get("mng_leave_album"))) return;
                    model.ChangePhotos(() => bridge.LeavePhotoAlbum(album.Id));
                    model.Back();
                }));
            }
            if (album.IsOwner)
            {
                row.Children.Add(Ui.Button(Texts.Get("delete_album"), async () =>
                {
                    if (!await NameDialog.Confirm(this, Texts.Get("delete_album"), Texts.Get("delete_album_confirm"), Texts.Get("delete"))) return;
                    model.ChangePhotos(() => bridge.DeletePhotoAlbum(album.Id));
                    model.Back();
                }));
            }
        }
        if (page.Filter.Scope == PhotoScope.Trash)
        {
            var note = Ui.Text(Texts.Get("trash_note", (int)(model.PhotoConfig?.TrashDays ?? 0)), "Caption", dim: true);
            note.VerticalAlignment = VerticalAlignment.Center;
            row.Children.Add(note);
            row.Children.Add(Ui.Button(Texts.Get("empty_trash"), async () =>
            {
                if (!await NameDialog.Confirm(this, Texts.Get("empty_trash"), Texts.Get("empty_trash_confirm"), Texts.Get("empty_trash"))) return;
                model.ChangePhotos(() => bridge.PurgePhotos(null));
            }));
        }
        return row;
    }
}

/// <summary>
/// Photos by the month they were taken in, newest first. The grid is as
/// long as there are photos from the start: the server tells how many each
/// month holds, and a month is asked for when it comes in view. Ctrl with a
/// click, or the right button, chooses photos, to do something to several
/// at once.
/// </summary>
internal sealed class PhotoGrid : Grid
{
    private const double Tile = 128;

    private sealed class Month(string name, int count)
    {
        public string Name => name;
        public int Count => count;
        public Photo[]? Photos;
        public bool Asked;
        public event Action? Arrived;
        public bool InView => Arrived != null;
        public void Tell() => Arrived?.Invoke();
    }

    private readonly AppModel model;
    private readonly PhotoFilter filter;
    private readonly PhotoAlbum? album;
    private readonly StackPanel column = new() { Padding = new Thickness(36, 0, 24, 24), Spacing = 4 };
    private readonly HashSet<string> chosen = [];
    private readonly Border bar = new()
    {
        HorizontalAlignment = HorizontalAlignment.Center,
        VerticalAlignment = VerticalAlignment.Bottom,
        Margin = new Thickness(0, 0, 0, 20),
        Padding = new Thickness(12, 4, 8, 4),
        CornerRadius = new CornerRadius(8),
        Background = Ui.Brush("AcrylicInAppFillColorDefaultBrush"),
        BorderBrush = Ui.Brush("CardStrokeColorDefaultBrush"),
        BorderThickness = new Thickness(1),
        Visibility = Visibility.Collapsed,
    };
    private List<Month> months = [];
    private event Action? ChosenChanged;
    private int asked;

    public PhotoGrid(AppModel model, PhotoFilter filter, PhotoAlbum? album)
    {
        this.model = model;
        this.filter = filter;
        this.album = album;
        Children.Add(new ScrollViewer { Content = column });
        Children.Add(bar);
        IDisposable? watching = null;
        Loaded += (_, _) => watching ??= model.Watch(Ask, nameof(AppModel.PhotosVersion));
        Unloaded += (_, _) =>
        {
            watching?.Dispose();
            watching = null;
        };
    }

    private bool Trash => filter.Scope == PhotoScope.Trash;

    private async void Ask()
    {
        var mine = ++asked;
        PhotoMonth[] found;
        try
        {
            found = await Hub.Bridge.PhotoMonths(filter);
        }
        catch (Exception failure)
        {
            model.Say(failure.Message);
            found = [];
        }
        if (mine != asked) return;
        chosen.Clear();
        ShowBar();
        months = found.Select(month => new Month(month.Month, (int)month.Count)).ToList();
        column.Children.Clear();
        if (months.Count == 0)
        {
            var nothing = Ui.Text(Texts.Get(Trash ? "trash_empty" : "no_photos"), dim: true);
            nothing.HorizontalAlignment = HorizontalAlignment.Center;
            nothing.Margin = new Thickness(0, 48, 0, 0);
            column.Children.Add(nothing);
            return;
        }
        foreach (var month in months)
        {
            var name = Ui.Text(Photos.MonthName(month.Name), "BodyStrong");
            name.Margin = new Thickness(0, 14, 0, 4);
            column.Children.Add(name);
            var tiles = new ItemsRepeater
            {
                Layout = new UniformGridLayout
                {
                    MinItemWidth = Tile,
                    MinItemHeight = Tile,
                    MinColumnSpacing = 3,
                    MinRowSpacing = 3,
                    ItemsStretch = UniformGridLayoutItemsStretch.Uniform,
                },
                ItemTemplate = new Made<int>((index, _) => MakeTile(month, index)),
                ItemsSource = Repeated.Places(Enumerable.Range(0, month.Count)),
            };
            column.Children.Add(tiles);
        }
    }

    private async void Want(Month month, int mine)
    {
        if (month.Asked) return;
        month.Asked = true;
        // Not for months that only fly by.
        await Task.Delay(120);
        if (mine != asked || !month.InView)
        {
            month.Asked = false;
            return;
        }
        try
        {
            month.Photos = await Hub.Bridge.PhotosOfMonth(filter, month.Name);
        }
        catch (Exception)
        {
            month.Asked = false;
            return;
        }
        if (mine == asked) month.Tell();
    }

    /// <summary>A photo in the grid: the middle of it, with what kind it is and whether it is a favourite.</summary>
    private UIElement MakeTile(Month month, int index)
    {
        var image = new Image { Stretch = Stretch.UniformToFill, HorizontalAlignment = HorizontalAlignment.Center, VerticalAlignment = VerticalAlignment.Center };
        var marks = new StackPanel { Orientation = Orientation.Horizontal, Spacing = 4, Margin = new Thickness(6), VerticalAlignment = VerticalAlignment.Bottom };
        var picked = new Border
        {
            BorderBrush = Ui.Brush("AccentFillColorDefaultBrush"),
            BorderThickness = new Thickness(3),
            Background = new SolidColorBrush(ColorHelper.FromArgb(70, 0, 0, 0)),
            Child = new FontIcon { Glyph = "\uE73E", FontSize = 22, Foreground = new SolidColorBrush(Colors.White) },
            Visibility = Visibility.Collapsed,
        };
        var waiting = Bones.Breathing(new Border { Background = Ui.Brush("ControlAltFillColorTertiaryBrush") });
        var tile = new Grid
        {
            Background = Ui.Brush("ControlAltFillColorSecondaryBrush"),
            Children = { waiting, image, marks, picked },
        };
        Photo? photo = null;
        void Fill()
        {
            photo = month.Photos is { } held && index < held.Length ? held[index] : null;
            if (photo == null) return;
            tile.Children.Remove(waiting);
            Photos.Show(image, photo, 240);
            marks.Children.Clear();
            var white = new SolidColorBrush(Colors.White);
            if (photo.Kind == PhotoKind.Video) marks.Children.Add(new FontIcon { Glyph = Glyph.Play, FontSize = 12, Foreground = white });
            if (photo.Favorite) marks.Children.Add(new FontIcon { Glyph = "\uEB52", FontSize = 12, Foreground = white });
            picked.Visibility = chosen.Contains(photo.Id) ? Visibility.Visible : Visibility.Collapsed;
        }
        void Mark() => picked.Visibility = photo != null && chosen.Contains(photo.Id) ? Visibility.Visible : Visibility.Collapsed;
        void Toggle()
        {
            if (photo == null) return;
            if (!chosen.Remove(photo.Id)) chosen.Add(photo.Id);
            ShowBar();
            ChosenChanged?.Invoke();
        }
        tile.Loaded += (_, _) =>
        {
            month.Arrived += Fill;
            ChosenChanged += Mark;
            if (month.Photos != null) Fill(); else Want(month, asked);
        };
        tile.Unloaded += (_, _) =>
        {
            month.Arrived -= Fill;
            ChosenChanged -= Mark;
        };
        tile.Tapped += (_, tapped) =>
        {
            if (photo == null) return;
            var ctrl = Microsoft.UI.Input.InputKeyboardSource.GetKeyStateForCurrentThread(VirtualKey.Control)
                .HasFlag(Windows.UI.Core.CoreVirtualKeyStates.Down);
            if (chosen.Count > 0 || ctrl)
            {
                Toggle();
                return;
            }
            var every = months.SelectMany(one => one.Photos ?? []).ToList();
            model.Viewer = new PhotoViewer(every, Math.Max(0, every.FindIndex(one => one.Id == photo.Id)), album);
        };
        tile.RightTapped += (_, tapped) =>
        {
            Toggle();
            tapped.Handled = true;
        };
        return tile;
    }

    /// <summary>What can be done to the photos that are chosen.</summary>
    private void ShowBar()
    {
        if (chosen.Count == 0)
        {
            bar.Visibility = Visibility.Collapsed;
            return;
        }
        var bridge = Hub.Bridge;
        var ids = chosen.ToArray();
        void Done(Func<Task> work)
        {
            chosen.Clear();
            ShowBar();
            ChosenChanged?.Invoke();
            model.ChangePhotos(work);
        }
        var count = Ui.Text(Texts.Get("selected_count", chosen.Count), wrap: false);
        count.VerticalAlignment = VerticalAlignment.Center;
        count.Margin = new Thickness(0, 0, 8, 0);
        var row = Ui.Row(2, PlayerParts.IconButton("\uE711", Texts.Get("close"), () =>
        {
            chosen.Clear();
            ShowBar();
            ChosenChanged?.Invoke();
        }), count);
        async void Delete()
        {
            var sure = await NameDialog.Confirm(this,
                Texts.Get(Trash ? "delete_forever" : "move_to_trash"),
                Trash ? Texts.Get("delete_forever_confirm") : Texts.Get("trash_note", (int)(model.PhotoConfig?.TrashDays ?? 0)),
                Texts.Get(Trash ? "delete_forever" : "move_to_trash"));
            if (sure) Done(() => Trash ? bridge.PurgePhotos(ids) : bridge.TrashPhotos(ids));
        }
        if (Trash)
        {
            row.Children.Add(PlayerParts.IconButton("\uE777", Texts.Get("restore"), () => Done(() => bridge.RestorePhotos(ids))));
            row.Children.Add(PlayerParts.IconButton(Glyph.Delete, Texts.Get("delete_forever"), Delete));
        }
        else
        {
            row.Children.Add(PlayerParts.IconButton("\uEB51", Texts.Get("favorite"), () => Done(() => bridge.SetPhotosFavorite(ids, true))));
            row.Children.Add(PlayerParts.IconButton("\uE8B9", Texts.Get("add_to_album"), async () =>
            {
                if (await Photos.PickAlbum(this) is { } to) Done(() => bridge.AddPhotosToAlbum(to, ids));
            }));
            if (album is { CanContribute: true })
            {
                row.Children.Add(PlayerParts.IconButton("\uE738", Texts.Get("remove_from_album"), () => Done(() => bridge.RemovePhotosFromAlbum(album.Id, ids))));
            }
            row.Children.Add(PlayerParts.IconButton(Glyph.Delete, Texts.Get("move_to_trash"), Delete));
        }
        bar.Child = row;
        bar.Visibility = Visibility.Visible;
    }
}

/// <summary>What holds photos, as cards: the albums, the folders, or the places they were taken at.</summary>
internal sealed class PhotoHolders : Grid
{
    public enum Kind { Albums, Folders, Places }

    private readonly AppModel model;
    private readonly Kind kind;
    private readonly StackPanel column = new() { Padding = new Thickness(36, 8, 24, 24), Spacing = 12 };
    private int asked;

    public PhotoHolders(AppModel model, Kind kind)
    {
        this.model = model;
        this.kind = kind;
        Children.Add(new ScrollViewer { Content = column });
        IDisposable? watching = null;
        Loaded += (_, _) => watching ??= model.Watch(Ask, nameof(AppModel.PhotosVersion));
        Unloaded += (_, _) =>
        {
            watching?.Dispose();
            watching = null;
        };
    }

    private static Button Card(Photo? cover, string name, int count, Action pressed)
    {
        var image = new Image { Stretch = Stretch.UniformToFill, HorizontalAlignment = HorizontalAlignment.Center, VerticalAlignment = VerticalAlignment.Center };
        if (cover != null) Photos.Show(image, cover, 480);
        var picture = new Grid
        {
            Width = 200,
            Height = 150,
            CornerRadius = new CornerRadius(6),
            Background = Ui.Brush("ControlAltFillColorSecondaryBrush"),
            Children = { image },
        };
        var button = new Button
        {
            Content = Ui.Column(6, picture, Ui.Text(name, wrap: false), Ui.Text(Texts.Get("photo_count", count), "Caption", dim: true)),
            Background = Ui.Brush("SubtleFillColorTransparentBrush"),
            BorderThickness = new Thickness(0),
            Padding = new Thickness(6),
            HorizontalContentAlignment = HorizontalAlignment.Left,
            Width = 212,
        };
        button.Click += (_, _) => pressed();
        return button;
    }

    private static VariableSizedWrapGrid Wrap() => new() { Orientation = Orientation.Horizontal, ItemWidth = 220 };

    private async void Ask()
    {
        var mine = ++asked;
        var bridge = Hub.Bridge;
        var parts = new List<UIElement>();
        switch (kind)
        {
            case Kind.Albums:
            {
                var albums = await AppModel.Or(() => bridge.PhotoAlbums(), []);
                parts.Add(Ui.Row(8, Ui.Button(Texts.Get("new_album"), async () =>
                {
                    var name = await NameDialog.Ask(this, Texts.Get("new_album"), Texts.Get("album_name"), Texts.Get("create"));
                    if (name != null) model.ChangePhotos(() => bridge.CreatePhotoAlbum(name));
                })));
                var wrap = Wrap();
                foreach (var album in albums)
                {
                    wrap.Children.Add(Card(album.Cover, album.Name, (int)album.Count,
                        () => model.Open(new Page.Photos(album.Name, Photos.Filter(PhotoScope.Album, album: album.Id), album))));
                }
                parts.Add(wrap);
                break;
            }
            case Kind.Folders:
                foreach (var shared in new[] { false, true })
                {
                    var folders = await AppModel.Or(() => bridge.PhotoFolders(shared), []);
                    if (folders.Length == 0) continue;
                    parts.Add(Ui.Text(Texts.Get(shared ? "shared_photos" : "my_photos"), "BodyStrong"));
                    var wrap = Wrap();
                    foreach (var folder in folders)
                    {
                        var name = folder.Path.Length > 0 ? folder.Path : Texts.Get("loose_files");
                        wrap.Children.Add(Card(folder.Cover, name, (int)folder.Count, () => model.Open(new Page.Photos(name,
                            Photos.Filter(shared ? PhotoScope.Shared : PhotoScope.Mine, directory: folder.DirectoryId, folder: folder.Path)))));
                    }
                    parts.Add(wrap);
                }
                break;
            case Kind.Places:
            {
                var wrap = Wrap();
                foreach (var place in await AppModel.Or(() => bridge.PhotoPlaces(), []))
                {
                    wrap.Children.Add(Card(place.Cover, place.Name, (int)place.Count,
                        () => model.Open(new Page.Photos(place.Name, Photos.Filter(place: place.Id)))));
                }
                parts.Add(wrap);
                break;
            }
        }
        if (mine != asked) return;
        column.Children.Clear();
        foreach (var part in parts) column.Children.Add(part);
        if (parts.OfType<VariableSizedWrapGrid>().All(wrap => wrap.Children.Count == 0) && kind != Kind.Albums)
        {
            column.Children.Add(Ui.Text(Texts.Get("no_photos"), dim: true));
        }
    }
}

/// <summary>
/// Photos one by one, as large as the window: to leaf through, zoom in on,
/// and do to one what the grid does to several. A film plays in place.
/// </summary>
internal sealed class PhotoViewerView : Grid
{
    private readonly AppModel model;
    private readonly PhotoViewer viewer;
    private readonly Image picture = new() { Stretch = Stretch.Uniform };
    private readonly Grid sheet = new();
    private readonly ScrollViewer zoom;
    private readonly MediaPlayerElement film = new() { AreTransportControlsEnabled = true, Visibility = Visibility.Collapsed };
    private readonly TextBlock name = Ui.Text("", "BodyStrong", wrap: false);
    private readonly TextBlock when = Ui.Text("", "Caption", dim: true, wrap: false);
    private readonly Button heart;
    private readonly Button slides;
    private readonly Dictionary<string, bool> hearts = [];
    private readonly DispatcherTimer turning = new() { Interval = TimeSpan.FromSeconds(5) };
    private int index = -1;

    public PhotoViewerView(AppModel model, PhotoViewer viewer)
    {
        this.model = model;
        this.viewer = viewer;
        RequestedTheme = ElementTheme.Dark;
        Background = new SolidColorBrush(Colors.Black);
        RowDefinitions.Add(new RowDefinition { Height = GridLength.Auto });
        RowDefinitions.Add(new RowDefinition());
        sheet.Children.Add(picture);
        zoom = new ScrollViewer
        {
            Content = sheet,
            ZoomMode = ZoomMode.Enabled,
            MinZoomFactor = 1,
            MaxZoomFactor = 6,
            HorizontalScrollMode = ScrollMode.Auto,
            HorizontalScrollBarVisibility = ScrollBarVisibility.Auto,
            VerticalScrollBarVisibility = ScrollBarVisibility.Auto,
        };
        zoom.SizeChanged += (_, _) =>
        {
            sheet.Width = zoom.ActualWidth;
            sheet.Height = zoom.ActualHeight;
        };
        zoom.DoubleTapped += (_, _) => zoom.ChangeView(null, null, zoom.ZoomFactor > 1.01f ? 1 : 2.5f);
        SetRow(zoom, 1);
        Children.Add(zoom);
        SetRow(film, 1);
        Children.Add(film);

        var before = PlayerParts.IconButton("\uE76B", Texts.Get("previous_photo"), () => Turn(-1), 20);
        before.HorizontalAlignment = HorizontalAlignment.Left;
        before.VerticalAlignment = VerticalAlignment.Center;
        before.Margin = new Thickness(8);
        var after = PlayerParts.IconButton("\uE76C", Texts.Get("next_photo"), () => Turn(1), 20);
        after.HorizontalAlignment = HorizontalAlignment.Right;
        after.VerticalAlignment = VerticalAlignment.Center;
        after.Margin = new Thickness(8);
        SetRow(before, 1);
        SetRow(after, 1);
        Children.Add(before);
        Children.Add(after);

        heart = PlayerParts.IconButton("\uEB51", Texts.Get("favorite"), ToggleHeart);
        slides = PlayerParts.IconButton("\uE786", Texts.Get("slideshow"), ToggleSlides);
        var info = PlayerParts.IconButton("\uE946", Texts.Get("info"), ShowInfo);
        var more = PlayerParts.IconButton(Glyph.More, Texts.Get("more"), () => { });
        var menu = new MenuFlyout();
        menu.Opening += (_, _) => FillMenu(menu);
        more.Flyout = menu;
        var white = new SolidColorBrush(Colors.White);
        name.Foreground = white;
        when.Foreground = new SolidColorBrush(Colors.White) { Opacity = 0.75 };
        var bar = Ui.Across(0, 4, Ui.Column(0, name, when), heart, slides, info, more);
        bar.Padding = new Thickness(20, 6, 12, 6);
        Children.Add(bar);

        turning.Tick += (_, _) =>
        {
            if (index + 1 < viewer.Photos.Count) Turn(1); else ToggleSlides();
        };
        IsTabStop = true;
        KeyDown += Keys;
        Loaded += (_, _) =>
        {
            Focus(FocusState.Programmatic);
            if (index < 0) Show(Math.Clamp(viewer.Index, 0, Math.Max(0, viewer.Photos.Count - 1)));
        };
        Unloaded += (_, _) =>
        {
            turning.Stop();
            StopFilm();
        };
    }

    private Photo? Photo => index >= 0 && index < viewer.Photos.Count ? viewer.Photos[index] : null;

    private bool Favorite(Photo photo) => hearts.TryGetValue(photo.Id, out var given) ? given : photo.Favorite;

    private void Turn(int by) => Show(index + by);

    private void StopFilm()
    {
        if (film.Source == null) return;
        film.MediaPlayer?.Pause();
        film.Source = null;
        film.Visibility = Visibility.Collapsed;
    }

    private async void Show(int to)
    {
        if (viewer.Photos.Count == 0)
        {
            model.Viewer = null;
            return;
        }
        if (to < 0 || to >= viewer.Photos.Count || to == index) return;
        index = to;
        var photo = viewer.Photos[to];
        StopFilm();
        zoom.ChangeView(0, 0, 1, true);
        name.Text = photo.FileName;
        when.Text = Moment(photo.TakenAt);
        ShowHeart();
        heart.Visibility = photo.Trashed ? Visibility.Collapsed : Visibility.Visible;
        // The small one that the grid had at once, the large one when it is there.
        Photos.Show(picture, photo, 240);
        var across = (uint)Math.Max(1080, zoom.ActualWidth * (XamlRoot?.RasterizationScale ?? 1));
        var path = await AppModel.Or(() => Hub.Bridge.PhotoPicture(photo.Id, photo.NodeUrl, across > 2160 ? 0u : 2160u), null);
        if (index != to) return;
        if (path != null)
        {
            picture.Tag = photo.Id + "|large";
            picture.Source = new BitmapImage(new Uri(path));
        }
        if (photo.Kind == PhotoKind.Video && photo.VideoFile is { } file)
        {
            var address = await AppModel.Or<string?>(async () => await Hub.Bridge.PhotoVideo(file, photo.NodeUrl), null);
            if (index != to || address == null) return;
            film.Source = Windows.Media.Core.MediaSource.CreateFromUri(new Uri(address));
            film.Visibility = Visibility.Visible;
            film.MediaPlayer.Play();
        }
    }

    private static string Moment(string takenAt) =>
        DateTimeOffset.TryParse(takenAt, CultureInfo.InvariantCulture, DateTimeStyles.AssumeLocal, out var taken)
            ? taken.ToString("f", CultureInfo.GetCultureInfo(Texts.Language))
            : takenAt;

    private void ShowHeart()
    {
        if (Photo is not { } photo) return;
        var given = Favorite(photo);
        PlayerParts.SetGlyph(heart, given ? "\uEB52" : "\uEB51", Texts.Get(given ? "unfavorite" : "favorite"));
    }

    private void ToggleHeart()
    {
        if (Photo is not { } photo) return;
        var to = !Favorite(photo);
        hearts[photo.Id] = to;
        ShowHeart();
        model.ChangePhotos(() => Hub.Bridge.SetPhotosFavorite([photo.Id], to));
    }

    /// <summary>A slideshow: every photo stays up for a while.</summary>
    private void ToggleSlides()
    {
        if (turning.IsEnabled) turning.Stop(); else turning.Start();
        PlayerParts.SetGlyph(slides, turning.IsEnabled ? Glyph.Pause : "\uE786", Texts.Get(turning.IsEnabled ? "stop_slideshow" : "slideshow"));
    }

    private void FillMenu(MenuFlyout menu)
    {
        menu.Items.Clear();
        if (Photo is not { } photo) return;
        var bridge = Hub.Bridge;
        void Add(string text, Action pressed)
        {
            var entry = new MenuFlyoutItem { Text = Texts.Get(text) };
            entry.Click += (_, _) => pressed();
            menu.Items.Add(entry);
        }
        void Gone(Func<Task> work)
        {
            model.ChangePhotos(work);
            model.Viewer = null;
        }
        if (photo.Trashed)
        {
            Add("restore", () => Gone(() => bridge.RestorePhotos([photo.Id])));
            Add("delete_forever", async () =>
            {
                if (await NameDialog.Confirm(this, Texts.Get("delete_forever"), Texts.Get("delete_forever_confirm"), Texts.Get("delete_forever")))
                {
                    Gone(() => bridge.PurgePhotos([photo.Id]));
                }
            });
            return;
        }
        Add("add_to_album", async () =>
        {
            if (await Photos.PickAlbum(this) is { } to) model.ChangePhotos(() => bridge.AddPhotosToAlbum(to, [photo.Id]));
        });
        if (viewer.Album is { } album)
        {
            if (album.CanManage || album.IsOwner) Add("set_as_cover", () => model.ChangePhotos(() => bridge.SetPhotoAlbumCover(album.Id, photo.Id)));
            if (album.CanContribute) Add("remove_from_album", () => Gone(() => bridge.RemovePhotosFromAlbum(album.Id, [photo.Id])));
        }
        Add("move_to_trash", async () =>
        {
            var note = Texts.Get("trash_note", (int)(model.PhotoConfig?.TrashDays ?? 0));
            if (await NameDialog.Confirm(this, Texts.Get("move_to_trash"), note, Texts.Get("move_to_trash"))) Gone(() => bridge.TrashPhotos([photo.Id]));
        });
    }

    /// <summary>What is known of a photo: when and where it was taken, with what, and where it is kept.</summary>
    private async void ShowInfo()
    {
        if (Photo is not { } photo) return;
        var known = await AppModel.Or<PhotoInfo?>(async () => await Hub.Bridge.PhotoInfo(photo.Id), null);
        var lines = new StackPanel { Spacing = 10, MinWidth = 320 };
        void Line(string title, string? value)
        {
            if (string.IsNullOrWhiteSpace(value)) return;
            lines.Children.Add(Ui.Column(0, Ui.Text(Texts.Get(title), "Caption", dim: true), Ui.Text(value)));
        }
        Line("info_taken", Moment(photo.TakenAt));
        var size = photo.Width != null && photo.Height != null ? $"{photo.Width} × {photo.Height}" : null;
        var megabytes = known != null ? $"{known.SizeBytes / 1_048_576.0:0.0} MB" : null;
        Line("info_size", string.Join(" · ", new[] { size, megabytes }.Where(part => part != null)));
        if (known != null)
        {
            Line("info_place", known.Place);
            Line("info_camera", known.Camera);
            Line("info_lens", known.Lens);
            var exposure = new List<string>();
            if (known.FNumber is { } f) exposure.Add($"f/{f:0.#}");
            if (known.ExposureTime is { } time) exposure.Add($"{time} s");
            if (known.Iso is { } iso) exposure.Add($"ISO {iso}");
            if (known.FocalLength is { } focal) exposure.Add($"{focal:0.#} mm");
            Line("info_exposure", string.Join(" · ", exposure));
            Line("folder", known.Folder);
            Line("info_uploaded_by", known.UploadedBy);
            Line("albums", string.Join(", ", known.Albums.Select(album => album.Name)));
        }
        await new ContentDialog
        {
            RequestedTheme = Ui.Theme,
            XamlRoot = XamlRoot,
            Title = photo.FileName,
            Content = lines,
            CloseButtonText = Texts.Get("close"),
        }.ShowAsync();
    }

    private void Keys(object sender, KeyRoutedEventArgs pressed)
    {
        switch (pressed.Key)
        {
            case VirtualKey.Left or VirtualKey.PageUp:
                Turn(-1);
                break;
            case VirtualKey.Right or VirtualKey.PageDown or VirtualKey.Space:
                Turn(1);
                break;
            case VirtualKey.Home:
                Show(0);
                break;
            case VirtualKey.End:
                Show(viewer.Photos.Count - 1);
                break;
            case VirtualKey.Escape:
                model.Viewer = null;
                break;
            default:
                return;
        }
        pressed.Handled = true;
    }
}
