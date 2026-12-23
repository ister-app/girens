using Girens.Core;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Controls;

namespace Girens.Views;

/// <summary>
/// For who runs an Ister server: finding out what went wrong on it. The
/// work that kept failing, what is incomplete in the libraries, what the
/// upkeep found, why a file is or is not in a library, and the settings a
/// node really runs with.
/// </summary>
internal sealed class DiagnosticsView : Grid
{
    private static readonly string[] Parts = ["diag_failed", "diag_incomplete", "diag_upkeep", "diag_file", "diag_settings"];

    private readonly AppModel model;
    private readonly StackPanel column = new() { Padding = new Thickness(36, 0, 36, 36), Spacing = 6 };
    private readonly string? item;
    private string part;
    private int asked;

    /// <param name="item">A film or an episode whose file to open on.</param>
    /// <param name="open">The part to open on: <c>failed</c>, <c>incomplete</c>, <c>upkeep</c>, <c>file</c> or <c>settings</c>.</param>
    public DiagnosticsView(AppModel model, string? item = null, string? open = null)
    {
        this.model = model;
        this.item = item;
        part = item != null ? "diag_file" : Parts.FirstOrDefault(one => one == $"diag_{open}") ?? Parts[0];
        RowDefinitions.Add(new RowDefinition { Height = GridLength.Auto });
        RowDefinitions.Add(new RowDefinition { Height = GridLength.Auto });
        RowDefinitions.Add(new RowDefinition());
        var title = Ui.Text(Texts.Get("diagnostics"), "Title");
        title.Margin = new Thickness(36, 24, 36, 0);
        Children.Add(title);
        var tabs = new SelectorBar { Margin = new Thickness(30, 8, 24, 8) };
        foreach (var name in Parts) tabs.Items.Add(new SelectorBarItem { Text = Texts.Get(name), Tag = name });
        tabs.SelectedItem = tabs.Items[Array.IndexOf(Parts, part)];
        tabs.SelectionChanged += (_, _) =>
        {
            part = tabs.SelectedItem?.Tag as string ?? part;
            Fill();
        };
        SetRow(tabs, 1);
        Children.Add(tabs);
        var scroll = new ScrollViewer { Content = column };
        SetRow(scroll, 2);
        Children.Add(scroll);
        Loaded += (_, _) => Fill();
    }

    private static TextBlock About(string text)
    {
        var about = Ui.Text(text, "Body", dim: true);
        about.Margin = new Thickness(2, 0, 0, 8);
        return about;
    }

    private static TextBlock Heading(string text)
    {
        var heading = Ui.Text(text, "BodyStrong");
        heading.Margin = new Thickness(2, 14, 0, 2);
        return heading;
    }

    private static ProgressRing Waiting() => new() { IsActive = true, Margin = new Thickness(0, 24, 0, 0), HorizontalAlignment = HorizontalAlignment.Center };

    /// <summary>What the server answers; nothing, and a word about it, when it refuses.</summary>
    private async Task<T?> Ask<T>(Func<Task<T>> ask) where T : class
    {
        T? answer = null;
        await model.Guarded(async () => answer = await ask());
        return answer;
    }

    private void Fill()
    {
        asked++;
        column.Children.Clear();
        switch (part)
        {
            case "diag_incomplete":
                Incomplete();
                break;
            case "diag_upkeep":
                Upkeep();
                break;
            case "diag_file":
                File();
                break;
            case "diag_settings":
                Settings();
                break;
            default:
                Failed();
                break;
        }
    }

    // ---- Work that kept failing ----

    private async void Settle(bool discard, string[]? ids, string? kind)
    {
        var bridge = Hub.Bridge;
        await model.Guarded(async () =>
        {
            var count = (int)(discard ? await bridge.DiscardFailedWork(ids, kind) : await bridge.RetryFailedWork(ids, kind));
            model.Say(Texts.Plural(discard ? "diag_thrown_away" : "diag_tried_again", count));
        });
        if (part == "diag_failed") Fill();
    }

    private async void SettleSure(bool discard, string[]? ids, string? kind, string title, string text, string done)
    {
        if (await NameDialog.Confirm(this, title, text, done)) Settle(discard, ids, kind);
    }

