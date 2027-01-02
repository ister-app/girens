using Girens.Core;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Controls;

namespace Girens.Views;

/// <summary>
/// What who runs an Ister server can do from here: see its nodes, say who
/// sees which library, start its upkeep, and watch what it is busy with.
/// </summary>
internal sealed class AdminView : Grid
{
    private readonly AppModel model;
    private readonly StackPanel column = new() { Padding = new Thickness(36, 0, 36, 36), Spacing = 6 };
    /// <summary>What the server is busy with, as it told last.</summary>
    private ServerActivity? activity;
    private bool watching;
    private string part = "admin_server";
    private int asked;
    private UploadPart? upload;

    /// <param name="open">The part to open on: <c>users</c>, <c>activity</c>, <c>photos</c> or <c>upload</c>.</param>
    public AdminView(AppModel model, string? open = null)
    {
        this.model = model;
        string[] names = ["admin_server", "admin_users", "admin_activity", "mng_photo_folders", "mng_upload"];
        part = open switch
        {
            "users" => names[1],
            "activity" => names[2],
            "photos" => names[3],
            "upload" => names[4],
            _ => names[0],
        };
        RowDefinitions.Add(new RowDefinition { Height = GridLength.Auto });
        RowDefinitions.Add(new RowDefinition());
        var tabs = new SelectorBar { Margin = new Thickness(30, 8, 24, 8) };
        foreach (var name in names)
        {
            tabs.Items.Add(new SelectorBarItem { Text = Texts.Get(name), Tag = name });
        }
        tabs.SelectedItem = tabs.Items[Array.IndexOf(names, part)];
        tabs.SelectionChanged += (_, _) =>
        {
            part = tabs.SelectedItem?.Tag as string ?? part;
            column.Children.Clear();
            Fill();
        };
        Children.Add(tabs);
        // Only a server that tells what went wrong on it has this.
        var diagnostics = Ui.Button(Texts.Get("diagnostics"), () => model.Open(new Page.Diagnostics()));
        diagnostics.HorizontalAlignment = HorizontalAlignment.Right;
        diagnostics.VerticalAlignment = VerticalAlignment.Center;
        diagnostics.Margin = new Thickness(0, 0, 36, 0);
        diagnostics.Visibility = Visibility.Collapsed;
        Children.Add(diagnostics);
        var scroll = new ScrollViewer { Content = column };
        SetRow(scroll, 1);
        Children.Add(scroll);
        Loaded += async (_, _) =>
        {
            Fill();
            Watch();
            if (await AppModel.Or(() => Hub.Bridge.HasDiagnostics(), false)) diagnostics.Visibility = Visibility.Visible;
        };
        Unloaded += async (_, _) =>
        {
            watching = false;
            await AppModel.Or(async () =>
            {
                await Hub.Bridge.UnwatchServerActivity();
                return true;
            }, false);
        };
    }

    /// <summary>Keeps what the server is busy with up to date, for as long as the view is there.</summary>
    private async void Watch()
    {
        if (watching) return;
        watching = true;
        while (watching)
        {
            var told = await AppModel.Or<ServerActivity?>(async () => await Hub.Bridge.WatchServerActivity(), null);
            // The server stopped telling, or the view went away.
            if (told == null || !watching) break;
            activity = told;
            if (part == "admin_activity") Fill();
        }
        watching = false;
    }

    private static TextBlock Heading(string text)
    {
        var heading = Ui.Text(text, "BodyStrong");
        heading.Margin = new Thickness(2, 18, 0, 4);
        return heading;
    }

    private static Border Line(string title, string? about, FrameworkElement? end = null)
    {
        var lines = Ui.Column(2, Ui.Text(title));
        if (!string.IsNullOrWhiteSpace(about)) lines.Children.Add(Ui.Text(about, "Caption", dim: true));
        return Ui.Card(end != null ? Ui.Across(0, 16, lines, end) : lines, new Thickness(16, 12, 16, 12));
    }

    private void Start(Func<Task> work) => model.Act(async () =>
    {
        await work();
        model.Say(Texts.Get("admin_started"));
    });

    private async void Fill()
    {
        var mine = ++asked;
        var parts = part switch
        {
            "mng_photo_folders" => await PhotoFolders.Parts(model, Fill),
            // The form stays as it was filled in while files are sent.
            "mng_upload" => [upload ??= new UploadPart(model)],
            "admin_users" => await Users(),
            "admin_activity" => await Activity(),
            _ => await Server(),
        };
        if (mine != asked || parts == null) return;
        column.Children.Clear();
        foreach (var one in parts) column.Children.Add(one);
    }

