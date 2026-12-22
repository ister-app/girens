using System.Globalization;
using System.Text;
using System.Text.Json;
using Girens.Core;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Controls;
using Microsoft.UI.Xaml.Input;
using Microsoft.UI.Xaml.Media;
using Microsoft.UI.Xaml.Media.Imaging;
using Microsoft.Web.WebView2.Core;
using Windows.System;

namespace Girens.Views;

/// <summary>What the readers of comics and of e-books have in common.</summary>
internal static class Reader
{
    /// <summary>The values of a position a reader wrote down as <c>kind;key=value;…</c>, when it is of this kind.</summary>
    public static Dictionary<string, string>? Position(string? location, string kind)
    {
        if (location == null || !location.StartsWith(kind + ";")) return null;
        var values = new Dictionary<string, string>();
        foreach (var part in location[(kind.Length + 1)..].Split(';'))
        {
            var at = part.IndexOf('=');
            if (at > 0) values[part[..at]] = part[(at + 1)..];
        }
        return values;
    }

    /// <summary>Writes down where the user is in a book; the lists then show it.</summary>
    public static void ReadTo(AppModel model, Reading reading, string location, double progress)
    {
        model.Change(() => Hub.Bridge.SetReadingProgress(reading.Book.Item.Id, location, progress));
    }

    public static TextBlock Notice(string text)
    {
        var notice = Ui.Text(text, dim: true);
        notice.HorizontalAlignment = HorizontalAlignment.Center;
        notice.VerticalAlignment = VerticalAlignment.Center;
        return notice;
    }
}

/// <summary>A comic: its pages as pictures, one at a time, to leaf through and zoom in on.</summary>
internal sealed class ComicReader : Grid
{
    private const string Kind = "ister-comic:v1";
    private static readonly int[] Widths = [480, 720, 1080, 1440, 2160];

    private readonly AppModel model;
    private readonly Reading reading;
    private readonly Image picture = new() { Stretch = Stretch.Uniform };
    private readonly Grid sheet = new();
    private readonly ScrollViewer zoom;
    private readonly Slider slider = new() { Minimum = 1, StepFrequency = 1, IsThumbToolTipEnabled = false, VerticalAlignment = VerticalAlignment.Center };
    private readonly TextBlock where = Ui.Text("", "Caption", dim: true, wrap: false);
    private readonly ProgressRing loading = new() { IsActive = true, Width = 40, Height = 40 };
    private int pages;
    private int page = -1;
    private int saved = -1;
    private bool following;

    public ComicReader(AppModel model, Reading reading)
    {
        this.model = model;
        this.reading = reading;
        Background = Ui.Brush("SolidBackgroundFillColorBaseBrush");
        RowDefinitions.Add(new RowDefinition());
        RowDefinitions.Add(new RowDefinition { Height = GridLength.Auto });
        sheet.Children.Add(picture);
        zoom = new ScrollViewer
        {
            Content = sheet,
            ZoomMode = ZoomMode.Enabled,
            MinZoomFactor = 1,
            MaxZoomFactor = 5,
            HorizontalScrollMode = ScrollMode.Auto,
            HorizontalScrollBarVisibility = ScrollBarVisibility.Auto,
            VerticalScrollBarVisibility = ScrollBarVisibility.Auto,
        };
        zoom.SizeChanged += (_, _) =>
        {
            sheet.Width = zoom.ActualWidth;
            sheet.Height = zoom.ActualHeight;
        };
        // A press on the side a page turns to turns it.
        zoom.Tapped += (_, tapped) =>
        {
            if (zoom.ZoomFactor > 1.01f) return;
            var at = tapped.GetPosition(zoom).X / Math.Max(1, zoom.ActualWidth);
            if (at < 0.3) Turn(reading.Book.RightToLeft ? 1 : -1);
            else if (at > 0.7) Turn(reading.Book.RightToLeft ? -1 : 1);
        };
        Children.Add(zoom);
        Children.Add(loading);

        var before = PlayerParts.IconButton("\uE76B", Texts.Get("previous_page"), () => Turn(reading.Book.RightToLeft ? 1 : -1));
        var after = PlayerParts.IconButton("\uE76C", Texts.Get("next_page"), () => Turn(reading.Book.RightToLeft ? -1 : 1));
        if (reading.Book.RightToLeft) slider.FlowDirection = FlowDirection.RightToLeft;
        slider.ValueChanged += (_, changed) =>
        {
            if (!following) Show((int)changed.NewValue - 1);
        };
        where.VerticalAlignment = VerticalAlignment.Center;
        where.MinWidth = 110;
        var bar = Ui.Across(2, 8, Ui.Text(reading.Book.Item.Title, "BodyStrong", wrap: false), before, slider, after, where);
        ((FrameworkElement)bar.Children[0]).VerticalAlignment = VerticalAlignment.Center;
        ((FrameworkElement)bar.Children[0]).MaxWidth = 260;
        bar.Padding = new Thickness(16, 6, 16, 6);
        SetRow(bar, 1);
        Children.Add(bar);

        IsTabStop = true;
        KeyDown += Keys;
        Loaded += (_, _) =>
        {
            Focus(FocusState.Programmatic);
            if (pages == 0) Open();
        };
        Unloaded += (_, _) => Save();
    }

