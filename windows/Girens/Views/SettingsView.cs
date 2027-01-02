using Girens.Core;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Controls;

namespace Girens.Views;

/// <summary>The settings, in the groups every Girens has them in: playback, this device, sharing and devices, the account, the server for who runs it, and what Girens is.</summary>
internal sealed class SettingsView : Grid
{
    private readonly AppModel model;
    private readonly ServerInfo server;
    private readonly StackPanel column = new() { Padding = new Thickness(36, 8, 36, 36), Spacing = 6 };

    private readonly string? part;

    /// <summary>With <paramref name="part"/> only that part of the settings, as the page the main one leads to.</summary>
    public SettingsView(AppModel model, ServerInfo server, string? part = null)
    {
        this.part = part;
        this.model = model;
        this.server = server;
        Children.Add(new ScrollViewer { Content = column });
        Loaded += (_, _) =>
        {
            if (column.Children.Count == 0) Fill();
        };
    }

    /// <summary>A setting as a card: what it is and what it does on the left, how to set it on the right.</summary>
    public static Border Line(string glyph, string title, string? about, FrameworkElement? set)
    {
        var lines = Ui.Column(2, Ui.Text(title));
        if (about != null) lines.Children.Add(Ui.Text(about, "Caption", dim: true));
        var parts = new List<FrameworkElement> { Ui.Icon(glyph, 18), lines };
        if (set != null) parts.Add(set);
        return Ui.Card(Ui.Across(1, 16, parts.ToArray()), new Thickness(16, 14, 16, 14));
    }

    /// <summary>The way to a part of the settings, as its title: "Settings" in it leads back, as in the settings of Windows.</summary>
    private BreadcrumbBar Crumbs(string title)
    {
        var crumbs = new BreadcrumbBar { ItemsSource = new[] { Texts.Get("settings"), title }, Margin = new Thickness(0, 0, 0, 8) };
        crumbs.Resources["BreadcrumbBarItemThemeFontSize"] = 28.0;
        crumbs.Resources["BreadcrumbBarChevronFontSize"] = 16.0;
        crumbs.Resources["BreadcrumbBarItemFontWeight"] = Microsoft.UI.Text.FontWeights.SemiBold;
        crumbs.ItemClicked += (_, clicked) =>
        {
            if (clicked.Index == 0) model.Back();
        };
        Microsoft.UI.Xaml.Automation.AutomationProperties.SetHeadingLevel(crumbs,
            Microsoft.UI.Xaml.Automation.Peers.AutomationHeadingLevel.Level1);
        return crumbs;
    }

    private static TextBlock Heading(string text)
    {
        var heading = Ui.Text(text, "BodyStrong");
        heading.Margin = new Thickness(2, 18, 0, 4);
        return heading;
    }

    private async Task<ToggleSwitch> Switch(string key)
    {
        var toggle = new ToggleSwitch
        {
            IsOn = await AppModel.Or(() => Hub.Bridge.Setting(key), "false") == "true",
            OnContent = null,
            OffContent = null,
            MinWidth = 0,
        };
        toggle.Toggled += (_, _) => model.Act(() => Hub.Bridge.SetSetting(key, toggle.IsOn ? "true" : "false"));
        return toggle;
    }

