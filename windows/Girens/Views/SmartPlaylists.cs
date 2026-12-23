using Girens.Core;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Controls;

namespace Girens.Views;

/// <summary>
/// The rules of a dynamic playlist, which holds whatever fits them: to
/// make one, or to change one that is there.
/// </summary>
internal static class SmartPlaylistDialog
{
    /// <summary>What kind of thing a rule looks at, which says how it can be compared.</summary>
    private enum Sort
    {
        Text,
        Number,
        Date,
        Flag,
    }

    /// <summary>What a rule can look at, by the name the server knows it by.</summary>
    private sealed record Field(string Id, string Name, Sort Sort);

    /// <summary>How something can be compared; <c>Fixed</c> is the value that goes with it.</summary>
    private sealed record Way(string Id, string Name, string? Fixed = null);

    /// <summary>A rule as the form shows it: <c>How</c> is the place of the way to compare in the list of its field.</summary>
    private sealed class Rule
    {
        public string Field = "TITLE";
        public int How;
        public string Value = "";
    }

    /// <summary>The orders a playlist can be in, by the name the server knows them by.</summary>
    private static readonly (string Id, string Name)[] Orders =
    [
        ("titleSort:asc", "smart_by_name"),
        ("titleSort:desc", "smart_by_name_last_first"),
        ("addedAt:desc", "smart_newest_first"),
        ("addedAt:asc", "smart_oldest_first"),
        ("year:desc", "smart_by_year_newest"),
        ("year:asc", "smart_by_year_oldest"),
    ];

    /// <summary>Whether a library can have such a playlist: films, shows and music can.</summary>
    private static bool Takes(Section section) =>
        section.Id.StartsWith("movie-") || section.Id.StartsWith("show-") || section.Id.StartsWith("artist-");

    private static List<Field> Fields(string section)
    {
        var music = section.StartsWith("artist-");
        var fields = new List<Field> { new("TITLE", Texts.Get("smart_title"), Sort.Text) };
        if (music)
        {
            fields.Add(new("ARTIST_NAME", Texts.Get("smart_artist"), Sort.Text));
            fields.Add(new("ALBUM_NAME", Texts.Get("smart_album"), Sort.Text));
        }
        fields.Add(new("GENRE", Texts.Get("smart_genre"), Sort.Text));
        fields.Add(new("RELEASE_YEAR", Texts.Get("smart_year"), Sort.Number));
        fields.Add(new("RATING", Texts.Get("smart_rating"), Sort.Number));
        if (music)
        {
            fields.Add(new("PLAY_COUNT", Texts.Get("smart_times_played"), Sort.Number));
            fields.Add(new("LAST_PLAYED_AT", Texts.Get("smart_last_played"), Sort.Date));
        }
        else
        {
            fields.Add(new("WATCHED", Texts.Get("smart_watched"), Sort.Flag));
        }
        fields.Add(new("DATE_ADDED", Texts.Get("smart_added"), Sort.Date));
        return fields;
    }

    private static Way[] Ways(Sort of) => of switch
    {
        Sort.Number =>
        [
            new("EQUALS", Texts.Get("smart_is")),
            new("GREATER_THAN", Texts.Get("smart_more_than")),
            new("LESS_THAN", Texts.Get("smart_less_than")),
        ],
        Sort.Date =>
        [
            new("IN_LAST_DAYS", Texts.Get("smart_in_last_days")),
            new("AFTER", Texts.Get("smart_after")),
            new("BEFORE", Texts.Get("smart_before")),
        ],
        Sort.Flag =>
        [
            new("EQUALS", Texts.Get("smart_yes"), "true"),
            new("EQUALS", Texts.Get("smart_no"), "false"),
        ],
        _ =>
        [
            new("CONTAINS", Texts.Get("smart_contains")),
            new("NOT_CONTAINS", Texts.Get("smart_not_contains")),
            new("EQUALS", Texts.Get("smart_is")),
            new("NOT_EQUALS", Texts.Get("smart_is_not")),
        ],
    };

    /// <summary>The ways to compare the field of a rule in a library; a field that is not known is compared as text.</summary>
    private static Way[] WaysOf(string section, string field) =>
        Ways(Fields(section).FirstOrDefault(one => one.Id == field)?.Sort ?? Sort.Text);

