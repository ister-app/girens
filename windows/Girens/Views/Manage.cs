using System.Collections.ObjectModel;
using Girens.Core;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Controls;
using Windows.Storage.Pickers;

namespace Girens.Views;

/// <summary>The folders the photos are in, with who each is for: to give one to somebody, to everybody or to nobody.</summary>
internal static class PhotoFolders
{
    public static async Task<List<UIElement>?> Parts(AppModel model, Action refill)
    {
        var bridge = Hub.Bridge;
        var folders = await AppModel.Or<PhotoFolderOwner[]?>(async () => await bridge.PhotoFolderOwners(), null);
        var users = await AppModel.Or<AdminUser[]?>(async () => await bridge.AdminUsers(), null);
        if (folders == null || users == null) return null;
        var parts = new List<UIElement>();
        var about = Ui.Text(Texts.Get(folders.Length == 0 ? "mng_folders_none" : "mng_folders_about"), "Body", dim: true);
        about.Margin = new Thickness(2, 0, 0, 8);
        parts.Add(about);
        foreach (var folder in folders)
        {
            var name = folder.Name.Length > 0 ? folder.Name : Texts.Get("mng_folder_loose");
            var under = $"{folder.Place} • {Texts.Plural("mng_photos", (int)folder.Photos)}";
            var lines = Ui.Column(2, Ui.Text(name), Ui.Text(under, "Caption", dim: true));
            if (folder.Album is { } album)
            {
                // The folder of an album goes with the album.
                var of = Ui.Text(Texts.Get("mng_folder_of_album", album), "Caption", dim: true);
                of.VerticalAlignment = VerticalAlignment.Center;
                parts.Add(Ui.Card(Ui.Across(0, 16, lines, of), new Thickness(16, 12, 16, 12)));
                continue;
            }
            var owner = new ComboBox { MinWidth = 220, VerticalAlignment = VerticalAlignment.Center };
            Ui.Name(owner, Texts.Get("mng_folder_for"));
            owner.Items.Add(new ComboBoxItem { Content = Texts.Get("mng_nobody"), Tag = "", IsSelected = folder.OwnerId == null && !folder.ForAll });
            owner.Items.Add(new ComboBoxItem { Content = Texts.Get("mng_everybody"), Tag = "*", IsSelected = folder.ForAll });
            foreach (var user in users)
            {
                owner.Items.Add(new ComboBoxItem
                {
                    Content = user.Name ?? user.Email ?? user.Id,
                    Tag = user.Id,
                    IsSelected = !folder.ForAll && folder.OwnerId == user.Id,
                });
            }
            owner.SelectionChanged += (_, _) =>
            {
                if ((owner.SelectedItem as ComboBoxItem)?.Tag is not string chosen) return;
                model.Act(async () =>
                {
                    try
                    {
                        await bridge.SetPhotoFolderOwner(folder.Id, chosen is "" or "*" ? null : chosen, chosen == "*");
                    }
                    finally
                    {
                        refill();
                    }
                });
            };
            parts.Add(Ui.Card(Ui.Across(0, 16, lines, owner), new Thickness(16, 12, 16, 12)));
        }
        return parts;
    }
}

/// <summary>
/// Sending files of this computer into a library: where they go, what the
/// server would make of each of them, and how far they are.
/// </summary>
internal sealed class UploadPart : StackPanel
{
    /// <summary>For trying without a hand on the mouse: the name of a directory and the folder to send.</summary>
    public static (string Directory, string Path)? Preset;
    /// <summary>The one that shows, for the same.</summary>
    public static UploadPart? Current;

    /// <summary>How many lines of files a preview shows at most; what is wrong comes first.</summary>
    private const int Most = 200;

    private readonly AppModel model;
    private readonly ComboBox directory = new() { Header = Texts.Get("mng_upload_to"), HorizontalAlignment = HorizontalAlignment.Stretch };
    private readonly TextBlock chosen = Ui.Text(Texts.Get("mng_upload_nothing_chosen"), "Body", dim: true);
    private readonly TextBox name = new() { Header = Texts.Get("mng_upload_name") };
    private readonly TextBox under = new() { Header = Texts.Get("mng_upload_under"), PlaceholderText = Texts.Get("mng_upload_under_hint") };
    private readonly ToggleSwitch loose = new() { Header = Texts.Get("mng_upload_loose"), OnContent = null, OffContent = null };
    private readonly ToggleSwitch overwrite = new() { Header = Texts.Get("mng_upload_overwrite"), OnContent = null, OffContent = null };
    private readonly Button preview;
    private readonly Button send;
    private readonly StackPanel previewed = new() { Spacing = 6 };
    private readonly StackPanel progress = new() { Spacing = 8 };
    private ServerDirectory[] directories = [];
    private UploadEntry[] entries = [];
    /// <summary>The folder the entries are in.</summary>
    private string? path;
    private int asked;
    /// <summary>What the form held when it last changed.</summary>
    private string form = "";