    private async void Open()
    {
        var file = reading.File;
        pages = (int)(file.Pages ?? await AppModel.Or(() => Hub.Bridge.ComicPages(file.Id, file.NodeUrl), 0u));
        if (pages == 0)
        {
            loading.IsActive = false;
            Children.Add(Reader.Notice(Texts.Get("cannot_read")));
            return;
        }
        slider.Maximum = pages;
        var book = reading.Book;
        var start = 0;
        // A book that was read to the end starts over.
        if (!book.Finished)
        {
            start = Reader.Position(book.Location, Kind)?.GetValueOrDefault("page") is { } written && int.TryParse(written, out var at)
                ? at
                : (int)((book.Progress ?? 0) * pages);
        }
        Show(Math.Clamp(start, 0, pages - 1));
    }

    private void Turn(int by) => Show(page + by);

    private async void Show(int index)
    {
        if (pages == 0 || index < 0 || index >= pages || index == page) return;
        page = index;
        following = true;
        slider.Value = index + 1;
        following = false;
        where.Text = Texts.Get("page_of", index + 1, pages);
        loading.IsActive = true;
        zoom.ChangeView(0, 0, 1, true);
        var file = reading.File;
        var across = (int)(zoom.ActualWidth * (XamlRoot?.RasterizationScale ?? 1));
        var width = (uint)Widths.FirstOrDefault(one => one >= across);
        var path = await AppModel.Or(() => Hub.Bridge.ComicPage(file.Id, file.NodeUrl, (uint)index, width), null);
        // Leafed on meanwhile.
        if (page != index) return;
        loading.IsActive = false;
        picture.Source = path != null ? new BitmapImage(new Uri(path)) : null;
        // The page after it, so that it is there when it is turned to.
        if (index + 1 < pages) _ = AppModel.Or(() => Hub.Bridge.ComicPage(file.Id, file.NodeUrl, (uint)index + 1, width), null);
        // Written down when the reader stays on it.
        await Task.Delay(1500);
        if (page == index) Save();
    }

    private void Save()
    {
        if (page < 0 || page == saved || pages == 0) return;
        saved = page;
        var fraction = (page + 1.0) / pages;
        Reader.ReadTo(model, reading, string.Create(CultureInfo.InvariantCulture, $"{Kind};page={page};pct={fraction:F6}"), fraction);
    }

