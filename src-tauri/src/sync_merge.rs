//! Three-way merges for profile files that changed on two computers.
//! `base` is the last copy both computers agreed on, so a removal on one side stays removed
//! instead of coming back from the other side.
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};

use serde_json::{Map, Value};

use crate::bookmarks::{self, BookmarkNode, BookmarkTree};
use crate::history::HistoryItem;
use crate::{paths, sync_conflicts};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Kind {
    Settings,
    Bookmarks,
    History,
    HistoryText,
    Downloads,
    Counters,
    /// Objects merge key by key, and lists whose rows have an `id` merge row by row.
    Records,
    /// One copy wins. The session and window positions only make sense as a unit.
    Whole,
}

fn kind(name: &str) -> Kind {
    match name {
        "settings.json" => Kind::Settings,
        "bookmarks.json" => Kind::Bookmarks,
        "history.json" => Kind::History,
        "history-text.json" => Kind::HistoryText,
        "downloads.json" => Kind::Downloads,
        "stats.json" => Kind::Counters,
        "boards.json" | "extensions.json" | "host-extensions.json" | "datasets.json"
        | "keywords.json" | "shortcuts.json" | "scripting.json" | "site-controls.json"
        | "permissions.json" | "containers.json" | "rewrite-rules.json" | "shopping.json" => {
            Kind::Records
        }
        _ => Kind::Whole,
    }
}

/// True when both copies hold the same shared content. The sync stamp never counts, and a
/// settings field that belongs to one computer does not either.
pub fn same(name: &str, left: &Value, right: &Value) -> bool {
    if kind(name) == Kind::Settings {
        return sync_conflicts::shared_eq(left, right);
    }
    left == right
}

/// Without a base there is no way to tell which side is older, so `theirs` (the sync folder)
/// wins every direct clash and nothing is treated as removed.
pub fn merge(
    name: &str,
    base: Option<&Value>,
    ours: &Value,
    theirs: &Value,
    ours_newer: bool,
) -> Value {
    let whole = || {
        if base.is_some() && ours_newer {
            ours.clone()
        } else {
            theirs.clone()
        }
    };
    match kind(name) {
        Kind::Settings => {
            let mut merged = theirs.clone();
            if let Some(base) = base {
                sync_conflicts::overlay_shared_edits(base, ours, &mut merged);
            }
            sync_conflicts::copy_machine_local(ours, &mut merged);
            merged
        }
        Kind::Bookmarks => merge_bookmarks(base, ours, theirs).unwrap_or_else(whole),
        Kind::History => merge_history(base, ours, theirs).unwrap_or_else(whole),
        Kind::HistoryText => merge_rows(
            "entries",
            base,
            ours,
            theirs,
            |row| row.get("url")?.as_str().map(str::to_string),
            |_, ours, theirs| {
                let newer = number(ours, "indexedAt") >= number(theirs, "indexedAt");
                if newer { ours.clone() } else { theirs.clone() }
            },
        )
        .unwrap_or_else(whole),
        Kind::Downloads => merge_rows(
            "items",
            base,
            ours,
            theirs,
            |row| {
                Some(format!(
                    "{}|{}|{}",
                    row.get("url")?.as_str()?,
                    number(row, "startedAt"),
                    row.get("computerName").and_then(Value::as_str).unwrap_or("")
                ))
            },
            merge_value,
        )
        .map(|merged| unique_ids(sorted(merged, "items", "startedAt"), "items"))
        .unwrap_or_else(whole),
        Kind::Counters => merge_counters(base, ours, theirs),
        Kind::Records => match base {
            Some(_) => merge_value(base, ours, theirs),
            None => merge_value(None, theirs, ours),
        },
        Kind::Whole => whole(),
    }
}

fn number(row: &Value, key: &str) -> u64 {
    row.get(key).and_then(Value::as_u64).unwrap_or(0)
}