    public UploadPart(AppModel model)
    {
        this.model = model;
        Spacing = 12;
        preview = Ui.Button(Texts.Get("mng_upload_preview"), Preview);
        send = Ui.Button(Texts.Get("mng_upload_send"), Send, accent: true);
        var about = Ui.Text(Texts.Get("mng_upload_about"), "Body", dim: true);
        chosen.VerticalAlignment = VerticalAlignment.Center;
        Children.Add(about);
        Children.Add(directory);
        Children.Add(Ui.Row(8,
            Ui.Button(Texts.Get("mng_upload_folder"), ChooseFolder),
            Ui.Button(Texts.Get("mng_upload_files"), ChooseFiles),
            chosen));
        Children.Add(name);
        Children.Add(under);
        Children.Add(Ui.Row(24, loose, overwrite));
        Children.Add(Ui.Row(8, preview, send));
        Children.Add(progress);
        Children.Add(previewed);

        // What was previewed is no longer what would be sent.
        void Changed()
        {
            // A box tells of its new text later, also when the text was put there before a preview.
            var now = $"{directory.SelectedIndex}\n{name.Text}\n{under.Text}\n{loose.IsOn}\n{overwrite.IsOn}";
            if (now == form) return;
            form = now;
            asked++;
            previewed.Children.Clear();
            name.IsEnabled = !loose.IsOn;
            Check(false);
        }
        directory.SelectionChanged += (_, _) => Changed();
        name.TextChanged += (_, _) => Changed();
        under.TextChanged += (_, _) => Changed();
        loose.Toggled += (_, _) => Changed();
        overwrite.Toggled += (_, _) => Changed();
        Check(false);

        IDisposable? watching = null;
        Loaded += (_, _) =>
        {
            Current = this;
            watching ??= model.Watch(Progress, nameof(AppModel.LibraryUpload));
            Fill();
        };
        Unloaded += (_, _) =>
        {
            if (Current == this) Current = null;
            watching?.Dispose();
            watching = null;
        };
    }

    private bool Running => model.LibraryUpload is { Ended: null };

    private void Check(bool seen)
    {
        preview.IsEnabled = Plan() != null;
        send.IsEnabled = seen && !Running;
    }

    private async void Fill()
    {
        if (directories.Length > 0) return;
        // The photos are sent from where they show.
        directories = (await AppModel.Or(async () => await Hub.Bridge.ServerDirectories(null), [])).Where(one => one.Kind != "PHOTO").ToArray();
        directory.Items.Clear();
        foreach (var one in directories)
        {
            directory.Items.Add(new ComboBoxItem
            {
                Content = Ui.Column(0, Ui.Text(one.Name, wrap: false), Ui.Text(one.About, "Caption", dim: true, wrap: false)),
                Tag = one,
                IsEnabled = one.Writable,
            });
        }
        if (Preset is { } preset)
        {
            Preset = null;
            directory.SelectedIndex = Array.FindIndex(directories, one => one.Name == preset.Directory);
            await Take(preset.Path, null);
            Preview();
        }
    }

    /// <summary>Takes what is in the folder at <paramref name="folder"/>, or only <paramref name="files"/> of it.</summary>
    private async Task Take(string folder, IReadOnlyList<string>? files)
    {
        UploadEntry[] found = [];
        if (files == null)
        {
            if (!await model.Guarded(async () => found = await Hub.Bridge.LocalUploadEntries(folder))) return;
        }
        else
        {
            found = files.Select(file => new UploadEntry(Path.GetFileName(file), (ulong)new FileInfo(file).Length)).ToArray();
        }
        path = folder;
        entries = found;
        chosen.Text = Texts.Get("mng_upload_chosen", files is { Count: 1 } ? files[0] : folder, Texts.Plural("mng_files", found.Length));
        // A folder keeps its name; loose files get a folder of their own only when it is one film or the like.
        loose.IsOn = files is { Count: > 1 };
        name.Text = files switch
        {
            null => Path.GetFileName(folder.TrimEnd('\\', '/')),
            { Count: 1 } => Path.GetFileNameWithoutExtension(files[0]),
            _ => "",
        };
        asked++;
        previewed.Children.Clear();
        Check(false);
    }

