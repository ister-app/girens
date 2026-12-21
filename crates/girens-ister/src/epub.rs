//! What is in an epub, read from the files of it the server hands out one
//! by one: which documents make up the book, in what order, and the table
//! of contents. Nothing here fetches anything.

use roxmltree::{Document, Node, ParsingOptions};

/// One document of the book, in reading order.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Chapter {
    /// What the book calls it; a reading position names it by this.
    pub id: String,
    /// Where it is in the epub, from its root.
    pub path: String,
}

/// A line of the table of contents.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Entry {
    pub title: String,
    /// The document it points into, from the root of the epub.
    pub path: String,
    /// The place in that document, when it is not its start.
    pub fragment: Option<String>,
    /// How deep it is nested, 0 for the outermost.
    pub depth: u32,
}

/// Where the table of contents of a book is.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Contents {
    /// A navigation document, of an epub 3.
    Nav(String),
    /// An NCX file, of an epub 2.
    Ncx(String),
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Package {
    pub title: Option<String>,
    pub chapters: Vec<Chapter>,
    pub contents: Option<Contents>,
}

fn parsed(text: &str) -> Result<Document<'_>, String> {
    let options = ParsingOptions {
        allow_dtd: true,
        ..ParsingOptions::default()
    };
    Document::parse_with_options(text, options).map_err(|err| err.to_string())
}

/// XML knows five named characters and a page of a book is written with
/// those of HTML; the one that is common in a table of contents is made a
/// character here.
fn without_html_names(text: &str) -> std::borrow::Cow<'_, str> {
    if text.contains("&nbsp;") {
        text.replace("&nbsp;", "\u{a0}").into()
    } else {
        text.into()
    }
}

fn named<'a, 'input>(node: Node<'a, 'input>, name: &str) -> impl Iterator<Item = Node<'a, 'input>> {
    let name = name.to_owned();
    node.children()
        .filter(move |child| child.is_element() && child.tag_name().name() == name)
}

/// An attribute by its name alone: `epub:type` is asked for as `type`.
fn attribute<'a>(node: Node<'a, '_>, name: &str) -> Option<&'a str> {
    node.attributes()
        .find(|attribute| attribute.name() == name)
        .map(|attribute| attribute.value())
}

/// The text in and below a node, with every run of white space one space.
fn text_of(node: Node) -> String {
    let all: String = node
        .descendants()
        .filter(|node| node.is_text())
        .filter_map(|node| node.text())
        .collect();
    all.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// The path of the package document, from `META-INF/container.xml`.
pub fn rootfile(container: &str) -> Option<String> {
    let document = parsed(container).ok()?;
    document
        .descendants()
        .find(|node| node.is_element() && node.tag_name().name() == "rootfile")
        .and_then(|node| node.attribute("full-path"))
        .map(|path| decoded(path.trim_start_matches('/')))
}

/// What the package document at `path` says the book is made of.
pub fn package(path: &str, text: &str) -> Result<Package, String> {
    let document = parsed(text)?;
    let root = document.root_element();
    let title = named(root, "metadata")
        .flat_map(|metadata| named(metadata, "title"))
        .map(text_of)
        .find(|title| !title.is_empty());

    struct Listed<'a> {
        id: &'a str,
        path: String,
        kind: &'a str,
        nav: bool,
    }
    let listed: Vec<Listed> = named(root, "manifest")
        .flat_map(|manifest| named(manifest, "item"))
        .filter_map(|item| {
            Some(Listed {
                id: item.attribute("id")?,
                path: resolve(path, item.attribute("href")?).0,
                kind: item.attribute("media-type").unwrap_or_default(),
                nav: item
                    .attribute("properties")
                    .is_some_and(|properties| properties.split_whitespace().any(|one| one == "nav")),
            })
        })
        .collect();

    let spine = named(root, "spine").next();
    let chapters = spine
        .into_iter()
        .flat_map(|spine| named(spine, "itemref"))
        // What is not part of the reading order (a note that opens from a
        // link, say) is not a chapter to page through.
        .filter(|itemref| itemref.attribute("linear") != Some("no"))
        .filter_map(|itemref| {
            let id = itemref.attribute("idref")?;
            let item = listed.iter().find(|item| item.id == id)?;
            Some(Chapter {
                id: id.to_owned(),
                path: item.path.clone(),
            })
        })
        .collect();

    let nav = listed.iter().find(|item| item.nav);
    let ncx = spine
        .and_then(|spine| spine.attribute("toc"))
        .and_then(|id| listed.iter().find(|item| item.id == id))
        .or_else(|| listed.iter().find(|item| item.kind == "application/x-dtbncx+xml"));
    let contents = nav
        .map(|item| Contents::Nav(item.path.clone()))
        .or_else(|| ncx.map(|item| Contents::Ncx(item.path.clone())));

    Ok(Package {
        title,
        chapters,
        contents,
    })
}