/// `ours` wins when both sides changed the same plain value.
fn merge_value(base: Option<&Value>, ours: &Value, theirs: &Value) -> Value {
    if ours == theirs || base == Some(theirs) {
        return ours.clone();
    }
    if base == Some(ours) {
        return theirs.clone();
    }
    if let (Some(our_map), Some(their_map)) = (ours.as_object(), theirs.as_object()) {
        let base_map = base.and_then(Value::as_object);
        let keys: BTreeSet<&String> = our_map.keys().chain(their_map.keys()).collect();
        let mut merged = Map::new();
        for key in keys {
            let before = base_map.and_then(|map| map.get(key));
            if let Some(value) =
                merge_presence(before, our_map.get(key), their_map.get(key), merge_value)
            {
                merged.insert(key.clone(), value);
            }
        }
        return Value::Object(merged);
    }
    if let (Some(our_rows), Some(their_rows)) = (ours.as_array(), theirs.as_array()) {
        let empty = Vec::new();
        let base_rows = base.and_then(Value::as_array).unwrap_or(&empty);
        if let Some(rows) = merge_list(base_rows, our_rows, their_rows, row_id, merge_value) {
            return Value::Array(rows);
        }
    }
    ours.clone()
}

/// A side that no longer has the value removed it, unless the other side edited it since.
fn merge_presence(
    base: Option<&Value>,
    ours: Option<&Value>,
    theirs: Option<&Value>,
    combine: impl Fn(Option<&Value>, &Value, &Value) -> Value,
) -> Option<Value> {
    match (ours, theirs) {
        (Some(ours), Some(theirs)) => Some(combine(base, ours, theirs)),
        (Some(only), None) | (None, Some(only)) => (base != Some(only)).then(|| only.clone()),
        (None, None) => None,
    }
}

fn row_id(row: &Value) -> Option<String> {
    match row.get("id")? {
        Value::String(id) if !id.is_empty() => Some(id.clone()),
        Value::Number(id) => Some(id.to_string()),
        _ => None,
    }
}

/// None when a row has no key or two rows share one. Those lists cannot be matched up.
fn keyed<'a>(
    rows: &'a [Value],
    key: impl Fn(&Value) -> Option<String>,
) -> Option<(Vec<String>, HashMap<String, &'a Value>)> {
    let mut order = Vec::with_capacity(rows.len());
    let mut map = HashMap::with_capacity(rows.len());
    for row in rows {
        let id = key(row)?;
        if map.insert(id.clone(), row).is_some() {
            return None;
        }
        order.push(id);
    }
    Some((order, map))
}

fn merge_list(
    base: &[Value],
    ours: &[Value],
    theirs: &[Value],
    key: impl Fn(&Value) -> Option<String> + Copy,
    combine: impl Fn(Option<&Value>, &Value, &Value) -> Value + Copy,
) -> Option<Vec<Value>> {
    let (base_order, base) = keyed(base, key)?;
    let (our_order, ours) = keyed(ours, key)?;
    let (their_order, theirs) = keyed(theirs, key)?;
    let mut kept = HashMap::new();
    for id in our_order.iter().chain(&their_order) {
        if kept.contains_key(id) {
            continue;
        }
        let merged = merge_presence(
            base.get(id).copied(),
            ours.get(id).copied(),
            theirs.get(id).copied(),
            combine,
        );
        if let Some(row) = merged {
            kept.insert(id.clone(), row);
        }
    }
    let ids = kept.keys().cloned().collect();
    let order = merge_order(&base_order, &our_order, &their_order, &ids);
    Some(order.iter().filter_map(|id| kept.remove(id)).collect())
}

/// Keeps the order of whichever side rearranged the list. A row only the other side has goes
/// after the row it followed there.
fn merge_order(
    base: &[String],
    ours: &[String],
    theirs: &[String],
    keep: &HashSet<String>,
) -> Vec<String> {
    let (first, second) = if ours == base { (theirs, ours) } else { (ours, theirs) };
    let mut placed = HashSet::new();
    let mut order: Vec<String> = Vec::with_capacity(keep.len());
    for id in first {
        if keep.contains(id) && placed.insert(id.as_str()) {
            order.push(id.clone());
        }
    }
    let mut previous: Option<&String> = None;
    for id in second {
        if !keep.contains(id) {
            continue;
        }
        if placed.insert(id.as_str()) {
            let at = previous
                .and_then(|previous| order.iter().position(|item| item == previous))
                .map_or(0, |index| index + 1);
            order.insert(at, id.clone());
        }
        previous = Some(id);
    }
    order
}

