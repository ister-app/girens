using System.ComponentModel;
using System.Runtime.CompilerServices;
using Girens.Core;
using Microsoft.UI.Dispatching;

namespace Girens;

/// <summary>Where the app is between starting and showing a server.</summary>
internal abstract record Stage
{
    public sealed record Starting : Stage;
    public sealed record SignIn : Stage;
    /// <summary>Signing in through the browser; <c>Plex</c> tells where.</summary>
    public sealed record Waiting(BrowserLogin Login, bool Plex) : Stage;
    public sealed record ChooseServer(ServerChoice[] Choices) : Stage;
    /// <summary>The servers that are signed in on this computer, to choose from.</summary>
    public sealed record Servers : Stage;
    /// <summary>What is kept on this computer, without a server.</summary>
    public sealed record Offline : Stage;
    public sealed record Connected(ServerInfo Server) : Stage;
}

/// <summary>The steps of adding a server: its kind first, then the sign-in that kind has.</summary>
internal enum SignInStep { Choose, Plex, Ister, Jellyfin, Local }

/// <summary>What the side bar leads to; each has pages of its own above it.</summary>
internal abstract record Place
{
    public sealed record Home : Place;
    public sealed record Search : Place;
    public sealed record Library(Section Section) : Place;
    public sealed record Photos : Place;
    public sealed record Comics(ComicLibrary Shelf) : Place;
    public sealed record Playlists : Place;
    public sealed record Downloads : Place;
    public sealed record Settings : Place;
    public sealed record NowPlaying : Place;
    /// <summary>What who runs the server does; <c>Part</c> is the part to open on.</summary>
    public sealed record Admin(string? Part = null) : Place;
}

/// <summary>A page above the first one of a place.</summary>
internal abstract record Page
{
    public sealed record Details(Item Item) : Page;
    /// <summary>Some of the photos: an album, a folder, a place, the favourites or the trash.</summary>
    public sealed record Photos(string Title, PhotoFilter Filter, PhotoAlbum? Album = null) : Page;
    /// <summary>A series of comics with its volumes.</summary>
    public sealed record Series(ComicSeries Comic) : Page;
    public sealed record Settings(string Part) : Page;
    /// <summary>What went wrong on the server; on the file of an item, or on one of its parts.</summary>
    public sealed record Diagnostics(string? Item = null, string? Part = null) : Page;
    /// <summary>What fits a view the user keeps, of the library it was opened from.</summary>
    public sealed record SavedView(Section Section, Core.SavedView View) : Page;
}

/// <summary>How far the files are that go into a library; <c>Ended</c> says how it went once it is over.</summary>
internal sealed record LibraryUpload(string Text, double Part, string? Ended = null);

/// <summary>What plays, as the pages show it.</summary>
/// <summary>A book that is open to read, and the file of it that is read.</summary>
internal sealed record Reading(BookInfo Book, BookFile File);

/// <summary>Photos to look at one by one, the one to begin at, and the album they are shown from.</summary>
internal sealed record PhotoViewer(IReadOnlyList<Photo> Photos, int Index, PhotoAlbum? Album = null);

internal sealed record Playing(
    Item Item,
    bool Video,
    bool Loading,
    bool Paused = false,
    long PositionMs = 0,
    Skippable? Skippable = null);

/// <summary>Something that tells who shows it when it changes.</summary>
internal abstract class Observable : INotifyPropertyChanged
{
    public event PropertyChangedEventHandler? PropertyChanged;

    protected bool Set<T>(ref T field, T value, [CallerMemberName] string name = "")
    {
        if (EqualityComparer<T>.Default.Equals(field, value)) return false;
        field = value;
        Changed(name);
        return true;
    }

    protected void Changed([CallerMemberName] string name = "") =>
        PropertyChanged?.Invoke(this, new PropertyChangedEventArgs(name));

    /// <summary>Does <paramref name="work"/> now and whenever one of the named properties changes; dispose to end that.</summary>
    public IDisposable Watch(Action work, params string[] names)
    {
        void Heard(object? sender, PropertyChangedEventArgs change)
        {
            if (names.Length == 0 || names.Contains(change.PropertyName)) work();
        }
        PropertyChanged += Heard;
        work();
        return new Ended(() => PropertyChanged -= Heard);
    }

    private sealed class Ended(Action end) : IDisposable
    {
        public void Dispose() => end();
    }
}

/// <summary>What the windows show: where the app is, what plays, and what the user asks of the core.</summary>
internal sealed class AppModel : Observable
{
    /// <summary>How near its end an item is when stopping there counts as having played it out.</summary>
    private const long EndingMs = 8000;

    private readonly DispatcherQueue ui;
    private static Bridge Bridge => Hub.Bridge;

    public AppModel(DispatcherQueue ui)
    {
        this.ui = ui;
        Hub.Heard += @event => ui.TryEnqueue(() => _ = Hear(@event));
    }

    private Stage stage = new Stage.Starting();
    public Stage Stage { get => stage; private set => Set(ref stage, value); }

    private bool busy;
    /// <summary>Something is being asked of the server for the whole window.</summary>
    public bool Busy { get => busy; private set => Set(ref busy, value); }

    private IReadOnlyList<Account> accounts = [];
    /// <summary>The servers that are signed in, as the overview lists them.</summary>
    public IReadOnlyList<Account> Accounts { get => accounts; private set => Set(ref accounts, value); }

    /// <summary>Whether each of them answers; absent while that is being asked.</summary>
    public Dictionary<string, bool> Reachable { get; } = new();

    /// <summary>The server that is connected, also while the overview is in front.</summary>
    private Stage.Connected? connectedTo;

