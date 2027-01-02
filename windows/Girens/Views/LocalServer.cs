using Girens.Core;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Controls;
using Windows.Storage.Pickers;

namespace Girens.Views;

/// <summary>What the user chose for the server on this computer.</summary>
/// <param name="Username">Of who is to run a server that is set up now; null when only its settings change.</param>
/// <param name="Password">The password of that account.</param>
internal sealed record LocalServerAnswer(string? Username, string? Password, LocalServerSettings Settings);

/// <summary>What the questions about the server on this computer come down to, apart from how they are asked.</summary>
internal static class LocalServerChoices
{
    /// <summary>The fewest characters the server takes as a password.</summary>
    public const int ShortestPassword = 8;

    /// <summary>The kinds of library a folder is asked for, with the name the library gets.</summary>
    public static (string Kind, string Name)[] Kinds() =>
    [
        ("MOVIE", Texts.Get("local_films")),
        ("SHOW", Texts.Get("local_series")),
        ("MUSIC", Texts.Get("local_music")),
        ("BOOK", Texts.Get("local_books")),
        ("COMIC", Texts.Get("local_comics")),
        ("PHOTO", Texts.Get("local_photos")),
    ];

    /// <summary>
    /// The settings with the chosen folders put in: one library per kind
    /// that has folders. Libraries of kinds that are not asked for stay as
    /// they were, and so does the name of a library that exists.
    /// </summary>
    public static LocalServerSettings WithFolders(
        LocalServerSettings settings, IEnumerable<(string Kind, string Name, IReadOnlyList<string> Folders)> chosen)
    {
        var libraries = settings.Libraries.ToList();
        foreach (var (kind, name, folders) in chosen)
        {
            var existing = libraries.FindIndex(library => library.Kind == kind);
            if (existing >= 0 && folders.Count == 0) libraries.RemoveAt(existing);
            else if (existing >= 0) libraries[existing] = libraries[existing] with { Folders = folders.ToArray() };
            else if (folders.Count > 0) libraries.Add(new LocalLibrary(name, kind, folders.ToArray()));
        }
        return settings with { Libraries = libraries.ToArray() };
    }

    /// <summary>Whether the server would take this account: only what can work is sent.</summary>
    public static bool AccountFits(string username, string password, string repeated)
    {
        var name = username.Trim();
        return name.Length > 0
            && !name.Any(char.IsWhiteSpace)
            // Counted as the server counts them: a character outside the common ones is one, not two.
            && password.EnumerateRunes().Count() >= ShortestPassword
            && password == repeated;
    }
}

/// <summary>
/// The questions about the server on this computer: who runs it when it is
/// new, what it is called, who may reach it, where the media is and the key
/// for posters. With <c>existing</c> the settings of a server that runs
/// already, to change; without, the account of its administrator is asked too.
/// </summary>
internal sealed class LocalServerForm : StackPanel
{
    private readonly bool settingUp;
    private readonly LocalServerSettings settings;
    private readonly TextBox username = new() { Header = Texts.Get("local_username") };
    // Not kept anywhere: a password belongs nowhere but here.
    private readonly PasswordBox password = new() { Header = Texts.Get("password") };
    private readonly PasswordBox repeated = new() { Header = Texts.Get("local_password_again") };
    private readonly TextBox name = new() { Header = Texts.Get("local_name") };
    private readonly ToggleSwitch onNetwork = new() { OnContent = null, OffContent = null, MinWidth = 0 };
    private readonly TextBox tmdb = new() { Header = Texts.Get("local_tmdb_token") };
    private readonly List<Folders> folders = [];
    private bool busy;

    /// <summary>The button that sends the answers, for who wants to hold it back while something else runs.</summary>
    public Button Done { get; }

