#if DEBUG
using Girens.Core;
using Microsoft.UI.Xaml;

namespace Girens;

/// <summary>
/// For trying the app without a hand on the mouse, in debug builds only.
/// <c>GIRENS_DEBUG_DO</c> holds steps apart by <c>;</c>, each with
/// <c>@seconds</c> after the start behind it:
/// <c>add-ister localhost:8080@3;go library 1@12;open-first@15</c>.
/// </summary>
internal static class Debugging
{
    public static void Start(AppModel model)
    {
        if (Environment.GetEnvironmentVariable("GIRENS_DEBUG_DO") is not { } steps) return;
        foreach (var step in steps.Split(';', StringSplitOptions.RemoveEmptyEntries | StringSplitOptions.TrimEntries))
        {
            var at = step.LastIndexOf('@');
            var seconds = at >= 0 && double.TryParse(step[(at + 1)..], out var given) ? given : 5;
            var what = (at >= 0 ? step[..at] : step).Split(' ', 2, StringSplitOptions.TrimEntries);
            var timer = new DispatcherTimer { Interval = TimeSpan.FromSeconds(seconds) };
            timer.Tick += (_, _) =>
            {
                timer.Stop();
                Log.Write($"debug: {string.Join(' ', what)}");
                try
                {
                    Do(model, what[0], what.Length > 1 ? what[1] : "");
                }
                catch (Exception err)
                {
                    Log.Write($"debug: {what[0]} failed: {err}");
                }
            };
            timer.Start();
        }
    }

