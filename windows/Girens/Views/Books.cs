using Girens.Core;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Controls;

namespace Girens.Views;

/// <summary>What the pages of books and comics have in common.</summary>
internal static class Books
{
    public static bool Reads(this BookInfo book) => book.Files.Any(file => file.Format != BookFormat.Other);

    /// <summary>How far a book is that was begun and not finished.</summary>
    public static double? Underway(this BookInfo book) =>
        book.Progress is { } progress && !book.Finished && progress > 0 && progress < 1 ? progress : null;

    /// <summary>
    /// Adds the button to read a book with to the buttons of its page, and
    /// the one to keep it on this computer; nothing for a book that cannot
    /// be read.
    /// </summary>
    public static async void AddReading(AppModel model, Item item, StackPanel row)
    {
        var book = await AppModel.Or<BookInfo?>(async () => await Hub.Bridge.BookInfo(item.Id), null);
        if (book == null || !book.Reads()) return;
        var read = Ui.Button(
            book.Underway() is { } underway ? Texts.Get("read_on", (int)Math.Round(underway * 100)) : Texts.Get("read"),
            () => model.Read(book));
        row.Children.Insert(Math.Min(1, row.Children.Count), read);
        if (KeepButton(model, book) is { } keep) row.Children.Add(keep);
    }

    /// <summary>
    /// The button that keeps an e-book or a comic on this computer, to read
    /// without the server, or no longer; null for a book that cannot be kept.
    /// </summary>
    public static Button? KeepButton(AppModel model, BookInfo book)
    {
        var file = book.Files.FirstOrDefault(one => one.Format == BookFormat.Epub)
            ?? book.Files.FirstOrDefault(one => one.Format is BookFormat.Cbz or BookFormat.Pdf);
        if (file == null) return null;
        var bridge = Hub.Bridge;
        var button = new Button();
        void Show() => button.Content = Texts.Get(bridge.IsBookKept(file.Id) ? "stop_keeping" : "keep_offline");
        Show();
        button.Click += (_, _) =>
        {
            if (bridge.IsBookKept(file.Id))
            {
                bridge.ForgetBook(file.Id);
                Show();
                model.KeptChanged();
                return;
            }
            button.IsEnabled = false;
            button.Content = new ProgressRing { IsActive = true, Width = 16, Height = 16 };
            model.Act(async () =>
            {
                try
                {
                    var about = book.Item;
                    if (file.Format != BookFormat.Epub)
                    {
                        await bridge.KeepComic(about.Id, file.Id, file.NodeUrl, about.Title, about.ParentTitle, book.RightToLeft, book.Location, book.Progress);
                    }
                    else
                    {
                        await bridge.KeepBook(about.Id, file.Id, file.NodeUrl, about.Title, about.ParentTitle, file.ReadAloud, book.Location, book.Progress);
                    }
                }
                finally
                {
                    button.IsEnabled = true;
                    Show();
                    model.KeptChanged();
                }
            });
        };
        return button;
    }
}

/// <summary>The series of a library of comics, a page of them at a time.</summary>
internal sealed class ComicsView : Grid
{
    private const uint PageSize = 60;
    private readonly ComicLibrary library;
    private readonly List<ComicSeries> series = [];
    private readonly ItemsRepeater grid;
    private readonly ScrollViewer scroll;
    private uint? total;
    private bool asking;

    public ComicsView(AppModel model, ComicLibrary library)
    {
        this.library = library;
        grid = Repeated.Grid<ComicSeries>(196, 326, (one, _) =>
        {
            var cover = new Cover { Width = 160, Height = 240, CornerRadius = new CornerRadius(6) };
            cover.Show(one.Id, one.Cover ?? "");
            return Ui.CardButton(
                Ui.Column(6, cover, Ui.Text(one.Title, wrap: false), Ui.Text(one.Year?.ToString() ?? "", "Caption", dim: true, wrap: false)),
                () => model.Open(new Page.Series(one)));
        });
        var column = Ui.Column(16, Ui.Text(library.Title, "Title"), grid);
        column.Padding = new Thickness(36, 8, 24, 24);
        scroll = new ScrollViewer { Content = column };
        // More once the end of what is there comes near.
        scroll.ViewChanged += (_, _) =>
        {
            if (scroll.VerticalOffset > scroll.ScrollableHeight - 600) More();
        };
        Children.Add(scroll);
        Loaded += (_, _) =>
        {
            if (series.Count == 0) More();
        };
    }