    private async void Fill()
    {
        var bridge = Hub.Bridge;
        // A part of the settings on a page of its own.
        switch (part)
        {
            case "playback":
                await FillPlayback();
                return;
            case "sleep":
                await FillSleep();
                return;
            case "language":
                await FillLanguages();
                return;
            case "sharing":
                await FillSharing();
                return;
            case "devices":
                await FillDevices();
                return;
            case "local_server":
                await FillLocalServer();
                return;
        }
        column.Children.Add(Ui.Text(Texts.Get("settings"), "Title"));
        void Part(string glyph, string title, string? about, string name)
        {
            var lines = Ui.Column(2, Ui.Text(title));
            if (about != null) lines.Children.Add(Ui.Text(about, "Caption", dim: true));
            var card = Ui.CardButton(Ui.Across(1, 16, Ui.Icon(glyph, 18), lines, Ui.Icon("\uE76C", 12)),
                () => model.Open(new Page.Settings(name)));
            card.HorizontalAlignment = HorizontalAlignment.Stretch;
            card.HorizontalContentAlignment = HorizontalAlignment.Stretch;
            column.Children.Add(card);
        }
        var account = model.Account;
        // Asked before anything shows, so that the page comes in one piece.
        var direct = await AppModel.Or(() => bridge.Setting("play-media-direct"), "false") == "true";
        var size = await AppModel.Or(() => bridge.Setting("transcode-media-to-resolution"), "");
        var sleeps = await AppModel.Or(() => bridge.Setting("sleep-auto"), "false") == "true";
        var scheme = await AppModel.Or(() => bridge.Setting("color-scheme"), "auto");
        var admin = server.HasAccountSettings && await AppModel.Or(() => bridge.IsAdmin(), false);
        // Only an Ister server tells where it got what it shows.
        var sources = await AppModel.Or(() => bridge.Attributions(), []);
        // Lending the server this computer to convert video with: only for a
        // server elsewhere, from an app that came with the program for it.
        var helps = await AppModel.Or(() => bridge.CanHelpTranscode(), false) ? await Helping.Line(model) : null;
        // The server this app runs on this computer, for who runs it.
        var local = admin && await AppModel.Or(() => bridge.IsOnLocalServer(), false);
        var reachedAt = local ? await LocalAddress() : null;

        column.Children.Add(Heading(Texts.Get("playback")));
        var plays = direct || !server.CanChooseResolution
            ? Texts.Get(direct ? "play_direct" : "converted")
            : Texts.Get("converted_to", Nearest(bridge.TranscodeResolutions(), size)?.Name ?? "");
        Part("\uE768", Texts.Get("playback"), plays, "playback");
        if (server.HasAccountSettings)
        {
            Part("\uF2B7", Texts.Get("language_settings"), $"{Texts.Get("spoken_languages")} · {Texts.Get("subtitle_languages")}", "language");
        }
        Part("\uE708", Texts.Get("sleep_timer"), $"{Texts.Get("sleep_auto")}: {Texts.Get(sleeps ? "on" : "off").ToLower()}", "sleep");

        column.Children.Add(Heading(Texts.Get("this_device")));
        var theme = new ComboBox { MinWidth = 220 };
        foreach (var value in new[] { "auto", "light", "dark" })
        {
            theme.Items.Add(new ComboBoxItem { Content = Texts.Get($"theme_{value}"), Tag = value, IsSelected = value == scheme });
        }
        theme.SelectionChanged += (_, _) =>
        {
            if ((theme.SelectedItem as ComboBoxItem)?.Tag is not string value) return;
            model.Act(() => bridge.SetSetting("color-scheme", value));
            App.Window.ApplyTheme(value);
        };
        column.Children.Add(Line("\uE790", Texts.Get("theme"), Texts.Get("theme_about"), theme));

        if (server.HasAccountSettings || server.HasDevices)
        {
            column.Children.Add(Heading(Texts.Get("sharing_and_devices")));
            if (server.HasAccountSettings) Part("\uE72D", Texts.Get("sharing_settings"), Texts.Get("now_playing_visibility"), "sharing");
            if (server.HasDevices) Part("\uE7F8", Texts.Get("devices"), Texts.Get("devices_about"), "devices");
        }

        column.Children.Add(Heading(Texts.Get("account")));
        column.Children.Add(Line(Glyph.Server, server.Name ?? server.Host,
            string.Join(" · ", new[] { account?.KindName(), server.Host }.Where(part => part != null)),
            Ui.Button(Texts.Get("servers"), model.ToOverview)));
        if (account?.Kind == AccountKind.Plex)
        {
            column.Children.Add(Line(Glyph.Cloud, account.Name, Texts.Get("servers_of_account"),
                Ui.Button(Texts.Get("other_server"), model.OtherServer)));
            column.Children.Add(Line(Glyph.Person, Texts.Get("switch_profile"), Texts.Get("switch_profile_about"),
                Ui.Button(Texts.Get("switch_profile"), () => ProfileDialog.Show(model, this))));
        }
        column.Children.Add(Line("\uF3B1", Texts.Get("sign_out"), Texts.Get("remove_server_text"),
            Ui.Button(Texts.Get("sign_out"), async () =>
            {
                if (account == null) return;
                var sure = await NameDialog.Confirm(this, Texts.Get("remove_server_title", account.ShownName()),
                    Texts.Get("remove_server_text"), Texts.Get("sign_out"));
                if (sure) model.SignOut();
            })));

        if (helps != null)
        {
            column.Children.Add(Heading(Texts.Get("this_computer")));
            column.Children.Add(helps);
            column.Children.Add(BackgroundLine());
        }
        if (local)
        {
            column.Children.Add(Heading(Texts.Get("this_computer")));
            column.Children.Add(Ui.Text(Texts.Get("local_runs_here"), "Caption", dim: true));
            Part(Glyph.Server, Texts.Get("local_folders_settings"), Texts.Get("local_folders_settings_about"), "local_server");
            // Where the other devices of the house sign in, when they may.
            if (reachedAt != null)
            {
                var address = Ui.Text(reachedAt);
                address.IsTextSelectionEnabled = true;
                column.Children.Add(Line("\uE774", Texts.Get("local_address"), null, address));
            }
            column.Children.Add(BackgroundLine());
        }
        if (admin)
        {
            column.Children.Add(Heading(Texts.Get("server_management")));
            var lines = Ui.Column(2, Ui.Text(Texts.Get("admin_server")),
                Ui.Text($"{Texts.Get("admin_users")} · {Texts.Get("admin_activity")}", "Caption", dim: true));
            var card = Ui.CardButton(Ui.Across(1, 16, Ui.Icon(Glyph.Server, 18), lines, Ui.Icon("\uE76C", 12)),
                () => model.Go(new Place.Admin()));
            card.HorizontalAlignment = HorizontalAlignment.Stretch;
            card.HorizontalContentAlignment = HorizontalAlignment.Stretch;
            column.Children.Add(card);
        }

        column.Children.Add(Heading(Texts.Get("about")));
        column.Children.Add(Line("\uE946", "Girens", $"{Texts.Get("version", Hub.Version)} · {Texts.Get("about_text")}",
            Ui.Link(Texts.Get("website"), () => MainWindow.OpenBrowser("https://github.com/ister-app/girens"))));
        if (sources.Length > 0)
        {
            column.Children.Add(Line("\uE8F1", Texts.Get("sources"), Texts.Get("sources_about"),
                Ui.Button(Texts.Get("sources"), () => ShowSources(sources))));
        }
    }

