using System.Runtime.InteropServices;
using Microsoft.Graphics.Display;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Controls;
using WinRT;

namespace Girens.Views;

/// <summary>
/// Where the video shows. mpv draws it itself, with Direct3D, on a swap
/// chain it makes for this panel; what the interface draws lies over it.
///
/// mpv has no window here to find the screen by, so it draws for a screen
/// without HDR unless told otherwise. For who asks for it in the settings,
/// the screen is looked at here and mpv is told to draw in HDR10 on one that
/// is set to show it. Dolby Vision is shown that way too: mpv works out
/// what it tells with each picture.
/// </summary>
internal sealed partial class VideoSurface : SwapChainPanel
{
    [ComImport, Guid("63aad0b8-7c24-40ff-85a8-640d944cc325"), InterfaceType(ComInterfaceType.InterfaceIsIUnknown)]
    private interface ISwapChainPanelNative
    {
        [PreserveSig]
        int SetSwapChain(nint swapChain);
    }

    /// <summary>The IDXGISwapChain2 of a swap chain, which can be scaled.</summary>
    private static readonly Guid SwapChain2 = new("a8be2ac4-199f-4946-b331-79599fb98de7");

    private readonly AppModel model;
    private readonly DispatcherTimer looking = new() { Interval = TimeSpan.FromMilliseconds(100) };
    private ulong mpv;
    private nint shown;
    private bool attached;
    /// <summary>The screen the window is on; it follows the window.</summary>
    private DisplayInformation? screen;
    /// <summary>Whether HDR is asked for in the settings.</summary>
    private bool wanted;
    /// <summary>What mpv was last told to draw for: HDR or not, and how bright the screen gets.</summary>
    private (bool Hdr, int Peak) drawn;

    /// <summary>The setting for HDR changed: the surfaces look at it again.</summary>
    public static event Action? Asked;

    public static void Ask() => Asked?.Invoke();

    public VideoSurface(AppModel model)
    {
        this.model = model;
        looking.Tick += (_, _) => Find();
        Loaded += (_, _) =>
        {
            model.MpvCreated += Attach;
            Asked += Look;
            Watch();
            if (model.Mpv != 0) Attach(model.Mpv);
        };
        Unloaded += (_, _) =>
        {
            model.MpvCreated -= Attach;
            Asked -= Look;
            if (screen != null) screen.AdvancedColorInfoChanged -= Changed;
            screen = null;
            Detach();
        };
        SizeChanged += (_, _) => Resize();
        CompositionScaleChanged += (_, _) => Resize();
    }

    /// <summary>The size of the panel in pixels of the screen.</summary>
    private (int Width, int Height) Pixels => (
        Math.Max(1, (int)Math.Round(ActualWidth * CompositionScaleX)),
        Math.Max(1, (int)Math.Round(ActualHeight * CompositionScaleY)));

    private async void Attach(ulong handle)
    {
        mpv = handle;
        if (attached || !IsLoaded) return;
        attached = true;
        wanted = await Wanted();
        // It may be gone again after the wait.
        if (!attached) return;
#if DEBUG
        // `GIRENS_DEBUG_MPV_LOG=<file>`: what mpv tells of its drawing, in that file.
        if (Environment.GetEnvironmentVariable("GIRENS_DEBUG_MPV_LOG") is { } file) Mpv.Set(mpv, "log-file", file);
#endif
        var (width, height) = Pixels;
        Mpv.Set(mpv, "d3d11-composition-size", $"{width}x{height}");
        // The picture stays while nothing plays, as the swap chain does.
        Mpv.Set(mpv, "force-window", "yes");
        Draw(wanted ? Screen() : default);
        looking.Start();
    }

    private static async Task<bool> Wanted() =>
        await AppModel.Or(() => Hub.Bridge.Setting("hdr-output"), "false") == "true";

    /// <summary>Has the screen of the window tell when it changes: another screen, or HDR set on or off.</summary>
    private void Watch()
    {
        try
        {
            screen = DisplayInformation.CreateForWindowId(App.Window.AppWindow.Id);
            screen.AdvancedColorInfoChanged += Changed;
        }
        catch (Exception err)
        {
            // Then it is drawn as before, for a screen without HDR.
            Log.Write($"The screen cannot be asked what it shows: {err.Message}");
        }
    }

    private void Changed(DisplayInformation sender, object args) => Redraw();

    private async void Look()
    {
        wanted = await Wanted();
        Redraw();
    }

    /// <summary>Whether the screen is set to show HDR, and how bright it gets, in nits.</summary>
    private (bool Hdr, int Peak) Screen()
    {
#if DEBUG
        // `GIRENS_DEBUG_HDR=1000`: as on a screen that shows HDR up to 1000 nits.
        if (int.TryParse(Environment.GetEnvironmentVariable("GIRENS_DEBUG_HDR"), out var said)) return (true, said);
#endif
        try
        {
            var colours = screen?.GetAdvancedColorInfo();
            if (colours?.CurrentAdvancedColorKind != DisplayAdvancedColorKind.HighDynamicRange) return default;
            return (true, (int)Math.Round(colours.MaxLuminanceInNits));
        }
        catch (Exception err)
        {
            Log.Write($"The screen does not tell what it shows: {err.Message}");
            return default;
        }
    }

