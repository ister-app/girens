using Girens.Views;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Controls;
using Microsoft.UI.Xaml.Media;
using Microsoft.UI.Xaml.Media.Imaging;

namespace Girens;

/// <summary>
/// The window: its title bar, and under it what the stage of the app asks
/// for. Sentences for the user come up at the bottom.
/// </summary>
internal sealed class MainWindow : Window
{
    private readonly AppModel model;
    private readonly TitleBar titleBar;
    private readonly ContentPresenter content = new()
    {
        HorizontalContentAlignment = HorizontalAlignment.Stretch,
        VerticalContentAlignment = VerticalAlignment.Stretch,
    };
    private readonly InfoBar said = new()
    {
        IsOpen = false,
        Severity = InfoBarSeverity.Informational,
        HorizontalAlignment = HorizontalAlignment.Center,
        VerticalAlignment = VerticalAlignment.Bottom,
        Margin = new Thickness(24),
        MaxWidth = 640,
    };
    private readonly DispatcherTimer saidFor = new() { Interval = TimeSpan.FromSeconds(6) };
    private Shell? shell;
    private PlayerView? player;
    private FrameworkElement? reader;
    private readonly Grid root = new();
    private bool asking;
    private bool themed;
    private MediaKeys? media;

    /// <summary>What sits in the middle of the title bar: the search field of a server.</summary>
    public UIElement? TitleContent
    {
        set => titleBar.Content = value;
    }

    public MainWindow(AppModel model)
    {
        this.model = model;
        Title = "Girens";
        SystemBackdrop = new MicaBackdrop();
        ExtendsContentIntoTitleBar = true;
        AppWindow.SetIcon(Path.Combine(AppContext.BaseDirectory, "Assets", "girens.ico"));
        Restore();
        Shortcuts();
        root.ActualThemeChanged += (_, _) =>
        {
            ColourButtons();
            Rethemed();
        };
        // The colours of high contrast are other ones again.
        var contrasted = Ui.HighContrast;
        colours.ColorValuesChanged += (_, _) => DispatcherQueue.TryEnqueue(() =>
        {
            if (contrasted == Ui.HighContrast) return;
            contrasted = Ui.HighContrast;
            ColourButtons();
            Rebuild();
        });
        model.Watch(ShowDownloading, nameof(AppModel.Downloading), nameof(AppModel.DownloadProgress));

        titleBar = new TitleBar
        {
            Title = "Girens",
            IconSource = new ImageIconSource
            {
                ImageSource = new BitmapImage(new Uri(Path.Combine(AppContext.BaseDirectory, "Assets", "girens.ico"))),
            },
            IsBackButtonVisible = true,
            IsBackButtonEnabled = false,
        };
        titleBar.BackRequested += (_, _) => GoBack();
        SetTitleBar(titleBar);

        root.RowDefinitions.Add(new RowDefinition { Height = GridLength.Auto });
        root.RowDefinitions.Add(new RowDefinition());
        root.Children.Add(titleBar);
        Grid.SetRow(content, 1);
        root.Children.Add(content);
        Grid.SetRow(said, 1);
        root.Children.Add(said);
        Content = root;

        saidFor.Tick += (_, _) =>
        {
            saidFor.Stop();
            said.IsOpen = false;
        };
        model.Message += text =>
        {
            said.Message = text;
            said.IsOpen = true;
            saidFor.Stop();
            saidFor.Start();
        };
        model.Browse += OpenBrowser;
        model.Navigated += ShowBack;
        model.Watch(ShowStage, nameof(AppModel.Stage), nameof(AppModel.SignInStep));
        model.Watch(ShowBack, nameof(AppModel.PlayerOpen), nameof(AppModel.Accounts), nameof(AppModel.Reading), nameof(AppModel.Viewer));
        model.Watch(ShowPlayer, nameof(AppModel.PlayerOpen), nameof(AppModel.Playing));
        model.Watch(ShowReader, nameof(AppModel.Reading), nameof(AppModel.Viewer));
        model.Watch(AskResume, nameof(AppModel.AsksResume));
        Activated += async (_, _) =>
        {
            if (themed) return;
            themed = true;
            media = new MediaKeys(model, WinRT.Interop.WindowNative.GetWindowHandle(this));
            ApplyTheme(await AppModel.Or(() => Hub.Bridge.Setting("color-scheme"), "auto"));
        };
        Closed += async (_, _) =>
        {
            try
            {
                await Hub.Bridge.Shutdown();
            }
            catch (Core.BridgeException)
            {
            }
        };
    }

