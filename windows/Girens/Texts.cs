using System.Globalization;
using System.Reflection;
using System.Text.RegularExpressions;
using System.Xml.Linq;
using Microsoft.UI.Xaml.Markup;

namespace Girens;

/// <summary>
/// The texts of the interface, in the language of the user. Most are the
/// ones of the Android app, read from its files; what only Windows says is
/// in <c>Strings</c>, in the same form.
/// </summary>
public static partial class Texts
{
    private static readonly Dictionary<string, string> Strings = new();
    private static readonly Dictionary<string, Dictionary<string, string>> Plurals = new();

    /// <summary>The language the texts are in: <c>nl</c>, or <c>en</c> for any other.</summary>
    public static string Language { get; }

    static Texts()
    {
        // `GIRENS_LANGUAGE=en` shows another language than the one of Windows.
        var wanted = Environment.GetEnvironmentVariable("GIRENS_LANGUAGE")
            ?? CultureInfo.CurrentUICulture.TwoLetterISOLanguageName;
        Language = wanted == "nl" ? "nl" : "en";
        foreach (var language in Language == "en" ? new[] { "en" } : new[] { "en", Language })
        {
            Load($"texts.shared.{language}");
            Load($"texts.own.{language}");
        }
    }

    private static void Load(string resource)
    {
        using var stream = Assembly.GetExecutingAssembly().GetManifestResourceStream(resource);
        if (stream == null) return;
        var root = XDocument.Load(stream).Root;
        if (root == null) return;
        foreach (var text in root.Elements("string"))
        {
            Strings[(string)text.Attribute("name")!] = Plain(text.Value);
        }
        foreach (var plural in root.Elements("plurals"))
        {
            var forms = new Dictionary<string, string>();
            foreach (var item in plural.Elements("item"))
            {
                forms[(string)item.Attribute("quantity")!] = Plain(item.Value);
            }
            Plurals[(string)plural.Attribute("name")!] = forms;
        }
    }

    [GeneratedRegex(@"\\(.)")]
    private static partial Regex Escaped();

    [GeneratedRegex(@"%(?:(\d+)\$)?[sd]|%%")]
    private static partial Regex Placeholder();

    /// <summary>A text as Android writes it in its files, as it reads.</summary>
    private static string Plain(string written)
    {
        return Escaped().Replace(written.Trim(), match => match.Groups[1].Value switch
        {
            "n" => "\n",
            "t" => "\t",
            var other => other,
        });
    }

    private static string Filled(string text, object?[] with)
    {
        var next = 0;
        return Placeholder().Replace(text, match =>
        {
            if (match.Value == "%%") return "%";
            var at = match.Groups[1].Success ? int.Parse(match.Groups[1].Value) - 1 : next++;
            return at < with.Length ? Convert.ToString(with[at], CultureInfo.CurrentCulture) ?? "" : "";
        });
    }

    /// <summary>The text called <paramref name="name"/>, with what it leaves open filled in.</summary>
    public static string Get(string name, params object?[] with)
    {
        return Strings.TryGetValue(name, out var text) ? Filled(text, with) : name;
    }

    /// <summary>The text called <paramref name="name"/> for so many of something.</summary>
    public static string Plural(string name, int count, params object?[] with)
    {
        if (!Plurals.TryGetValue(name, out var forms)) return name;
        var form = count == 1 && forms.ContainsKey("one") ? "one" : "other";
        var filled = with.Length == 0 ? new object?[] { count } : with;
        return forms.TryGetValue(form, out var text) ? Filled(text, filled) : name;
    }
}

/// <summary><c>{l:T K=cancel}</c> in XAML: the text of that name.</summary>
[MarkupExtensionReturnType(ReturnType = typeof(string))]
public sealed class T : MarkupExtension
{
    public string K { get; set; } = "";

    protected override object ProvideValue() => Texts.Get(K);
}