    public LocalServerForm(LocalServerSettings? existing, Action<LocalServerAnswer> done)
    {
        settingUp = existing == null;
        settings = existing ?? new LocalServerSettings(null, false, null, null, []);
        Spacing = 8;

        if (settingUp)
        {
            Children.Add(Heading(Texts.Get("local_account"), Texts.Get("local_account_about")));
            username.Text = Environment.UserName;
            Children.Add(username);
            Children.Add(password);
            Children.Add(repeated);
            username.TextChanged += (_, _) => Check();
            password.PasswordChanged += (_, _) => Check();
            repeated.PasswordChanged += (_, _) => Check();
        }

        Children.Add(Heading(Texts.Get("local_server"), null));
        name.Text = settings.Name ?? Environment.MachineName;
        Children.Add(name);
        onNetwork.IsOn = settings.OnNetwork;
        Ui.Name(onNetwork, Texts.Get("local_on_network"));
        Children.Add(SettingsView.Line(Glyph.Server, Texts.Get("local_on_network"), Texts.Get("local_on_network_about"), onNetwork));

        Children.Add(Heading(Texts.Get("local_media"), Texts.Get("local_media_about")));
        foreach (var (kind, title) in LocalServerChoices.Kinds())
        {
            var chosen = settings.Libraries.FirstOrDefault(library => library.Kind == kind)?.Folders ?? [];
            var one = new Folders(kind, title, chosen);
            folders.Add(one);
            Children.Add(one);
        }

        Children.Add(Heading(Texts.Get("local_artwork"), Texts.Get("local_artwork_about")));
        tmdb.Text = settings.TmdbApiKey ?? "";
        Children.Add(tmdb);
        var site = Ui.Link("themoviedb.org", () => MainWindow.OpenBrowser("https://www.themoviedb.org/settings/api"));
        Children.Add(site);

        Done = Ui.Button(Texts.Get(settingUp ? "local_set_up" : "save"), () => done(Answer()), accent: true);
        Done.HorizontalAlignment = HorizontalAlignment.Stretch;
        Done.Margin = new Thickness(0, 12, 0, 0);
        Children.Add(Done);
        Check();
    }

    /// <summary>Whether something runs that the answers have to wait for.</summary>
    public bool Busy
    {
        get => busy;
        set
        {
            busy = value;
            Check();
        }
    }

    private static StackPanel Heading(string title, string? about)
    {
        var heading = Ui.Column(2, Ui.Text(title, "BodyStrong"));
        if (about != null) heading.Children.Add(Ui.Text(about, "Caption", dim: true));
        heading.Margin = new Thickness(2, 14, 0, 4);
        return heading;
    }

    private void Check()
    {
        Done.IsEnabled = !busy
            && (!settingUp || LocalServerChoices.AccountFits(username.Text, password.Password, repeated.Password));
    }

    private LocalServerAnswer Answer()
    {
        var chosen = folders.Select(one => (one.Kind, one.Title, (IReadOnlyList<string>)one.Chosen));
        var called = name.Text.Trim();
        var key = tmdb.Text.Trim();
        var answered = LocalServerChoices.WithFolders(settings, chosen) with
        {
            Name = called.Length > 0 ? called : null,
            OnNetwork = onNetwork.IsOn,
            // Where the other devices sign in, which the server tells them itself.
            Address = onNetwork.IsOn ? Hub.Bridge.LocalServerNetworkAddress() : null,
            TmdbApiKey = key.Length > 0 ? key : null,
        };
        return settingUp
            ? new LocalServerAnswer(username.Text.Trim(), password.Password, answered)
            : new LocalServerAnswer(null, null, answered);
    }

    /// <summary>One kind of media: the folders chosen for it, and the lines that show them.</summary>
    private sealed class Folders : StackPanel
    {
        public string Kind { get; }
        public string Title { get; }
        public List<string> Chosen { get; }
        private readonly TextBlock about = Ui.Text("", "Caption", dim: true, wrap: false);
        private readonly StackPanel lines = new() { Spacing = 2 };

        public Folders(string kind, string title, IEnumerable<string> chosen)
        {
            Kind = kind;
            Title = title;
            Chosen = chosen.ToList();
            Spacing = 2;
            var add = PlayerParts.IconButton("\uE8F4", Texts.Get("local_add_folder"), Choose);
            ToolTipService.SetToolTip(add, Texts.Get("local_add_folder"));
            Children.Add(Ui.Card(
                Ui.Column(6, Ui.Across(0, 16, Ui.Column(2, Ui.Text(title), about), add), lines),
                new Thickness(16, 10, 8, 10)));
            Show();
        }