    private async void ChooseFolder()
    {
        var picker = new FolderPicker { SuggestedStartLocation = PickerLocationId.VideosLibrary };
        picker.FileTypeFilter.Add("*");
        WinRT.Interop.InitializeWithWindow.Initialize(picker, WinRT.Interop.WindowNative.GetWindowHandle(App.Window));
        if (await picker.PickSingleFolderAsync() is { } folder) await Take(folder.Path, null);
    }

    private async void ChooseFiles()
    {
        var picker = new FileOpenPicker { SuggestedStartLocation = PickerLocationId.VideosLibrary };
        picker.FileTypeFilter.Add("*");
        WinRT.Interop.InitializeWithWindow.Initialize(picker, WinRT.Interop.WindowNative.GetWindowHandle(App.Window));
        var files = await picker.PickMultipleFilesAsync();
        // Files that are chosen together are in one folder.
        if (files.Count > 0 && Path.GetDirectoryName(files[0].Path) is { } folder) await Take(folder, files.Select(file => file.Path).ToList());
    }

    /// <summary>What is asked for, or nothing while something is missing.</summary>
    private UploadPlan? Plan()
    {
        if ((directory.SelectedItem as ComboBoxItem)?.Tag is not ServerDirectory to || entries.Length == 0) return null;
        var called = loose.IsOn ? null : name.Text.Trim();
        if (called is { Length: 0 }) return null;
        var parent = under.Text.Trim().Replace('\\', '/').Trim('/');
        return new UploadPlan(to.Id, to.Node, parent.Length > 0 ? parent : null, called, overwrite.IsOn, entries);
    }

    private async void Preview()
    {
        if (Plan() is not { } plan) return;
        var mine = ++asked;
        previewed.Children.Clear();
        previewed.Children.Add(new ProgressRing { IsActive = true, HorizontalAlignment = HorizontalAlignment.Center, Margin = new Thickness(0, 16, 0, 0) });
        UploadPreview? found = null;
        await model.Guarded(async () => found = await Hub.Bridge.UploadPreview(plan));
        if (mine != asked) return;
        previewed.Children.Clear();
        if (found == null) return;
        var summary = Ui.Text(found.Summary, "BodyStrong");
        summary.Margin = new Thickness(2, 8, 0, 0);
        previewed.Children.Add(summary);
        // What is left out or cannot be stored is what to look at.
        var wrong = found.Files.Where(file => file.Tone != ReportTone.Good).ToArray();
        var right = found.Files.Where(file => file.Tone == ReportTone.Good).ToArray();
        var sections = new List<ReportSection>();
        if (found.Folders.Length > 0) sections.Add(new ReportSection(Texts.Get("mng_upload_folders"), found.Folders));
        if (wrong.Length > 0) sections.Add(new ReportSection(Texts.Get("mng_upload_left_out"), wrong.Take(Most).ToArray()));
        if (right.Length > 0) sections.Add(new ReportSection(Texts.Get("mng_upload_sent"), right.Take(Math.Max(0, Most - wrong.Length)).ToArray()));
        previewed.Children.Add(new ReportList(sections.ToArray()));
        var hidden = found.Files.Length - Math.Min(wrong.Length, Most) - Math.Min(right.Length, Math.Max(0, Most - wrong.Length));
        if (hidden > 0) previewed.Children.Add(Ui.Text(Texts.Plural("mng_upload_more", hidden), "Caption", dim: true));
        Check(found.Count > 0);
    }

    /// <summary>Sends what the last preview showed.</summary>
    public void Send()
    {
        if (Plan() is not { } plan || path == null || Running) return;
        send.IsEnabled = false;
        model.SendToLibrary(plan, path);
    }