/// The table of contents in the navigation document at `path`.
pub fn nav(path: &str, text: &str) -> Vec<Entry> {
    let text = without_html_names(text);
    let Ok(document) = parsed(&text) else {
        return Vec::new();
    };
    let navs = || {
        document
            .descendants()
            .filter(|node| node.is_element() && node.tag_name().name() == "nav")
    };
    // A navigation document may also list the pages and the landmarks.
    let Some(toc) = navs()
        .find(|nav| attribute(*nav, "type").is_some_and(|kind| kind.split_whitespace().any(|one| one == "toc")))
        .or_else(|| navs().next())
    else {
        return Vec::new();
    };
    let mut entries = Vec::new();
    for list in named(toc, "ol") {
        nav_list(path, list, 0, &mut entries);
    }
    entries
}

fn nav_list(path: &str, list: Node, depth: u32, entries: &mut Vec<Entry>) {
    for line in named(list, "li") {
        if let Some(link) = named(line, "a").next() {
            let title = text_of(link);
            if let (Some(href), false) = (link.attribute("href"), title.is_empty()) {
                let (path, fragment) = resolve(path, href);
                entries.push(Entry {
                    title,
                    path,
                    fragment,
                    depth,
                });
            }
        }
        for below in named(line, "ol") {
            nav_list(path, below, depth + 1, entries);
        }
    }
}

/// The table of contents in the NCX file at `path`.
pub fn ncx(path: &str, text: &str) -> Vec<Entry> {
    let Ok(document) = parsed(text) else {
        return Vec::new();
    };
    let mut entries = Vec::new();
    for map in named(document.root_element(), "navMap") {
        ncx_points(path, map, 0, &mut entries);
    }
    entries
}

fn ncx_points(path: &str, above: Node, depth: u32, entries: &mut Vec<Entry>) {
    for point in named(above, "navPoint") {
        let title = named(point, "navLabel").next().map(text_of).unwrap_or_default();
        let source = named(point, "content")
            .next()
            .and_then(|content| content.attribute("src"));
        if let (Some(source), false) = (source, title.is_empty()) {
            let (path, fragment) = resolve(path, source);
            entries.push(Entry {
                title,
                path,
                fragment,
                depth,
            });
        }
        ncx_points(path, point, depth + 1, entries);
    }
}

/// Where `href`, written in the file at `from`, points: the path from the
/// root of the epub and the place in that file.
pub fn resolve(from: &str, href: &str) -> (String, Option<String>) {
    let (file, fragment) = match href.split_once('#') {
        Some((file, fragment)) => (file, Some(decoded(fragment)).filter(|it| !it.is_empty())),
        None => (href, None),
    };
    if file.is_empty() {
        return (from.to_owned(), fragment);
    }
    let mut parts: Vec<String> = if file.starts_with('/') {
        Vec::new()
    } else {
        let mut parts: Vec<String> = from.split('/').map(str::to_owned).collect();
        parts.pop();
        parts
    };
    for part in file.split('/') {
        match part {
            "" | "." => {}
            ".." => {
                parts.pop();
            }
            part => parts.push(decoded(part)),
        }
    }
    (parts.join("/"), fragment)
}

/// `%20` and the like made the characters they stand for.
fn decoded(text: &str) -> String {
    let bytes = text.as_bytes();
    let mut plain = Vec::with_capacity(bytes.len());
    let mut at = 0;
    while at < bytes.len() {
        let hex = |index: usize| bytes.get(index).and_then(|byte| (*byte as char).to_digit(16));
        match (bytes[at], hex(at + 1), hex(at + 2)) {
            (b'%', Some(high), Some(low)) => {
                plain.push((high * 16 + low) as u8);
                at += 3;
            }
            (byte, _, _) => {
                plain.push(byte);
                at += 1;
            }
        }
    }
    String::from_utf8_lossy(&plain).into_owned()
}

/// A path of the epub as it goes in an address: every part of it encoded,
/// the slashes between them kept.
pub fn encoded(path: &str) -> String {
    let mut address = String::with_capacity(path.len());
    for byte in path.bytes() {
        match byte {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' | b'/' => {
                address.push(byte as char);
            }
            byte => address.push_str(&format!("%{byte:02X}")),
        }
    }
    address
}

#[cfg(test)]
mod tests {
    use super::*;

    const CONTAINER: &str = r#"<?xml version="1.0"?>
<container version="1.0" xmlns="urn:oasis:names:tc:opendocument:xmlns:container">
  <rootfiles><rootfile full-path="OEBPS/content.opf" media-type="application/oebps-package+xml"/></rootfiles>
</container>"#;

    const OPF: &str = r#"<?xml version="1.0"?>
<package xmlns="http://www.idpf.org/2007/opf" version="3.0">
  <metadata xmlns:dc="http://purl.org/dc/elements/1.1/"><dc:title>Night  Flight</dc:title></metadata>
  <manifest>
    <item id="nav" href="nav.xhtml" media-type="application/xhtml+xml" properties="nav"/>
    <item id="ncx" href="toc.ncx" media-type="application/x-dtbncx+xml"/>
    <item id="one" href="text/one%20first.xhtml" media-type="application/xhtml+xml"/>
    <item id="two" href="text/two.xhtml" media-type="application/xhtml+xml"/>
    <item id="note" href="text/note.xhtml" media-type="application/xhtml+xml"/>
    <item id="css" href="../style.css" media-type="text/css"/>
  </manifest>
  <spine toc="ncx"><itemref idref="one"/><itemref idref="note" linear="no"/><itemref idref="two"/><itemref idref="gone"/></spine>
</package>"#;

