using System.Globalization;
using Girens.Core;

namespace Girens;

/// <summary>How items are written and shaped, wherever they show.</summary>
internal static class Format
{
    /// <summary><c>1:02:03</c> or <c>2:03</c>.</summary>
    public static string Clock(long milliseconds)
    {
        var seconds = milliseconds / 1000;
        var (hours, minutes, rest) = (seconds / 3600, seconds / 60 % 60, seconds % 60);
        return hours > 0 ? $"{hours}:{minutes:00}:{rest:00}" : $"{minutes}:{rest:00}";
    }

    /// <summary>A length in whole minutes: rounded, and never the "0 min" of a short clip.</summary>
    public static string Minutes(long ms) => $"{Math.Max(1, (ms + 30_000) / 60_000)} min";

    /// <summary>A book, a comic or a chapter of one: its cover stands upright, unlike that of an album.</summary>
    public static bool IsBook(this Item item) => item.Id.StartsWith("book-") || item.Id.StartsWith("chapter-");

    /// <summary>Whether the picture of the item is square, like the sleeve of an album.</summary>
    public static bool IsSquare(this Item item) =>
        !item.IsBook() && item.Kind is Kind.Artist or Kind.Album or Kind.Track or Kind.Playlist;

    /// <summary>Width over height of the picture of the item.</summary>
    public static double CoverRatio(this Item item) =>
        item.IsSquare() || item.Kind == Kind.Photo ? 1.0
        : item.Kind == Kind.Clip ? 16.0 / 9.0
        : 2.0 / 3.0;

    private static string? Joined(params string?[] parts)
    {
        var said = string.Join(" · ", parts.Where(part => !string.IsNullOrEmpty(part)));
        return said.Length > 0 ? said : null;
    }

    /// <summary>What to write under the title in a list or on a card.</summary>
    public static string? Subtitle(this Item item) => item.Kind switch
    {
        Kind.Episode => Joined(item.GrandparentTitle, item.SeasonEpisode),
        Kind.Track => item.Performers ?? item.ParentTitle,
        Kind.Album => Joined(item.ParentTitle, item.Year?.ToString()),
        Kind.Season => item.ParentTitle,
        _ => item.Year?.ToString(),
    };

    /// <summary>
    /// The line under the title as its parts, each with the item it leads
    /// to when it names one: the artist of an album, the series of a season.
    /// </summary>
    public static (string Text, string? Id)[] SubtitleParts(this Item item) => Parts(item.Kind switch
    {
        Kind.Episode => [(item.GrandparentTitle, item.GrandparentId), (item.SeasonEpisode, item.ParentId)],
        Kind.Track => [.. item.PerformerParts(), (item.ParentTitle, item.ParentId)],
        Kind.Album => [(item.ParentTitle, item.ParentId), (item.Year?.ToString(), null)],
        Kind.Season => [(item.ParentTitle, item.ParentId)],
        _ => [(item.Year?.ToString(), null)],
    });

    /// <summary>
    /// Whom a track is by, each name leading to its page: the artist, and
    /// each guest after a "feat.".
    /// </summary>
    public static (string Text, string? Id)[] PerformerParts(this Item item) => Parts(
        [(item.GrandparentTitle, item.GrandparentId), .. item.Guests.Select(guest => ((string?)(Featuring + guest.Title), (string?)guest.Id))]);

    /// <summary>What the name of a guest on a track begins with in a line of links.</summary>
    public const string Featuring = "feat. ";

    /// <summary>The two lines of a card as parts that lead on: an episode goes by its series, with itself under it.</summary>
    public static ((string Text, string? Id)[] Title, (string Text, string? Id)[] Under) CardParts(this Item item) => item.Kind == Kind.Episode
        ? (Parts([(item.GrandparentTitle ?? item.Title, item.GrandparentTitle == null ? null : item.GrandparentId)]),
            Parts([(item.SeasonEpisode, item.ParentId), (item.Title, null)]))
        // A chapter stands for its book: the book by name, with the chapter under it.
        : item.IsChapterOfNamedBook()
        ? ([(item.ParentTitle!, item.ParentId)], [(item.Title, null)])
        : ([(item.Title, null)], item.SubtitleParts());

    private static (string Text, string? Id)[] Parts((string? Text, string? Id)[] parts) =>
        parts.Where(part => !string.IsNullOrEmpty(part.Text)).Select(part => (part.Text!, part.Id)).ToArray();

    /// <summary>The two lines of a card: an episode goes by its series, with itself under it.</summary>
    public static (string Title, string? Under) CardLines(this Item item) => item.Kind == Kind.Episode
        ? (item.GrandparentTitle ?? item.Title, Joined(item.SeasonEpisode, item.Title))
        : item.IsChapterOfNamedBook() ? (item.ParentTitle!, item.Title)
        : (item.Title, item.Subtitle());

    private static bool IsChapterOfNamedBook(this Item item) =>
        item.Id.StartsWith("chapter-") && !string.IsNullOrEmpty(item.ParentTitle);

    /// <summary>
    /// Whether the item is something one keeps up with rather than plays
    /// over and over: an episode of a podcast or a chapter of a book.
    /// </summary>
    public static bool IsFollowed(this Item item) => item.Id.StartsWith("podcast") || item.Id.StartsWith("chapter-");

    /// <summary>
    /// How far the user is in the item, from 0 to 1; null when not begun.
    /// Of a book the server tells how far the user is in all of it, which
    /// is what shows unless only the item <paramref name="itself"/> is asked for.
    /// </summary>
    public static double? Progress(this Item item, bool itself = false)
    {
        if (!itself && item.WholeProgress is { } whole) return whole > 0 ? Math.Clamp(whole, 0, 1) : null;
        if (item.DurationMs is not { } duration || duration == 0 || item.ViewOffsetMs == 0) return null;
        return Math.Clamp((double)item.ViewOffsetMs / duration, 0, 1);
    }

    /// <summary>How much of a begun item is left to play, as <c>12 min left</c>; null when not begun.</summary>
    public static string? TimeLeft(this Item item) =>
        item.ViewOffsetMs > 0 && item.DurationMs is { } duration && duration > item.ViewOffsetMs
            ? Texts.Get("time_left", Minutes((long)(duration - item.ViewOffsetMs)))
            : null;

    /// <summary>A day the bridge writes as <c>2020-01-02</c>, as the user writes days; null when it is not one.</summary>
    public static string? Day(string? written)
    {
        if (!DateOnly.TryParseExact(written, "yyyy-MM-dd", CultureInfo.InvariantCulture, DateTimeStyles.None, out var day)) return null;
        // The long form of the culture, without the day of the week and with a short month.
        var culture = CultureInfo.CurrentCulture;
        var pattern = culture.DateTimeFormat.LongDatePattern.Replace("dddd", "").Replace("MMMM", "MMM").Trim(' ', ',', '.');
        return day.ToString(pattern, culture);
    }
}
