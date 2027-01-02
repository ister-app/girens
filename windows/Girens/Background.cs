using System.Runtime.InteropServices;
using Microsoft.UI.Xaml;

namespace Girens;

/// <summary>
/// Girens in the background. While it runs a server on this computer, or
/// lends the computer to one, closing the window would take that away from
/// whoever is watching on another device. So the window only hides, and an
/// icon in the notification area tells that Girens is still there, opens it
/// again and quits it for real.
/// </summary>
internal static class Background
{
    /// <summary>The setting that says whether closing the window leaves Girens running.</summary>
    public const string Setting = "server-in-background";

    private static MainWindow window = null!;
    private static AppModel model = null!;
    private static DispatcherTimer? timer;
    private static bool quitting;
    private static bool told;
    private static bool hidden;
    private static string shown = "";

    /// <summary>Whether closing the window leaves Girens running; it does unless the user said otherwise.</summary>
    public static bool Wanted
    {
        get => Hub.Settings.Read(Setting) != "false";
        set => Hub.Settings.Write(Setting, value ? "true" : "false");
    }

    /// <summary>What this computer does for others now, in words, when it does anything.</summary>
    private static string? Working()
    {
        if (Hub.Bridge.LocalServerRunning()) return Texts.Get("background_server_runs");
        if (Hub.Bridge.HelperRunning()) return Texts.Get("background_helps");
        return null;
    }

    /// <summary>Whether closing the window now leaves Girens running.</summary>
    private static bool Stays => !quitting && Wanted && Working() != null;

    /// <summary>Keeps the icon as it should be for as long as the app runs, and the window when it is closed.</summary>
    public static void Watch(MainWindow main, AppModel with)
    {
        window = main;
        model = with;
        window.AppWindow.Closing += (_, closing) =>
        {
            if (!Stays) return;
            // A server runs on this computer, or it helps one: Girens
            // stays, out of sight, and only what plays here ends.
            closing.Cancel = true;
            if (model.Playing != null) model.Stop();
            Refresh();
            window.AppWindow.Hide();
            hidden = true;
            if (told) return;
            // Said once: after that the user knows where Girens went.
            told = true;
            Tray.Say(Texts.Get("background_stays_title"), Texts.Get("background_stays_text"));
        };
        window.Closed += (_, _) =>
        {
            timer?.Stop();
            Tray.Remove();
        };
        timer = new DispatcherTimer { Interval = TimeSpan.FromSeconds(2) };
        timer.Tick += (_, _) => Refresh();
        timer.Start();
        Refresh();
    }

    private static void Refresh()
    {
        if (quitting) return;
        var working = Working();
        if (working != null)
        {
            if (shown != working) Tray.Show(working, Open, Menu);
            shown = working;
            return;
        }
        if (shown.Length > 0) Tray.Remove();
        shown = "";
        // Nothing runs any more that Girens stayed for: a window that was
        // hidden comes back, or there would be no way to reach it.
        if (hidden && !window.AppWindow.IsVisible) window.ComeForward();
        hidden = false;
    }

    private static void Open() => window.ComeForward();

    private static void Menu()
    {
        switch (Tray.Ask(shown, Texts.Get("background_open"), Texts.Get("background_quit")))
        {
            case 1:
                Open();
                break;
            case 2:
                Quit();
                break;
        }
    }

    /// <summary>Ends Girens, whatever runs: the server of this computer stops with it.</summary>
    public static void Quit()
    {
        quitting = true;
        timer?.Stop();
        Tray.Remove();
        window.Close();
    }

#if DEBUG
    /// <summary>What a click on the icon does, and what its menu would: for trying without a mouse.</summary>
    public static void Try(string what)
    {
        if (what == "open") Open();
        else if (what == "quit") Quit();
        else if (what == "menu") Menu();
    }
#endif

    /// <summary>
    /// The icon in the notification area of the taskbar. WinUI has nothing
    /// for it, so it is asked of the shell itself, which answers to a window
    /// of its own that never shows.
    /// </summary>
    private static class Tray
    {
        private const int WmUser = 0x0400;
        private const int Told = WmUser + 1;
        private const int WmLeftUp = 0x0202;
        private const int WmLeftDouble = 0x0203;
        private const int WmRightUp = 0x0205;
        private const int WmContextMenu = 0x007B;
        private const int BalloonClicked = WmUser + 5;
        private const int WmNull = 0;