    /// <summary>A long text of the server, to read and to copy.</summary>
    private static UIElement Long(string title, string text)
    {
        var copy = PlayerParts.IconButton("\uE8C8", Texts.Get("copy"), () =>
        {
            var package = new Windows.ApplicationModel.DataTransfer.DataPackage();
            package.SetText(text);
            Windows.ApplicationModel.DataTransfer.Clipboard.SetContent(package);
        });
        var shown = new TextBlock
        {
            Text = text,
            FontFamily = new Microsoft.UI.Xaml.Media.FontFamily("Consolas"),
            FontSize = 12,
            TextWrapping = TextWrapping.Wrap,
            IsTextSelectionEnabled = true,
        };
        return Ui.Column(2,
            Ui.Across(0, 8, Ui.Text(title, "Caption", dim: true), copy),
            new ScrollViewer { Content = shown, MaxHeight = 220 });
    }

    private Expander Work(FailedWork work)
    {
        var head = Ui.Column(2, Ui.Text(work.Kind ?? Texts.Get("diag_unknown_work")));
        var about = string.Join(" • ", new[] { work.Message, work.Ago }.Where(one => !string.IsNullOrWhiteSpace(one)));
        if (about.Length > 0) head.Children.Add(Ui.Text(about, "Caption", dim: true));
        head.Margin = new Thickness(0, 8, 0, 8);
        var more = new StackPanel { Spacing = 12 };
        if (work.Queue != null) more.Children.Add(Ui.Column(2, Ui.Text(Texts.Get("diag_failed_in"), "Caption", dim: true), Ui.Text(work.Queue)));
        if (work.Payload != null) more.Children.Add(Long(Texts.Get("diag_about"), work.Payload));
        if (work.Trace != null) more.Children.Add(Long(Texts.Get("diag_where"), work.Trace));
        var actions = Ui.Row(8, Ui.Button(Texts.Get("diag_try_again"), () => Settle(false, [work.Id], null)));
        if (work.Kind != null) actions.Children.Add(Ui.Button(Texts.Get("diag_try_kind_again", work.Kind), () => Settle(false, null, work.Kind)));
        actions.Children.Add(Ui.Button(Texts.Get("diag_throw_away"), () => SettleSure(true, [work.Id], null,
            Texts.Get("diag_throw_away_title"), Texts.Get("diag_throw_away_about"), Texts.Get("diag_throw_away_done"))));
        more.Children.Add(actions);
        return new Expander
        {
            Header = head,
            Content = more,
            HorizontalAlignment = HorizontalAlignment.Stretch,
            HorizontalContentAlignment = HorizontalAlignment.Stretch,
        };
    }

    private async void Failed()
    {
        var mine = asked;
        column.Children.Add(About(Texts.Get("diag_failed_about")));
        var waiting = Waiting();
        column.Children.Add(waiting);
        var failed = await Ask(async () => await Hub.Bridge.FailedWork());
        // There may be more than the server lists at a time.
        var count = Math.Max((int)await AppModel.Or(async () => await Hub.Bridge.FailedWorkCount(), 0u), failed?.Length ?? 0);
        if (mine != asked) return;
        column.Children.Remove(waiting);
        if (failed == null) return;
        column.Children.Add(Heading(count == 0 ? Texts.Get("diag_nothing_failed") : Texts.Plural("diag_failed_count", count)));
        if (count > failed.Length) column.Children.Add(About(Texts.Plural("mng_failed_first", failed.Length)));
        if (failed.Length == 0) return;
        foreach (var work in failed) column.Children.Add(Work(work));
        var all = Ui.Row(8,
            Ui.Button(Texts.Get("diag_try_all_again"), () => SettleSure(false, null, null,
                Texts.Get("diag_try_all_title"), Texts.Get("diag_try_all_about"), Texts.Get("diag_try_again"))),
            Ui.Button(Texts.Get("diag_throw_all_away"), () => SettleSure(true, null, null,
                Texts.Get("diag_throw_all_title"), Texts.Get("diag_throw_all_about"), Texts.Get("diag_throw_away_done"))));
        all.Margin = new Thickness(0, 12, 0, 0);
        column.Children.Add(all);
    }

    // ---- What is incomplete in the libraries ----

    private async void Redo(Finding[] items)
    {
        var bridge = Hub.Bridge;
        await model.Guarded(async () =>
        {
            var started = 0;
            // Each kind with what the server does again for it.
            foreach (var group in items.Where(item => item.Redo != null).GroupBy(item => item.Redo!))
            {
                started += (int)(await bridge.RedoFor(group.Key, group.Select(item => item.Id).ToArray())).Started;
            }
            model.Say(Texts.Plural("diag_started_again", started));
        });
    }