    /// <summary>The size of the list that is stored, or else the one nearest to it in height: another app may have written one this list does not have.</summary>
    private static Resolution? Nearest(Resolution[] sizes, string stored)
    {
        static int Height(string value) => int.TryParse(value.Split('x').LastOrDefault(), out var height) ? height : 1080;
        return sizes.FirstOrDefault(one => one.Value == stored)
            ?? sizes.OrderBy(one => Math.Abs(Height(one.Value) - Height(stored))).FirstOrDefault();
    }

    /// <summary>How things play: as they are or converted, and what is preferred.</summary>
    private async Task FillPlayback()
    {
        var bridge = Hub.Bridge;
        column.Children.Add(Crumbs(Texts.Get("playback")));
        var direct = await Switch("play-media-direct");
        column.Children.Add(Line("\uE768", Texts.Get("play_direct"), Texts.Get("play_direct_about"), direct));
        var resolution = new ComboBox { MinWidth = 140 };
        var sizes = bridge.TranscodeResolutions();
        var current = Nearest(sizes, await AppModel.Or(() => bridge.Setting("transcode-media-to-resolution"), ""));
        foreach (var size in sizes)
        {
            resolution.Items.Add(new ComboBoxItem { Content = size.Name, Tag = size.Value, IsSelected = size == current });
        }
        resolution.SelectionChanged += (_, _) =>
        {
            if ((resolution.SelectedItem as ComboBoxItem)?.Tag is string value)
            {
                model.Act(() => bridge.SetSetting("transcode-media-to-resolution", value));
            }
        };
        var converting = Line("\uE8B2", Texts.Get("resolution"), null, resolution);
        // Only a video that is converted has a size to choose.
        void ShowConverting() => converting.Visibility =
            server.CanChooseResolution && !direct.IsOn ? Visibility.Visible : Visibility.Collapsed;
        direct.Toggled += (_, _) => ShowConverting();
        ShowConverting();
        column.Children.Add(converting);
        column.Children.Add(Line("\uE8D6", Texts.Get("prefer_clips"), Texts.Get("prefer_clips_about"), await Switch("prefer-music-clips")));
        column.Children.Add(Line("\uE995", Texts.Get("keep_surround"), Texts.Get("keep_surround_about"), await Switch("keep-surround")));
        column.Children.Add(Line("\uE7F5", Texts.Get("passthrough"), Texts.Get("passthrough_about"), await Switch("audio-passthrough")));
        var hdr = new ToggleSwitch
        {
            IsOn = await AppModel.Or(() => bridge.Setting("hdr-output"), "false") == "true",
            OnContent = null,
            OffContent = null,
            MinWidth = 0,
        };
        hdr.Toggled += (_, _) => model.Act(async () =>
        {
            await bridge.SetSetting("hdr-output", hdr.IsOn ? "true" : "false");
            // The video that shows is drawn anew for it.
            VideoSurface.Ask();
        });
        column.Children.Add(Line("\uE7F4", Texts.Get("hdr_output"), Texts.Get("hdr_output_about"), hdr));
        // Kept by the server with the account, so only where it keeps such things.
        if (!server.HasAccountSettings) return;
        var known = await AppModel.Or<AccountSettings?>(async () => await bridge.AccountSettings(), null);
        if (known == null) return;
        var skips = new ToggleSwitch { IsOn = known.AutoSkipIntro, OnContent = null, OffContent = null, MinWidth = 0 };
        skips.Toggled += (_, _) => model.Act(async () =>
        {
            // Asked again first: the languages may have changed since.
            var now = await bridge.AccountSettings() ?? known;
            await bridge.SetAccountSettings(now with { AutoSkipIntro = skips.IsOn });
        });
        column.Children.Add(Line("\uEB9D", Texts.Get("auto_skip_intro"), Texts.Get("auto_skip_intro_about"), skips));
    }