        private const int Add = 0;
        private const int Modify = 1;
        private const int Delete = 2;
        private const int WithMessage = 0x01;
        private const int WithIcon = 0x02;
        private const int WithTip = 0x04;
        private const int WithInfo = 0x10;
        private const int ShowTip = 0x80;
        // The icon of the app next to the sentence, not one for a warning.
        private const int InfoOwnIcon = 0x04;
        private const int InfoLargeIcon = 0x20;

        [StructLayout(LayoutKind.Sequential, CharSet = CharSet.Unicode)]
        private struct NotifyIconData
        {
            public int Size;
            public nint Window;
            public int Id;
            public int Flags;
            public int CallbackMessage;
            public nint Icon;
            [MarshalAs(UnmanagedType.ByValTStr, SizeConst = 128)] public string Tip;
            public int State;
            public int StateMask;
            [MarshalAs(UnmanagedType.ByValTStr, SizeConst = 256)] public string Info;
            public int Version;
            [MarshalAs(UnmanagedType.ByValTStr, SizeConst = 64)] public string InfoTitle;
            public int InfoFlags;
            public Guid Item;
            public nint BalloonIcon;
        }

        private delegate nint WindowProc(nint window, uint message, nint wide, nint @long);

        [StructLayout(LayoutKind.Sequential, CharSet = CharSet.Unicode)]
        private struct WindowClass
        {
            public int Style;
            public WindowProc Procedure;
            public int ClassExtra;
            public int WindowExtra;
            public nint Instance;
            public nint Icon;
            public nint Cursor;
            public nint Background;
            public string? MenuName;
            public string ClassName;
        }

        [StructLayout(LayoutKind.Sequential)]
        private struct Point
        {
            public int X;
            public int Y;
        }

        [DllImport("shell32.dll", CharSet = CharSet.Unicode)]
        private static extern bool Shell_NotifyIconW(int what, ref NotifyIconData data);

        [DllImport("user32.dll", CharSet = CharSet.Unicode, SetLastError = true)]
        private static extern ushort RegisterClassW(ref WindowClass @class);

        [DllImport("user32.dll", CharSet = CharSet.Unicode, SetLastError = true)]
        private static extern nint CreateWindowExW(
            int extended, string @class, string name, int style, int x, int y, int width, int height,
            nint parent, nint menu, nint instance, nint param);

        [DllImport("user32.dll")]
        private static extern nint DefWindowProcW(nint window, uint message, nint wide, nint @long);

        [DllImport("user32.dll", CharSet = CharSet.Unicode)]
        private static extern uint RegisterWindowMessageW(string name);

        [DllImport("user32.dll", CharSet = CharSet.Unicode)]
        private static extern nint LoadImageW(nint instance, string name, int type, int width, int height, int flags);

        [DllImport("user32.dll")]
        private static extern int GetSystemMetrics(int which);

        [DllImport("user32.dll")]
        private static extern nint CreatePopupMenu();

        [DllImport("user32.dll", CharSet = CharSet.Unicode)]
        private static extern bool AppendMenuW(nint menu, int flags, nint id, string? text);

        [DllImport("user32.dll")]
        private static extern int TrackPopupMenuEx(nint menu, int flags, int x, int y, nint window, nint area);

        [DllImport("user32.dll")]
        private static extern bool DestroyMenu(nint menu);

        [DllImport("user32.dll")]
        private static extern bool GetCursorPos(out Point point);

        [DllImport("user32.dll")]
        private static extern bool SetForegroundWindow(nint window);

        [DllImport("user32.dll")]
        private static extern bool PostMessageW(nint window, uint message, nint wide, nint @long);

        [DllImport("kernel32.dll", CharSet = CharSet.Unicode)]
        private static extern nint GetModuleHandleW(string? name);

        // Kept for as long as the process: Windows calls it.
        private static readonly WindowProc Procedure = Hear;
        private static nint listener;
        private static nint icon;
        private static uint taskbarCreated;
        private static bool there;
        private static string tip = "";
        private static Action? clicked;
        private static Action? asked;

        private static NotifyIconData Data() => new()
        {
            Size = Marshal.SizeOf<NotifyIconData>(),
            Window = listener,
            Id = 1,
            Tip = "",
            Info = "",
            InfoTitle = "",
        };