    #[test]
    fn the_container_names_the_package() {
        assert_eq!(rootfile(CONTAINER).as_deref(), Some("OEBPS/content.opf"));
        assert_eq!(rootfile("<nothing/>"), None);
    }

    #[test]
    fn the_package_lists_the_chapters_in_reading_order() {
        let package = package("OEBPS/content.opf", OPF).unwrap();
        assert_eq!(package.title.as_deref(), Some("Night Flight"));
        let chapters: Vec<_> = package
            .chapters
            .iter()
            .map(|chapter| (chapter.id.as_str(), chapter.path.as_str()))
            .collect();
        assert_eq!(
            chapters,
            [("one", "OEBPS/text/one first.xhtml"), ("two", "OEBPS/text/two.xhtml")]
        );
        assert_eq!(package.contents, Some(Contents::Nav("OEBPS/nav.xhtml".into())));
    }

    #[test]
    fn an_old_book_has_its_contents_in_an_ncx() {
        let old = OPF.replace(r#" properties="nav""#, "");
        let package = package("content.opf", &old).unwrap();
        assert_eq!(package.contents, Some(Contents::Ncx("toc.ncx".into())));
    }

    #[test]
    fn a_navigation_document_gives_nested_entries() {
        let text = r##"<!DOCTYPE html>
<html xmlns="http://www.w3.org/1999/xhtml" xmlns:epub="http://www.idpf.org/2007/ops"><body>
<nav epub:type="landmarks"><ol><li><a href="text/cover.xhtml">Cover</a></li></ol></nav>
<nav epub:type="toc"><h1>Contents</h1><ol>
  <li><a href="text/one.xhtml">Part&nbsp;<b>one</b></a>
    <ol><li><a href="text/one.xhtml#second">The   second</a></li></ol></li>
  <li><span>No link</span></li>
  <li><a href="../two.xhtml">Two</a></li>
</ol></nav></body></html>"##;
        let entries = nav("OEBPS/nav.xhtml", text);
        let seen: Vec<_> = entries
            .iter()
            .map(|entry| {
                (
                    entry.title.as_str(),
                    entry.path.as_str(),
                    entry.fragment.as_deref(),
                    entry.depth,
                )
            })
            .collect();
        assert_eq!(
            seen,
            [
                ("Part one", "OEBPS/text/one.xhtml", None, 0),
                ("The second", "OEBPS/text/one.xhtml", Some("second"), 1),
                ("Two", "two.xhtml", None, 0),
            ]
        );
    }

    #[test]
    fn an_ncx_gives_nested_entries() {
        let text = r##"<ncx xmlns="http://www.daisy.org/z3986/2005/ncx/"><navMap>
<navPoint id="a"><navLabel><text>One</text></navLabel><content src="text/one.xhtml"/>
  <navPoint id="b"><navLabel><text>Inside</text></navLabel><content src="text/one.xhtml#in"/></navPoint>
</navPoint>
<navPoint id="c"><navLabel><text>Two</text></navLabel><content src="text/two.xhtml"/></navPoint>
</navMap></ncx>"##;
        let entries = ncx("OEBPS/toc.ncx", text);
        assert_eq!(entries.len(), 3);
        assert_eq!(entries[1].title, "Inside");
        assert_eq!(entries[1].path, "OEBPS/text/one.xhtml");
        assert_eq!(entries[1].fragment.as_deref(), Some("in"));
        assert_eq!(entries[1].depth, 1);
        assert_eq!(entries[2].depth, 0);
    }

    #[test]
    fn what_cannot_be_read_gives_no_contents() {
        assert!(nav("nav.xhtml", "<html><body>").is_empty());
        assert!(ncx("toc.ncx", "not xml").is_empty());
        assert!(package("content.opf", "not xml").is_err());
    }

    #[test]
    fn a_link_is_followed_from_the_file_it_is_in() {
        assert_eq!(resolve("a/b/c.xhtml", "d.xhtml"), ("a/b/d.xhtml".into(), None));
        assert_eq!(resolve("a/b/c.xhtml", "../d.xhtml#x"), ("a/d.xhtml".into(), Some("x".into())));
        assert_eq!(resolve("a/b/c.xhtml", "#x"), ("a/b/c.xhtml".into(), Some("x".into())));
        assert_eq!(resolve("c.xhtml", "./e%20f.xhtml"), ("e f.xhtml".into(), None));
        assert_eq!(resolve("a/c.xhtml", "/root.xhtml"), ("root.xhtml".into(), None));
    }

    #[test]
    fn a_path_is_encoded_part_by_part() {
        assert_eq!(encoded("OEBPS/text/one first.xhtml"), "OEBPS/text/one%20first.xhtml");
        assert_eq!(encoded("é.xhtml"), "%C3%A9.xhtml");
    }
}