    /// <summary>
    /// Asks for the rules of a new playlist, or with <paramref name="id"/>
    /// and what is <paramref name="known"/> of it for the new ones of that
    /// playlist. Gives the id of the playlist that was made or changed, or
    /// nothing when the user thought better of it.
    /// </summary>
    public static async Task<string?> Show(AppModel model, FrameworkElement on, string? id = null, SmartPlaylist? known = null)
    {
        var bridge = Hub.Bridge;
        var saved = await Ask(model, on, Texts.Get(id == null ? "smart_new" : "smart_edit_title"),
            Texts.Get(id == null ? "smart_create" : "smart_save"), known, id == null, null, [], null, async (asked, _) =>
            {
                if (id != null) await bridge.UpdateSmartPlaylist(id, asked);
                else id = await bridge.CreateSmartPlaylist(asked);
            });
        if (saved) model.ServerChanged();
        return saved ? id : null;
    }

    /// <summary>What a view can show, as a library names it.</summary>
    public static string KindName(Kind kind) => Texts.Get(kind switch
    {
        Kind.Artist => "artists",
        Kind.Album => "albums",
        Kind.Track => "tracks",
        Kind.Episode => "episodes",
        Kind.Movie => "movies",
        _ => "shows",
    });

    /// <summary>
    /// Asks for the rules of a view of the library <paramref name="section"/>:
    /// a new one, or the new ones of the view that is <paramref name="known"/>.
    /// Gives the view as the server keeps it, or nothing when the user
    /// thought better of it.
    /// </summary>
    public static async Task<SavedView?> ShowView(AppModel model, FrameworkElement on, string section, SavedView? known = null)
    {
        var bridge = Hub.Bridge;
        var kinds = bridge.ViewKinds(section);
        if (kinds.Length == 0) return null;
        SavedView? kept = null;
        var rules = known == null ? null : new SmartPlaylist(known.Name, section, known.Any, known.Rules, known.Limit, known.Sort);
        var saved = await Ask(model, on, Texts.Get(known == null ? "mng_view_new" : "mng_view_change"), Texts.Get("save"),
            rules, false, section, kinds, known?.Holds ?? kinds[0], async (asked, holds) =>
            {
                // A view over every library stays one.
                kept = await bridge.SaveView(new SavedView(known?.Id ?? "", asked.Name, holds ?? kinds[0],
                    known != null ? known.Section : section, asked.Any, asked.Rules, asked.Limit, asked.Sort, true));
            });
        return saved ? kept : null;
    }