    private void ShowStage()
    {
        if (model.Stage is not Stage.Connected) TitleContent = null;
        content.Content = model.Stage switch
        {
            Stage.Starting => new StartingView(),
            Stage.SignIn => new SignInView(model),
            Stage.Waiting waiting => new WaitingView(model, waiting),
            Stage.ChooseServer choose => new ChooseServerView(model, choose),
            Stage.Servers => new ServersView(model),
            Stage.Offline => new DownloadsView(model, offline: true),
            Stage.Connected connected => shell is { } kept && kept.Server == connected.Server
                ? kept
                : shell = new Shell(model, connected.Server, this),
            _ => null,
        };
        ShowBack();
    }

    /// <summary>A book that is read lies over the pages, under the title bar.</summary>
    private void ShowReader()
    {
        object? over = model.Reading != null ? model.Reading : model.Viewer;
        if (reader != null)
        {
            if (ReferenceEquals(reader.Tag, over)) return;
            root.Children.Remove(reader);
            reader = null;
        }
        reader = over switch
        {
            Reading { File.Format: Core.BookFormat.Epub } book => new EpubReader(model, book),
            Reading comic => new ComicReader(model, comic),
            PhotoViewer photos => new PhotoViewerView(model, photos),
            _ => null,
        };
        if (reader == null) return;
        reader.Tag = over;
        reader.Transitions = [Ui.Entrance()];
        Grid.SetRow(reader, 1);
        root.Children.Add(reader);
    }

    /// <summary>The player lies over everything else, the title bar too, for as long as it is open.</summary>
    private void ShowPlayer()
    {
        var open = model.PlayerOpen && model.Playing != null;
        if (open && player == null)
        {
            player = new PlayerView(model, this);
            Grid.SetRowSpan(player, 2);
            root.Children.Add(player);
            Ui.FadeIn(player);
            // The title bar keeps its buttons; the rest of it is the player's.
            titleBar.Opacity = 0;
            titleBar.IsHitTestVisible = false;
            ColourButtons();
        }
        else if (!open && player != null)
        {
            root.Children.Remove(player);
            player = null;
            titleBar.Opacity = 1;
            titleBar.IsHitTestVisible = true;
            ColourButtons();
        }
    }

    /// <summary>An item that was partly watched: where to start it.</summary>
    private async void AskResume()
    {
        if (model.AsksResume is not { } item || asking || root.XamlRoot == null) return;
        asking = true;
        var dialog = new ContentDialog
        {
            RequestedTheme = Ui.Theme,
            XamlRoot = root.XamlRoot,
            Title = Texts.Get("resume_title"),
            Content = item.Title,
            PrimaryButtonText = Texts.Get("resume_from", Format.Clock((long)item.ViewOffsetMs)),
            SecondaryButtonText = Texts.Get("from_beginning"),
            CloseButtonText = Texts.Get("cancel"),
            DefaultButton = ContentDialogButton.Primary,
        };
        var answer = await dialog.ShowAsync();
        asking = false;
        // Answered elsewhere meanwhile, by another device for one.
        if (model.AsksResume == null) return;
        model.AnswerResume(answer switch
        {
            ContentDialogResult.Primary => new Core.Start.Resume(),
            ContentDialogResult.Secondary => new Core.Start.Beginning(),
            _ => null,
        });
    }