    private void Progress()
    {
        progress.Children.Clear();
        progress.Visibility = model.LibraryUpload == null ? Visibility.Collapsed : Visibility.Visible;
        if (model.LibraryUpload is not { } upload)
        {
            Check(previewed.Children.OfType<ReportList>().Any());
            return;
        }
        send.IsEnabled = false;
        if (upload.Ended is { } ended)
        {
            var said = Ui.Text(ended, "BodyStrong");
            said.VerticalAlignment = VerticalAlignment.Center;
            progress.Children.Add(Ui.Card(Ui.Across(0, 16, Ui.Column(2, said, Ui.Text(upload.Text, "Caption", dim: true)),
                Ui.Button(Texts.Get("close"), () => model.LibraryUpload = null)), new Thickness(16, 12, 16, 12)));
            return;
        }
        var bar = new ProgressBar { Minimum = 0, Maximum = 1, Value = upload.Part };
        progress.Children.Add(Ui.Card(Ui.Across(0, 16, Ui.Column(8, Ui.Text(upload.Text), bar),
            Ui.Button(Texts.Get("mng_upload_stop"), model.StopLibraryUpload)), new Thickness(16, 12, 16, 12)));
    }
}

/// <summary>The views of a library the user keeps: to open, to change, to throw away, and to make another.</summary>
internal static class ViewsPart
{
    /// <summary>What a view is called together with what it shows.</summary>
    private static string About(SavedView view) => string.Join(" • ", new[]
    {
        SmartPlaylistDialog.KindName(view.Holds),
        view.Section == null ? Texts.Get("mng_view_every_library") : null,
        Texts.Plural("mng_view_rules", view.Rules.Length),
    }.Where(one => one != null));

    public static async Task<UIElement> Make(AppModel model, Section section, FrameworkElement on)
    {
        var bridge = Hub.Bridge;
        var views = await AppModel.Or(async () => await bridge.SavedViews(section.Id), []);
        var column = new StackPanel { Padding = new Thickness(36, 8, 36, 36), Spacing = 6 };
        var about = Ui.Text(Texts.Get(views.Length == 0 ? "mng_views_none" : "mng_views_about"), "Body", dim: true);
        about.Margin = new Thickness(2, 0, 0, 8);
        column.Children.Add(about);
        foreach (var view in views)
        {
            var lines = Ui.Column(2, Ui.Text(view.Name), Ui.Text(About(view), "Caption", dim: true));
            var more = PlayerParts.IconButton(Glyph.More, Texts.Get("more"), () => { });
            more.Flyout = Menu(model, section, view, on);
            var card = Ui.CardButton(Ui.Across(0, 16, lines, more), () => model.Open(new Page.SavedView(section, view)));
            card.Padding = new Thickness(16, 10, 8, 10);
            card.ContextFlyout = Menu(model, section, view, on);
            column.Children.Add(card);
        }
        var add = Ui.Row(8, Ui.Button(Texts.Get("mng_view_new"), async () =>
        {
            if (await SmartPlaylistDialog.ShowView(model, on, section.Id) is not { } made) return;
            model.ServerChanged();
            model.Open(new Page.SavedView(section, made));
        }, accent: views.Length == 0));
        add.Margin = new Thickness(0, 12, 0, 0);
        column.Children.Add(add);
        return new ScrollViewer { Content = column };
    }

    /// <summary>Changes a view when its rules are a plain list; tells why not otherwise.</summary>
    public static async Task<SavedView?> Change(AppModel model, Section section, SavedView view, FrameworkElement on)
    {
        if (!view.Plain)
        {
            model.Say(Texts.Get("mng_view_not_plain"));
            return null;
        }
        var kept = await SmartPlaylistDialog.ShowView(model, on, section.Id, view);
        if (kept != null) model.ServerChanged();
        return kept;
    }

    public static async Task<bool> Delete(AppModel model, SavedView view, FrameworkElement on)
    {
        if (!await NameDialog.Confirm(on, Texts.Get("mng_view_delete"), Texts.Get("mng_view_delete_about", view.Name), Texts.Get("delete"))) return false;
        if (!await model.Guarded(() => Hub.Bridge.DeleteView(view.Id))) return false;
        model.ServerChanged();
        return true;
    }

    private static MenuFlyout Menu(AppModel model, Section section, SavedView view, FrameworkElement on)
    {
        var menu = new MenuFlyout();
        var change = new MenuFlyoutItem { Text = Texts.Get("mng_view_change"), IsEnabled = view.Plain };
        change.Click += async (_, _) => await Change(model, section, view, on);
        var delete = new MenuFlyoutItem { Text = Texts.Get("delete"), Icon = Ui.Icon(Glyph.Delete) };
        delete.Click += async (_, _) => await Delete(model, view, on);
        menu.Items.Add(change);
        menu.Items.Add(delete);
        return menu;
    }
}