    private void Keys(object sender, KeyRoutedEventArgs pressed)
    {
        var forward = reading.Book.RightToLeft ? -1 : 1;
        switch (pressed.Key)
        {
            case VirtualKey.Left:
                Turn(-forward);
                break;
            case VirtualKey.Right:
                Turn(forward);
                break;
            case VirtualKey.PageDown or VirtualKey.Space:
                Turn(1);
                break;
            case VirtualKey.PageUp:
                Turn(-1);
                break;
            case VirtualKey.Home:
                Show(0);
                break;
            case VirtualKey.End:
                Show(pages - 1);
                break;
            case VirtualKey.Escape:
                model.Reading = null;
                break;
            default:
                return;
        }
        pressed.Handled = true;
    }
}

/// <summary>
/// An e-book: its text, a chapter at a time, in a web view that asks the
/// core for the files of the book.
/// </summary>
internal sealed class EpubReader : Grid
{
    private const string Kind = "ister:v1";
    private const string Host = "book.girens.invalid";
    private const string Blocks = "p,h1,h2,h3,h4,h5,h6,li,blockquote,pre,figure,table";

    /// <summary>The sizes of the text, in percents, as the desktop has them; the setting is a step in these.</summary>
    private static readonly int[] Sizes = [70, 80, 90, 100, 115, 130, 150, 175, 200];

    /// <summary>Tells where the page is scrolled to, a moment after it stopped.</summary>
    private const string Telling =
        "(function(){var t;function tell(){var d=document.documentElement;var range=d.scrollHeight-window.innerHeight;" +
        "var b=document.querySelectorAll('" + Blocks + "');var first=0;" +
        "for(var i=0;i<b.length;i++){if(b[i].getBoundingClientRect().bottom>1){first=i;break;}}" +
        "window.chrome.webview.postMessage(JSON.stringify({within:range>24?window.scrollY/range:1,block:first}));}" +
        "window.addEventListener('scroll',function(){clearTimeout(t);t=setTimeout(tell,250);});" +
        "window.addEventListener('keydown',function(e){if(e.key==='Escape')window.chrome.webview.postMessage(JSON.stringify({leave:true}));});})()";

    private readonly AppModel model;
    private readonly Reading reading;
    private readonly WebView2 web = new();
    private readonly TextBlock where = Ui.Text("", "Caption", dim: true, wrap: false);
    private readonly Button before;
    private readonly Button after;
    private readonly Button contents;
    private EpubBook? book;
    private int chapter;
    private double within;
    private int? toBlock;
    private string? fragment;
    private int block;
    private (int, int) saved;
    private int size = 3;
    private int stirred;

    public EpubReader(AppModel model, Reading reading)
    {
        this.model = model;
        this.reading = reading;
        Background = Ui.Brush("SolidBackgroundFillColorBaseBrush");
        RowDefinitions.Add(new RowDefinition());
        RowDefinitions.Add(new RowDefinition { Height = GridLength.Auto });
        web.DefaultBackgroundColor = Microsoft.UI.Colors.Transparent;
        Children.Add(web);

        before = PlayerParts.IconButton("\uE76B", Texts.Get("previous_chapter"), () => Go(chapter - 1));
        after = PlayerParts.IconButton("\uE76C", Texts.Get("next_chapter"), () => Go(chapter + 1));
        contents = PlayerParts.IconButton("\uE8FD", Texts.Get("contents"), () => { });
        var smaller = PlayerParts.IconButton("\uE8E7", Texts.Get("smaller_text"), () => Resize(-1));
        var larger = PlayerParts.IconButton("\uE8E8", Texts.Get("larger_text"), () => Resize(1));
        where.VerticalAlignment = VerticalAlignment.Center;
        var title = Ui.Text(reading.Book.Item.Title, "BodyStrong", wrap: false);
        title.VerticalAlignment = VerticalAlignment.Center;
        var bar = Ui.Across(0, 8, title, where, contents, smaller, larger, before, after);
        bar.Padding = new Thickness(16, 6, 16, 6);
        SetRow(bar, 1);
        Children.Add(bar);

        Loaded += (_, _) =>
        {
            if (book == null) Open();
        };
        Unloaded += (_, _) =>
        {
            Save();
            web.Close();
        };
        ActualThemeChanged += (_, _) => Restyle();
    }