    /// <summary>The sleep timer that starts by itself at night: whether, between which times, and after what it pauses.</summary>
    private async Task FillSleep()
    {
        var bridge = Hub.Bridge;
        async Task<int> Number(string key, int otherwise) =>
            int.TryParse(await AppModel.Or(() => bridge.Setting(key), ""), out var value) ? value : otherwise;
        column.Children.Add(Crumbs(Texts.Get("sleep_timer")));
        column.Children.Add(Ui.Text(Texts.Get("sleep_intro"), "Caption", dim: true));
        var auto = await Switch("sleep-auto");
        column.Children.Add(Line("\uE708", Texts.Get("sleep_auto"), Texts.Get("sleep_auto_about"), auto));
        TimePicker Time(string key, int minutes)
        {
            var picker = new TimePicker { SelectedTime = TimeSpan.FromMinutes(minutes), MinuteIncrement = 5 };
            picker.SelectedTimeChanged += (_, changed) =>
            {
                if (changed.NewTime is { } time) model.Act(() => bridge.SetSetting(key, ((int)time.TotalMinutes).ToString()));
            };
            return picker;
        }
        var from = Line("\uE823", Texts.Get("sleep_from"), null, Time("sleep-from", await Number("sleep-from", 22 * 60)));
        var until = Line("\uE823", Texts.Get("sleep_until"), null, Time("sleep-until", await Number("sleep-until", 6 * 60)));
        var after = new ComboBox { MinWidth = 180 };
        var items = await Number("sleep-items", 0);
        var minutes = await Number("sleep-minutes", 30);
        foreach (var choice in AppModel.SleepMinutes)
        {
            after.Items.Add(new ComboBoxItem { Content = Texts.Get("sleep_minutes", choice), Tag = (choice, 0), IsSelected = items == 0 && minutes == choice });
        }
        foreach (var choice in AppModel.SleepCounts)
        {
            after.Items.Add(new ComboBoxItem { Content = Texts.Plural("sleep_after_items", choice), Tag = (0, choice), IsSelected = items == choice });
        }
        after.SelectionChanged += (_, _) =>
        {
            if ((after.SelectedItem as ComboBoxItem)?.Tag is not (int forMinutes, int forItems)) return;
            model.Act(async () =>
            {
                await bridge.SetSetting("sleep-items", forItems.ToString());
                if (forMinutes > 0) await bridge.SetSetting("sleep-minutes", forMinutes.ToString());
            });
        };
        var then = Line("\uE769", Texts.Get("sleep_default"), null, after);
        void Show() => from.Visibility = until.Visibility = then.Visibility = auto.IsOn ? Visibility.Visible : Visibility.Collapsed;
        auto.Toggled += (_, _) => Show();
        Show();
        column.Children.Add(from);
        column.Children.Add(until);
        column.Children.Add(then);
    }

