using Girens.Core;
using Windows.Media;
using Windows.Storage;
using Windows.Storage.Streams;

namespace Girens;

/// <summary>
/// What plays, told to Windows: it shows it with the volume and on the
/// lock screen, and the media keys of the keyboard reach the player.
/// </summary>
internal sealed class MediaKeys
{
    private readonly AppModel model;
    private readonly SystemMediaTransportControls controls;
    private string? showing;
    private long toldAt = -10_000;

    public MediaKeys(AppModel model, nint window)
    {
        this.model = model;
        controls = SystemMediaTransportControlsInterop.GetForWindow(window);
        controls.IsPlayEnabled = controls.IsPauseEnabled = controls.IsStopEnabled = true;
        controls.ButtonPressed += (_, pressed) => App.Window.DispatcherQueue.TryEnqueue(() => Pressed(pressed.Button));
        controls.PlaybackPositionChangeRequested += (_, asked) => App.Window.DispatcherQueue.TryEnqueue(() =>
            model.Act(() => Hub.Bridge.SeekTo((ulong)asked.RequestedPlaybackPosition.TotalMilliseconds)));
        model.Watch(Tell, nameof(AppModel.Playing), nameof(AppModel.Player));
    }

    private void Pressed(SystemMediaTransportControlsButton button)
    {
        var bridge = Hub.Bridge;
        switch (button)
        {
            case SystemMediaTransportControlsButton.Play when model.Playing?.Paused == true:
            case SystemMediaTransportControlsButton.Pause when model.Playing?.Paused == false:
                model.Act(() => bridge.PlayPause());
                break;
            case SystemMediaTransportControlsButton.Next:
                model.Act(() => bridge.Next());
                break;
            case SystemMediaTransportControlsButton.Previous:
                model.Act(() => bridge.Previous());
                break;
            case SystemMediaTransportControlsButton.Stop:
                model.Stop();
                break;
        }
    }

    private void Tell()
    {
        if (model.Playing is not { } playing)
        {
            if (showing == null) return;
            showing = null;
            controls.PlaybackStatus = MediaPlaybackStatus.Closed;
            controls.DisplayUpdater.ClearAll();
            controls.DisplayUpdater.Update();
            controls.IsEnabled = false;
            return;
        }
        controls.IsEnabled = true;
        controls.PlaybackStatus = playing.Loading ? MediaPlaybackStatus.Changing
            : playing.Paused ? MediaPlaybackStatus.Paused : MediaPlaybackStatus.Playing;
        controls.IsNextEnabled = model.Player?.HasNext == true;
        controls.IsPreviousEnabled = model.Player?.HasPrevious == true;
        if (showing != playing.Item.Id)
        {
            showing = playing.Item.Id;
            toldAt = -10_000;
            Describe(playing.Item);
        }
        // Windows counts on by itself: told now and then, and after a jump.
        if (Math.Abs(playing.PositionMs - toldAt) < 5000 && !playing.Paused) return;
        toldAt = playing.PositionMs;
        var length = (long)(playing.Item.DurationMs ?? 0);
        controls.UpdateTimelineProperties(new SystemMediaTransportControlsTimelineProperties
        {
            StartTime = TimeSpan.Zero,
            MinSeekTime = TimeSpan.Zero,
            Position = TimeSpan.FromMilliseconds(playing.PositionMs),
            MaxSeekTime = TimeSpan.FromMilliseconds(length),
            EndTime = TimeSpan.FromMilliseconds(length),
        });
    }

    private async void Describe(Item item)
    {
        var updater = controls.DisplayUpdater;
        var (title, under) = item.CardLines();
        if (item.IsVideo())
        {
            updater.Type = MediaPlaybackType.Video;
            updater.VideoProperties.Title = title;
            updater.VideoProperties.Subtitle = under ?? "";
        }
        else
        {
            updater.Type = MediaPlaybackType.Music;
            updater.MusicProperties.Title = title;
            updater.MusicProperties.Artist = under ?? "";
        }
        updater.Thumbnail = null;
        updater.Update();
        // The picture comes later; by then something else may play.
        if (item.Cover is not { } cover) return;
        var file = await AppModel.Or(() => Hub.Bridge.Cover(item.Id, cover, 300, 300), null);
        if (file == null || showing != item.Id) return;
        try
        {
            updater.Thumbnail = RandomAccessStreamReference.CreateFromFile(await StorageFile.GetFileFromPathAsync(file));
            updater.Update();
        }
        catch (Exception failure)
        {
            Log.Write($"No picture for Windows of what plays: {failure.Message}");
        }
    }
}