    private Place place = new Place.Home();
    public Place Place { get => place; private set => Set(ref place, value); }

    /// <summary>The pages above the first one of the place that shows.</summary>
    public List<Page> Pages { get; } = [];

    private IReadOnlyList<Section> sections = [];
    /// <summary>The libraries of the server.</summary>
    public IReadOnlyList<Section> Sections { get => sections; private set => Set(ref sections, value); }

    private string query = "";
    /// <summary>What is being searched for.</summary>
    public string Query { get => query; set => Set(ref query, value); }

    private Playing? playing;
    public Playing? Playing { get => playing; private set => Set(ref playing, value); }

    private PlayerState? player;
    /// <summary>The player with its queue and streams, renewed when they change.</summary>
    public PlayerState? Player { get => player; private set => Set(ref player, value); }

    private bool repeat;
    public bool Repeat { get => repeat; private set => Set(ref repeat, value); }

    private double speed = 1.0;
    public double Speed { get => speed; private set => Set(ref speed, value); }

    private SubtitlePictures? subtitles;
    public SubtitlePictures? Subtitles { get => subtitles; private set => Set(ref subtitles, value); }

    private PhotoConfig? photoConfig;
    /// <summary>Whether the server has photos, and what goes with them.</summary>
    public PhotoConfig? PhotoConfig { get => photoConfig; private set => Set(ref photoConfig, value); }

    private IReadOnlyList<ComicLibrary> comicLibraries = [];
    public IReadOnlyList<ComicLibrary> ComicLibraries { get => comicLibraries; private set => Set(ref comicLibraries, value); }

    private Item? ended;
    /// <summary>The last of a queue of music that ran out: what to suggest more after.</summary>
    public Item? Ended { get => ended; set => Set(ref ended, value); }

    private RemoteState? remote;
    /// <summary>What plays elsewhere and which other players there are.</summary>
    public RemoteState? Remote { get => remote; private set => Set(ref remote, value); }

    private bool downloading;
    public bool Downloading { get => downloading; private set => Set(ref downloading, value); }

    /// <summary>How far the copy of each item is, from 0 to 1; absent when not known.</summary>
    public Dictionary<string, double> DownloadProgress { get; } = new();

    private int downloadsVersion;
    /// <summary>Counts up when what is kept on this computer changed.</summary>
    public int DownloadsVersion { get => downloadsVersion; private set => Set(ref downloadsVersion, value); }

    private bool playerOpen;
    /// <summary>Whether the player fills the window.</summary>
    public bool PlayerOpen { get => playerOpen; set => Set(ref playerOpen, value); }

    private Item? asksResume;
    /// <summary>An item that was partly watched and asks where to start.</summary>
    public Item? AsksResume { get => asksResume; private set => Set(ref asksResume, value); }

    private int homeVersion;
    /// <summary>Counts up when what the start page shows may have changed.</summary>
    public int HomeVersion { get => homeVersion; private set => Set(ref homeVersion, value); }

    private SignInStep signInStep = SignInStep.Choose;
    /// <summary>How far adding a server is: choosing its kind, or signing in to one.</summary>
    public SignInStep SignInStep { get => signInStep; set => Set(ref signInStep, value); }

    /// <summary>The address and the name of a Jellyfin account whose session ran out, to sign in again.</summary>
    public (string Address, string Name)? JellyfinAgain { get; private set; }

    private string? jellyfinCode;
    /// <summary>The code of a Jellyfin server that waits to be approved on another device.</summary>
    public string? JellyfinCode { get => jellyfinCode; private set => Set(ref jellyfinCode, value); }

    /// <summary>Sentences for the user.</summary>
    public event Action<string>? Message;

    /// <summary>Pages to open in the browser.</summary>
    public event Action<string>? Browse;

    /// <summary>The pages above the place, or the place itself, changed.</summary>
    public event Action? Navigated;

    /// <summary>The mpv that plays was made; its handle is what draws the picture.</summary>
    public event Action<ulong>? MpvCreated;

    /// <summary>The handle of that mpv; 0 until something played.</summary>
    public ulong Mpv { get; private set; }

    private CancellationTokenSource? login;

    /// <summary>Whether the last start ended on a server that did not answer, rather than on one that refused.</summary>
    private bool unreachable;

    public void Say(string text)
    {
        if (!string.IsNullOrWhiteSpace(text)) Message?.Invoke(text);
    }

    /// <summary>Does <paramref name="work"/>, and tells the user when it fails.</summary>
    public async void Act(Func<Task> work) => await Guarded(work);

    public async Task<bool> Guarded(Func<Task> work)
    {
        try
        {
            await work();
            return true;
        }
        catch (OperationCanceledException)
        {
            return false;
        }
        catch (BridgeException err)
        {
            Log.Write($"{err.GetType().Name}: {err.Message}");
            Say(err.Message);
            return false;
        }
    }

    /// <summary>What <paramref name="ask"/> answers, or <paramref name="otherwise"/> when the core refuses.</summary>
    public static async Task<T> Or<T>(Func<Task<T>> ask, T otherwise)
    {
        try
        {
            return await ask();
        }
        catch (BridgeException)
        {
            return otherwise;
        }
    }

    public async void Begin() => await Start();

    private async Task Start()
    {
        unreachable = false;
        try
        {
            await Bridge.Prepare();
            await LoadAccounts();
            if (!Accounts.Any(account => account.Active))
            {
                Stage = Accounts.Count == 0 ? new Stage.SignIn() : new Stage.Servers();
                return;
            }
            await Bridge.RestoreAccount();
            if (await Bridge.ConnectStoredServer())
            {
                await Connected();
                return;
            }
        }
        catch (BridgeException.Network err)
        {
            Say(err.Message);
            unreachable = true;
            ToOverview();
            return;
        }
        catch (BridgeException)
        {
            // Choosing or signing in again is what is left.
        }
        await ChooseOrSignIn();
    }