    private async Task<List<UIElement>?> Server()
    {
        var bridge = Hub.Bridge;
        var details = await AppModel.Or<ServerDetails?>(async () => await bridge.ServerDetails(), null);
        var libraries = await AppModel.Or<AdminLibrary[]?>(async () => await bridge.AdminLibraries(), null);
        if (details == null || libraries == null) return null;
        var parts = new List<UIElement> { Heading(Texts.Get("server")), Line(details.Name, details.Url) };
        foreach (var node in details.Nodes) parts.Add(Line(node.Name, $"{Texts.Get("version", node.Version)} • {node.Url}"));
        parts.Add(Heading(Texts.Get("libraries")));
        foreach (var library in libraries)
        {
            var forAll = new ToggleSwitch { IsOn = library.ForAll, OnContent = null, OffContent = null, MinWidth = 0 };
            forAll.Toggled += (_, _) => model.Act(async () =>
            {
                await bridge.SetLibraryForAll(library.Id, forAll.IsOn);
                Fill();
            });
            var more = PlayerParts.IconButton(Glyph.More, Texts.Get("more"), () => { });
            var menu = new MenuFlyout();
            var scan = new MenuFlyoutItem { Text = Texts.Get("scan_library") };
            scan.Click += (_, _) => Start(() => bridge.ScanLibraries(library.Id));
            var fetch = new MenuFlyoutItem { Text = Texts.Get("fetch_missing") };
            fetch.Click += (_, _) => Start(() => bridge.FetchMissingMetadata(library.Id));
            menu.Items.Add(scan);
            menu.Items.Add(fetch);
            more.Flyout = menu;
            parts.Add(Line(library.Title, Texts.Get(library.ForAll ? "library_for_all" : "library_restricted"), Ui.Row(8, forAll, more)));
        }
        parts.Add(Ui.Text(Texts.Get("library_for_all_hint"), "Caption", dim: true));
        parts.Add(Heading(Texts.Get("maintenance")));
        parts.Add(Ui.Row(8,
            Ui.Button(Texts.Get("scan_all"), () => Start(() => bridge.ScanLibraries(null))),
            Ui.Button(Texts.Get("fetch_missing"), () => Start(() => bridge.FetchMissingMetadata(null))),
            Ui.Button(Texts.Get("rebuild_search"), () => Start(() => bridge.RebuildSearchIndex()))));
        // A fourth one no longer fits beside the others.
        parts.Add(Ui.Row(8, Ui.Button(Texts.Get("mng_refresh_podcasts"), () => Start(() => bridge.RefreshPodcasts()))));
        parts.AddRange(await Computers());
        return parts;
    }

    /// <summary>
    /// The computers that were added to convert video for the server, each
    /// with what who runs the server can do with it. Nothing when there are
    /// none, or when the server has no such thing.
    /// </summary>
    private async Task<List<UIElement>> Computers()
    {
        var bridge = Hub.Bridge;
        var computers = await AppModel.Or(() => bridge.ClusterComputers(), []);
        var parts = new List<UIElement>();
        if (computers.Length == 0) return parts;
        parts.Add(Heading(Texts.Get("helper_computers")));
        parts.Add(Ui.Text(Texts.Get("helper_computers_about"), "Caption", dim: true));
        foreach (var computer in computers)
        {
            var state = Texts.Get(!computer.Approved ? "helper_waiting_in"
                : computer.Connected ? "helper_connected"
                : "helper_not_connected");
            var about = string.Join(" · ", new[] { state, computer.AddedByName, computer.Platform }.Where(one => one != null));
            var remove = PlayerParts.IconButton(Glyph.Delete, Texts.Get("helper_remove_computer"), () => Change(
                () => bridge.RemoveClusterComputer(computer.Id), "helper_remove_computer_failed"));
            ToolTipService.SetToolTip(remove, Texts.Get("helper_remove_computer"));
            // One that somebody else added waits until it is let in.
            var letIn = computer.Approved ? null : Ui.Button(Texts.Get("helper_let_in"), () => Change(
                () => bridge.ApproveClusterComputer(computer.Id), "helper_let_in_failed"), accent: true);
            parts.Add(Line(computer.Name, about, Ui.Row(8, letIn, remove)));
        }
        return parts;
    }

    /// <summary>Does something with a computer of the cluster and shows the list as it is after it.</summary>
    private async void Change(Func<Task> work, string failed)
    {
        try
        {
            await work();
            Fill();
        }
        catch (BridgeException err)
        {
            Log.Write($"{err.GetType().Name}: {err.Message}");
            model.Say(Texts.Get(failed));
        }
    }