        private async void Choose()
        {
            var picker = new FolderPicker { SuggestedStartLocation = PickerLocationId.ComputerFolder };
            picker.FileTypeFilter.Add("*");
            WinRT.Interop.InitializeWithWindow.Initialize(picker, WinRT.Interop.WindowNative.GetWindowHandle(App.Window));
            if (await picker.PickSingleFolderAsync() is not { } folder || Chosen.Contains(folder.Path)) return;
            Chosen.Add(folder.Path);
            Show();
        }

        /// <summary>Shows the folders as they are chosen now.</summary>
        private void Show()
        {
            about.Text = Chosen.Count switch
            {
                0 => Texts.Get("local_no_folder"),
                1 => Chosen[0],
                var count => Texts.Plural("local_folders", count),
            };
            lines.Children.Clear();
            lines.Visibility = Chosen.Count > 0 ? Visibility.Visible : Visibility.Collapsed;
            foreach (var path in Chosen.ToList())
            {
                var remove = PlayerParts.IconButton(Glyph.Delete, Texts.Get("local_remove_folder"), () =>
                {
                    Chosen.Remove(path);
                    Show();
                }, 12);
                ToolTipService.SetToolTip(remove, Texts.Get("local_remove_folder"));
                lines.Children.Add(Ui.Across(0, 8, Ui.Text(path, "Caption", wrap: false), remove));
            }
        }
    }
}

/// <summary>Where this computer stands with the server it lends its processor to, in words.</summary>
internal static class Helping
{
    public static string Text(HelperStanding standing) => Texts.Get(standing switch
    {
        HelperStanding.Starting => "helper_starting",
        HelperStanding.Waiting => "helper_waiting",
        HelperStanding.Ready => "helper_ready",
        HelperStanding.Working => "helper_working",
        HelperStanding.Unreachable => "helper_unreachable",
        HelperStanding.Removed => "helper_removed",
        _ => "helper_not_added",
    });

    /// <summary>Whether the switch is on with this standing: the computer is part of the cluster, or asked to be.</summary>
    public static bool Added(HelperStanding standing) => standing is not (HelperStanding.NotAdded or HelperStanding.Removed);

    /// <summary>
    /// The line to lend the server this computer for converting video: a
    /// switch, and under its name where the computer stands, which changes
    /// by what happens at the server.
    /// </summary>
    public static async Task<Border> Line(AppModel model)
    {
        var bridge = Hub.Bridge;
        var standing = await AppModel.Or(() => bridge.HelperStanding(), HelperStanding.NotAdded);
        var about = Ui.Text(Text(standing), "Caption", dim: true);
        var help = new ToggleSwitch { IsOn = Added(standing), OnContent = null, OffContent = null, MinWidth = 0 };
        Ui.Name(help, Texts.Get("helper_help"));
        var line = Ui.Card(
            Ui.Across(1, 16, Ui.Icon("\uE950", 18), Ui.Column(2, Ui.Text(Texts.Get("helper_help")), about), help),
            new Thickness(16, 14, 16, 14));

        // Set while the code below puts the switch back, so that doing so is
        // not taken for the wish of the user.
        var ours = false;
        help.Toggled += async (_, _) =>
        {
            if (ours) return;
            var wanted = help.IsOn;
            help.IsEnabled = false;
            try
            {
                if (wanted) await bridge.HelpTranscode();
                else await bridge.StopHelpingTranscode();
            }
            catch (BridgeException err)
            {
                Log.Write($"{err.GetType().Name}: {err.Message}");
                model.Say(Texts.Get(wanted ? "helper_add_failed" : "helper_remove_failed"));
                ours = true;
                help.IsOn = !wanted;
                ours = false;
            }
            about.Text = Text(await AppModel.Or(() => bridge.HelperStanding(), HelperStanding.NotAdded));
            help.IsEnabled = true;
        };

        // Looked at every two seconds, for as long as the line is there.
        var timer = line.DispatcherQueue.CreateTimer();
        timer.Interval = TimeSpan.FromSeconds(2);
        timer.Tick += async (_, _) =>
        {
            if (!help.IsEnabled) return;
            var now = await AppModel.Or(() => bridge.HelperStanding(), HelperStanding.NotAdded);
            if (help.IsEnabled) about.Text = Text(now);
        };
        line.Loaded += (_, _) => timer.Start();
        line.Unloaded += (_, _) => timer.Stop();
        return line;
    }
}