    private async Task LoadAccounts()
    {
        Accounts = await Or(async () => (IReadOnlyList<Account>)await Bridge.Accounts(), []);
    }

    /// <summary>Asks each server whether it answers, for the overview.</summary>
    private void CheckReachable()
    {
        Reachable.Clear();
        Changed(nameof(Reachable));
        foreach (var account in Accounts)
        {
            Act(async () =>
            {
                Reachable[account.Id] = await Or(() => Bridge.AccountReachable(account.Id), false);
                Changed(nameof(Reachable));
            });
        }
    }

    /// <summary>To the overview of the servers; what is connected stays so.</summary>
    public async void ToOverview()
    {
        await LoadAccounts();
        Stage = Accounts.Count == 0 ? new Stage.SignIn() : new Stage.Servers();
        CheckReachable();
    }

    /// <summary>Where going back from the overview or from adding a server leads.</summary>
    private Stage? BehindOverview => Stage switch
    {
        Stage.Servers => connectedTo,
        Stage.SignIn when SignInStep != SignInStep.Choose => new Stage.SignIn(),
        Stage.SignIn when Accounts.Count > 0 => new Stage.Servers(),
        Stage.ChooseServer => connectedTo ?? (Accounts.Count > 1 ? new Stage.Servers() : (Stage?)null),
        _ => null,
    };

    public bool CanLeaveOverview => BehindOverview != null;

    /// <summary>Away from the overview or from adding a server, to where one was.</summary>
    public void LeaveOverview()
    {
        // From signing in to one kind of server back to choosing the kind.
        if (Stage is Stage.SignIn && SignInStep != SignInStep.Choose)
        {
            SignInStep = SignInStep.Choose;
            return;
        }
        if (BehindOverview is { } behind) Stage = behind;
    }

    /// <summary>The name of the server that is connected, for the overview.</summary>
    public string? ConnectedName => connectedTo?.Server.Name;

    public void AddServer()
    {
        SignInStep = SignInStep.Choose;
        Stage = new Stage.SignIn();
    }

    /// <summary>To what is kept on this computer, for when no server answers.</summary>
    public void ToOffline() => Stage = new Stage.Offline();

    /// <summary>Opens one of the servers of the overview.</summary>
    public async void OpenAccount(Account account)
    {
        if (account.Active && connectedTo != null)
        {
            Stage = connectedTo;
            return;
        }
        Stage = new Stage.Starting();
        Forget();
        await Guarded(() => Bridge.SwitchAccount(account.Id));
        await Start();
        // An Ister server that answers but lets nobody in: the sign-in to
        // it ran out, and signing in again is what opens it.
        if (Stage is Stage.Servers && !unreachable && account.Kind == AccountKind.Ister && account.ServerUrl is { } address)
        {
            SignInIster(address);
        }
        // A Jellyfin server that no longer takes the session: its address
        // and the name are filled in to sign in again.
        if (Stage is Stage.Servers && !unreachable && account.Kind == AccountKind.Jellyfin && account.ServerUrl is { } jellyfin)
        {
            JellyfinAgain = (jellyfin, account.Name);
            signInStep = SignInStep.Jellyfin;
            Stage = new Stage.SignIn();
        }
    }

    /// <summary>Forgets a server and its sign-in on this computer.</summary>
    public async void RemoveAccount(Account account)
    {
        if (account.Active) Forget();
        await Guarded(() => Bridge.RemoveAccount(account.Id));
        ToOverview();
    }

    /// <summary>Nothing is connected any more, or is about not to be.</summary>
    private void Forget()
    {
        connectedTo = null;
        Playing = null;
        PlayerOpen = false;
        Reading = null;
        Viewer = null;
        Sections = [];
        Query = "";
        views.Clear();
        sorts.Clear();
        Pages.Clear();
        Place = new Place.Home();
        Navigated?.Invoke();
    }

    private async Task ChooseOrSignIn()
    {
        var servers = await Or(() => Bridge.Servers(), []);
        await LoadAccounts();
        if (servers.Length == 1)
        {
            Connect(servers[0].Id);
            return;
        }
        Stage = servers.Length > 0 ? new Stage.ChooseServer(servers)
            : Accounts.Count > 0 ? new Stage.Servers()
            : new Stage.SignIn();
        if (Stage is Stage.Servers) CheckReachable();
    }

    private async Task Connected()
    {
        var server = await Or(() => Bridge.Server(), null);
        if (server == null)
        {
            await ChooseOrSignIn();
            return;
        }
        Pictures.Forget();
        Forget();
        await LoadAccounts();
        var now = new Stage.Connected(server);
        connectedTo = now;
        // Before the window shows the server: the side bar lists these.
        Sections = await Or(async () => (IReadOnlyList<Section>)await Bridge.Sections(), []);
        ComicLibraries = await Or(async () => (IReadOnlyList<ComicLibrary>)await Bridge.ComicLibraries(), []);
        PhotoConfig = await Or<PhotoConfig?>(async () => await Bridge.PhotoConfig(), null);
        Stage = now;
        HomeVersion++;
        await RefreshPlayer();
        await RefreshRemote();
        Downloading = await Or(() => Bridge.DownloadsBusy(), false);
        // A computer that was added to this cluster goes on transcoding for it.
        await Or(async () =>
        {
            await Bridge.ResumeHelpingTranscode();
            return true;
        }, false);
    }

    /// <summary>Whether the server lets the user keep copies on this computer.</summary>
    public bool CanDownload => connectedTo?.Server.CanDownload == true;