    /// <summary>
    /// The form of rules. <paramref name="within"/> is the library the
    /// rules are of when that is not to choose; <paramref name="kinds"/>
    /// are what can be shown, when there is a choice.
    /// </summary>
    private static async Task<bool> Ask(AppModel model, FrameworkElement on, string title, string done, SmartPlaylist? known,
        bool chooseLibrary, string? within, Kind[] kinds, Kind? holds, Func<SmartPlaylist, Kind?, Task> save)
    {
        var libraries = model.Sections.Where(Takes).ToList();
        var section = within ?? known?.Section ?? libraries.FirstOrDefault()?.Id ?? "";
        // The server names the order by year in two ways.
        var sort = known?.Sort?.Replace("originallyAvailableAt", "year") ?? Orders[0].Id;
        var rules = new List<Rule>();
        foreach (var rule in known?.Rules ?? [])
        {
            var how = Array.FindIndex(WaysOf(section, rule.Field),
                way => way.Id == rule.Operator && (way.Fixed == null || way.Fixed == rule.Value));
            rules.Add(new Rule { Field = rule.Field, How = Math.Max(0, how), Value = rule.Value ?? "" });
        }
        if (rules.Count == 0) rules.Add(new Rule());

        var name = new TextBox { Header = Texts.Get("smart_name"), Text = known?.Name ?? "" };
        // The library of a playlist is not changed afterwards.
        var library = new ComboBox
        {
            Header = Texts.Get("library"),
            HorizontalAlignment = HorizontalAlignment.Stretch,
            IsEnabled = chooseLibrary,
            Visibility = within == null ? Visibility.Visible : Visibility.Collapsed,
        };
        var shows = new ComboBox
        {
            Header = Texts.Get("mng_view_shows"),
            HorizontalAlignment = HorizontalAlignment.Stretch,
            Visibility = kinds.Length > 1 ? Visibility.Visible : Visibility.Collapsed,
        };
        foreach (var kind in kinds) shows.Items.Add(new ComboBoxItem { Content = KindName(kind), Tag = kind, IsSelected = kind == holds });
        shows.SelectionChanged += (_, _) =>
        {
            if ((shows.SelectedItem as ComboBoxItem)?.Tag is Kind chosen) holds = chosen;
        };
        foreach (var one in libraries)
        {
            library.Items.Add(new ComboBoxItem { Content = one.Title, Tag = one.Id, IsSelected = one.Id == section });
        }
        var fits = new ComboBox { Header = Texts.Get("smart_holds"), HorizontalAlignment = HorizontalAlignment.Stretch };
        fits.Items.Add(new ComboBoxItem { Content = Texts.Get("smart_all_rules"), Tag = false, IsSelected = known?.Any != true });
        fits.Items.Add(new ComboBoxItem { Content = Texts.Get("smart_any_rule"), Tag = true, IsSelected = known?.Any == true });
        var rows = new StackPanel { Spacing = 8 };
        var add = new Button { Content = Ui.Row(8, Ui.Icon(Glyph.Add, 14), Ui.Text(Texts.Get("smart_add_rule"), wrap: false)) };
        var limit = new NumberBox
        {
            Header = Texts.Get("smart_at_most"),
            Description = Texts.Get("smart_at_most_about"),
            Minimum = 0,
            SmallChange = 1,
            Value = known?.Limit ?? 0,
            SpinButtonPlacementMode = NumberBoxSpinButtonPlacementMode.Inline,
        };
        var order = new ComboBox { Header = Texts.Get("smart_order"), HorizontalAlignment = HorizontalAlignment.Stretch };
        foreach (var (value, text) in Orders)
        {
            order.Items.Add(new ComboBoxItem { Content = Texts.Get(text), Tag = value, IsSelected = value == sort });
        }

        var form = Ui.Column(16, name, library, shows, fits,
            Ui.Column(8, Ui.Text(Texts.Get("smart_rules")), rows, add), limit, order);
        var dialog = new ContentDialog
        {
            RequestedTheme = Ui.Theme,
            XamlRoot = on.XamlRoot,
            Title = title,
            Content = new ScrollViewer { Content = form, Padding = new Thickness(0, 0, 16, 0) },
            PrimaryButtonText = done,
            CloseButtonText = Texts.Get("cancel"),
            DefaultButton = ContentDialogButton.Primary,
        };
        // Three things side by side make a rule: that asks for more room than a dialog has of itself.
        dialog.Resources["ContentDialogMaxWidth"] = 720.0;
        form.Width = 600;

        // What is asked for, or nothing while something is missing.
        SmartPlaylist? Wanted()
        {
            if (name.Text.Trim().Length == 0 || section.Length == 0 || rules.Count == 0) return null;
            var asked = new List<SmartRule>();
            foreach (var rule in rules)
            {
                var ways = WaysOf(section, rule.Field);
                if (rule.How < 0 || rule.How >= ways.Length) return null;
                var value = ways[rule.How].Fixed ?? rule.Value.Trim();
                if (value.Length == 0) return null;
                asked.Add(new SmartRule(rule.Field, ways[rule.How].Id, value));
            }
            // An emptied field counts as 0, which is all that fits.
            var most = double.IsNaN(limit.Value) ? 0 : Math.Floor(limit.Value);
            return new SmartPlaylist(name.Text.Trim(), section, (fits.SelectedItem as ComboBoxItem)?.Tag is true,
                asked.ToArray(), most > 0 ? (uint)most : null, sort);
        }

        var busy = false;
        void Check() => dialog.IsPrimaryButtonEnabled = !busy && Wanted() != null;

        void Draw()
        {
            rows.Children.Clear();
            foreach (var rule in rules) rows.Children.Add(Row(rule));
            Check();
        }

        // One rule: what it looks at, how that is compared and with what, and a button to take it away.
        Grid Row(Rule rule)
        {
            var field = new ComboBox { HorizontalAlignment = HorizontalAlignment.Stretch };
            Ui.Name(field, Texts.Get("smart_rules"));
            foreach (var one in Fields(section))
            {
                field.Items.Add(new ComboBoxItem { Content = one.Name, Tag = one.Id, IsSelected = one.Id == rule.Field });
            }
            var how = new ComboBox { HorizontalAlignment = HorizontalAlignment.Stretch };
            var value = new TextBox { Text = rule.Value };
            var remove = new Button { Content = Ui.Icon("\uE711", 12), IsEnabled = rules.Count > 1, Padding = new Thickness(9) };
            Ui.Name(remove, Texts.Get("smart_remove_rule"));
            var setting = false;
            void Hows()
            {
                setting = true;
                how.Items.Clear();
                var ways = WaysOf(section, rule.Field);
                for (var at = 0; at < ways.Length; at++)
                {
                    how.Items.Add(new ComboBoxItem { Content = ways[at].Name, Tag = at });
                }
                how.SelectedIndex = rule.How < ways.Length ? rule.How : -1;
                // A way with a value of its own asks for none.
                value.Visibility = rule.How < ways.Length && ways[rule.How].Fixed != null ? Visibility.Collapsed : Visibility.Visible;
                setting = false;
            }
            Hows();
            field.SelectionChanged += (_, _) =>
            {
                if ((field.SelectedItem as ComboBoxItem)?.Tag is not string chosen || chosen == rule.Field) return;
                rule.Field = chosen;
                rule.How = 0;
                Hows();
                Check();
            };
            how.SelectionChanged += (_, _) =>
            {
                if (setting || (how.SelectedItem as ComboBoxItem)?.Tag is not int chosen) return;
                rule.How = chosen;
                value.Visibility = WaysOf(section, rule.Field)[chosen].Fixed != null ? Visibility.Collapsed : Visibility.Visible;
                Check();
            };
            value.TextChanged += (_, _) =>
            {
                rule.Value = value.Text;
                Check();
            };
            remove.Click += (_, _) =>
            {
                rules.Remove(rule);
                Draw();
            };
            var row = new Grid { ColumnSpacing = 8 };
            row.ColumnDefinitions.Add(new ColumnDefinition { Width = new GridLength(170) });
            row.ColumnDefinitions.Add(new ColumnDefinition { Width = new GridLength(190) });
            row.ColumnDefinitions.Add(new ColumnDefinition { Width = new GridLength(1, GridUnitType.Star) });
            row.ColumnDefinitions.Add(new ColumnDefinition { Width = GridLength.Auto });
            FrameworkElement[] parts = [field, how, value, remove];
            for (var at = 0; at < parts.Length; at++)
            {
                Grid.SetColumn(parts[at], at);
                parts[at].VerticalAlignment = VerticalAlignment.Center;
                row.Children.Add(parts[at]);
            }
            return row;
        }

        name.TextChanged += (_, _) => Check();
        library.SelectionChanged += (_, _) =>
        {
            if ((library.SelectedItem as ComboBoxItem)?.Tag is not string chosen || chosen == section) return;
            section = chosen;
            // Another library holds other things: the rules start over.
            rules.Clear();
            rules.Add(new Rule());
            Draw();
        };
        order.SelectionChanged += (_, _) =>
        {
            if ((order.SelectedItem as ComboBoxItem)?.Tag is string chosen) sort = chosen;
        };
        add.Click += (_, _) =>
        {
            rules.Add(new Rule());
            Draw();
        };
        Draw();

        var saved = false;
        dialog.PrimaryButtonClick += async (_, pressed) =>
        {
            if (Wanted() is not { } asked)
            {
                pressed.Cancel = true;
                return;
            }
            // The dialog stays until the server has answered, and when it refused.
            var wait = pressed.GetDeferral();
            busy = true;
            Check();
            var kept = await model.Guarded(() => save(asked, holds));
            busy = false;
            Check();
            if (kept) saved = true; else pressed.Cancel = true;
            wait.Complete();
        };
        await dialog.ShowAsync();
        return saved;
    }

    /// <summary>Asks for a new dynamic playlist and opens the page of the one that was made.</summary>
    public static async void Make(AppModel model, FrameworkElement on)
    {
        if (await Show(model, on) is not { Length: > 0 } made) return;
        if (await AppModel.Or<Item?>(async () => await Hub.Bridge.Item(made), null) is { } playlist)
        {
            model.Open(new Page.Details(playlist));
        }
    }

    /// <summary>
    /// Asks for the new rules of the dynamic playlist <paramref name="playlist"/>,
    /// when the server gives the ones it has; its page asks again afterwards.
    /// </summary>
    public static async void Edit(AppModel model, FrameworkElement on, Item playlist)
    {
        SmartPlaylist? known = null;
        if (!await model.Guarded(async () => known = await Hub.Bridge.SmartPlaylist(playlist.Id))) return;
        if (known == null)
        {
            model.Say(Texts.Get("smart_only_on_server"));
            return;
        }
        if (await Show(model, on, playlist.Id, known) == null) return;
        // The page was opened with the old name.
        if (known.Name != playlist.Title && await AppModel.Or<Item?>(async () => await Hub.Bridge.Item(playlist.Id), null) is { } now)
        {
            model.Renamed(playlist, now.Title);
        }
    }
}