    /// <summary>The languages a server knows by three letters, by what they are called here.</summary>
    private static readonly Lazy<Dictionary<string, string>> Languages = new(() =>
    {
        var names = new Dictionary<string, string>();
        var here = System.Globalization.CultureInfo.GetCultureInfo(Texts.Language);
        foreach (var culture in System.Globalization.CultureInfo.GetCultures(System.Globalization.CultureTypes.NeutralCultures))
        {
            var code = culture.ThreeLetterISOLanguageName;
            if (code.Length != 3 || culture.Name.Contains('-') || names.ContainsKey(code)) continue;
            var name = here.TwoLetterISOLanguageName == "en" ? culture.EnglishName : culture.DisplayName;
            if (name.Length > 0) names[code] = char.ToUpper(name[0], here) + name[1..];
        }
        return names;
    });

    private static string LanguageName(string code)
    {
        if (Languages.Value.TryGetValue(code, out var name)) return name;
        // Written down by two letters, by another app.
        try
        {
            var culture = System.Globalization.CultureInfo.GetCultureInfo(code);
            return Languages.Value.GetValueOrDefault(culture.ThreeLetterISOLanguageName, code);
        }
        catch (System.Globalization.CultureNotFoundException)
        {
            return code;
        }
    }

    /// <summary>The languages to hear and to read, in the order they are preferred, and what follows from them.</summary>
    private async Task FillLanguages()
    {
        var bridge = Hub.Bridge;
        var known = await AppModel.Or<AccountSettings?>(async () => await bridge.AccountSettings(), null);
        if (known == null) return;
        void Save(AccountSettings changed)
        {
            known = changed;
            model.Act(() => bridge.SetAccountSettings(changed));
        }
        column.Children.Add(Crumbs(Texts.Get("language_settings")));
        column.Children.Add(Ui.Text(Texts.Get("language_applies"), "Caption", dim: true));
        void List(string title, string hint, Func<string[]> chosen, Action<string[]> change)
        {
            var lines = new StackPanel { Spacing = 4 };
            void Show()
            {
                lines.Children.Clear();
                var now = chosen();
                if (now.Length == 0) lines.Children.Add(Ui.Text(Texts.Get("no_preference"), dim: true));
                for (var at = 0; at < now.Length; at++)
                {
                    var index = at;
                    var code = now[at];
                    var up = PlayerParts.IconButton("\uE70E", Texts.Get("move_up"), () =>
                    {
                        var moved = now.ToList();
                        moved.RemoveAt(index);
                        moved.Insert(index - 1, code);
                        change(moved.ToArray());
                        Show();
                    }, 12);
                    up.Visibility = index > 0 ? Visibility.Visible : Visibility.Collapsed;
                    var remove = PlayerParts.IconButton("\uE711", Texts.Get("remove"), () =>
                    {
                        change(now.Where(one => one != code).ToArray());
                        Show();
                    }, 12);
                    var name = Ui.Text($"{index + 1}. {LanguageName(code)}");
                    name.VerticalAlignment = VerticalAlignment.Center;
                    lines.Children.Add(Ui.Across(0, 4, name, up, remove));
                }
                var add = new AutoSuggestBox { PlaceholderText = Texts.Get("add_language"), Width = 260, HorizontalAlignment = HorizontalAlignment.Left };
                add.TextChanged += (_, typed) =>
                {
                    if (typed.Reason != AutoSuggestionBoxTextChangeReason.UserInput) return;
                    var query = add.Text.Trim();
                    add.ItemsSource = Languages.Value
                        .Where(one => !now.Contains(one.Key) && (one.Value.Contains(query, StringComparison.CurrentCultureIgnoreCase) || one.Key == query.ToLowerInvariant()))
                        .OrderBy(one => one.Value)
                        .Select(one => one.Value)
                        .Take(12)
                        .ToList();
                };
                add.SuggestionChosen += (_, picked) =>
                {
                    var code = Languages.Value.FirstOrDefault(one => one.Value == picked.SelectedItem as string).Key;
                    if (code == null) return;
                    change(now.Append(code).ToArray());
                    Show();
                };
                lines.Children.Add(add);
            }
            Show();
            column.Children.Add(Ui.Card(Ui.Column(10, Ui.Column(2, Ui.Text(title), Ui.Text(hint, "Caption", dim: true)), lines), new Thickness(16, 14, 16, 14)));
        }
        List(Texts.Get("spoken_languages"), Texts.Get("spoken_hint"), () => known.AudioLanguages, to => Save(known with { AudioLanguages = to }));
        List(Texts.Get("subtitle_languages"), Texts.Get("subtitle_hint"), () => known.SubtitleLanguages, to => Save(known with { SubtitleLanguages = to }));
        ToggleSwitch Toggle(bool on, Action<bool> change)
        {
            var toggle = new ToggleSwitch { IsOn = on, OnContent = null, OffContent = null, MinWidth = 0 };
            toggle.Toggled += (_, _) => change(toggle.IsOn);
            return toggle;
        }
        column.Children.Add(Line("\uED1E", Texts.Get("hide_matching"), Texts.Get("hide_matching_about"),
            Toggle(known.HideSubtitlesMatchingAudio, on => Save(known with { HideSubtitlesMatchingAudio = on }))));
    }