/// Merges one list inside a document and takes every other field from `merge_value`.
fn merge_rows(
    field: &str,
    base: Option<&Value>,
    ours: &Value,
    theirs: &Value,
    key: impl Fn(&Value) -> Option<String> + Copy,
    combine: impl Fn(Option<&Value>, &Value, &Value) -> Value + Copy,
) -> Option<Value> {
    let empty = Vec::new();
    let rows = |value: Option<&'_ Value>| -> Vec<Value> {
        value
            .and_then(|value| value.get(field))
            .and_then(Value::as_array)
            .unwrap_or(&empty)
            .clone()
    };
    let merged = merge_list(&rows(base), &rows(Some(ours)), &rows(Some(theirs)), key, combine)?;
    let mut document = theirs.as_object()?.clone();
    document.insert(field.to_string(), Value::Array(merged));
    Some(Value::Object(document))
}

/// Newest first.
fn sorted(mut document: Value, field: &str, time: &str) -> Value {
    if let Some(rows) = document.get_mut(field).and_then(Value::as_array_mut) {
        rows.sort_by_key(|row| std::cmp::Reverse(number(row, time)));
    }
    document
}

/// Each computer numbers its own rows, so rows from both can share a number.
fn unique_ids(mut document: Value, field: &str) -> Value {
    if let Some(rows) = document.get_mut(field).and_then(Value::as_array_mut) {
        let mut next = rows.iter().map(|row| number(row, "id")).max().unwrap_or(0) + 1;
        let mut seen = HashSet::new();
        for row in rows {
            if !seen.insert(number(row, "id")) {
                row["id"] = Value::from(next);
                next += 1;
            }
        }
    }
    document
}

/// Adds up what each computer counted since the base.
fn merge_counters(base: Option<&Value>, ours: &Value, theirs: &Value) -> Value {
    if let (Some(our_map), Some(their_map)) = (ours.as_object(), theirs.as_object()) {
        let keys: BTreeSet<&String> = our_map.keys().chain(their_map.keys()).collect();
        let merged = keys
            .into_iter()
            .map(|key| {
                let before = base.and_then(|value| value.get(key));
                let value = match (our_map.get(key), their_map.get(key)) {
                    (Some(ours), Some(theirs)) => merge_counters(before, ours, theirs),
                    (Some(only), None) | (None, Some(only)) => only.clone(),
                    (None, None) => Value::Null,
                };
                (key.clone(), value)
            })
            .collect();
        return Value::Object(merged);
    }
    match (ours.as_u64(), theirs.as_u64()) {
        (Some(ours), Some(theirs)) => match base.and_then(Value::as_u64) {
            Some(before) => Value::from(
                before
                    .saturating_add(ours.saturating_sub(before))
                    .saturating_add(theirs.saturating_sub(before)),
            ),
            None => Value::from(ours.max(theirs)),
        },
        _ => theirs.clone(),
    }
}

fn history_items(value: Option<&Value>) -> Option<Vec<HistoryItem>> {
    match value.and_then(|value| value.get("items")) {
        Some(items) => serde_json::from_value(items.clone()).ok(),
        None => Some(Vec::new()),
    }
}

fn merge_history(base: Option<&Value>, ours: &Value, theirs: &Value) -> Option<Value> {
    let base = history_items(base)?;
    let ours = history_items(Some(ours))?;
    let theirs = history_items(Some(theirs))?;
    let visits = |items: &[HistoryItem]| -> BTreeMap<String, u64> {
        items
            .iter()
            .map(|item| (paths::pin_key(&item.url), item.last_visited))
            .collect()
    };
    let (before, here, there) = (visits(&base), visits(&ours), visits(&theirs));
    let mut merged = sync_conflicts::merge_history_items(&base, &ours, &theirs);
    // Cleared on one computer and not visited again on the other: it stays cleared.
    merged.retain(|item| {
        let key = paths::pin_key(&item.url);
        match (before.get(&key), here.get(&key), there.get(&key)) {
            (Some(old), Some(last), None) | (Some(old), None, Some(last)) => last > old,
            _ => true,
        }
    });
    let document = serde_json::json!({ "items": merged });
    Some(unique_ids(document, "items"))
}

struct Flat {
    /// Without its children.
    node: BookmarkNode,
    folder: bool,
    parent: String,
}