    private async Task<List<UIElement>?> Users()
    {
        var bridge = Hub.Bridge;
        var users = await AppModel.Or<AdminUser[]?>(async () => await bridge.AdminUsers(), null);
        var libraries = await AppModel.Or<AdminLibrary[]?>(async () => await bridge.AdminLibraries(), null);
        if (users == null || libraries == null) return null;
        var restricted = libraries.Where(library => !library.ForAll).ToList();
        var parts = new List<UIElement>();
        foreach (var user in users)
        {
            var about = string.Join(" • ", new[] { user.Email, user.Admin ? Texts.Get("admin") : null }.Where(one => one != null));
            var sees = new StackPanel { Spacing = 2 };
            // The libraries that are not for all: whether this one sees them.
            foreach (var library in restricted)
            {
                var box = new CheckBox { Content = library.Title, IsChecked = user.Libraries.Contains(library.Id) };
                box.Click += (_, _) => model.Act(() => bridge.SetUserLibraryAccess(user.Id, library.Id, box.IsChecked == true));
                sees.Children.Add(box);
            }
            var head = Ui.Column(2, Ui.Text(user.Name ?? user.Email ?? user.Id));
            if (about.Length > 0) head.Children.Add(Ui.Text(about, "Caption", dim: true));
            parts.Add(restricted.Count == 0
                ? Ui.Card(head, new Thickness(16, 12, 16, 12))
                : new Expander
                {
                    Header = head,
                    Content = sees,
                    HorizontalAlignment = HorizontalAlignment.Stretch,
                    HorizontalContentAlignment = HorizontalAlignment.Left,
                });
        }
        parts.Add(Ui.Text(Texts.Get(restricted.Count == 0 ? "users_all_see_all" : "users_hint"), "Caption", dim: true));
        return parts;
    }

    private async Task<List<UIElement>?> Activity()
    {
        // Until the server told of a change: what it is busy with now.
        var known = activity ?? await AppModel.Or<ServerActivity?>(async () => await Hub.Bridge.ServerActivity(), null);
        if (known == null) return null;
        var parts = new List<UIElement>();
        foreach (var node in known.Nodes)
        {
            parts.Add(Heading(node.Node));
            if (node.About is { } about)
            {
                // The build, FFmpeg and the database connections of the node.
                var told = Ui.Text(about.Text, "Caption", dim: true);
                if (ReportList.Mark(about.Tone) is { } mark) told.Foreground = Ui.Brush(mark.Brush);
                told.Margin = new Thickness(2, 0, 0, 4);
                parts.Add(told);
            }
            parts.Add(Line(Texts.Get("work_done", (int)(node.Done ?? 0)),
                node.Failed is > 0 ? Texts.Get("work_failed", (int)node.Failed) : null));
            foreach (var work in node.WorkingOn)
            {
                parts.Add(Line(work.Subject ?? work.Context ?? work.Kind,
                    string.Join(" • ", new[] { work.Subject != null ? work.Context : null, work.Step ?? work.Kind }.Where(one => one != null))));
            }
            if (node.WorkingOn.Length == 0) parts.Add(Line(Texts.Get("work_idle"), null));
        }
        if (known.Transcodes.Length > 0)
        {
            parts.Add(Heading(Texts.Get("transcodes")));
            foreach (var transcode in known.Transcodes) parts.Add(Line(transcode.Title ?? transcode.Quality,
                string.Join(" • ", new[] { transcode.Quality, transcode.Progress, transcode.Node }.Where(one => !string.IsNullOrWhiteSpace(one)))));
        }
        if (known.Queues.Length > 0)
        {
            parts.Add(Heading(Texts.Get("queues_waiting")));
            foreach (var queue in known.Queues) parts.Add(Line(queue.Name, queue.Waiting.ToString()));
        }
        if (known.Failures.Length > 0)
        {
            parts.Add(Heading(Texts.Get("recent_failures")));
            foreach (var failure in known.Failures.Take(30))
            {
                var at = failure.At.Length >= 19 ? failure.At[..19].Replace('T', ' ') : failure.At;
                parts.Add(Line(failure.Kind ?? failure.Node, string.Join("\n", new[] { failure.Message, at }.Where(one => one != null))));
            }
        }
        // How full the converters are and how the last conversions ended.
        if (known.More.Length > 0) parts.Add(new ReportList(known.More));
        return parts;
    }
}