    private void ShowBack()
    {
        titleBar.IsBackButtonEnabled = model.Stage is Stage.Connected ? model.CanGoBack : model.CanLeaveOverview;
    }

    private void GoBack()
    {
        if (model.Stage is Stage.Connected) model.Back(); else model.LeaveOverview();
        ShowBack();
    }

    [System.Runtime.InteropServices.DllImport("user32.dll")]
    private static extern bool SetForegroundWindow(nint window);

    private nint Handle => WinRT.Interop.WindowNative.GetWindowHandle(this);

    /// <summary>Shows the window on top, for a second start of the app; also when it was hidden, with the app in the background.</summary>
    public void ComeForward()
    {
        if (!AppWindow.IsVisible) AppWindow.Show();
        if (AppWindow.Presenter is Microsoft.UI.Windowing.OverlappedPresenter { State: Microsoft.UI.Windowing.OverlappedPresenterState.Minimized } shown)
        {
            shown.Restore();
        }
        SetForegroundWindow(Handle);
    }

    /// <summary>The window as large as it was left; the debug steps may size it after.</summary>
    private void Restore()
    {
        var settings = Hub.Settings;
        if (int.TryParse(settings.Read("window-size-width"), out var width) && int.TryParse(settings.Read("window-size-height"), out var height)
            && width >= 480 && height >= 360)
        {
            AppWindow.Resize(new Windows.Graphics.SizeInt32(width, height));
        }
        if (settings.Read("window-maximized") == "true" && AppWindow.Presenter is Microsoft.UI.Windowing.OverlappedPresenter presenter)
        {
            presenter.Maximize();
        }
        AppWindow.Changed += (_, changed) =>
        {
            // On the way to or from full screen the window has sizes that are not the user's.
            if (KeepsSize) return;
            if (!changed.DidSizeChange || AppWindow.Presenter is not Microsoft.UI.Windowing.OverlappedPresenter now) return;
            var maximized = now.State == Microsoft.UI.Windowing.OverlappedPresenterState.Maximized;
            settings.Write("window-maximized", maximized ? "true" : "false");
            if (now.State != Microsoft.UI.Windowing.OverlappedPresenterState.Restored) return;
            settings.Write("window-size-width", AppWindow.Size.Width.ToString());
            settings.Write("window-size-height", AppWindow.Size.Height.ToString());
        };
    }

    /// <summary>The keys that work wherever the keyboard is: back, and to the search field.</summary>
    private void Shortcuts()
    {
        void Add(Windows.System.VirtualKey key, Windows.System.VirtualKeyModifiers with, Action pressed)
        {
            var shortcut = new Microsoft.UI.Xaml.Input.KeyboardAccelerator { Key = key, Modifiers = with };
            shortcut.Invoked += (_, invoked) =>
            {
                pressed();
                invoked.Handled = true;
            };
            root.KeyboardAccelerators.Add(shortcut);
        }
        root.KeyboardAcceleratorPlacementMode = Microsoft.UI.Xaml.Input.KeyboardAcceleratorPlacementMode.Hidden;
        Add(Windows.System.VirtualKey.Left, Windows.System.VirtualKeyModifiers.Menu, GoBack);
        Add(Windows.System.VirtualKey.GoBack, Windows.System.VirtualKeyModifiers.None, GoBack);
        Add(Windows.System.VirtualKey.F, Windows.System.VirtualKeyModifiers.Control, () => shell?.FocusSearch());
        Add(Windows.System.VirtualKey.K, Windows.System.VirtualKeyModifiers.Control, () => shell?.FocusSearch());
        // The back button of a mouse.
        root.PointerPressed += (_, pressed) =>
        {
            if (!pressed.GetCurrentPoint(root).Properties.IsXButton1Pressed) return;
            GoBack();
            pressed.Handled = true;
        };
    }