    /// <summary>Whether the server keeps playlists that hold whatever fits their rules.</summary>
    public bool CanSmartPlaylists => connectedTo?.Server.CanSmartPlaylists == true;

    /// <summary>The account whose server is connected.</summary>
    public Account? Account => Accounts.FirstOrDefault(account => account.Active);

    public async void Connect(string server)
    {
        Busy = true;
        var done = await Guarded(() => Bridge.ConnectServer(server));
        Busy = false;
        if (done) await Connected();
    }

    public async void SignInPlex()
    {
        var waiting = new CancellationTokenSource();
        login = waiting;
        await Guarded(async () =>
        {
            var started = await Bridge.StartPlexLogin();
            Stage = new Stage.Waiting(started, Plex: true);
            Browse?.Invoke(started.Url);
            while (!await Bridge.FinishPlexLogin())
            {
                await Task.Delay(2000, waiting.Token);
            }
            waiting.Token.ThrowIfCancellationRequested();
            await ChooseOrSignIn();
        });
        if (Stage is Stage.Waiting && !waiting.IsCancellationRequested) Stage = new Stage.SignIn();
    }

    /// <summary>Signs in at plex.tv without the browser; <paramref name="code"/> is empty without two-factor authentication.</summary>
    public async void SignInPlexPassword(string name, string password, string code)
    {
        Busy = true;
        var done = await Guarded(() => Bridge.PlexPasswordLogin(name.Trim(), password, code.Trim()));
        Busy = false;
        if (done) await ChooseOrSignIn();
    }

    /// <summary>Connects to a Plex server by its address and a token, without a plex.tv account.</summary>
    public async void ConnectPlexServer(string url, string token)
    {
        Busy = true;
        var done = await Guarded(() => Bridge.ConnectUrl(url.Trim(), token.Trim()));
        Busy = false;
        if (done) await Connected();
    }

    /// <summary>The name of the Ister server at <paramref name="address"/>, or null when none answers there.</summary>
    public Task<string?> FindIster(string address) => Or<string?>(async () => await Bridge.FindIster(address.Trim()), null);

    /// <summary>Whether this app came with a server to run on this computer: whether to offer "I have no server".</summary>
    public bool HasLocalServer => Bridge.HasLocalServer();

    private string? working;

    /// <summary>What takes a while right now, in words, for the page that waits for it.</summary>
    public string? Working { get => working; private set => Set(ref working, value); }

    /// <summary>
    /// Starts the server that came with the app on this computer. A new one
    /// goes on to the questions it is set up with; one that was set up
    /// before is signed in to like any other.
    /// </summary>
    public async void StartLocalServer()
    {
        if (Busy) return;
        Busy = true;
        Working = Texts.Get("local_starting");
        LocalServer? started = null;
        try
        {
            started = await Bridge.StartLocalServer();
        }
        catch (BridgeException err)
        {
            // What the server says is wrong is written for the user; the
            // rest is in the log of the server, which the message ends with.
            Log.Write($"{err.GetType().Name}: {err.Message}");
            Say(Texts.Get("local_not_started", err.Message));
        }
        Working = null;
        Busy = false;
        // The user went elsewhere while it started: the server runs, and is there when asked for again.
        if (started == null || Stage is not Stage.SignIn || SignInStep != SignInStep.Choose) return;
        if (started.NeedsSetup) SignInStep = SignInStep.Local;
        else SignInIster(started.Address);
    }

    /// <summary>Makes the account that runs the new server on this computer, and gives the server what was chosen for it.</summary>
    public async void SetUpLocalServer(string username, string password, LocalServerSettings settings)
    {
        if (Busy) return;
        Busy = true;
        Working = Texts.Get("local_setting_up");
        var done = false;
        try
        {
            await Bridge.SetUpLocalServer(username, password, "");
            done = true;
        }
        catch (BridgeException err)
        {
            Log.Write($"{err.GetType().Name}: {err.Message}");
            Say(Texts.Get("local_not_started", err.Message));
        }
        if (done)
        {
            // The account is there now; settings that are refused can be put
            // right from the settings, so they do not undo the sign-in.
            try
            {
                await Bridge.SaveLocalServerSettings(settings);
            }
            catch (BridgeException err)
            {
                Log.Write($"{err.GetType().Name}: {err.Message}");
                Say($"{Texts.Get("local_settings_refused")}: {err.Message}");
            }
        }
        Working = null;
        Busy = false;
        if (done) await Connected();
    }

    public async void SignInIster(string address)
    {
        var waiting = new CancellationTokenSource();
        login = waiting;
        Busy = true;
        await Guarded(async () =>
        {
            var started = await Bridge.StartIsterLogin(address.Trim());
            Busy = false;
            Stage = new Stage.Waiting(started, Plex: false);
            Browse?.Invoke(started.Url);
            await Bridge.FinishIsterLogin();
            if (waiting.IsCancellationRequested) return;
            await Connected();
        });
        Busy = false;
        if (Stage is Stage.Waiting && !waiting.IsCancellationRequested) Stage = new Stage.SignIn();
    }

    /// <summary>The Jellyfin server at <paramref name="address"/>, or null when none answers there.</summary>
    public Task<JellyfinFound?> FindJellyfin(string address) =>
        Or<JellyfinFound?>(async () => await Bridge.FindJellyfin(address.Trim()), null);

