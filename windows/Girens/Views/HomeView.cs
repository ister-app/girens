using Girens.Core;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Controls;

namespace Girens.Views;

/// <summary>
/// The start page of a server: what the user is in the middle of, and of
/// each library what came last.
/// </summary>
internal sealed class HomeView : Grid
{
    /// <summary>How many of the newest items of a library are shown.</summary>
    private const uint Newest = 20;

    /// <summary>Every card of the start page is as high as the next.</summary>
    private const double Art = 170;

    private readonly AppModel model;
    private readonly StackPanel rows = new() { Padding = new Thickness(30, 0, 24, 24) };
    private readonly ProgressBar asking = new() { IsIndeterminate = true, VerticalAlignment = VerticalAlignment.Top };
    private int asked;

    public HomeView(AppModel model)
    {
        this.model = model;
        Children.Add(new ScrollViewer { Content = rows });
        Children.Add(asking);
        IDisposable? watching = null;
        Loaded += (_, _) => watching ??= model.Watch(Fill, nameof(AppModel.HomeVersion), nameof(AppModel.Sections));
        Unloaded += (_, _) =>
        {
            watching?.Dispose();
            watching = null;
        };
    }

    private void Open(Item item) => model.Open(new Page.Details(item));

    private async void Fill()
    {
        var mine = ++asked;
        asking.Visibility = Visibility.Visible;
        var bridge = Hub.Bridge;
        // All at once; each row shows when its answer is there.
        var deck = AppModel.Or(() => bridge.OnDeck(), []);
        var newest = model.Sections
            .Select(section => (section, items: AppModel.Or(() => bridge.SectionNewest(section.Id, section.Kind, Newest), [])))
            .ToList();
        var playlists = AppModel.Or(() => bridge.Playlists(), []);

        var filled = new List<UIElement>();
        var deckRow = new ItemRow(Texts.Get("continue_watching"));
        deckRow.Show(await deck, Art, Open, wide: true);
        filled.Add(deckRow);
        foreach (var (section, items) in newest)
        {
            var row = new ItemRow(section.Title, () => model.Go(new Place.Library(section)));
            row.Show(await items, Art, Open);
            filled.Add(row);
        }
        var playlistRow = new ItemRow(Texts.Get("playlists"), () => model.Go(new Place.Playlists()));
        playlistRow.Show(await playlists, Art, Open);
        filled.Add(playlistRow);
        // A newer question was asked while this one was answered.
        if (mine != asked) return;
        rows.Children.Clear();
        foreach (var row in filled) rows.Children.Add(row);
        asking.Visibility = Visibility.Collapsed;
    }
}