#[derive(Default)]
struct FlatTree {
    nodes: HashMap<String, Flat>,
    children: HashMap<String, Vec<String>>,
}

impl FlatTree {
    fn new(tree: &BookmarkTree) -> Option<Self> {
        let mut flat = Self::default();
        flat.walk(bookmarks::BAR, &tree.bar)?;
        flat.walk(bookmarks::OTHER, &tree.other)?;
        Some(flat)
    }

    /// None when two bookmarks share an id, or one has none.
    fn walk(&mut self, parent: &str, folder: &BookmarkNode) -> Option<()> {
        for child in folder.children.as_deref().unwrap_or(&[]) {
            let id = child.id.clone();
            if id.is_empty() || id == bookmarks::BAR || id == bookmarks::OTHER {
                return None;
            }
            let mut node = child.clone();
            node.children = None;
            let flat = Flat {
                node,
                folder: child.url.is_none() && !child.separator,
                parent: parent.to_string(),
            };
            if self.nodes.insert(id.clone(), flat).is_some() {
                return None;
            }
            self.children.entry(parent.to_string()).or_default().push(id.clone());
            self.walk(&id, child)?;
        }
        Some(())
    }

    fn order(&self, parent: &str) -> &[String] {
        self.children.get(parent).map_or(&[], Vec::as_slice)
    }
}

fn payload_eq(left: &BookmarkNode, right: &BookmarkNode) -> bool {
    left.title == right.title && left.url == right.url && left.separator == right.separator
}

/// Matches bookmarks by id, so a move between folders is a move and not a second copy.
fn merge_bookmarks(base: Option<&Value>, ours: &Value, theirs: &Value) -> Option<Value> {
    let parse = |value: &Value| serde_json::from_value::<BookmarkTree>(value.clone()).ok();
    let our_tree = parse(ours)?;
    let their_tree = parse(theirs)?;
    let base = match base {
        Some(base) => FlatTree::new(&parse(base)?)?,
        None => FlatTree::default(),
    };
    let ours = FlatTree::new(&our_tree)?;
    let theirs = FlatTree::new(&their_tree)?;

    let mut merged: HashMap<String, Flat> = HashMap::new();
    let ids: BTreeSet<&String> = ours.nodes.keys().chain(theirs.nodes.keys()).collect();
    for id in &ids {
        let before = base.nodes.get(*id);
        let chosen = match (ours.nodes.get(*id), theirs.nodes.get(*id)) {
            (Some(our), Some(their)) => {
                let kept_payload = before.is_some_and(|old| payload_eq(&our.node, &old.node));
                let kept_parent = before.is_some_and(|old| our.parent == old.parent);
                Some(Flat {
                    node: if kept_payload { &their.node } else { &our.node }.clone(),
                    folder: our.folder,
                    parent: if kept_parent { &their.parent } else { &our.parent }.clone(),
                })
            }
            (Some(only), None) | (None, Some(only)) => {
                let untouched = before.is_some_and(|old| {
                    payload_eq(&only.node, &old.node) && only.parent == old.parent
                });
                (!untouched).then(|| copy_flat(only))
            }
            (None, None) => None,
        };
        if let Some(chosen) = chosen {
            merged.insert((*id).clone(), chosen);
        }
    }
    // A folder removed on one side comes back when the other side put something new in it.
    loop {
        let missing: Vec<String> = merged
            .values()
            .map(|flat| flat.parent.clone())
            .filter(|parent| {
                parent != bookmarks::BAR
                    && parent != bookmarks::OTHER
                    && !merged.contains_key(parent)
            })
            .collect();
        if missing.is_empty() {
            break;
        }
        for id in missing {
            let folder = ours.nodes.get(&id).or_else(|| theirs.nodes.get(&id))?;
            merged.insert(id, copy_flat(folder));
        }
    }
    // Each side moved a folder into the other's: neither hangs off a root any more.
    let mut names: Vec<String> = merged.keys().cloned().collect();
    names.sort();
    for id in &names {
        let mut seen = HashSet::new();
        let mut at = id.clone();
        while let Some(flat) = merged.get(&at) {
            if !seen.insert(at.clone()) {
                if let Some(flat) = merged.get_mut(&at) {
                    flat.parent = bookmarks::OTHER.into();
                }
                break;
            }
            at = flat.parent.clone();
        }
    }

    let mut inside: HashMap<String, HashSet<String>> = HashMap::new();
    for (id, flat) in &merged {
        inside.entry(flat.parent.clone()).or_default().insert(id.clone());
    }
    let mut children: HashMap<String, Vec<String>> = HashMap::new();
    for (parent, ids) in inside {
        let mut order =
            merge_order(base.order(&parent), ours.order(&parent), theirs.order(&parent), &ids);
        // Neither side listed these here, such as a folder pulled out of a loop.
        let mut rest: Vec<String> = ids.into_iter().filter(|id| !order.contains(id)).collect();
        rest.sort();
        order.extend(rest);
        children.insert(parent, order);
    }

    let mut tree = our_tree;
    tree.bar.children = Some(build(bookmarks::BAR, &children, &merged));
    tree.other.children = Some(build(bookmarks::OTHER, &children, &merged));
    serde_json::to_value(tree).ok()
}