/// <summary>What fits a view the user keeps, as it is now.</summary>
internal sealed class SavedViewPage : Grid
{
    private readonly AppModel model;
    private readonly Section section;
    private readonly TextBlock title = Ui.Text("", "Title", wrap: false);
    private readonly TextBlock about = Ui.Text("", "Caption", dim: true);
    private readonly ContentPresenter body = new()
    {
        HorizontalContentAlignment = HorizontalAlignment.Stretch,
        VerticalContentAlignment = VerticalAlignment.Stretch,
    };
    private SavedView view;
    private int asked;

    public SavedViewPage(AppModel model, Section section, SavedView view)
    {
        this.model = model;
        this.section = section;
        this.view = view;
        RowDefinitions.Add(new RowDefinition { Height = GridLength.Auto });
        RowDefinitions.Add(new RowDefinition());
        var change = Ui.Button(Texts.Get("mng_view_change"), async () =>
        {
            if (await ViewsPart.Change(model, section, this.view, this) is not { } kept) return;
            this.view = kept;
            Fill();
        });
        change.IsEnabled = view.Plain;
        var delete = Ui.Button(Texts.Get("delete"), async () =>
        {
            if (await ViewsPart.Delete(model, this.view, this)) model.Back();
        });
        var actions = Ui.Row(8, change, delete);
        actions.VerticalAlignment = VerticalAlignment.Bottom;
        var head = Ui.Across(0, 16, Ui.Column(2, title, about), actions);
        head.Margin = new Thickness(36, 24, 36, 8);
        Children.Add(head);
        SetRow(body, 1);
        Children.Add(body);
        Loaded += (_, _) => Fill();
    }

    private async void Fill()
    {
        var mine = ++asked;
        title.Text = view.Name;
        var places = Bones.Lines(10);
        places.Margin = new Thickness(30, 8, 24, 24);
        body.Content = view.Holds == Kind.Track ? places : new StackPanel { Padding = new Thickness(30, 0, 24, 24), Children = { Bones.Row(view.Holds == Kind.Episode ? 124 : 220, view.Holds == Kind.Episode ? 16.0 / 9.0 : view.Holds is Kind.Artist or Kind.Album ? 1 : 2.0 / 3.0) } };
        Item[]? found = null;
        await model.Guarded(async () => found = await Hub.Bridge.ViewItems(view.Id));
        if (mine != asked) return;
        // A library of films is called as its films are.
        var holds = SmartPlaylistDialog.KindName(view.Holds);
        about.Text = string.Join(" • ", new[] { section.Title, holds == section.Title ? null : holds, found?.Length.ToString() }.Where(one => one != null));
        if (found == null || found.Length == 0)
        {
            var none = Ui.Text(Texts.Get(found == null ? "mng_view_failed" : "mng_view_empty"), dim: true);
            none.HorizontalAlignment = HorizontalAlignment.Center;
            none.VerticalAlignment = VerticalAlignment.Center;
            body.Content = none;
            return;
        }
        // Tracks are told apart by their names: a line each.
        var lines = view.Holds == Kind.Track;
        var wide = view.Holds == Kind.Episode;
        var square = view.Holds is Kind.Artist or Kind.Album;
        var height = wide ? 124.0 : square ? 160.0 : 220.0;
        var width = Math.Round(height * (wide ? 16.0 / 9.0 : square ? 1.0 : 2.0 / 3.0));
        var repeater = lines
            ? Repeated.List<Item>((item, _) => new ItemLine(model, item, numbered: false, () => model.Play(item)))
            : Repeated.Grid<Item>(width + 12, height + 56, (item, _) => new ItemTile(item, height, one => model.Open(new Page.Details(one)), wide: wide));
        repeater.ItemsSource = new ObservableCollection<Placed<Item>>(Repeated.Places(found));
        repeater.Margin = new Thickness(30, 8, 24, 24);
        body.Content = new ScrollViewer { Content = repeater };
    }
}

/// <summary>Who is in an album of photos and what each may do there, for who the album belongs to and its managers.</summary>
internal static class AlbumMembersDialog
{
    private static readonly (string Id, string Name)[] Roles =
    [
        ("VIEWER", "mng_role_viewer"),
        ("CONTRIBUTOR", "mng_role_contributor"),
        ("MANAGER", "mng_role_manager"),
    ];