    public async void SignInJellyfin(string address, string name, string password)
    {
        Busy = true;
        var done = false;
        try
        {
            await Bridge.JellyfinLogin(address.Trim(), name.Trim(), password);
            done = true;
        }
        catch (BridgeException.Unauthorized)
        {
            Say(Texts.Get("jellyfin_refused"));
        }
        catch (BridgeException err)
        {
            Log.Write($"{err.GetType().Name}: {err.Message}");
            Say(err.Message);
        }
        Busy = false;
        if (!done) return;
        JellyfinAgain = null;
        await Connected();
    }

    /// <summary>Signs in with a code (Quick Connect), which is shown until it was approved elsewhere.</summary>
    public async void SignInJellyfinCode(string address)
    {
        var waiting = new CancellationTokenSource();
        login = waiting;
        Busy = true;
        await Guarded(async () =>
        {
            JellyfinCode = await Bridge.StartJellyfinCode(address.Trim());
            Busy = false;
            while (!await Bridge.FinishJellyfinCode())
            {
                await Task.Delay(2000, waiting.Token);
            }
            waiting.Token.ThrowIfCancellationRequested();
            JellyfinCode = null;
            JellyfinAgain = null;
            await Connected();
        });
        if (login != waiting) return;
        Busy = false;
        JellyfinCode = null;
    }

    public void CancelJellyfinCode()
    {
        login?.Cancel();
        login = null;
        JellyfinCode = null;
        Busy = false;
        Act(() => Bridge.CancelLogin());
    }

    public void CancelSignIn()
    {
        login?.Cancel();
        Stage = new Stage.SignIn();
        Act(() => Bridge.CancelLogin());
    }

    /// <summary>To the list of servers of the account, to use another.</summary>
    public async void OtherServer()
    {
        var servers = await Or(() => Bridge.Servers(), []);
        if (servers.Length > 0) Stage = new Stage.ChooseServer(servers);
    }

    public void SignOut()
    {
        if (Account is { } account) RemoveAccount(account);
    }

    /// <summary>Something on the server changed that pages show.</summary>
    public void ServerChanged() => HomeVersion++;

    public void Open(Page page)
    {
        // A chapter stands for its book, which is what it opens: a book is
        // taken as a whole.
        if (page is Page.Details { Item: { ParentId: { } book } chapter } && chapter.Id.StartsWith("chapter-"))
        {
            OpenItem(book);
            return;
        }
        Pages.Add(page);
        Navigated?.Invoke();
    }

    /// <summary>Goes on as another profile of the Plex Home; false when it was refused, as for a wrong PIN.</summary>
    public async Task<bool> SwitchProfile(string id, string? pin)
    {
        if (!await Guarded(() => Bridge.SwitchProfile(id, pin))) return false;
        await Connected();
        return true;
    }

    private bool fill;
    /// <summary>Whether the picture fills the screen, losing what does not fit.</summary>
    public bool Fill { get => fill; private set => Set(ref fill, value); }

    public void ToggleFill()
    {
        Fill = !Fill;
        Act(() => Bridge.SetVideoFill(Fill));
    }

    /// <summary>To the page of an item known by its id only, as a link in a line names it.</summary>
    public void OpenItem(string id) => Act(async () =>
    {
        var item = await Hub.Bridge.Item(id);
        PlayerOpen = false;
        Open(new Page.Details(item));
    });

    /// <summary>To a place of the side bar; to its first page when it is showing already.</summary>
    public void Go(Place to)
    {
        Pages.Clear();
        place = to;
        Changed(nameof(Place));
        Navigated?.Invoke();
    }

    private int libraryVersion;
    /// <summary>Counts up when a library is to ask the server again.</summary>
    public int LibraryVersion { get => libraryVersion; private set => Set(ref libraryVersion, value); }

    public void RefreshLibrary() => LibraryVersion++;

    /// <summary>What each library is browsed by, by its uuid; asked when shown.</summary>
    private readonly Dictionary<string, Kind> views = new();

    /// <summary>The order each library is browsed in, by its uuid and what it is browsed by; asked when shown.</summary>
    private readonly Dictionary<(string, Kind?), string> sorts = new();

    /// <summary>
    /// The kind of items a library is browsed by, when that is not what it
    /// holds itself: the albums or tracks of music, the episodes of series.
    /// </summary>
    public Kind? BrowsedBy(Section section) =>
        views.TryGetValue(section.Uuid, out var kind) && kind != section.Kind && section.Kinds.Contains(kind) ? kind : null;

    /// <summary>Browses a library by another kind of items, and remembers that.</summary>
    public void BrowseBy(Section section, Kind kind)
    {
        views[section.Uuid] = kind;
        Act(() => Bridge.SetSectionView(section.Uuid, kind != section.Kind ? kind : null));
    }

    /// <summary>The order a library is in, for what it is browsed by now.</summary>
    public string? SortOf(Section section) => sorts.GetValueOrDefault((section.Uuid, BrowsedBy(section)));

    /// <summary>Browses a library in another order, and remembers that.</summary>
    public void Sort(Section section, string sort)
    {
        var of = BrowsedBy(section);
        sorts[(section.Uuid, of)] = sort;
        Act(() => Bridge.SetSectionSort(section.Uuid, of, sort));
    }

    /// <summary>Finds out what a library was browsed by last, and in which order.</summary>
    public async Task RecallView(Section section)
    {
        try
        {
            var kind = views.TryGetValue(section.Uuid, out var known) ? known : await Bridge.SectionView(section.Uuid) ?? section.Kind;
            Kind? of = kind != section.Kind ? kind : null;
            if (!sorts.ContainsKey((section.Uuid, of)) && await Bridge.SectionSort(section.Uuid, of) is { } sort)
            {
                sorts[(section.Uuid, of)] = sort;
            }
            views.TryAdd(section.Uuid, kind);
        }
        catch (BridgeException)
        {
            // As the server has it then.
            views.TryAdd(section.Uuid, section.Kind);
        }
    }

