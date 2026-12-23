//! The views a user keeps: rules that pick from a library what fits them,
//! under a name. Unlike a playlist by rules a view can hold artists,
//! albums and shows too, and it is looked at, not played.

use girens_model::model::SmartRule;
use girens_model::model::{Item, ItemKind};
use girens_model::{Error, ItemId, Result};
use serde::Deserialize;
use serde_json::{json, Value};

use crate::map::{self, Kind};
use crate::queries;
use crate::server::{sort_of, sorting_of, IsterServer};

/// A view of the user.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct View {
    /// What the server knows it by; empty for one that is not kept yet.
    pub id: String,
    pub name: String,
    /// What it shows: artists, albums, tracks, films, shows or episodes.
    pub holds: ItemKind,
    /// The library it is of, see [`IsterServer::sections`]; none for one
    /// over every library.
    pub section: Option<ItemId>,
    /// Whether one rule that fits is enough, rather than all of them.
    pub any: bool,
    pub rules: Vec<SmartRule>,
    /// How many it shows at most.
    pub limit: Option<u32>,
    /// The order, as a library is sorted: `addedAt:desc`.
    pub sort: Option<String>,
    /// Whether the rules are a plain list. One with rules within rules,
    /// made elsewhere, is shown but not changed: [`View::rules`] is not
    /// all of it.
    pub plain: bool,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
struct Kept {
    id: String,
    name: String,
    kind: String,
    library_id: Option<String>,
    filter: Value,
    sorting: Option<String>,
    sorting_order: Option<String>,
}

/// What the server calls the kind a view shows.
fn holds_name(kind: ItemKind) -> Option<&'static str> {
    Some(match kind {
        ItemKind::Artist => "ARTIST",
        ItemKind::Album => "ALBUM",
        ItemKind::Track => "TRACK",
        ItemKind::Movie => "MOVIE",
        ItemKind::Show => "SHOW",
        ItemKind::Episode => "EPISODE",
        _ => return None,
    })
}

/// The kind a view shows and the kind of library that has it.
fn holds_of(name: &str) -> Option<(ItemKind, Kind)> {
    Some(match name {
        "ARTIST" => (ItemKind::Artist, Kind::Artist),
        "ALBUM" => (ItemKind::Album, Kind::Artist),
        "TRACK" => (ItemKind::Track, Kind::Artist),
        "MOVIE" => (ItemKind::Movie, Kind::Movie),
        "SHOW" => (ItemKind::Show, Kind::Show),
        "EPISODE" => (ItemKind::Episode, Kind::Show),
        _ => return None,
    })
}

/// The kinds a view of this library can show, the one a library is
/// browsed by first.
pub fn kinds_of(section: ItemId) -> Vec<ItemKind> {
    match map::split(section) {
        Some((Kind::Movie, _)) => vec![ItemKind::Movie],
        Some((Kind::Show, _)) => vec![ItemKind::Show, ItemKind::Episode],
        Some((Kind::Artist, _)) => vec![ItemKind::Artist, ItemKind::Album, ItemKind::Track],
        _ => Vec::new(),
    }
}

fn view(kept: &Kept) -> Option<View> {
    let (holds, library) = holds_of(&kept.kind)?;
    let rule = |condition: &Value| {
        Some(SmartRule {
            field: condition["field"].as_str()?.to_owned(),
            operator: condition["operator"].as_str()?.to_owned(),
            value: condition["value"].as_str().map(str::to_owned),
        })
    };
    let rules = kept.filter["conditions"]
        .as_array()
        .map(|conditions| conditions.iter().filter_map(rule).collect())
        .unwrap_or_default();
    Some(View {
        id: kept.id.clone(),
        name: kept.name.clone(),
        holds,
        section: kept.library_id.as_deref().map(|uuid| map::id(library, uuid)),
        any: kept.filter["match"].as_str() == Some("ANY"),
        rules,
        limit: kept.filter["limit"].as_u64().map(|limit| limit as u32),
        // The year is named as the rules of a playlist name it.
        sort: kept
            .sorting
            .as_ref()
            .map(|sorting| sort_of(Some(sorting), kept.sorting_order.as_deref()).replace("originallyAvailableAt:", "year:")),
        plain: !kept.filter["groups"].as_array().is_some_and(|groups| !groups.is_empty()),
    })
}

/// The rules of a view as the server takes them.
fn filter_of(wanted: &View) -> Value {
    let conditions: Vec<Value> = wanted
        .rules
        .iter()
        .map(|rule| json!({ "field": rule.field, "operator": rule.operator, "value": rule.value }))
        .collect();
    json!({
        "match": if wanted.any { "ANY" } else { "ALL" },
        "conditions": conditions,
        "limit": wanted.limit,
    })
}

fn input(wanted: &View) -> Result<Value> {
    let missing = || Error::Server("a view cannot show this".into());
    let holds = holds_name(wanted.holds).ok_or_else(missing)?;
    let library = match wanted.section {
        Some(section) => Some(map::split(section).ok_or(Error::NotFound(section))?.1),
        None => None,
    };
    let mut input = json!({
        "name": wanted.name,
        "kind": holds,
        "libraryId": library,
        "filter": filter_of(wanted),
    });
    if wanted.sort.is_some() {
        let (sorting, order) = sorting_of(wanted.sort.as_deref());
        input["sorting"] = sorting;
        input["sortingOrder"] = order;
    }
    Ok(input)
}

