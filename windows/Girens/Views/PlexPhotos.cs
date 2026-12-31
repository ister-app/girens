using Girens.Core;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Controls;
using Microsoft.UI.Xaml.Input;
using Microsoft.UI.Xaml.Media;
using Microsoft.UI.Xaml.Media.Imaging;
using Windows.System;

namespace Girens.Views;

/// <summary>An album of photos of a Plex server: its photos and the albums in it, asked for as they come in view.</summary>
internal sealed class PlexAlbumView : Grid
{
    private const uint PageSize = 60;

    public PlexAlbumView(AppModel model, Item album)
    {
        var pages = new Pages<Item>(PageSize, async (offset, size) =>
        {
            var page = await Hub.Bridge.ChildrenPage(album.Id, offset, size);
            return (page.Items, (int)page.Total);
        });
        var grid = LongList.Grid(pages, 172, 216, () => Bones.Tile(160, 160), (item, _) => new ItemTile(item, 160, one => model.Open(new Page.Details(one))));
        var nothing = Ui.Text(Texts.Get("empty"), dim: true);
        nothing.Visibility = Visibility.Collapsed;
        var column = Ui.Column(16, Ui.Text(album.Title, "Title"), nothing, grid);
        column.Padding = new Thickness(36, 8, 24, 24);
        Children.Add(new ScrollViewer { Content = column });
        Loaded += async (_, _) =>
        {
            if (pages.Known) return;
            try
            {
                await pages.Start();
            }
            catch (Exception failure)
            {
                model.Say(failure.Message);
            }
            if (pages.Length > 0) return;
            grid.Visibility = Visibility.Collapsed;
            nothing.Visibility = Visibility.Visible;
        };
    }
}

/// <summary>A photo of a Plex server, as large as it fits, with the other photos of its album a key away.</summary>
internal sealed class PlexPhotoView : Grid
{
    private readonly Image picture = new() { Stretch = Stretch.Uniform };
    private readonly TextBlock where = Ui.Text("", "Caption", wrap: false);
    private List<Item> around;
    private int index;

    public PlexPhotoView(Item photo)
    {
        around = [photo];
        Background = new SolidColorBrush(Microsoft.UI.Colors.Black);
        RequestedTheme = ElementTheme.Dark;
        Children.Add(picture);
        where.HorizontalAlignment = HorizontalAlignment.Center;
        where.VerticalAlignment = VerticalAlignment.Bottom;
        where.Margin = new Thickness(12);
        where.Foreground = new SolidColorBrush(Microsoft.UI.Colors.White);
        Children.Add(where);
        var before = PlayerParts.IconButton("\uE76B", Texts.Get("previous_photo"), () => Show(index - 1), 20);
        before.HorizontalAlignment = HorizontalAlignment.Left;
        before.VerticalAlignment = VerticalAlignment.Center;
        var after = PlayerParts.IconButton("\uE76C", Texts.Get("next_photo"), () => Show(index + 1), 20);
        after.HorizontalAlignment = HorizontalAlignment.Right;
        after.VerticalAlignment = VerticalAlignment.Center;
        before.Margin = after.Margin = new Thickness(8);
        Children.Add(before);
        Children.Add(after);
        IsTabStop = true;
        KeyDown += (_, pressed) =>
        {
            if (pressed.Key is VirtualKey.Left or VirtualKey.PageUp) Show(index - 1);
            else if (pressed.Key is VirtualKey.Right or VirtualKey.PageDown or VirtualKey.Space) Show(index + 1);
            else return;
            pressed.Handled = true;
        };
        var asked = false;
        Loaded += (_, _) =>
        {
            Focus(FocusState.Programmatic);
            Show(index, again: true);
            if (asked) return;
            asked = true;
            Around(photo);
        };
        SizeChanged += (_, _) => Show(index, again: true);
    }

    /// <summary>Until the album answered there is the photo itself; then its place among the others.</summary>
    private async void Around(Item photo)
    {
        if (photo.ParentId is not { } album) return;
        var all = (await AppModel.Or(() => Hub.Bridge.Children(album), [])).Where(one => one.Kind == Kind.Photo && !one.PhotoAlbum).ToList();
        var at = all.FindIndex(one => one.Id == photo.Id);
        if (at < 0) return;
        around = all;
        index = at;
        Show(index, again: true);
    }

    private async void Show(int to, bool again = false)
    {
        if (to < 0 || to >= around.Count || (to == index && !again) || ActualWidth < 1) return;
        index = to;
        var one = around[to];
        where.Text = around.Count > 1 ? $"{to + 1} / {around.Count}" : "";
        if (one.Cover == null) return;
        // A square of the longer side: the server keeps the shape of the
        // photo, which is then large enough either way.
        var scale = XamlRoot?.RasterizationScale ?? 1;
        var side = (uint)(Math.Ceiling(Math.Max(ActualWidth, ActualHeight) * scale / 240) * 240);
        var path = await AppModel.Or(() => Hub.Bridge.Cover(one.Id, one.Cover, side, side), null);
        if (index == to && path != null) picture.Source = new BitmapImage(new Uri(path));
    }
}
