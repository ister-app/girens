using Girens.Core;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Controls;
using Microsoft.UI.Xaml.Input;

namespace Girens.Views;

/// <summary>While the app finds out where it stands.</summary>
internal sealed class StartingView : Grid
{
    public StartingView()
    {
        Children.Add(new ProgressRing
        {
            IsActive = true,
            Width = 40,
            Height = 40,
            HorizontalAlignment = HorizontalAlignment.Center,
            VerticalAlignment = VerticalAlignment.Center,
        });
    }
}

/// <summary>
/// Adding a server, a step at a time: first what kind it is, then the
/// ways that kind has to sign in.
/// </summary>
internal sealed class SignInView : Grid
{
    private readonly AppModel model;
    private readonly ProgressBar busy = new() { IsIndeterminate = true, VerticalAlignment = VerticalAlignment.Top };
    private readonly List<Control> pausing = [];
    private readonly IDisposable watching;

    public SignInView(AppModel model)
    {
        this.model = model;
        var column = Ui.Column(12);
        column.Children.Add(Ui.Text(model.SignInStep switch
        {
            SignInStep.Plex => "Plex",
            SignInStep.Ister => "Ister",
            SignInStep.Jellyfin => "Jellyfin",
            SignInStep.Local => Texts.Get("local_new_title"),
            _ => Texts.Get("add_server_title"),
        }, "Title"));
        switch (model.SignInStep)
        {
            case SignInStep.Choose:
                column.Children.Add(Ui.Text(Texts.Get("choose_kind"), dim: true));
                column.Children.Add(KindCard("Plex", Texts.Get("kind_plex_about"), SignInStep.Plex));
                column.Children.Add(KindCard("Ister", Texts.Get("kind_ister_about"), SignInStep.Ister));
                column.Children.Add(KindCard("Jellyfin", Texts.Get("kind_jellyfin_about"), SignInStep.Jellyfin));
                // Only an app that came with a server can start one.
                if (model.HasLocalServer) column.Children.Add(LocalCard());
                break;
            case SignInStep.Plex:
                Plex(column);
                break;
            case SignInStep.Ister:
                Ister(column);
                break;
            case SignInStep.Jellyfin:
                Jellyfin(column);
                break;
            case SignInStep.Local:
                Local(column);
                break;
        }
        // What takes a while says so: the first start of a server takes a minute.
        var working = Ui.Text("", "Caption", dim: true);
        working.TextAlignment = TextAlignment.Center;
        working.HorizontalAlignment = HorizontalAlignment.Center;
        column.Children.Add(working);
        Children.Add(Ui.Centered(column, middle: false));
        Children.Add(busy);
        watching = model.Watch(() =>
        {
            busy.Visibility = model.Busy ? Visibility.Visible : Visibility.Collapsed;
            foreach (var control in pausing) control.IsEnabled = !model.Busy;
            if (questions != null) questions.Busy = model.Busy;
            working.Text = model.Working ?? "";
            working.Visibility = model.Working != null ? Visibility.Visible : Visibility.Collapsed;
        }, nameof(AppModel.Busy), nameof(AppModel.Working));
        Unloaded += (_, _) =>
        {
            watching.Dispose();
            watchingCode?.Dispose();
        };
    }

    private IDisposable? watchingCode;

    /// <summary>The questions a new server on this computer is set up with, when they show.</summary>
    private LocalServerForm? questions;

    /// <summary>One of the kinds of server to choose between: its name behind its first letter, and what it takes.</summary>
    private Button KindCard(string name, string about, SignInStep step)
    {
        var lines = Ui.Column(2, Ui.Text(name, "Subtitle"), Ui.Text(about, "Caption", dim: true));
        var card = Ui.CardButton(
            Ui.Across(1, 16, Ui.Initial(name, 48), lines, Ui.Icon(Glyph.ChevronRight, 14)),
            () => model.SignInStep = step);
        // Not while the server of this computer starts: that leads on by itself.
        pausing.Add(card);
        return card;
    }

    /// <summary>For who has no server: starting the one that came with the app, on this computer.</summary>
    private Button LocalCard()
    {
        var lines = Ui.Column(2,
            Ui.Text(Texts.Get("local_none"), "Subtitle"),
            Ui.Text(Texts.Get("local_none_about"), "Caption", dim: true));
        var picture = new Border
        {
            Width = 48,
            Height = 48,
            CornerRadius = new CornerRadius(24),
            Background = Ui.Brush("ControlAltFillColorTertiaryBrush"),
            Child = Ui.Icon(Glyph.Server, 20),
        };
        var setUp = Ui.Text(Texts.Get("local_set_up"), "BodyStrong");
        var card = Ui.CardButton(Ui.Across(1, 16, picture, lines, setUp), model.StartLocalServer);
        pausing.Add(card);
        return card;
    }