impl IsterServer {
    async fn kept_views(&self, library: Option<&str>) -> Result<Vec<Kept>> {
        #[derive(Deserialize)]
        #[serde(rename_all = "camelCase")]
        struct Answer {
            saved_views: Vec<Kept>,
        }
        let answer: Answer = self.query(queries::SAVED_VIEWS, json!({ "library": library })).await?;
        Ok(answer.saved_views)
    }

    /// The views of the user by name: of one library, or all they have.
    /// With a library, the views over every library that show what it has
    /// are among them.
    pub async fn views(&self, section: Option<ItemId>) -> Result<Vec<View>> {
        let Some(section) = section else {
            return Ok(self.kept_views(None).await?.iter().filter_map(view).collect());
        };
        let (_, uuid) = map::split(section).ok_or(Error::NotFound(section))?;
        let kinds = kinds_of(section);
        Ok(self
            .kept_views(None)
            .await?
            .iter()
            .filter(|kept| kept.library_id.as_deref().is_none_or(|library| library == uuid))
            .filter_map(view)
            .filter(|view| kinds.contains(&view.holds))
            .collect())
    }

    /// Keeps a view; gives it as the server has it.
    pub async fn create_view(&self, wanted: &View) -> Result<View> {
        #[derive(Deserialize)]
        #[serde(rename_all = "camelCase")]
        struct Answer {
            create_saved_view: Kept,
        }
        let answer: Answer = self.query(queries::CREATE_SAVED_VIEW, json!({ "input": input(wanted)? })).await?;
        view(&answer.create_saved_view).ok_or_else(|| Error::Server("the server kept a view Girens cannot show".into()))
    }

    /// Gives the view [`View::id`] the name, rules and order of `wanted`.
    pub async fn update_view(&self, wanted: &View) -> Result<View> {
        #[derive(Deserialize)]
        #[serde(rename_all = "camelCase")]
        struct Answer {
            update_saved_view: Kept,
        }
        let variables = json!({ "id": wanted.id, "input": input(wanted)? });
        let answer: Answer = self.query(queries::UPDATE_SAVED_VIEW, variables).await?;
        view(&answer.update_saved_view).ok_or_else(|| Error::Server("the server kept a view Girens cannot show".into()))
    }

    pub async fn delete_view(&self, id: &str) -> Result<()> {
        let _: Value = self.query(queries::DELETE_SAVED_VIEW, json!({ "id": id })).await?;
        Ok(())
    }

    /// What fits the view the server keeps as `id`, as it is now.
    pub async fn view_items(&self, id: &str) -> Result<Vec<Item>> {
        let kept = self
            .kept_views(None)
            .await?
            .into_iter()
            .find(|kept| kept.id == id)
            .ok_or_else(|| Error::Server("the view is gone".into()))?;
        self.filtered(
            &kept.kind,
            kept.library_id.as_deref(),
            Some(kept.filter),
            kept.sorting.as_deref(),
            kept.sorting_order.as_deref(),
        )
        .await
    }

    /// What fits the rules of `wanted`, without the view being kept.
    pub async fn view_preview(&self, wanted: &View) -> Result<Vec<Item>> {
        let input = input(wanted)?;
        self.filtered(
            input["kind"].as_str().unwrap_or_default(),
            input["libraryId"].as_str(),
            Some(filter_of(wanted)),
            input["sorting"].as_str(),
            input["sortingOrder"].as_str(),
        )
        .await
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn kept(value: Value) -> Kept {
        serde_json::from_value(value).unwrap()
    }

    #[test]
    fn a_view_is_read_and_written_the_same() {
        let read = view(&kept(json!({
            "id": "v1", "name": "Old albums", "kind": "ALBUM", "libraryId": "lib",
            "sorting": "RELEASE_YEAR", "sortingOrder": "DESCENDING",
            "filter": { "match": "ANY", "limit": 50, "groups": [],
                "conditions": [{ "field": "RELEASE_YEAR", "operator": "LESS_THAN", "value": "1980" }] },
        })))
        .unwrap();
        assert_eq!(read.holds, ItemKind::Album);
        assert_eq!(read.section, Some(map::id(Kind::Artist, "lib")));
        assert_eq!(read.sort.as_deref(), Some("year:desc"));
        assert!(read.any && read.plain);
        let written = input(&read).unwrap();
        assert_eq!(written["kind"], "ALBUM");
        assert_eq!(written["libraryId"], "lib");
        assert_eq!(written["sorting"], "RELEASE_YEAR");
        assert_eq!(written["sortingOrder"], "DESCENDING");
        assert_eq!(written["filter"]["match"], "ANY");
        assert_eq!(written["filter"]["limit"], 50);
        assert_eq!(written["filter"]["conditions"][0]["value"], "1980");
    }

    #[test]
    fn a_view_with_rules_within_rules_is_not_plain() {
        let read = view(&kept(json!({
            "id": "v2", "name": "Nested", "kind": "MOVIE", "libraryId": null,
            "filter": { "match": "ALL", "conditions": [], "groups": [{ "match": "ANY", "conditions": [] }] },
        })))
        .unwrap();
        assert!(!read.plain);
        assert_eq!(read.section, None);
        assert_eq!(read.sort, None);
    }

    #[test]
    fn a_library_tells_what_its_views_can_show() {
        assert_eq!(kinds_of(map::id(Kind::Show, "s")), [ItemKind::Show, ItemKind::Episode]);
        assert!(kinds_of(map::id(Kind::Book, "b")).is_empty());
    }
}