    private static async void Do(AppModel model, string step, string with)
    {
        switch (step)
        {
            case "add-ister":
                model.SignInIster(with);
                break;
            case "add-jellyfin":
            {
                // `add-jellyfin <address> <name>:<password>`; without the pair, with a code.
                var asked = with.Split(' ', 2);
                var pair = asked.Length > 1 ? asked[1].Split(':', 2) : [];
                if (pair.Length == 2) model.SignInJellyfin(asked[0], pair[0], pair[1]);
                else
                {
                    model.AddServer();
                    model.SignInStep = SignInStep.Jellyfin;
                    model.SignInJellyfinCode(asked[0]);
                }
                break;
            }
            case "add-plex":
                model.SignInPlex();
                break;
            case "sign-in":
                model.AddServer();
                if (with.Length > 0) model.SignInStep = Enum.Parse<SignInStep>(with, ignoreCase: true);
                break;
            case "overview":
                model.ToOverview();
                break;
            case "back":
                model.Back();
                break;
            // `go home|search|playlists|downloads|settings|photos`, `go library <n>` (from 1).
            case "go":
                var parts = with.Split(' ');
                model.Go(parts[0] switch
                {
                    "search" => new Place.Search(),
                    "playlists" => new Place.Playlists(),
                    "downloads" => new Place.Downloads(),
                    "settings" => new Place.Settings(),
                    "nowplaying" => new Place.NowPlaying(),
                    // `go admin users|activity|photos|upload`.
                    "admin" => new Place.Admin(parts.Length > 1 ? parts[1] : null),
                    "photos" => new Place.Photos(),
                    "library" => new Place.Library(model.Sections[int.Parse(parts[1]) - 1]),
                    "comics" => new Place.Comics(model.ComicLibraries[int.Parse(parts[1]) - 1]),
                    _ => new Place.Home(),
                });
                break;
            // `diagnose failed|incomplete|upkeep|file|settings`, or `diagnose item <id>` for the file of an item.
            case "diagnose":
                model.Go(new Place.Admin());
                model.Open(with.StartsWith("item ") ? new Page.Diagnostics(with[5..]) : new Page.Diagnostics(null, with));
                break;
            // `upload <directory> <folder>`: the form to send files into a library, filled in and previewed; `upload send` sends that.
            case "upload":
                if (with == "send") Views.UploadPart.Current?.Send();
                else if (with == "stop") model.StopLibraryUpload();
                else
                {
                    var given = with.Split(' ', 2);
                    Views.UploadPart.Preset = (given[0], given[1]);
                    model.Go(new Place.Admin("upload"));
                }
                break;
            // `views <n>`: the views of library n; `views <n> <m>`: the m-th of them; `views <n> new`: the form for a new one.
            case "views":
            {
                var asked = with.Split(' ');
                var of = model.Sections[int.Parse(asked[0]) - 1];
                Views.LibraryView.OpenOnViews = true;
                model.Go(new Place.Library(of));
                if (asked.Length > 1 && asked[1] == "new") await Views.SmartPlaylistDialog.ShowView(model, (FrameworkElement)App.Window.Content, of.Id);
                else if (asked.Length > 1) model.Open(new Page.SavedView(of, (await Hub.Bridge.SavedViews(of.Id))[int.Parse(asked[1]) - 1]));
                break;
            }
            // `artwork <id>`: the pictures of an item to choose from.
            // `artwork <id> <file>` also sends that picture as the cover.
            case "artwork":
            {
                var given = with.Split(' ', 2);
                if (given.Length > 1) Views.ArtworkDialog.SendNow = given[1];
                Views.ArtworkDialog.Show(model, (FrameworkElement)App.Window.Content, await Hub.Bridge.Item(given[0]));
                break;
            }
            // `members <n>`: who is in the n-th album of photos.
            case "members":
            {
                var albums = await Hub.Bridge.PhotoAlbums();
                if (int.Parse(with) > albums.Length) Log.Write($"debug: there are {albums.Length} albums");
                else Views.AlbumMembersDialog.Show(model, (FrameworkElement)App.Window.Content, albums[int.Parse(with) - 1]);
                break;
            }
            case "search":
                model.Query = with;
                model.Go(new Place.Search());
                break;
            // `open <id>`: the page of that item.
            case "open":
                model.Open(new Page.Details(await Hub.Bridge.Item(with)));
                break;
            // `open-newest 1 3`: the page of the third of the newest items of the first library.
            case "open-newest":
            case "play-newest":
                var which = with.Split(' ');
                var library = model.Sections[int.Parse(which[0]) - 1];
                var newest = await Hub.Bridge.SectionNewest(library.Id, library.Kind, 20);
                var found = newest[int.Parse(which[1]) - 1];
                Log.Write($"debug: {found.Id} {found.Title}");
                if (step == "open-newest") model.Open(new Page.Details(found)); else model.Play(found);
                break;
            case "play":
                model.Play(await Hub.Bridge.Item(with));
                break;
            // `set hdr-output true`: a setting, as its switch would.
            case "set":
                var keyAndValue = with.Split(' ', 2);
                await Hub.Bridge.SetSetting(keyAndValue[0], keyAndValue[1]);
                Views.VideoSurface.Ask();
                break;
            case "resume":
                model.AnswerResume(new Start.Resume());
                break;
            case "restart":
                model.AnswerResume(new Start.Beginning());
                break;
            case "fill":
                model.ToggleFill();
                break;
            case "pause":
                await Hub.Bridge.Pause();
                break;
            case "seek":
                await Hub.Bridge.SeekTo(ulong.Parse(with) * 1000);
                break;
            case "stop":
                model.Stop();
                break;
            // `cast 192.168.40.120`: a Chromecast that is not found by itself, by its address.
            case "cast":
                await Hub.Bridge.ReceiverFound(with, with, "", with, 8009);
                await Hub.Bridge.PlayOnTarget(with);
                break;
            // `target 1`: the first of what there is to play on; `steer 1`: the controls of the first session elsewhere.
            case "target":
                if (model.Remote?.Targets.ElementAtOrDefault(int.Parse(with) - 1) is { } target) await Hub.Bridge.PlayOnTarget(target.Id);
                break;
            case "steer":
                if (model.Remote?.Sessions.Where(session => !session.Own).ElementAtOrDefault(int.Parse(with) - 1) is not { } elsewhere) break;
                await Hub.Bridge.Steer(elsewhere.Id);
                model.PlayerOpen = true;
                break;
            // `uncast`: lets go and leaves it playing there; `here`: what plays there goes on here.
            case "uncast":
                await Hub.Bridge.LeaveThere();
                break;
            case "here":
                await Hub.Bridge.PlayHere();
                break;
            case "player":
                model.PlayerOpen = with != "close";
                break;
            // `size 1200x800`: the window so large.
            case "read":
                // `read <book id>`: opens a book in the reader.
                if (await Hub.Bridge.BookInfo(with) is { } book) model.Read(book);
                break;
            case "read-comic":
                // The first book of the first series of the first library of comics.
                var shelf = (await Hub.Bridge.ComicLibraries())[0];
                var first = (await Hub.Bridge.ComicSeries(shelf.Id, 0, 1)).Series[0];
                var whole = await Hub.Bridge.ComicSeriesDetails(first.Id);
                if (with == "series") model.Open(new Page.Series(whole)); else model.Read(whole.Books[0]);
                break;
            case "settings":
                // `settings playback`: a part of the settings on its own page.
                model.Open(new Page.Settings(with));
                break;
            case "scroll":
                // `scroll <pixels>`: scrolls the tallest thing that scrolls so far down.
                var scrolls = new List<Microsoft.UI.Xaml.Controls.ScrollViewer>();
                void Find(Microsoft.UI.Xaml.DependencyObject from)
                {
                    for (var at = 0; at < Microsoft.UI.Xaml.Media.VisualTreeHelper.GetChildrenCount(from); at++)
                    {
                        var child = Microsoft.UI.Xaml.Media.VisualTreeHelper.GetChild(from, at);
                        if (child is Microsoft.UI.Xaml.Controls.ScrollViewer one && one.ScrollableHeight > 0) scrolls.Add(one);
                        Find(child);
                    }
                }
                Find(App.Window.Content);
                scrolls.OrderByDescending(one => one.ActualHeight * one.ActualWidth).FirstOrDefault()?.ChangeView(null, double.Parse(with), null, true);
                break;
            case "view-photo":
                // The newest photos of the server, in the viewer.
                var recent = await Hub.Bridge.RecentPhotos(Views.Photos.Filter(), 20);
                if (recent.Length > 0) model.Viewer = new PhotoViewer(recent, 0);
                break;
            case "size":
                var size = with.Split('x');
                App.Window.AppWindow.MoveAndResize(new Windows.Graphics.RectInt32(20, 10, int.Parse(size[0]), int.Parse(size[1])));
                break;
            case "max":
                (App.Window.AppWindow.Presenter as Microsoft.UI.Windowing.OverlappedPresenter)?.Maximize();
                break;
            case "theme":
                if (App.Window.Content is FrameworkElement root)
                {
                    root.RequestedTheme = with == "dark" ? ElementTheme.Dark : ElementTheme.Light;
                }
                break;
            case "quit":
                App.Window.Close();
                break;
            default:
                Log.Write($"debug: cannot do {step}");
                break;
        }
    }
}
#endif