    public void Shuffle(Section section)
    {
        Act(() => Bridge.PlaySection(section.Id, BrowsedBy(section), SortOf(section), true));
    }

    /// <summary>Changes what the server holds (a playlist, say) and has the pages ask again.</summary>
    public void Change(Func<Task> work)
    {
        Act(async () =>
        {
            await work();
            HomeVersion++;
        });
    }

    /// <summary>Keeps an item on this computer, or no longer.</summary>
    /// <remarks>With <paramref name="next"/>, only so many episodes from where the user is, which make room as they are watched.</remarks>
    /// <remarks>A video is converted to <paramref name="height"/> when one is given; else the file is kept as it is.</remarks>
    public void Keep(Item item, bool keep, uint? next = null, uint? height = null)
    {
        Act(async () =>
        {
            if (keep) await Bridge.Keep(new Kept(item.Id, Converted: height != null, OnlyUnwatched: next != null, MaxItems: next, Height: height));
            else await Bridge.StopKeeping(item.Id);
            await Bridge.RunDownloads();
            DownloadsVersion++;
        });
    }

    /// <summary>Has the page of <paramref name="item"/> show its new name.</summary>
    public void Renamed(Item item, string name)
    {
        var at = Pages.FindLastIndex(page => page is Page.Details details && details.Item.Id == item.Id);
        if (at < 0) return;
        Pages[at] = new Page.Details(item with { Title = name });
        Navigated?.Invoke();
    }

    /// <summary>Whether there is something to go back to within the server.</summary>
    /// <summary>The minutes and the counts of items a sleep timer is offered with.</summary>
    public static readonly int[] SleepMinutes = [15, 30, 45, 60, 90];
    public static readonly int[] SleepCounts = [1, 2, 3, 5];

    /// <summary>When the sleep timer pauses playback; null when it counts no minutes.</summary>
    public DateTime? SleepAt { get => sleepAt; private set => Set(ref sleepAt, value); }
    private DateTime? sleepAt;

    /// <summary>After how many more items the sleep timer pauses, the one that plays among them; null when it counts none.</summary>
    public int? SleepItems { get => sleepItems; private set => Set(ref sleepItems, value); }
    private int? sleepItems;

    public bool Sleeps => SleepAt != null || SleepItems != null;

    /// <summary>The item that began to play last, to count the ones that follow it.</summary>
    private string? started;
    private int sleepRun;

    /// <summary>Pauses what plays after so many minutes; null lets it play on.</summary>
    public async void SleepIn(int? minutes)
    {
        var mine = ++sleepRun;
        SleepItems = null;
        SleepAt = minutes is { } some ? DateTime.Now.AddMinutes(some) : null;
        if (minutes is not { } wait) return;
        await Task.Delay(TimeSpan.FromMinutes(wait));
        if (mine != sleepRun) return;
        SleepAt = null;
        await Guarded(() => Bridge.Pause());
    }

    /// <summary>Pauses once so many items have played, the one that plays among them; null lets it play on.</summary>
    public void SleepAfter(int? items)
    {
        SleepIn(null);
        SleepItems = items;
    }

    /// <summary>Starts the timer as the user set it for the night, when it is night and none runs.</summary>
    private async void SleepByItself()
    {
        if (Sleeps) return;
        async Task<int> Number(string key, int otherwise) =>
            int.TryParse(await Or(() => Bridge.Setting(key), ""), out var value) ? value : otherwise;
        if (await Or(() => Bridge.Setting("sleep-auto"), "false") != "true") return;
        var from = await Number("sleep-from", 22 * 60);
        var until = await Number("sleep-until", 6 * 60);
        var now = DateTime.Now.Hour * 60 + DateTime.Now.Minute;
        // The night may run past midnight.
        var night = from != until && (from < until ? now >= from && now < until : now >= from || now < until);
        if (!night || Sleeps) return;
        var items = await Number("sleep-items", 0);
        if (items > 0)
        {
            SleepAfter(items);
            Say(Texts.Plural("sleep_started_items", items));
        }
        else
        {
            var minutes = await Number("sleep-minutes", 30);
            SleepIn(minutes);
            Say(Texts.Get("sleep_started", minutes));
        }
    }

    /// <summary>The photos of the server changed: whoever shows them asks again.</summary>
    public int PhotosVersion { get => photosVersion; private set => Set(ref photosVersion, value); }
    private int photosVersion;

    /// <summary>Does something to photos, and has what shows them ask again.</summary>
    public void ChangePhotos(Func<Task> work)
    {
        Act(async () =>
        {
            try
            {
                await work();
            }
            finally
            {
                PhotosVersion++;
            }
        });
    }

    /// <summary>The files that go into a library, while they do and until the user has seen how it ended.</summary>
    public LibraryUpload? LibraryUpload { get => libraryUpload; set => Set(ref libraryUpload, value); }
    private LibraryUpload? libraryUpload;
    private CancellationTokenSource? libraryUploadStop;

    /// <summary>Stops the files that go into a library; what the server has of unfinished ones is thrown away.</summary>
    public void StopLibraryUpload() => libraryUploadStop?.Cancel();