fn copy_flat(flat: &Flat) -> Flat {
    Flat {
        node: flat.node.clone(),
        folder: flat.folder,
        parent: flat.parent.clone(),
    }
}

fn build(
    parent: &str,
    children: &HashMap<String, Vec<String>>,
    nodes: &HashMap<String, Flat>,
) -> Vec<BookmarkNode> {
    children
        .get(parent)
        .into_iter()
        .flatten()
        .filter_map(|id| {
            let flat = nodes.get(id)?;
            let mut node = flat.node.clone();
            if flat.folder {
                node.children = Some(build(id, children, nodes));
            }
            Some(node)
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn link(id: &str) -> Value {
        json!({"id": id, "title": id, "url": format!("https://example.com/{id}")})
    }

    fn folder(id: &str, children: Vec<Value>) -> Value {
        json!({"id": id, "title": id, "url": null, "children": children})
    }

    fn tree(children: Vec<Value>) -> Value {
        json!({"bar": folder("bar", children), "other": folder("other", vec![])})
    }

    fn shape(value: &Value) -> String {
        fn walk(node: &Value) -> String {
            let id = node["id"].as_str().unwrap();
            match node["children"].as_array() {
                Some(children) => {
                    format!("{id}({})", children.iter().map(walk).collect::<Vec<_>>().join(" "))
                }
                None => id.to_string(),
            }
        }
        format!("{} {}", walk(&value["bar"]), walk(&value["other"]))
    }

    fn merged(name: &str, base: &Value, ours: &Value, theirs: &Value) -> Value {
        merge(name, Some(base), ours, theirs, true)
    }

    #[test]
    fn a_bookmark_removed_on_one_computer_stays_removed() {
        let base = tree(vec![link("a"), link("b"), link("c")]);
        let ours = tree(vec![link("a"), link("c"), link("mine")]);
        let theirs = tree(vec![link("a"), link("b"), link("theirs"), link("c")]);
        let result = merged("bookmarks.json", &base, &ours, &theirs);
        assert_eq!(shape(&result), "bar(a theirs c mine) other()");
    }

    #[test]
    fn a_bookmark_moved_on_one_computer_is_not_duplicated() {
        let base = tree(vec![link("a"), folder("f", vec![link("b")])]);
        let ours = tree(vec![folder("f", vec![link("b"), link("a")])]);
        let theirs = tree(vec![link("a"), folder("f", vec![link("b")]), link("new")]);
        let result = merged("bookmarks.json", &base, &ours, &theirs);
        assert_eq!(shape(&result), "bar(f(b a) new) other()");
    }

    #[test]
    fn a_removed_folder_returns_only_for_a_new_bookmark_inside_it() {
        let base = tree(vec![folder("f", vec![link("a")])]);
        let ours = tree(vec![]);
        let theirs = tree(vec![folder("f", vec![link("a"), link("new")])]);
        let result = merged("bookmarks.json", &base, &ours, &theirs);
        assert_eq!(shape(&result), "bar(f(new)) other()");
    }

    #[test]
    fn folders_moved_into_each_other_are_all_kept() {
        let base = tree(vec![folder("f", vec![link("a")]), folder("g", vec![link("b")])]);
        let ours = tree(vec![folder("g", vec![link("b"), folder("f", vec![link("a")])])]);
        let theirs = tree(vec![folder("f", vec![link("a"), folder("g", vec![link("b")])])]);
        let text = shape(&merged("bookmarks.json", &base, &ours, &theirs));
        for id in ["f(", "g(", "a", "b"] {
            assert!(text.contains(id), "{id} missing from {text}");
        }
    }

    #[test]
    fn cleared_history_stays_cleared_unless_visited_again() {
        let item = |id: u32, page: &str, count: u32, when: u64| {
            json!({"id": id, "url": format!("https://example.com/{page}"), "title": page,
                "visitCount": count, "lastVisited": when, "typedCount": 0})
        };
        let base = json!({"items": [item(2, "again", 1, 20), item(1, "gone", 1, 10)]});
        let ours = json!({"items": [item(3, "mine", 1, 40)]});
        let theirs = json!({"items": [
            item(3, "theirs", 1, 50), item(2, "again", 2, 45), item(1, "gone", 1, 10)
        ]});
        let result = merged("history.json", &base, &ours, &theirs);
        let items = result["items"].as_array().unwrap();
        let titles: Vec<_> = items.iter().map(|item| item["title"].as_str().unwrap()).collect();
        assert_eq!(titles, ["theirs", "again", "mine"]);
        let ids: HashSet<_> = items.iter().map(|item| item["id"].as_u64().unwrap()).collect();
        assert_eq!(ids.len(), 3);
    }

    #[test]
    fn settings_take_both_edits_and_keep_this_computers_folder() {
        let base = json!({"theme": "zinc", "homePage": "a", "downloadDir": "C:\\old"});
        let ours = json!({"theme": "zinc", "homePage": "b", "downloadDir": "C:\\mine"});
        let theirs = json!({"theme": "nord", "homePage": "a", "downloadDir": "D:\\theirs"});
        assert_eq!(
            merged("settings.json", &base, &ours, &theirs),
            json!({"theme": "nord", "homePage": "b", "downloadDir": "C:\\mine"})
        );
        let first = merge("settings.json", None, &ours, &theirs, true);
        assert_eq!(first["homePage"], "a", "no base: the sync folder wins");
    }

    #[test]
    fn records_merge_by_id_and_honor_removals() {
        let base = json!({"pins": [{"id": "a", "t": 1}, {"id": "b", "t": 1}], "last": null});
        let ours = json!({"pins": [{"id": "n", "t": 1}, {"id": "a", "t": 2}, {"id": "b", "t": 1}], "last": "x"});
        let theirs = json!({"pins": [{"id": "a", "t": 1}, {"id": "o", "t": 1}], "last": null});
        assert_eq!(
            merged("boards.json", &base, &ours, &theirs),
            json!({"pins": [{"id": "n", "t": 1}, {"id": "a", "t": 2}, {"id": "o", "t": 1}], "last": "x"})
        );
    }

    #[test]
    fn counters_add_up_and_downloads_get_their_own_numbers() {
        let base = json!({"sites": {"a": 10}});
        let ours = json!({"sites": {"a": 15, "b": 1}});
        let theirs = json!({"sites": {"a": 12, "c": 2}});
        assert_eq!(
            merged("stats.json", &base, &ours, &theirs),
            json!({"sites": {"a": 17, "b": 1, "c": 2}})
        );
        let row = |id: u32, url: &str, at: u32| json!({"id": id, "url": url, "startedAt": at, "computerName": url});
        let base = json!({"items": []});
        let ours = json!({"items": [row(1, "x", 5)]});
        let theirs = json!({"items": [row(1, "y", 9)]});
        let result = merged("downloads.json", &base, &ours, &theirs);
        let rows = result["items"].as_array().unwrap();
        assert_eq!(rows[0]["url"], "y");
        assert_ne!(rows[0]["id"], rows[1]["id"]);
    }

    #[test]
    fn one_session_wins_and_the_sync_folder_wins_without_a_base() {
        let (ours, theirs) = (json!({"tabs": [1]}), json!({"tabs": [2]}));
        assert_eq!(merged("session.json", &json!({}), &ours, &theirs), ours);
        assert_eq!(merge("session.json", Some(&json!({})), &ours, &theirs, false), theirs);
        assert_eq!(merge("session.json", None, &ours, &theirs, true), theirs);
    }
}