    /// <summary>Who sees what this user plays, and who may control it.</summary>
    private async Task FillSharing()
    {
        var bridge = Hub.Bridge;
        var known = await AppModel.Or<SharingSettings?>(async () => await bridge.SharingSettings(), null);
        if (known == null) return;
        void Save(SharingSettings changed)
        {
            known = changed;
            model.Act(() => bridge.SetSharingSettings(changed));
        }
        column.Children.Add(Crumbs(Texts.Get("sharing_settings")));
        StackPanel People(Func<string[]> chosen, Action<string[]> change)
        {
            var people = new StackPanel { Margin = new Thickness(28, 0, 0, 4) };
            foreach (var person in known.People)
            {
                var box = new CheckBox { Content = person.Name, IsChecked = chosen().Contains(person.Id) };
                box.Click += (_, _) => change(box.IsChecked == true
                    ? chosen().Append(person.Id).Distinct().ToArray()
                    : chosen().Where(one => one != person.Id).ToArray());
                people.Children.Add(box);
            }
            return people;
        }
        var seen = new RadioButtons { Header = Texts.Get("now_playing_visibility") };
        var seenBy = People(() => known.VisibleTo, to => Save(known with { VisibleTo = to }));
        var scopes = new[] { (VisibleScope.Everyone, "scope_everyone"), (VisibleScope.People, "scope_people"), (VisibleScope.Nobody, "scope_private") };
        foreach (var (scope, name) in scopes) seen.Items.Add(new RadioButton { Content = Texts.Get(name), Tag = scope });
        seen.SelectedIndex = Array.FindIndex(scopes, one => one.Item1 == known.Visible);
        seenBy.Visibility = known.Visible == VisibleScope.People ? Visibility.Visible : Visibility.Collapsed;
        seen.SelectionChanged += (_, _) =>
        {
            if ((seen.SelectedItem as RadioButton)?.Tag is not VisibleScope scope || scope == known.Visible) return;
            Save(known with { Visible = scope });
            seenBy.Visibility = scope == VisibleScope.People ? Visibility.Visible : Visibility.Collapsed;
        };
        column.Children.Add(Ui.Card(Ui.Column(4, seen, seenBy), new Thickness(16, 14, 16, 14)));

        var controlled = new RadioButtons { Header = Texts.Get("remote_control_sharing") };
        var controlledBy = People(() => known.ControlledBy, to => Save(known with { ControlledBy = to }));
        var controls = new[]
        {
            (ControlScope.WhoeverSees, "scope_same"), (ControlScope.Everyone, "scope_everyone"),
            (ControlScope.People, "scope_people"), (ControlScope.Nobody, "scope_private"),
        };
        foreach (var (scope, name) in controls) controlled.Items.Add(new RadioButton { Content = Texts.Get(name), Tag = scope });
        controlled.SelectedIndex = Array.FindIndex(controls, one => one.Item1 == known.Control);
        controlledBy.Visibility = known.Control == ControlScope.People ? Visibility.Visible : Visibility.Collapsed;
        controlled.SelectionChanged += (_, _) =>
        {
            if ((controlled.SelectedItem as RadioButton)?.Tag is not ControlScope scope || scope == known.Control) return;
            Save(known with { Control = scope });
            controlledBy.Visibility = scope == ControlScope.People ? Visibility.Visible : Visibility.Collapsed;
        };
        column.Children.Add(Ui.Card(Ui.Column(4, controlled, controlledBy), new Thickness(16, 14, 16, 14)));
    }

