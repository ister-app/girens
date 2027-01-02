using Microsoft.UI.Dispatching;
using Microsoft.UI.Xaml;

namespace Girens;

public partial class App : Application
{
    internal static MainWindow Window { get; private set; } = null!;

    internal static AppModel Model { get; private set; } = null!;

    public App()
    {
        InitializeComponent();
        // The theme the user chose holds for the whole app from the start;
        // one chosen later holds for the window, and fully after a restart.
        try
        {
            var scheme = new FileSettings(Path.Combine(Hub.DataDir, "settings.json")).Read("color-scheme");
            if (scheme == "light") RequestedTheme = ApplicationTheme.Light;
            else if (scheme == "dark") RequestedTheme = ApplicationTheme.Dark;
        }
        catch (Exception failure)
        {
            Log.Write($"The theme was not read: {failure.Message}");
        }
        UnhandledException += (_, failure) => Log.Write($"Unhandled: {failure.Exception}");
        AppDomain.CurrentDomain.UnhandledException += (_, failure) => Log.Write($"Unhandled: {failure.ExceptionObject}");
#if DEBUG
        // `GIRENS_DEBUG_ERRORS=1` writes down every error, also the ones that are dealt with.
        if (Environment.GetEnvironmentVariable("GIRENS_DEBUG_ERRORS") != null)
        {
            AppDomain.CurrentDomain.FirstChanceException += (_, failure) =>
                Log.Write($"First chance: {failure.Exception.GetType().Name}: {failure.Exception.Message}\n{failure.Exception.StackTrace}");
        }
#endif
        TaskScheduler.UnobservedTaskException += (_, failure) => Log.Write($"Unobserved: {failure.Exception}");
    }

    protected override void OnLaunched(LaunchActivatedEventArgs args)
    {
        Hub.Start();
        Model = new AppModel(DispatcherQueue.GetForCurrentThread());
        Window = new MainWindow(Model);
        Window.Activate();
        Background.Watch(Window, Model);
        Model.Begin();
#if DEBUG
        Debugging.Start(Model);
#endif
    }

    [STAThread]
    private static void Main()
    {
        WinRT.ComWrappersSupport.InitializeComWrappers();
        // One Girens at a time: a second start shows the window of the first.
        var first = Microsoft.Windows.AppLifecycle.AppInstance.FindOrRegisterForKey("girens");
        if (!first.IsCurrent)
        {
            var activation = Microsoft.Windows.AppLifecycle.AppInstance.GetCurrent().GetActivatedEventArgs();
            first.RedirectActivationToAsync(activation).AsTask().Wait(TimeSpan.FromSeconds(5));
            return;
        }
        first.Activated += (_, _) => Window?.DispatcherQueue.TryEnqueue(() => Window.ComeForward());
        Start(started =>
        {
            var context = new DispatcherQueueSynchronizationContext(DispatcherQueue.GetForCurrentThread());
            SynchronizationContext.SetSynchronizationContext(context);
            _ = new App();
        });
        // The server of this computer runs for as long as the app does, also
        // with its window closed; it is given the time to put away what it
        // was doing.
        if (Hub.Started)
        {
            Hub.Bridge.StopHelper();
            Hub.Bridge.StopLocalServer();
        }
    }
}

/// <summary>What goes wrong, for whoever looks: in <c>girens.log</c> next to the data, and on the debugger.</summary>
internal static class Log
{
    private static readonly object Turn = new();

    public static void Write(string line)
    {
        System.Diagnostics.Debug.WriteLine(line);
        try
        {
            lock (Turn) File.AppendAllText(Path.Combine(Hub.DataDir, "girens.log"), $"{DateTime.Now:HH:mm:ss} {line}\n");
        }
        catch (IOException)
        {
        }
    }
}