    private async void Incomplete()
    {
        var mine = asked;
        var bridge = Hub.Bridge;
        var checks = bridge.LibraryChecks();
        var libraries = (await AppModel.Or(async () => await bridge.AdminLibraries(), [])).Where(library => library.Kind != "PHOTO").ToArray();
        if (mine != asked) return;
        var check = new ComboBox { Header = Texts.Get("diag_look_for"), MinWidth = 260 };
        foreach (var one in checks) check.Items.Add(one.Title);
        check.SelectedIndex = 0;
        var library = new ComboBox { Header = Texts.Get("diag_library"), MinWidth = 220 };
        library.Items.Add(Texts.Get("diag_all_libraries"));
        foreach (var one in libraries) library.Items.Add(one.Title);
        library.SelectedIndex = 0;
        var about = About("");
        about.Margin = new Thickness(2, 8, 0, 0);
        var body = new StackPanel { Spacing = 6 };
        var looked = 0;
        async void Look()
        {
            var now = ++looked;
            var chosen = checks[Math.Max(check.SelectedIndex, 0)];
            about.Text = chosen.Description;
            body.Children.Clear();
            body.Children.Add(Waiting());
            var found = await Ask(async () => await bridge.LibraryFindings(chosen.Id, library.SelectedIndex > 0 ? libraries[library.SelectedIndex - 1].Id : null));
            if (now != looked || mine != asked) return;
            body.Children.Clear();
            if (found == null) return;
            body.Children.Add(Heading(found.Total > found.Items.Length
                ? Texts.Get("diag_found_first", found.Total, found.Items.Length)
                : Texts.Plural("diag_found", (int)found.Total)));
            foreach (var one in found.Items)
            {
                var lines = Ui.Column(2, Ui.Text(one.Title ?? one.Id));
                var under = Ui.Text(string.Join(" • ", new[] { one.Kind, one.Detail }.Where(text => !string.IsNullOrWhiteSpace(text))), "Caption", dim: true);
                under.IsTextSelectionEnabled = true;
                lines.Children.Add(under);
                FrameworkElement line = one.Redo != null
                    ? Ui.Across(0, 16, lines, PlayerParts.IconButton("\uE72C", Texts.Get("diag_try_this_again"), () => Redo([one])))
                    : lines;
                body.Children.Add(Ui.Card(line, new Thickness(16, 10, 16, 10)));
            }
            // Two folders for one title are not solved by trying again.
            if (chosen.Id != "DuplicateTmdbIds" && found.Items.Any(one => one.Redo != null))
            {
                var all = Ui.Row(8, Ui.Button(Texts.Get("diag_try_these_again"), () => Redo(found.Items)));
                all.Margin = new Thickness(0, 12, 0, 0);
                body.Children.Add(all);
            }
        }
        check.SelectionChanged += (_, _) => Look();
        library.SelectionChanged += (_, _) => Look();
        column.Children.Add(Ui.Row(12, check, library));
        column.Children.Add(about);
        column.Children.Add(body);
        Look();
    }

    // ---- What the upkeep found ----

    private async void Upkeep()
    {
        var mine = asked;
        var waiting = Waiting();
        column.Children.Add(waiting);
        var found = await Ask(async () => await Hub.Bridge.MaintenanceReport());
        var directories = await AppModel.Or(async () => await Hub.Bridge.ServerDirectories(null), []);
        if (mine != asked) return;
        column.Children.Remove(waiting);
        if (directories.Length > 0)
        {
            // Having a directory checked now, rather than waiting for the night.
            var directory = new ComboBox { MinWidth = 320, PlaceholderText = Texts.Get("mng_check_which") };
            Ui.Name(directory, Texts.Get("mng_check_which"));
            foreach (var one in directories) directory.Items.Add(new ComboBoxItem { Content = $"{one.Name} • {one.Library}", Tag = one });
            var check = Ui.Button(Texts.Get("mng_check_missing"), () =>
            {
                if ((directory.SelectedItem as ComboBoxItem)?.Tag is not ServerDirectory chosen) return;
                model.Act(async () => model.Say(Texts.Get(await Hub.Bridge.CheckMissingFiles(chosen.Node, chosen.Id) ? "diag_checking" : "diag_checking_already")));
            });
            check.IsEnabled = false;
            directory.SelectionChanged += (_, _) => check.IsEnabled = directory.SelectedItem != null;
            column.Children.Add(About(Texts.Get("mng_check_about")));
            column.Children.Add(Ui.Row(8, directory, check));
        }
        if (found == null) return;
        if (found.Length == 0) column.Children.Add(About(Texts.Get("diag_no_upkeep")));
        else column.Children.Add(new ReportList(found));
    }

    // ---- A file ----