    /// <summary>How far downloading is, on the button of the app in the taskbar.</summary>
    private void ShowDownloading()
    {
        var progress = model.DownloadProgress.Values.ToList();
        if (!model.Downloading) Taskbar.Clear(Handle);
        else if (progress.Count == 0) Taskbar.Busy(Handle);
        else Taskbar.Show(Handle, progress.Average());
    }

    /// <summary>The buttons of the window in the colours of the theme of the app, which need not be that of Windows.</summary>
    public void ColourButtons()
    {
        var bar = AppWindow.TitleBar;
        var dark = player != null || root.ActualTheme == ElementTheme.Dark;
        var ink = dark ? Microsoft.UI.Colors.White : Microsoft.UI.Colors.Black;
        bar.ButtonForegroundColor = bar.ButtonHoverForegroundColor = bar.ButtonPressedForegroundColor = ink;
        bar.ButtonHoverBackgroundColor = Microsoft.UI.ColorHelper.FromArgb(30, ink.R, ink.G, ink.B);
        bar.ButtonPressedBackgroundColor = Microsoft.UI.ColorHelper.FromArgb(50, ink.R, ink.G, ink.B);
        bar.ButtonInactiveForegroundColor = Microsoft.UI.ColorHelper.FromArgb(140, ink.R, ink.G, ink.B);
        // Going full screen and back the title bar of Windows shows for a
        // moment: black over the player, so that nothing lights up.
        Windows.UI.Color? black = player != null ? Microsoft.UI.Colors.Black : null;
        bar.BackgroundColor = bar.InactiveBackgroundColor = black;
        bar.ForegroundColor = bar.InactiveForegroundColor = black;
        DarkenButtons(false);
    }

    /// <summary>Whether the size of the window is not written down, as it is changing to or from full screen.</summary>
    public bool KeepsSize { get; set; }

    /// <summary>The buttons of the window on black, for the moment the window changes to or from full screen; otherwise they lie over what the window shows.</summary>
    public void DarkenButtons(bool dark)
    {
        var bar = AppWindow.TitleBar;
        bar.ButtonBackgroundColor = bar.ButtonInactiveBackgroundColor = dark ? Microsoft.UI.Colors.Black : Microsoft.UI.Colors.Transparent;
    }


    private readonly Windows.UI.ViewManagement.UISettings colours = new();

    /// <summary>The theme that shows is another one: what was built in the colours of the old one is built again.</summary>
    private void Rethemed()
    {
        if (Ui.Theme == root.ActualTheme) return;
        var first = Ui.Theme == ElementTheme.Default;
        Ui.Theme = root.ActualTheme;
        // At the start everything is in the theme of the app already.
        var started = Application.Current.RequestedTheme == ApplicationTheme.Dark ? ElementTheme.Dark : ElementTheme.Light;
        if (first && Ui.Theme == started) return;
        Rebuild();
    }

    private void Rebuild()
    {
        shell = null;
        ShowStage();
    }

    /// <summary>Shows the app light, dark, or with <c>auto</c> as Windows is set.</summary>
    public void ApplyTheme(string scheme)
    {
        root.RequestedTheme = scheme switch
        {
            "light" => ElementTheme.Light,
            "dark" => ElementTheme.Dark,
            _ => ElementTheme.Default,
        };
        ColourButtons();
        Rethemed();
    }

    /// <summary>Opens a page in the browser of the user.</summary>
    public static async void OpenBrowser(string url)
    {
        // `GIRENS_DEBUG_LOGIN_URL=<file>` writes the address there instead,
        // for a sign-in that something else finishes.
        if (Environment.GetEnvironmentVariable("GIRENS_DEBUG_LOGIN_URL") is { } file)
        {
            File.WriteAllText(file, url);
            return;
        }
        await Windows.System.Launcher.LaunchUriAsync(new Uri(url));
    }
}