    private async void Open()
    {
        var file = reading.File;
        var bridge = Hub.Bridge;
        if (int.TryParse(await AppModel.Or(() => bridge.Setting("reader-text-size"), "3"), out var step))
        {
            size = Math.Clamp(step, 0, Sizes.Length - 1);
        }
        try
        {
            book = await bridge.EpubOpen(file.Id, file.NodeUrl);
        }
        catch (Exception failure)
        {
            Log.Write($"The book did not open: {failure.Message}");
        }
        if (book == null || book.Chapters.Length == 0)
        {
            Children.Add(Reader.Notice(Texts.Get("cannot_read")));
            return;
        }
        Start(book);
        // What the web view keeps does not belong next to the program.
        Environment.SetEnvironmentVariable("WEBVIEW2_USER_DATA_FOLDER", Path.Combine(Hub.DataDir, "cache", "webview"));
        await web.EnsureCoreWebView2Async();
        var core = web.CoreWebView2;
        core.Settings.AreDefaultContextMenusEnabled = false;
        core.Settings.AreDevToolsEnabled = false;
        core.Settings.IsStatusBarEnabled = false;
        core.AddWebResourceRequestedFilter($"https://{Host}/*", CoreWebView2WebResourceContext.All);
        core.WebResourceRequested += Serve;
        core.NavigationStarting += Leaving;
        core.NavigationCompleted += (_, _) => Arrived();
        core.WebMessageReceived += Told;
        await core.AddScriptToExecuteOnDocumentCreatedAsync(Telling);
        FillContents(book);
        Load();
    }

    /// <summary>Where to begin: where the user was, by whichever reader wrote that down.</summary>
    private void Start(EpubBook book)
    {
        var about = reading.Book;
        var chapters = book.Chapters;
        // A book that was read to the end starts over.
        if (about.Finished) return;
        var written = Reader.Position(about.Location, Kind);
        var named = written?.GetValueOrDefault("spine") is { } spine
            ? Array.FindIndex(chapters, one => one.Id == Uri.UnescapeDataString(spine))
            : -1;
        if (written != null && named >= 0)
        {
            chapter = named;
            if (written.GetValueOrDefault("scroll") is { } scroll
                && double.TryParse(scroll, NumberStyles.Float, CultureInfo.InvariantCulture, out var at))
            {
                within = at;
            }
            else if (written.GetValueOrDefault("block") is { } first && int.TryParse(first, out var index))
            {
                toBlock = index;
            }
        }
        else
        {
            // Written down by another reader: the part of the book it was at.
            var whole = Math.Clamp((about.Progress ?? 0) * chapters.Length, 0, chapters.Length - 0.001);
            chapter = (int)whole;
            within = whole - chapter;
        }
        saved = (chapter, (int)Math.Round(within * 200));
    }

    private static string Address(string path, string? fragment = null)
    {
        var encoded = string.Join("/", path.Split('/').Select(Uri.EscapeDataString));
        return $"https://{Host}/{encoded}" + (fragment != null ? "#" + Uri.EscapeDataString(fragment) : "");
    }

    private static string Mime(string path) => Path.GetExtension(path).TrimStart('.').ToLowerInvariant() switch
    {
        "xhtml" or "xht" => "application/xhtml+xml",
        "html" or "htm" => "text/html",
        "css" => "text/css",
        "js" => "text/javascript",
        "svg" => "image/svg+xml",
        "jpg" or "jpeg" => "image/jpeg",
        "png" => "image/png",
        "gif" => "image/gif",
        "webp" => "image/webp",
        "ttf" => "font/ttf",
        "otf" => "font/otf",
        "woff" => "font/woff",
        "woff2" => "font/woff2",
        "mp3" => "audio/mpeg",
        "m4a" or "mp4" => "audio/mp4",
        "ncx" or "opf" or "xml" or "smil" => "application/xml",
        _ => "application/octet-stream",
    };

    private static string Hex(Windows.UI.Color color) => $"#{color.R:X2}{color.G:X2}{color.B:X2}";