    /// <summary>A new server on this computer: who runs it, what it is called and where the media is.</summary>
    private void Local(StackPanel column)
    {
        questions = new LocalServerForm(null, answer =>
        {
            if (answer is { Username: { } username, Password: { } password })
            {
                model.SetUpLocalServer(username, password, answer.Settings);
            }
        });
        column.Children.Add(questions);
    }

    private static TextBox Field(string label, string? about = null) => new()
    {
        Header = label,
        PlaceholderText = about ?? "",
        HorizontalAlignment = HorizontalAlignment.Stretch,
    };

    /// <summary>Has Enter in any of the fields do what the button does.</summary>
    private static void OnEnter(Action submit, params Control[] fields)
    {
        foreach (var field in fields)
        {
            field.KeyDown += (_, pressed) =>
            {
                if (pressed.Key != Windows.System.VirtualKey.Enter) return;
                pressed.Handled = true;
                submit();
            };
        }
    }

    private void Plex(StackPanel column)
    {
        // The usual way: open, and with the one button that stands out.
        var browser = Ui.Button(Texts.Get("sign_in_title"), model.SignInPlex, accent: true);
        browser.HorizontalAlignment = HorizontalAlignment.Stretch;
        pausing.Add(browser);
        column.Children.Add(Ui.Card(Ui.Column(12,
            Ui.Column(2,
                Ui.Text(Texts.Get("sign_in_plex_browser"), "BodyStrong"),
                Ui.Text(Texts.Get("sign_in_plex_browser_about"), "Caption", dim: true)),
            browser)));
        column.Children.Add(Ui.Text(Texts.Get("sign_in_other_ways"), "BodyStrong", dim: true));

        var name = Field(Texts.Get("username"));
        // Not kept anywhere: a password belongs nowhere but here.
        var password = new PasswordBox { Header = Texts.Get("password") };
        var code = Field(Texts.Get("verification_code"), Texts.Get("verification_code_about"));
        void WithPassword()
        {
            if (string.IsNullOrWhiteSpace(name.Text) || password.Password.Length == 0 || model.Busy) return;
            model.SignInPlexPassword(name.Text, password.Password, code.Text);
        }
        var signIn = Ui.Button(Texts.Get("sign_in_title"), WithPassword);
        OnEnter(WithPassword, name, password, code);
        pausing.Add(signIn);
        column.Children.Add(Folded(
            Texts.Get("sign_in_password_title"), Texts.Get("sign_in_password_about"),
            Ui.Column(8, name, password, code, signIn)));

        var url = Field(Texts.Get("plex_server_url"), Texts.Get("plex_server_url_about"));
        var token = new PasswordBox { Header = Texts.Get("token") };
        void WithToken()
        {
            if (string.IsNullOrWhiteSpace(url.Text) || string.IsNullOrWhiteSpace(token.Password) || model.Busy) return;
            model.ConnectPlexServer(url.Text, token.Password);
        }
        var connect = Ui.Button(Texts.Get("connect"), WithToken);
        OnEnter(WithToken, url, token);
        pausing.Add(connect);
        column.Children.Add(Folded(
            Texts.Get("sign_in_token_title"), Texts.Get("sign_in_token_about"),
            Ui.Column(8, url, token, connect)));
    }

    /// <summary>A way to sign in that is used less: folded until it is asked for.</summary>
    private static Expander Folded(string title, string about, UIElement content) => new()
    {
        Header = new StackPanel
        {
            Margin = new Thickness(0, 12, 0, 12),
            Children = { Ui.Text(title, "BodyStrong"), Ui.Text(about, "Caption", dim: true) },
        },
        Content = content,
        HorizontalAlignment = HorizontalAlignment.Stretch,
        HorizontalContentAlignment = HorizontalAlignment.Stretch,
    };