    private static ComboBox RoleBox(string? role, bool withRemove)
    {
        var box = new ComboBox { MinWidth = 190, VerticalAlignment = VerticalAlignment.Center };
        Ui.Name(box, Texts.Get("mng_member_role"));
        foreach (var (id, text) in Roles) box.Items.Add(new ComboBoxItem { Content = Texts.Get(text), Tag = id, IsSelected = id == role });
        if (withRemove) box.Items.Add(new ComboBoxItem { Content = Texts.Get("mng_member_remove"), Tag = "" });
        return box;
    }

    public static async void Show(AppModel model, FrameworkElement on, PhotoAlbum album)
    {
        var bridge = Hub.Bridge;
        var list = new StackPanel { Spacing = 6, MinWidth = 440 };
        async Task Fill()
        {
            var found = await AppModel.Or<AlbumMembers?>(async () => await bridge.PhotoAlbumMembers(album.Id), null);
            list.Children.Clear();
            if (found == null)
            {
                list.Children.Add(Ui.Text(Texts.Get("mng_members_failed"), dim: true));
                return;
            }
            async void Set(string user, string? role)
            {
                await model.Guarded(() => bridge.SetPhotoAlbumMember(album.Id, user, role));
                await Fill();
            }
            if (found.Members.Length == 0) list.Children.Add(Ui.Text(Texts.Get("mng_members_none"), dim: true));
            foreach (var member in found.Members)
            {
                var role = RoleBox(member.Role, withRemove: true);
                role.SelectionChanged += (_, _) =>
                {
                    if ((role.SelectedItem as ComboBoxItem)?.Tag is string chosen && chosen != member.Role) Set(member.Id, chosen.Length > 0 ? chosen : null);
                };
                list.Children.Add(Ui.Card(Ui.Across(0, 16, Ui.Text(member.Name), role), new Thickness(16, 8, 16, 8)));
            }
            if (found.Others.Length == 0) return;
            var who = new ComboBox { HorizontalAlignment = HorizontalAlignment.Stretch, PlaceholderText = Texts.Get("mng_member_who"), VerticalAlignment = VerticalAlignment.Center };
            Ui.Name(who, Texts.Get("mng_member_who"));
            foreach (var other in found.Others) who.Items.Add(new ComboBoxItem { Content = other.Name, Tag = other.Id });
            var given = RoleBox("VIEWER", withRemove: false);
            var add = Ui.Button(Texts.Get("mng_member_add"), () =>
            {
                if ((who.SelectedItem as ComboBoxItem)?.Tag is string user && (given.SelectedItem as ComboBoxItem)?.Tag is string role) Set(user, role);
            });
            add.IsEnabled = false;
            who.SelectionChanged += (_, _) => add.IsEnabled = who.SelectedItem != null;
            var heading = Ui.Text(Texts.Get("mng_member_add_title"), "BodyStrong");
            heading.Margin = new Thickness(2, 12, 0, 0);
            list.Children.Add(heading);
            var row = new Grid { ColumnSpacing = 8 };
            row.ColumnDefinitions.Add(new ColumnDefinition());
            row.ColumnDefinitions.Add(new ColumnDefinition { Width = GridLength.Auto });
            row.ColumnDefinitions.Add(new ColumnDefinition { Width = GridLength.Auto });
            FrameworkElement[] parts = [who, given, add];
            for (var at = 0; at < parts.Length; at++)
            {
                Grid.SetColumn(parts[at], at);
                row.Children.Add(parts[at]);
            }
            list.Children.Add(row);
        }
        await Fill();
        var about = Ui.Text(Texts.Get("mng_members_about"), "Caption", dim: true);
        about.MaxWidth = 460;
        about.HorizontalAlignment = HorizontalAlignment.Left;
        var dialog = new ContentDialog
        {
            RequestedTheme = Ui.Theme,
            XamlRoot = on.XamlRoot,
            Title = Texts.Get("mng_members_title", album.Name),
            Content = new ScrollViewer { Content = Ui.Column(12, about, list), MaxHeight = 460, Padding = new Thickness(0, 0, 16, 0) },
            CloseButtonText = Texts.Get("close"),
        };
        dialog.Resources["ContentDialogMaxWidth"] = 640.0;
        await dialog.ShowAsync();
    }
}