    /// <summary>
    /// Sends the files of <paramref name="plan"/>, which are in the folder
    /// <paramref name="path"/>, into a library: piece by piece, as large as
    /// the server asks, going on where the server says it is.
    /// </summary>
    public async void SendToLibrary(UploadPlan plan, string path)
    {
        if (LibraryUpload is { Ended: null }) return;
        var stop = libraryUploadStop = new CancellationTokenSource();
        LibraryUpload = new LibraryUpload(Texts.Get("mng_upload_starting"), 0);
        UploadSession? session = null;
        try
        {
            session = await Bridge.StartUpload(plan);
            var files = session.Files.Where(file => file.Open).ToArray();
            var all = files.Aggregate(0UL, (sum, file) => sum + file.Size);
            var before = 0UL;
            for (var done = 0; done < files.Length; done++)
            {
                var file = files[done];
                var at = Math.Min(file.Received, file.Size);
                while (at < file.Size)
                {
                    stop.Token.ThrowIfCancellationRequested();
                    var piece = await Bridge.LocalUploadPiece(path, file.Path, at, Math.Min(file.Piece, file.Size - at));
                    // Where the server goes on: after this piece, or where it lost track.
                    at = Math.Min(await Bridge.UploadPiece(plan.Node, session.Id, file.Id, at, piece), file.Size);
                    LibraryUpload = new LibraryUpload(
                        Bridge.UploadProgressText((uint)done, (uint)files.Length, before + at, all),
                        all > 0 ? (double)(before + at) / all : 0);
                }
                stop.Token.ThrowIfCancellationRequested();
                await Bridge.FinishUploadFile(plan.Node, session.Id, file.Id);
                before += file.Size;
                LibraryUpload = new LibraryUpload(
                    Bridge.UploadProgressText((uint)done + 1, (uint)files.Length, before, all), all > 0 ? (double)before / all : 1);
            }
            LibraryUpload = new LibraryUpload(LibraryUpload?.Text ?? "", 1, Texts.Plural("mng_upload_done", files.Length));
        }
        catch (Exception failure) when (failure is BridgeException or OperationCanceledException or IOException)
        {
            // What is half there is of no use: the server throws it away, and the same files can be sent again.
            if (session != null)
            {
                var (node, id) = (plan.Node, session.Id);
                await Or(async () =>
                {
                    await Bridge.StopUpload(node, id);
                    return true;
                }, false);
            }
            Log.Write($"The upload ended: {failure.Message}");
            LibraryUpload = new LibraryUpload(LibraryUpload?.Text ?? "", LibraryUpload?.Part ?? 0,
                failure is OperationCanceledException ? Texts.Get("mng_upload_stopped") : Texts.Get("mng_upload_failed", failure.Message));
        }
    }

    /// <summary>How many of how many photos were sent to the server, while that goes on.</summary>
    public (int Done, int Of)? Uploading { get => uploading; set => Set(ref uploading, value); }
    private (int Done, int Of)? uploading;

    /// <summary>The photos that are looked at one by one, over everything else.</summary>
    public PhotoViewer? Viewer { get => viewer; set => Set(ref viewer, value); }
    private PhotoViewer? viewer;

    /// <summary>The book that is being read, over everything else.</summary>
    public Reading? Reading { get => reading; set => Set(ref reading, value); }
    private Reading? reading;

    /// <summary>Opens what there is to read of a book: the text rather than the pictures of its pages.</summary>
    public void Read(BookInfo book)
    {
        var file = book.Files.FirstOrDefault(one => one.Format == BookFormat.Epub)
            ?? book.Files.FirstOrDefault(one => one.Format != BookFormat.Other);
        if (file != null) Reading = new Reading(book, file);
    }

    /// <summary>What is kept on this computer changed.</summary>
    public void KeptChanged() => DownloadsVersion++;

    public bool CanGoBack => Reading != null || Viewer != null || PlayerOpen || Pages.Count > 0 || Place is not Place.Home;

    /// <summary>One page back; false when the first page of Home is showing.</summary>
    public bool Back()
    {
        if (Reading != null)
        {
            Reading = null;
            return true;
        }
        if (Viewer != null)
        {
            Viewer = null;
            return true;
        }
        if (PlayerOpen)
        {
            PlayerOpen = false;
            return true;
        }
        if (Pages.Count > 0)
        {
            Pages.RemoveAt(Pages.Count - 1);
            Navigated?.Invoke();
            return true;
        }
        if (Place is not Place.Home)
        {
            Go(new Place.Home());
            return true;
        }
        return false;
    }

    public void Play(Item item, bool shuffle = false, Start? start = null)
    {
        // What the server does not have yet cannot be played: it is fetched first.
        if (item.Pending)
        {
            FetchPending(item);
            return;
        }
        // The page of a video opens at once: the server takes a moment to make the queue,
        // and until then nothing would tell that the click was taken. Not when the core is
        // to ask where to start first. The core tells when it does not start after all.
        var shown = item.IsVideo() && Playing == null && (start is not (null or Core.Start.Ask) || item.ViewOffsetMs == 0);
        if (shown)
        {
            Ended = null;
            Playing = new Playing(item, Video: false, Loading: true);
            PlayerOpen = true;
        }
        Act(() => Bridge.Play(item.Id, shuffle, start ?? new Start.Ask(), shown));
    }

    /// <summary>Has the server fetch an episode it only knows from the feed, and tells the user so.</summary>
    public async void FetchPending(Item item)
    {
        try
        {
            await Bridge.FetchPending(item.Id);
            Say(Texts.Get("fetching_episode"));
            // The server needs a moment; then the pages ask again and show what it has.
            await Task.Delay(TimeSpan.FromSeconds(5));
            HomeVersion++;
        }
        catch (BridgeException err)
        {
            Log.Write($"{err.GetType().Name}: {err.Message}");
            Say(Texts.Get("fetch_episode_failed"));
        }
    }

    /// <summary>Plays one of the lists of tracks of an artist from a track of it on.</summary>
    public void PlayArtistList(string artist, ArtistList list, Item track)
    {
        Act(() => Bridge.PlayArtistList(artist, list, track.Id));
    }