    private void File()
    {
        var mine = asked;
        var bridge = Hub.Bridge;
        var body = new StackPanel { Spacing = 6 };
        var looked = 0;
        async void Show(Func<Task<PathReport>> ask)
        {
            var now = ++looked;
            body.Children.Clear();
            body.Children.Add(Waiting());
            var found = await Ask(ask);
            if (now != looked || mine != asked) return;
            body.Children.Clear();
            if (found == null) return;
            body.Children.Add(new ReportList(found.Sections));
            var conversion = new StackPanel { Spacing = 6 };
            var actions = Ui.Row(8);
            actions.Margin = new Thickness(0, 12, 0, 0);
            if (found.File is { } file)
            {
                actions.Children.Add(Ui.Button(Texts.Get("diag_conversion"), async () =>
                {
                    if (await Ask(async () => await bridge.TranscodeReport(file)) is not { } state || now != looked) return;
                    conversion.Children.Clear();
                    conversion.Children.Add(Heading(Texts.Get("diag_conversion_title")));
                    conversion.Children.Add(new ReportList(state));
                }));
                actions.Children.Add(Ui.Button(Texts.Get("diag_look_again"), () => model.Act(async () =>
                    model.Say(Texts.Plural("diag_started_again", (int)(await bridge.LookAtFileAgain(file)).Started)))));
            }
            if (found.Directory is { } directory)
            {
                actions.Children.Add(Ui.Button(Texts.Get("diag_check_directory"), () => model.Act(async () =>
                    model.Say(Texts.Get(await bridge.CheckMissingFiles(found.Node, directory) ? "diag_checking" : "diag_checking_already")))));
            }
            if (actions.Children.Count > 0) body.Children.Add(actions);
            body.Children.Add(conversion);
        }

        var path = new TextBox { PlaceholderText = Texts.Get("diag_path") };
        void LookAtPath()
        {
            var typed = path.Text.Trim();
            if (typed.Length > 0) Show(async () => await bridge.PathReport(typed));
        }
        path.KeyDown += (_, pressed) =>
        {
            if (pressed.Key == Windows.System.VirtualKey.Enter) LookAtPath();
        };
        column.Children.Add(About(Texts.Get("diag_file_about")));
        column.Children.Add(Ui.Across(0, 8, path, Ui.Button(Texts.Get("diag_look"), LookAtPath, accent: true)));
        column.Children.Add(body);
        if (item != null) OfItem(item, body, Show, mine);
    }

    /// <summary>The file of a film or an episode: the one there is, or the one that is chosen.</summary>
    private async void OfItem(string id, StackPanel body, Action<Func<Task<PathReport>>> show, int mine)
    {
        var bridge = Hub.Bridge;
        body.Children.Add(Waiting());
        var files = await Ask(async () => await bridge.ServerFiles(id));
        if (mine != asked) return;
        body.Children.Clear();
        if (files == null) return;
        if (files.Length == 0) body.Children.Add(About(Texts.Get("diag_no_file")));
        else if (files.Length == 1) show(async () => await bridge.FileReport(files[0].Id));
        else
        {
            foreach (var file in files)
            {
                body.Children.Add(Ui.CardButton(Ui.Text(file.Path), () => show(async () => await bridge.FileReport(file.Id))));
            }
        }
    }

    // ---- The settings of a node ----

    private async void Settings()
    {
        var mine = asked;
        var bridge = Hub.Bridge;
        column.Children.Add(About(Texts.Get("diag_settings_about")));
        var details = await AppModel.Or<ServerDetails?>(async () => await bridge.ServerDetails(), null);
        if (mine != asked) return;
        var nodes = details?.Nodes ?? [];
        var node = new ComboBox { MinWidth = 220 };
        foreach (var one in nodes) node.Items.Add(one.Name);
        var search = new AutoSuggestBox { PlaceholderText = Texts.Get("diag_search_settings"), QueryIcon = new SymbolIcon(Symbol.Find) };
        var report = new ReportList();
        var body = new StackPanel { Spacing = 6 };
        var looked = 0;
        async void Look()
        {
            var now = ++looked;
            body.Children.Clear();
            body.Children.Add(Waiting());
            var found = await Ask(async () => await bridge.NodeConfig(node.SelectedIndex >= 0 ? nodes[node.SelectedIndex].Url : null));
            if (now != looked || mine != asked) return;
            body.Children.Clear();
            if (found == null) return;
            report.Sections = found;
            body.Children.Add(report);
        }
        search.TextChanged += (_, _) => report.Filter = search.Text;
        // One node needs no choosing.
        column.Children.Add(nodes.Length > 1 ? Ui.Across(1, 8, node, search) : search);
        column.Children.Add(body);
        if (nodes.Length > 1)
        {
            node.SelectedIndex = 0;
            node.SelectionChanged += (_, _) => Look();
        }
        Look();
    }
}