    private void Ister(StackPanel column)
    {
        var address = Field(Texts.Get("sign_in_ister_address"));
        var about = Ui.Text(Texts.Get("ister_address_about"), "Caption", dim: true);
        void Submit()
        {
            if (!string.IsNullOrWhiteSpace(address.Text) && !model.Busy) model.SignInIster(address.Text);
        }
        var signIn = Ui.Button(Texts.Get("sign_in_ister"), Submit, accent: true);
        signIn.HorizontalAlignment = HorizontalAlignment.Stretch;
        signIn.IsEnabled = false;
        // What answers at the address, looked up a moment after the typing stops.
        var typed = 0;
        address.TextChanged += async (_, _) =>
        {
            var mine = ++typed;
            var text = address.Text;
            signIn.IsEnabled = !string.IsNullOrWhiteSpace(text) && !model.Busy;
            about.Text = Texts.Get(string.IsNullOrWhiteSpace(text) ? "ister_address_about" : "ister_opens_browser");
            if (string.IsNullOrWhiteSpace(text)) return;
            await Task.Delay(600);
            if (mine != typed) return;
            about.Text = Texts.Get("ister_looking");
            var name = await model.FindIster(text);
            if (mine != typed) return;
            about.Text = name != null ? Texts.Get("ister_found", name) : Texts.Get("ister_not_found");
        };
        OnEnter(Submit, address);
        column.Children.Add(address);
        column.Children.Add(about);
        column.Children.Add(signIn);
        Loaded += (_, _) => address.Focus(FocusState.Programmatic);
    }

    /// <summary>
    /// A Jellyfin server: its address, a name and a password, or a code
    /// that is approved on a device that is signed in already.
    /// </summary>
    private void Jellyfin(StackPanel column)
    {
        var again = model.JellyfinAgain;
        var address = Field(Texts.Get("sign_in_ister_address"));
        var about = Ui.Text(Texts.Get("jellyfin_address_about"), "Caption", dim: true);
        var name = Field(Texts.Get("jellyfin_username"));
        // Not kept anywhere: a password belongs nowhere but here.
        var password = new PasswordBox { Header = Texts.Get("password") };
        bool Filled() => !string.IsNullOrWhiteSpace(address.Text) && !string.IsNullOrWhiteSpace(name.Text);
        void Submit()
        {
            if (Filled() && !model.Busy) model.SignInJellyfin(address.Text, name.Text, password.Password);
        }
        var signIn = Ui.Button(Texts.Get("sign_in_jellyfin"), Submit, accent: true);
        signIn.HorizontalAlignment = HorizontalAlignment.Stretch;
        pausing.Add(signIn);

        // Only where the server takes a code.
        var useCode = Ui.Button(Texts.Get("jellyfin_code"), () =>
        {
            if (!string.IsNullOrWhiteSpace(address.Text) && !model.Busy) model.SignInJellyfinCode(address.Text);
        });
        useCode.HorizontalAlignment = HorizontalAlignment.Stretch;
        pausing.Add(useCode);
        var withCode = Ui.Card(Ui.Column(12,
            Ui.Column(2,
                Ui.Text(Texts.Get("jellyfin_code"), "BodyStrong"),
                Ui.Text(Texts.Get("jellyfin_code_about"), "Caption", dim: true)),
            useCode));
        withCode.Visibility = Visibility.Collapsed;

        // What answers at the address, looked up a moment after the typing stops.
        var typed = 0;
        address.TextChanged += async (_, _) =>
        {
            var mine = ++typed;
            var text = address.Text;
            withCode.Visibility = Visibility.Collapsed;
            about.Text = Texts.Get("jellyfin_address_about");
            if (string.IsNullOrWhiteSpace(text)) return;
            await Task.Delay(600);
            if (mine != typed) return;
            about.Text = Texts.Get("ister_looking");
            var found = await model.FindJellyfin(text);
            if (mine != typed) return;
            about.Text = found != null ? Texts.Get("jellyfin_found", found.Name) : Texts.Get("jellyfin_not_found");
            withCode.Visibility = found?.QuickConnect == true ? Visibility.Visible : Visibility.Collapsed;
        };
        OnEnter(Submit, address, name, password);

        var form = Ui.Column(12);
        if (again is { } ended) form.Children.Add(Ui.Text(Texts.Get("session_ended", ended.Address), dim: true));
        form.Children.Add(address);
        form.Children.Add(about);
        form.Children.Add(name);
        form.Children.Add(password);
        form.Children.Add(signIn);
        form.Children.Add(withCode);

        // A code that waits to be approved takes the place of the form.
        var how = Ui.Text(Texts.Get("jellyfin_code_how"), "Caption", dim: true);
        how.TextAlignment = TextAlignment.Center;
        var waitingFor = Ui.Text(Texts.Get("jellyfin_code_waiting"), "BodyStrong");
        waitingFor.HorizontalAlignment = HorizontalAlignment.Center;
        var shown = Ui.Text("", "Title");
        shown.CharacterSpacing = 200;
        shown.IsTextSelectionEnabled = true;
        shown.HorizontalAlignment = HorizontalAlignment.Center;
        var cancel = Ui.Link(Texts.Get("cancel"), model.CancelJellyfinCode);
        cancel.HorizontalAlignment = HorizontalAlignment.Center;
        var code = Ui.Card(Ui.Column(12, waitingFor, how, shown, cancel));

        column.Children.Add(form);
        column.Children.Add(code);
        watchingCode = model.Watch(() =>
        {
            shown.Text = model.JellyfinCode ?? "";
            code.Visibility = model.JellyfinCode != null ? Visibility.Visible : Visibility.Collapsed;
            form.Visibility = model.JellyfinCode != null ? Visibility.Collapsed : Visibility.Visible;
        }, nameof(AppModel.JellyfinCode));
        Loaded += (_, _) =>
        {
            if (again is { } account)
            {
                address.Text = account.Address;
                name.Text = account.Name;
                password.Focus(FocusState.Programmatic);
            }
            else address.Focus(FocusState.Programmatic);
        };
    }
}