    public void PlayFromPlaylist(Item playlist, Item item)
    {
        Act(() => Bridge.PlayPlaylistItem(playlist.Id, item.Id));
    }

    public void AnswerResume(Start? start)
    {
        AsksResume = null;
        Act(() => start == null ? Bridge.Stop() : Bridge.StartCurrent(start));
    }

    public void Stop()
    {
        PlayerOpen = false;
        Act(() => Bridge.Stop());
    }

    private async Task RefreshPlayer()
    {
        Player = await Or<PlayerState?>(async () => await Bridge.PlayerState(), null);
    }

    private async Task RefreshRemote()
    {
        Remote = await Or<RemoteState?>(async () => await Bridge.RemoteState(), null);
    }

    private async Task Hear(Event @event)
    {
        switch (@event)
        {
            case Event.Message message:
                Say(message.Text);
                break;
            case Event.Player heard:
                await Hear(heard.Event);
                break;
            case Event.Downloads heard:
                Hear(heard.Event);
                break;
            case Event.RemoteChanged:
                await RefreshRemote();
                break;
        }
    }

    private void Hear(DownloadEvent @event)
    {
        switch (@event)
        {
            case DownloadEvent.Busy heard:
                Downloading = heard.BusyValue;
                if (!heard.BusyValue) DownloadProgress.Clear();
                DownloadsVersion++;
                break;
            case DownloadEvent.Progress heard when heard.Fraction is { } fraction:
                DownloadProgress[heard.Id] = fraction;
                Changed(nameof(DownloadProgress));
                break;
            case DownloadEvent.Ended heard:
                DownloadProgress.Remove(heard.Item.Id);
                DownloadsVersion++;
                break;
            case DownloadEvent.ListChanged:
                DownloadsVersion++;
                break;
            case DownloadEvent.Wanted:
                // Something was watched or played that another copy follows.
                Act(() => Bridge.RunDownloads());
                break;
        }
    }

    private async Task Hear(PlayerEvent @event)
    {
        switch (@event)
        {
            case PlayerEvent.MpvCreated created:
                Mpv = created.Handle;
                MpvCreated?.Invoke(created.Handle);
                break;
            case PlayerEvent.Busy heard:
                Busy = heard.BusyValue;
                break;
            case PlayerEvent.Loading heard:
                Ended = null;
                Playing = new Playing(heard.Item, Video: Playing?.Video ?? false, Loading: true);
                if (heard.Item.IsVideo()) PlayerOpen = true;
                break;
            case PlayerEvent.AskResume heard:
                AsksResume = heard.Item;
                break;
            case PlayerEvent.Started heard:
                // Another item began: one less to go before playback pauses.
                if (SleepItems is { } counted && started != null && started != heard.Item.Id)
                {
                    if (counted <= 1)
                    {
                        SleepItems = null;
                        Act(() => Bridge.Pause());
                    }
                    else
                    {
                        SleepItems = counted - 1;
                    }
                }
                // Playback that begins from nothing may start the timer by itself.
                var begins = started == null;
                started = heard.Item.Id;
                if (begins) SleepByItself();
                Playing = new Playing(heard.Item, heard.Video, Loading: false);
                if (heard.Video) PlayerOpen = true;
                await RefreshPlayer();
                break;
            case PlayerEvent.Paused heard:
                if (Playing != null) Playing = Playing with { Paused = heard.PausedValue };
                break;
            case PlayerEvent.Position heard:
                if (Playing != null) Playing = Playing with { PositionMs = (long)heard.PositionMs };
                break;
            case PlayerEvent.Skippable heard:
                if (Playing != null) Playing = Playing with { Skippable = heard.Part };
                break;
            case PlayerEvent.QueueChanged or PlayerEvent.StreamsChanged:
                await RefreshPlayer();
                break;
            case PlayerEvent.RepeatChanged heard:
                Repeat = heard.Repeat;
                break;
            case PlayerEvent.SpeedChanged heard:
                Speed = heard.Speed;
                break;
            case PlayerEvent.Subtitles heard:
                Subtitles = heard.Pictures;
                break;
            case PlayerEvent.Stopped:
                // A queue of music that played to its end, and was not
                // stopped: the last of it was nearly over and nothing came
                // after.
                var last = Playing;
                var length = (long)(last?.Item.DurationMs ?? 0);
                Ended = last is { Video: false, Loading: false } && Player?.HasNext != true
                    && length > 0 && last.PositionMs >= length - EndingMs
                    ? last.Item
                    : null;
                Playing = null;
                PlayerOpen = false;
                AsksResume = null;
                Subtitles = null;
                started = null;
                SleepIn(null);
                // What was watched moved on the start page.
                HomeVersion++;
                await RefreshPlayer();
                break;
        }
    }
}

internal static class Items
{
    /// <summary>Whether the item is watched rather than listened to.</summary>
    public static bool IsVideo(this Item item) => item.Kind is Kind.Movie or Kind.Episode or Kind.Clip;

    /// <summary>The name an account goes by in the overview: the address of a server, the name of a plex.tv account.</summary>
    public static string ShownName(this Account account)
    {
        if (account.Kind == AccountKind.Plex || account.ServerUrl is not { } url) return account.Name;
        var at = url.IndexOf("://", StringComparison.Ordinal);
        var address = (at < 0 ? url : url[(at + 3)..]).TrimEnd('/');
        return address.Length > 0 ? address : account.Name;
    }

    public static string KindName(this Account account) => Texts.Get(account.Kind switch
    {
        AccountKind.Plex => "kind_plex",
        AccountKind.Server => "kind_server",
        AccountKind.Jellyfin => "kind_jellyfin",
        _ => "kind_ister",
    });
}
