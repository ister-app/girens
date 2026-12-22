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
    private readonly DispatcherTimer again = new() { Interval = TimeSpan.FromSeconds(3) };
    private string part = "admin_server";
    private int asked;

    public AdminView(AppModel model)
    {
        this.model = model;
        RowDefinitions.Add(new RowDefinition { Height = GridLength.Auto });
        RowDefinitions.Add(new RowDefinition());
        var tabs = new SelectorBar { Margin = new Thickness(30, 8, 24, 8) };
        foreach (var name in new[] { "admin_server", "admin_users", "admin_activity" })
        {
            tabs.Items.Add(new SelectorBarItem { Text = Texts.Get(name), Tag = name });
        }
        tabs.SelectedItem = tabs.Items[0];
        tabs.SelectionChanged += (_, _) =>
        {
            part = tabs.SelectedItem?.Tag as string ?? part;
            column.Children.Clear();
            Fill();
        };
        Children.Add(tabs);
        var scroll = new ScrollViewer { Content = column };
        SetRow(scroll, 1);
        Children.Add(scroll);
        // What the server works on changes by the second.
        again.Tick += (_, _) =>
        {
            if (part == "admin_activity") Fill();
        };
        Loaded += (_, _) =>
        {
            again.Start();
            Fill();
        };
        Unloaded += (_, _) => again.Stop();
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
        return parts;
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

    private static async Task<List<UIElement>?> Activity()
    {
        var known = await AppModel.Or<ServerActivity?>(async () => await Hub.Bridge.ServerActivity(), null);
        if (known == null) return null;
        var parts = new List<UIElement>();
        foreach (var node in known.Nodes)
        {
            parts.Add(Heading(node.Node));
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
            foreach (var transcode in known.Transcodes) parts.Add(Line(transcode.Title ?? transcode.Quality, $"{transcode.Quality} • {transcode.Node}"));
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
        return parts;
    }
}
