using System.Runtime.InteropServices;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Controls;
using WinRT;

namespace Girens.Views;

/// <summary>
/// Where the video shows. mpv draws it itself, with Direct3D, on a swap
/// chain it makes for this panel; what the interface draws lies over it.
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

    public VideoSurface(AppModel model)
    {
        this.model = model;
        looking.Tick += (_, _) => Find();
        Loaded += (_, _) =>
        {
            model.MpvCreated += Attach;
            if (model.Mpv != 0) Attach(model.Mpv);
        };
        Unloaded += (_, _) =>
        {
            model.MpvCreated -= Attach;
            Detach();
        };
        SizeChanged += (_, _) => Resize();
        CompositionScaleChanged += (_, _) => Resize();
    }

    /// <summary>The size of the panel in pixels of the screen.</summary>
    private (int Width, int Height) Pixels => (
        Math.Max(1, (int)Math.Round(ActualWidth * CompositionScaleX)),
        Math.Max(1, (int)Math.Round(ActualHeight * CompositionScaleY)));

    private void Attach(ulong handle)
    {
        mpv = handle;
        if (attached || !IsLoaded) return;
        attached = true;
        var (width, height) = Pixels;
        Mpv.Set(mpv, "d3d11-composition-size", $"{width}x{height}");
        // The picture stays while nothing plays, as the swap chain does.
        Mpv.Set(mpv, "force-window", "yes");
        Mpv.Set(mpv, "vo", "gpu-next,gpu");
        looking.Start();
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
        Fit();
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
        if (shown != 0)
        {
            this.As<ISwapChainPanelNative>().SetSwapChain(0);
            shown = 0;
        }
        // mpv may not touch the swap chain after this.
        Mpv.Set(mpv, "vo", "null");
        Mpv.Set(mpv, "force-window", "no");
    }
}