    /// <summary>
    /// Has mpv make its swap chain and draw: in ten bits with the curve of
    /// HDR10 for a screen that shows HDR, else as it decides itself.
    /// </summary>
    private void Draw((bool Hdr, int Peak) how)
    {
        drawn = how;
        // What the swap chain is made with; mpv reads it when it starts to draw.
        Mpv.Set(mpv, "d3d11-output-format", how.Hdr ? "rgb10_a2" : "auto");
        Mpv.Set(mpv, "d3d11-output-csp", how.Hdr ? "pq" : "auto");
        Peak(how);
        Mpv.Set(mpv, "vo", "gpu-next,gpu");
        if (wanted) Log.Write(how.Hdr
            ? $"The screen shows HDR up to {how.Peak} nits: the video is drawn in HDR10"
            : "The screen is not set to show HDR: the video is drawn without");
    }

    /// <summary>Tells mpv how bright the screen gets, for it to fit brighter video into.</summary>
    private void Peak((bool Hdr, int Peak) how) =>
        Mpv.Set(mpv, "target-peak", how.Hdr && how.Peak > 0 ? how.Peak.ToString() : "auto");

    /// <summary>The screen or the setting changed: mpv draws anew when that asks for another swap chain.</summary>
    private void Redraw()
    {
        if (!attached) return;
        var now = wanted ? Screen() : default;
        if (now == drawn) return;
        if (now.Hdr == drawn.Hdr)
        {
            drawn = now;
            Peak(now);
            return;
        }
        Release();
        // mpv makes a swap chain when it starts to draw, so it stops first.
        Mpv.Set(mpv, "vo", "null");
        Draw(now);
    }

    /// <summary>Takes the swap chain off the panel, before mpv lets go of it.</summary>
    private void Release()
    {
        if (shown == 0) return;
        this.As<ISwapChainPanelNative>().SetSwapChain(0);
        shown = 0;
    }

    /// <summary>mpv makes its swap chain a moment after it was asked to draw; then it is shown.</summary>
    private void Find()
    {
        if (!attached) return;
        var found = (nint)(Mpv.Number(mpv, "display-swapchain") ?? 0);
        if (found == 0 || found == shown) return;
        shown = found;
        var code = this.As<ISwapChainPanelNative>().SetSwapChain(found);
        if (code < 0) Log.Write($"The video cannot be shown: error {code:x8}");
        if (wanted) Log.Write($"mpv draws the video in {Depth()}");
        Fit();
    }

    /// <summary>What mpv made its swap chain of, for the log.</summary>
    private unsafe string Depth()
    {
        var iid = SwapChain2;
        if (Marshal.QueryInterface(shown, in iid, out var chain) < 0) return "an unknown format";
        try
        {
            // DXGI_SWAP_CHAIN_DESC1: twelve numbers, the third of which is the format.
            var made = stackalloc uint[12];
            // IDXGISwapChain1::GetDesc1, the 19th of its functions.
            var describe = (delegate* unmanaged[Stdcall]<nint, uint*, int>)(*(void***)chain)[18];
            if (describe(chain, made) < 0) return "an unknown format";
            return made[2] switch
            {
                10 => "16 bits",
                24 => "10 bits",
                28 or 87 => "8 bits",
                var other => $"format {other}",
            };
        }
        finally
        {
            Marshal.Release(chain);
        }
    }

    private void Resize()
    {
        if (!attached) return;
        var (width, height) = Pixels;
        Mpv.Set(mpv, "d3d11-composition-size", $"{width}x{height}");
        Fit();
    }

    /// <summary>
    /// The swap chain is in pixels of the screen, the panel in the larger
    /// ones of a screen that is set to enlarge: it is shown as much smaller.
    /// </summary>
    private unsafe void Fit()
    {
        if (shown == 0) return;
        var iid = SwapChain2;
        if (Marshal.QueryInterface(shown, in iid, out var chain) < 0) return;
        try
        {
            var matrix = stackalloc float[6] { 1f / CompositionScaleX, 0, 0, 1f / CompositionScaleY, 0, 0 };
            // IDXGISwapChain2::SetMatrixTransform, the 35th of its functions.
            var set = (delegate* unmanaged[Stdcall]<nint, float*, int>)(*(void***)chain)[34];
            set(chain, matrix);
        }
        finally
        {
            Marshal.Release(chain);
        }
    }

    private void Detach()
    {
        looking.Stop();
        if (!attached) return;
        attached = false;
        Release();
        // mpv may not touch the swap chain after this.
        Mpv.Set(mpv, "vo", "null");
        Mpv.Set(mpv, "force-window", "no");
    }
}