/// <summary>While the user signs in in the browser.</summary>
internal sealed class WaitingView : Grid
{
    public WaitingView(AppModel model, Stage.Waiting stage)
    {
        var column = Ui.Column(16);
        column.HorizontalAlignment = HorizontalAlignment.Center;
        column.Children.Add(new ProgressRing { IsActive = true, Width = 40, Height = 40 });
        var waiting = Ui.Text(Texts.Get(stage.Plex ? "sign_in_plex_waiting" : "sign_in_ister_waiting"));
        waiting.TextAlignment = TextAlignment.Center;
        column.Children.Add(waiting);
        // For a browser on another device: the code to type there.
        if (stage.Login is { LinkCode: { } code, LinkPage: { } page })
        {
            var link = Ui.Text(Texts.Get("link_code_about", page), "Caption", dim: true);
            link.TextAlignment = TextAlignment.Center;
            var shown = Ui.Text(code, "Title");
            shown.CharacterSpacing = 200;
            shown.IsTextSelectionEnabled = true;
            shown.HorizontalAlignment = HorizontalAlignment.Center;
            column.Children.Add(Ui.Card(Ui.Column(8, link, shown)));
        }
        var again = Ui.Button(Texts.Get("open_browser_again"), () => MainWindow.OpenBrowser(stage.Login.Url));
        again.HorizontalAlignment = HorizontalAlignment.Center;
        column.Children.Add(again);
        var cancel = Ui.Link(Texts.Get("cancel"), model.CancelSignIn);
        cancel.HorizontalAlignment = HorizontalAlignment.Center;
        column.Children.Add(cancel);
        Children.Add(Ui.Centered(column));
    }
}

/// <summary>The servers of an account, to choose the one to use.</summary>
internal sealed class ChooseServerView : Grid
{
    public ChooseServerView(AppModel model, Stage.ChooseServer stage)
    {
        var column = Ui.Column(8);
        column.Children.Add(Ui.Text(Texts.Get("choose_server"), "Title"));
        var buttons = new List<Button>();
        foreach (var server in stage.Choices)
        {
            var button = Ui.CardButton(
                Ui.Across(1, 16, Ui.Icon(Glyph.Server, 20), Ui.Text(server.Name, "BodyStrong"), Ui.Icon(Glyph.ChevronRight, 14)),
                () => model.Connect(server.Id));
            buttons.Add(button);
            column.Children.Add(button);
        }
        var busy = new ProgressBar { IsIndeterminate = true };
        column.Children.Add(busy);
        column.Children.Add(Ui.Link(Texts.Get("to_servers"), model.ToOverview));
        Children.Add(Ui.Centered(column));
        var watching = model.Watch(() =>
        {
            busy.Opacity = model.Busy ? 1 : 0;
            foreach (var button in buttons) button.IsEnabled = !model.Busy;
        }, nameof(AppModel.Busy));
        Unloaded += (_, _) => watching.Dispose();
    }
}

/// <summary>
/// The servers that are signed in on this computer: whether each answers,
/// and where one is opened, added or removed.
/// </summary>
internal sealed class ServersView : Grid
{
    private readonly AppModel model;
    private readonly StackPanel list = Ui.Column(8);