    /// <summary>Whether closing the window leaves Girens, and what this computer does for others, running.</summary>
    private static Border BackgroundLine()
    {
        var stays = new ToggleSwitch { IsOn = Girens.Background.Wanted, OnContent = null, OffContent = null, MinWidth = 0 };
        Ui.Name(stays, Texts.Get("background_keep"));
        stays.Toggled += (_, _) => Girens.Background.Wanted = stays.IsOn;
        return Line("\uE8A7", Texts.Get("background_keep"), Texts.Get("background_keep_about"), stays);
    }

    /// <summary>Where other devices reach the server of this computer, or nothing when they may not or there is no network.</summary>
    private static async Task<string?> LocalAddress()
    {
        var settings = await AppModel.Or<LocalServerSettings?>(async () => await Hub.Bridge.LocalServerSettings(), null);
        return settings?.OnNetwork == true ? Hub.Bridge.LocalServerNetworkAddress() : null;
    }

    /// <summary>What was chosen for the server on this computer when it was set up, to change.</summary>
    private async Task FillLocalServer()
    {
        var bridge = Hub.Bridge;
        column.Children.Add(Crumbs(Texts.Get("local_title")));
        LocalServerSettings settings;
        try
        {
            settings = await bridge.LocalServerSettings();
        }
        catch (BridgeException err)
        {
            Log.Write($"{err.GetType().Name}: {err.Message}");
            column.Children.Add(Ui.Text(Texts.Get("local_settings_unread"), dim: true));
            return;
        }
        LocalServerForm? form = null;
        form = new LocalServerForm(settings, async answer =>
        {
            if (form == null) return;
            // The server stops and starts with them, which takes a few seconds.
            form.Busy = true;
            try
            {
                await bridge.SaveLocalServerSettings(answer.Settings);
                model.Say(Texts.Get("local_settings_saved"));
            }
            catch (BridgeException err)
            {
                Log.Write($"{err.GetType().Name}: {err.Message}");
                model.Say($"{Texts.Get("local_settings_refused")}: {err.Message}");
            }
            form.Busy = false;
        });
        form.MaxWidth = 640;
        form.HorizontalAlignment = HorizontalAlignment.Left;
        column.Children.Add(form);
    }