    /// <summary>The look of the text: the colours of the app, the size that is set, a column that reads well.</summary>
    private string Look()
    {
        var dark = ActualTheme == ElementTheme.Dark;
        var text = dark ? "#F2F2F2" : "#1B1B1B";
        var back = dark ? "#202020" : "#FAFAFA";
        var link = Ui.Resource<object>("SystemAccentColor") is Windows.UI.Color accent && !dark ? Hex(accent) : "#60CDFF";
        return $"html{{font-size:{Sizes[size]}% !important;background:{back} !important}}" +
            $"body{{background:{back} !important;color:{text} !important;" +
            "margin:0 auto !important;max-width:720px;padding:32px 28px 96px !important;line-height:1.55;overflow-wrap:break-word}" +
            $"p,div,span,li,td,th,h1,h2,h3,h4,h5,h6,blockquote{{color:{text} !important;background-color:transparent !important}}" +
            $"a,a *{{color:{link} !important}}" +
            "img,svg,video{max-width:100% !important;height:auto !important}";
    }

    /// <summary>Hands the web view a file of the book; a chapter with the style of the reader in it, so that it never shows without.</summary>
    private async void Serve(CoreWebView2 core, CoreWebView2WebResourceRequestedEventArgs asked)
    {
        var waiting = asked.GetDeferral();
        try
        {
            var file = reading.File;
            var path = Uri.UnescapeDataString(new Uri(asked.Request.Uri).AbsolutePath.TrimStart('/'));
            var bytes = await Hub.Bridge.EpubResource(file.Id, file.NodeUrl, path);
            var mime = Mime(path);
            if (mime is "application/xhtml+xml" or "text/html")
            {
                var text = Encoding.UTF8.GetString(bytes);
                var head = text.IndexOf("</head>", StringComparison.OrdinalIgnoreCase);
                if (head >= 0)
                {
                    bytes = Encoding.UTF8.GetBytes(text[..head] + $"<style id=\"girens-style\">{Look()}</style>" + text[head..]);
                }
            }
            asked.Response = core.Environment.CreateWebResourceResponse(
                new MemoryStream(bytes).AsRandomAccessStream(), 200, "OK", $"Content-Type: {mime}");
        }
        catch (Exception)
        {
            asked.Response = core.Environment.CreateWebResourceResponse(null, 404, "Not Found", "");
        }
        finally
        {
            waiting.Complete();
        }
    }

    /// <summary>A link in the text: to another chapter, which then is the one being read, or out of the book, to the browser.</summary>
    private void Leaving(CoreWebView2 core, CoreWebView2NavigationStartingEventArgs going)
    {
        var to = new Uri(going.Uri);
        if (to.Host != Host)
        {
            going.Cancel = true;
            if (to.Scheme is "http" or "https") MainWindow.OpenBrowser(going.Uri);
            return;
        }
        var path = Uri.UnescapeDataString(to.AbsolutePath.TrimStart('/'));
        var index = Array.FindIndex(book!.Chapters, one => one.Path == path);
        if (index < 0 || index == chapter) return;
        chapter = index;
        within = 0;
        toBlock = null;
        Told();
    }

    private void Go(int index, string? at = null, bool always = false)
    {
        if (book == null || index < 0 || index >= book.Chapters.Length) return;
        if (index == chapter && !always) return;
        chapter = index;
        within = 0;
        toBlock = null;
        fragment = at;
        Load();
    }

    private void Load()
    {
        web.CoreWebView2.Navigate(Address(book!.Chapters[chapter].Path, fragment));
        Told();
    }

    /// <summary>The chapter is there: to where the user was in it.</summary>
    private async void Arrived()
    {
        if (fragment != null)
        {
            fragment = null;
            return;
        }
        if (toBlock is { } index)
        {
            toBlock = null;
            await web.ExecuteScriptAsync($"(function(){{var b=document.querySelectorAll('{Blocks}');if(b[{index}])b[{index}].scrollIntoView();}})()");
        }
        else if (within > 0)
        {
            var to = within.ToString("F4", CultureInfo.InvariantCulture);
            await web.ExecuteScriptAsync($"window.scrollTo(0,{to}*(document.documentElement.scrollHeight-window.innerHeight))");
        }
        web.Focus(FocusState.Programmatic);
    }