        /// <summary>The window the shell tells what happens to the icon; nobody sees it.</summary>
        private static bool Listen()
        {
            if (listener != 0) return true;
            var instance = GetModuleHandleW(null);
            var @class = new WindowClass { Procedure = Procedure, Instance = instance, ClassName = "GirensBackground" };
            RegisterClassW(ref @class);
            listener = CreateWindowExW(0, "GirensBackground", "Girens", 0, 0, 0, 0, 0, 0, 0, instance, 0);
            if (listener == 0)
            {
                Log.Write($"No icon in the notification area: error {Marshal.GetLastWin32Error()}");
                return false;
            }
            // The taskbar says so when it starts anew, after which it has no icons.
            taskbarCreated = RegisterWindowMessageW("TaskbarCreated");
            const int smallWidth = 49, smallHeight = 50, fromFile = 0x10, anIcon = 1;
            icon = LoadImageW(0, Path.Combine(AppContext.BaseDirectory, "Assets", "girens.ico"), anIcon,
                GetSystemMetrics(smallWidth), GetSystemMetrics(smallHeight), fromFile);
            return true;
        }

        /// <summary>Shows the icon, or what it says when it is there already.</summary>
        public static void Show(string status, Action onClick, Action onMenu)
        {
            if (!Listen()) return;
            clicked = onClick;
            asked = onMenu;
            tip = status;
            Put();
        }

        private static void Put()
        {
            var data = Data();
            data.Flags = WithMessage | WithIcon | WithTip | ShowTip;
            data.CallbackMessage = Told;
            data.Icon = icon;
            // The tip holds 127 characters.
            var text = $"Girens\n{tip}";
            data.Tip = text.Length > 127 ? text[..127] : text;
            if (there && Shell_NotifyIconW(Modify, ref data)) return;
            there = Shell_NotifyIconW(Add, ref data);
            if (!there) Log.Write("The notification area took no icon");
        }

        public static void Remove()
        {
            if (!there) return;
            there = false;
            var data = Data();
            Shell_NotifyIconW(Delete, ref data);
        }

        /// <summary>A sentence from the icon, which Windows shows as a notification.</summary>
        public static void Say(string title, string text)
        {
            if (!there) return;
            var data = Data();
            data.Flags = WithInfo;
            data.InfoTitle = title.Length > 63 ? title[..63] : title;
            data.Info = text.Length > 255 ? text[..255] : text;
            data.InfoFlags = InfoOwnIcon | InfoLargeIcon;
            Shell_NotifyIconW(Modify, ref data);
        }

        /// <summary>
        /// The menu of the icon, at the pointer: what it says first, which
        /// cannot be chosen, and under it the lines that can. Gives the
        /// number of the line that was chosen, from 1, or 0 for none.
        /// </summary>
        public static int Ask(string status, params string[] lines)
        {
            const int text = 0, greyed = 0x1, separator = 0x800;
            const int rightButton = 0x2, returnsChoice = 0x100, bottomAligned = 0x20;
            var menu = CreatePopupMenu();
            AppendMenuW(menu, text | greyed, 0, status);
            AppendMenuW(menu, separator, 0, null);
            for (var line = 0; line < lines.Length; line++) AppendMenuW(menu, text, line + 1, lines[line]);
            GetCursorPos(out var at);
            // Without this the menu stays when the user clicks next to it.
            SetForegroundWindow(listener);
            var chosen = TrackPopupMenuEx(menu, rightButton | returnsChoice | bottomAligned, at.X, at.Y, listener, 0);
            PostMessageW(listener, WmNull, 0, 0);
            DestroyMenu(menu);
            return chosen;
        }

        private static nint Hear(nint window, uint message, nint wide, nint @long)
        {
            try
            {
                if (message == Told)
                {
                    switch ((int)@long & 0xFFFF)
                    {
                        // Done after Windows has its answer: the menu waits for the user.
                        case WmLeftUp or WmLeftDouble or BalloonClicked:
                            if (clicked is { } open) Background.window.DispatcherQueue.TryEnqueue(() => open());
                            break;
                        case WmRightUp or WmContextMenu:
                            if (asked is { } menu) Background.window.DispatcherQueue.TryEnqueue(() => menu());
                            break;
                    }
                    return 0;
                }
                if (message == taskbarCreated && taskbarCreated != 0 && there)
                {
                    there = false;
                    Put();
                    return 0;
                }
            }
            catch (Exception failure)
            {
                // Nothing may leave towards Windows, which called this.
                Log.Write($"The icon in the notification area: {failure}");
            }
            return DefWindowProcW(window, message, wide, @long);
        }
    }
}