    /// <summary>The programs and libraries Girens is made with, and under which terms.</summary>
    private async void ShowSources(Attribution[] sources)
    {
        var lines = new StackPanel { Spacing = 10, MinWidth = 380 };
        foreach (var source in sources)
        {
            var line = Ui.Column(0, Ui.Text(source.Name, "BodyStrong"));
            if (source.License != null) line.Children.Add(Ui.Text(source.License, "Caption", dim: true));
            if (source.Notice != null) line.Children.Add(Ui.Text(source.Notice, "Caption", dim: true));
            if (source.Url is { } url) line.Children.Add(Ui.Link(url, () => MainWindow.OpenBrowser(url)));
            lines.Children.Add(line);
        }
        await new ContentDialog
        {
            RequestedTheme = Ui.Theme,
            XamlRoot = XamlRoot,
            Title = Texts.Get("sources"),
            Content = new ScrollViewer { Content = lines, MaxHeight = 480 },
            CloseButtonText = Texts.Get("close"),
        }.ShowAsync();
    }

    /// <summary>The players the user is signed in on at this server, to rename or to sign out from here.</summary>
    private async Task FillDevices()
    {
        if (!server.HasDevices) return;
        var bridge = Hub.Bridge;
        column.Children.Add(Crumbs(Texts.Get("devices")));
        var list = new StackPanel { Spacing = 6 };
        column.Children.Add(list);
        async Task Show()
        {
            var devices = await AppModel.Or(() => bridge.MyDevices(), []);
            list.Children.Clear();
            if (devices.Length == 0) list.Children.Add(Ui.Text(Texts.Get("no_devices"), dim: true));
            foreach (var device in devices)
            {
                var about = string.Join(" · ", new[]
                {
                    device.Platform,
                    device.Own ? Texts.Get("this_device") : device.Online ? Texts.Get("online") : null,
                }.Where(part => !string.IsNullOrEmpty(part)));
                var rename = Ui.Button(Texts.Get("rename"), async () =>
                {
                    var name = await NameDialog.Ask(this, Texts.Get("rename"), Texts.Get("device_name"), Texts.Get("rename"), device.Name);
                    if (name == null) return;
                    await model.Guarded(() => bridge.RenameDevice(device.Id, name));
                    await Show();
                });
                var remove = Ui.Button(Texts.Get("remove"), async () =>
                {
                    var sure = await NameDialog.Confirm(this, Texts.Get("remove_device"),
                        Texts.Get(device.Own ? "remove_this_device_about" : "remove_device_about"), Texts.Get("remove"));
                    if (!sure) return;
                    await model.Guarded(() => bridge.RemoveDevice(device.Id));
                    await Show();
                });
                list.Children.Add(Line(Remotes.Glyph(device.Platform), device.Name, about, Ui.Row(8, rename, remove)));
            }
        }
        await Show();
    }
}