    /// <summary>Shows where in the book the reader is.</summary>
    private void Told()
    {
        if (book == null) return;
        where.Text = Texts.Get("chapter_of", chapter + 1, book.Chapters.Length);
        before.IsEnabled = chapter > 0;
        after.IsEnabled = chapter < book.Chapters.Length - 1;
    }

    private async void Told(CoreWebView2 core, CoreWebView2WebMessageReceivedEventArgs message)
    {
        try
        {
            using var told = JsonDocument.Parse(message.TryGetWebMessageAsString());
            if (told.RootElement.TryGetProperty("leave", out _))
            {
                model.Reading = null;
                return;
            }
            within = Math.Clamp(told.RootElement.GetProperty("within").GetDouble(), 0, 1);
            block = told.RootElement.GetProperty("block").GetInt32();
        }
        catch (Exception)
        {
            return;
        }
        // Written down a moment after the user stopped scrolling.
        var mine = ++stirred;
        await Task.Delay(1500);
        if (mine == stirred) Save();
    }

    private double Fraction()
    {
        var chapters = book!.Chapters.Length;
        return chapter == chapters - 1 && within >= 0.98 ? 1.0 : (chapter + Math.Clamp(within, 0, 1)) / chapters;
    }

    private void Save()
    {
        if (book == null) return;
        var now = (chapter, (int)Math.Round(within * 200));
        if (now == saved) return;
        saved = now;
        var fraction = Fraction();
        var location = string.Create(CultureInfo.InvariantCulture,
            $"{Kind};spine={Uri.EscapeDataString(book.Chapters[chapter].Id)};block={block};pct={fraction:F6};scroll={Math.Clamp(within, 0, 1):F4}");
        Reader.ReadTo(model, reading, location, fraction);
    }

    private void Resize(int by)
    {
        var to = Math.Clamp(size + by, 0, Sizes.Length - 1);
        if (to == size) return;
        size = to;
        model.Act(() => Hub.Bridge.SetSetting("reader-text-size", size.ToString()));
        Restyle();
    }

    private async void Restyle()
    {
        if (web.CoreWebView2 == null) return;
        var style = Look().Replace("'", "\\'");
        await web.ExecuteScriptAsync(
            "(function(){var s=document.getElementById('girens-style');" +
            "if(!s){s=document.createElementNS('http://www.w3.org/1999/xhtml','style');s.id='girens-style';" +
            "(document.head||document.documentElement).appendChild(s);}" +
            $"s.textContent='{style}';}})()");
    }

    private void FillContents(EpubBook book)
    {
        if (book.Contents.Length == 0)
        {
            contents.Visibility = Visibility.Collapsed;
            return;
        }
        var list = new StackPanel { MinWidth = 300, MaxWidth = 420 };
        var flyout = new Flyout { Content = new ScrollViewer { Content = list, MaxHeight = 520 } };
        foreach (var entry in book.Contents)
        {
            var line = new Button
            {
                Content = Ui.Text(entry.Title, wrap: true),
                HorizontalAlignment = HorizontalAlignment.Stretch,
                HorizontalContentAlignment = HorizontalAlignment.Left,
                Background = Ui.Brush("SubtleFillColorTransparentBrush"),
                BorderThickness = new Thickness(0),
                Padding = new Thickness(8 + 16 * entry.Depth, 6, 8, 6),
            };
            line.Click += (_, _) =>
            {
                flyout.Hide();
                var index = Array.FindIndex(book.Chapters, one => one.Path == entry.Path);
                if (index >= 0) Go(index, entry.Fragment, always: true);
            };
            list.Children.Add(line);
        }
        contents.Flyout = flyout;
    }
}