    private async void More()
    {
        if (asking || (total != null && series.Count >= total)) return;
        asking = true;
        var page = await AppModel.Or<ComicSeriesPage?>(async () => await Hub.Bridge.ComicSeries(library.Id, (uint)series.Count, PageSize), null);
        asking = false;
        if (page == null || page.Series.Length == 0)
        {
            total = (uint)series.Count;
            return;
        }
        total = page.Total;
        series.AddRange(page.Series);
        grid.ItemsSource = Repeated.Places(series.ToList());
    }
}

/// <summary>A series of comics: what it is, and its books to read.</summary>
internal sealed class SeriesView : Grid
{
    private readonly AppModel model;
    private readonly StackPanel column = new() { Padding = new Thickness(36, 8, 24, 24), Spacing = 12 };
    private ComicSeries series;
    private bool asked;

    public SeriesView(AppModel model, ComicSeries brief)
    {
        this.model = model;
        series = brief;
        Children.Add(new ScrollViewer { Content = column });
        IDisposable? watching = null;
        Loaded += (_, _) => watching ??= model.Watch(Ask, nameof(AppModel.HomeVersion));
        Unloaded += (_, _) =>
        {
            watching?.Dispose();
            watching = null;
        };
        Fill();
    }

    private async void Ask()
    {
        var found = await AppModel.Or<ComicSeries?>(async () => await Hub.Bridge.ComicSeriesDetails(series.Id), null);
        if (found == null) return;
        series = found;
        asked = true;
        Fill();
    }

    private void Fill()
    {
        column.Children.Clear();
        column.Children.Add(Ui.Text(series.Title, "Title"));
        if (series.Year is { } year) column.Children.Add(Ui.Text(year.ToString(), "Caption", dim: true));
        if (!string.IsNullOrWhiteSpace(series.Summary))
        {
            var summary = Ui.Text(series.Summary);
            summary.MaxWidth = 800;
            summary.HorizontalAlignment = HorizontalAlignment.Left;
            column.Children.Add(summary);
        }
        // Manga reads the other way; the server guesses, the reader knows.
        var direction = new ToggleSwitch { Header = Texts.Get("right_to_left"), IsOn = series.RightToLeft, IsEnabled = asked };
        direction.Toggled += (_, _) =>
        {
            if (direction.IsOn != series.RightToLeft) model.Change(() => Hub.Bridge.SetComicDirection(series.Id, direction.IsOn));
        };
        column.Children.Add(direction);
        var books = new VariableSizedWrapGrid { Orientation = Orientation.Horizontal, ItemWidth = 172 };
        foreach (var one in series.Books)
        {
            var book = one with { RightToLeft = series.RightToLeft };
            var tile = new ItemTile(book.Item with { Watched = book.Finished }, 240, _ =>
            {
                if (book.Reads()) model.Read(book);
            });
            var parts = Ui.Column(4, tile);
            if (book.Underway() is { } underway)
            {
                parts.Children.Add(new ProgressBar { Value = underway * 100, Width = 160, HorizontalAlignment = HorizontalAlignment.Left, Margin = new Thickness(6, 0, 0, 0) });
            }
            if (Books.KeepButton(model, book) is { } keep)
            {
                keep.Style = Ui.Resource<Style>("TextBlockButtonStyle");
                parts.Children.Add(keep);
            }
            parts.Margin = new Thickness(0, 0, 0, 16);
            books.Children.Add(parts);
        }
        column.Children.Add(books);
    }
}