    public ServersView(AppModel model)
    {
        this.model = model;
        var add = Ui.Button(Texts.Get("add_server").TrimEnd('…', '.'), model.AddServer, accent: true);
        var column = Ui.Column(16,
            Ui.Across(0, 16, Ui.Text(Texts.Get("servers"), "Title"), add),
            list);
        Children.Add(Ui.Centered(column, width: 640, middle: false));
        var watching = model.Watch(Fill, nameof(AppModel.Accounts), nameof(AppModel.Reachable), nameof(AppModel.DownloadsVersion));
        Unloaded += (_, _) => watching.Dispose();
    }

    private async void Fill()
    {
        list.Children.Clear();
        if (model.Accounts.Count == 0)
        {
            list.Children.Add(Ui.Text(Texts.Get("no_servers_yet"), dim: true));
            return;
        }
        // The one in use first and apart, so that it is plain which that is.
        var used = model.Accounts.FirstOrDefault(account => account.Active);
        var others = model.Accounts.Where(account => !account.Active).ToList();
        if (used != null)
        {
            list.Children.Add(Ui.Text(Texts.Get("in_use"), "BodyStrong", dim: true));
            list.Children.Add(ServerCard(used, model.ConnectedName));
            if (others.Count > 0) list.Children.Add(Ui.Text(Texts.Get("other_servers"), "BodyStrong", dim: true));
        }
        foreach (var account in others) list.Children.Add(ServerCard(account, null));
        // What is kept on this computer plays without a server.
        var filled = list.Children.Count;
        var copies = await AppModel.Or(async () => (await Hub.Bridge.OfflineItems()).Length > 0, false);
        if (copies && list.Children.Count == filled)
        {
            list.Children.Insert(0, Ui.CardButton(
                Ui.Across(1, 16, Ui.Icon(Glyph.Download, 20), Ui.Text(Texts.Get("available_offline")), Ui.Icon(Glyph.ChevronRight, 14)),
                model.ToOffline));
        }
    }

    /// <summary>
    /// A server of the overview: what it is called, what kind it is and
    /// whether it answers. The one in use has <paramref name="connected"/>,
    /// the name of what it is connected to.
    /// </summary>
    private Grid ServerCard(Account account, string? connected)
    {
        var title = !string.IsNullOrWhiteSpace(connected) ? connected : account.ShownName();
        var reachable = model.Reachable.TryGetValue(account.Id, out var answers) ? answers : (bool?)null;
        var about = string.Join(" · ", new[]
        {
            account.KindName(),
            account.Kind == AccountKind.Plex || title == account.ShownName() ? null : account.ShownName(),
            reachable == false ? Texts.Get("unreachable") : null,
        }.Where(part => part != null));
        var picture = account.Active
            ? Ui.Initial(title)
            : new Border
            {
                Width = 44,
                Height = 44,
                CornerRadius = new CornerRadius(22),
                Background = Ui.Brush("ControlAltFillColorTertiaryBrush"),
                Child = Ui.Icon(account.Kind == AccountKind.Plex ? Glyph.Person : Glyph.Server, 18),
            };
        var state = reachable == null
            ? new ProgressRing { IsActive = true, Width = 16, Height = 16 }
            : (FrameworkElement)Ui.Icon(reachable == true ? Glyph.ChevronRight : Glyph.Offline, 14);
        var open = Ui.CardButton(
            Ui.Across(1, 16, picture, Ui.Column(2, Ui.Text(title, "BodyStrong", wrap: false), Ui.Text(about, "Caption", dim: true, wrap: false)), state),
            () => model.OpenAccount(account));
        if (account.Active) open.BorderBrush = Ui.Brush("AccentFillColorDefaultBrush");

        var remove = new MenuFlyoutItem { Text = Texts.Get("remove"), Icon = Ui.Icon(Glyph.Delete) };
        remove.Click += async (_, _) =>
        {
            var asked = new ContentDialog
            {
                RequestedTheme = Ui.Theme,
                XamlRoot = XamlRoot,
                Title = Texts.Get("remove_server_title", account.ShownName()),
                Content = Texts.Get("remove_server_text"),
                PrimaryButtonText = Texts.Get("remove"),
                CloseButtonText = Texts.Get("cancel"),
                DefaultButton = ContentDialogButton.Close,
            };
            if (await asked.ShowAsync() == ContentDialogResult.Primary) model.RemoveAccount(account);
        };
        var more = new Button
        {
            Content = Ui.Icon(Glyph.More),
            Flyout = new MenuFlyout { Items = { remove } },
            VerticalAlignment = VerticalAlignment.Stretch,
        };
        Ui.Name(more, Texts.Get("more"));
        return Ui.Across(0, 8, open, more);
    }
}
