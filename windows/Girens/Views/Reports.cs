using Girens.Core;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Controls;

namespace Girens.Views;

/// <summary>
/// What the server tells about something, as the core put it into words:
/// lines under a heading, each a name with what is known under it. The
/// lines without a heading come first and say what to make of the rest.
/// </summary>
internal sealed class ReportList : StackPanel
{
    private ReportSection[] sections = [];
    private string filter = "";

    public ReportList()
    {
        Spacing = 4;
    }

    public ReportList(ReportSection[] sections) : this()
    {
        Sections = sections;
    }

    public ReportSection[] Sections
    {
        get => sections;
        set
        {
            sections = value;
            Draw();
        }
    }

    /// <summary>Only the lines that hold this are shown; all of them when it is empty.</summary>
    public string Filter
    {
        get => filter;
        set
        {
            filter = value.Trim();
            Draw();
        }
    }

    /// <summary>The colour and the symbol a line that is not plain gets.</summary>
    public static (string Glyph, string Brush)? Mark(ReportTone tone) => tone switch
    {
        ReportTone.Good => ("\uE930", "SystemFillColorSuccessBrush"),
        ReportTone.Warning => ("\uE7BA", "SystemFillColorCautionBrush"),
        ReportTone.Bad => ("\uEA39", "SystemFillColorCriticalBrush"),
        _ => null,
    };

    private static Border Line(ReportLine line, bool opening)
    {
        // What a report opens with is a sentence with what to do under
        // it; the rest is a name with what is known under it.
        var title = opening ? Ui.Text(line.Title, "BodyStrong") : Ui.Text(line.Title, "Caption", dim: true);
        var lines = Ui.Column(2, title);
        if (!string.IsNullOrWhiteSpace(line.Text))
        {
            var text = opening ? Ui.Text(line.Text, "Caption", dim: true) : Ui.Text(line.Text);
            text.IsTextSelectionEnabled = true;
            lines.Children.Add(text);
        }
        if (Mark(line.Tone) is not { } mark) return Ui.Card(lines, new Thickness(16, 10, 16, 10));
        var icon = Ui.Icon(mark.Glyph, 18);
        icon.Foreground = Ui.Brush(mark.Brush);
        return Ui.Card(Ui.Across(0, 16, lines, icon), new Thickness(16, 10, 16, 10));
    }

    private void Draw()
    {
        Children.Clear();
        foreach (var section in sections)
        {
            var shown = section.Lines
                .Where(line => filter.Length == 0 || $"{line.Title} {line.Text}".Contains(filter, StringComparison.CurrentCultureIgnoreCase))
                .ToList();
            if (shown.Count == 0) continue;
            if (section.Title.Length > 0)
            {
                var heading = Ui.Text(section.Title, "BodyStrong");
                heading.Margin = new Thickness(2, 14, 0, 2);
                Children.Add(heading);
            }
            foreach (var line in shown) Children.Add(Line(line, section.Title.Length == 0));
        }
    }
}
