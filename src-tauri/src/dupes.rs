//! Similar products from other brands or models (dupes), read from store pages with their own
//! prices and images.

use std::time::Duration;

use serde::{Deserialize, Serialize};
use tauri::AppHandle;

use crate::coupons::Reader;
use crate::prices;
use crate::shopping::{self, DealReporter, SearchResult};
use crate::tools::{self, ProductPrice};
use crate::{settings, tabs, webview2};

const CACHE_MS: u64 = 60 * 60 * 1000;
const MAX_QUERIES: usize = 12;
const DUPE_LIMIT: usize = 12;
const MAX_STORED: usize = 100;
/// Dupes the assistant names from articles, each searched for its own store page.
const NAMED_LIMIT: usize = 4;
const PAGES_PER_NAMED: usize = 2;
/// A title from the same brand that shares this share of the name is the product itself.
const SAME_PRODUCT: u32 = 80;
const NAME_CUTS: [&str; 7] = [" - ", " – ", ",", " with ", " | ", "(", " featuring "];
/// Small words that never name a kind of product.
const KIND_FILLER: [&str; 8] = ["in", "of", "and", "for", "with", "the", "series", "edition"];

const CRUMBS_SCRIPT: &str = r#"(function () {
  function clean(text) { return (text || "").replace(/\s+/g, " ").trim(); }
  var scripts = document.querySelectorAll('script[type="application/ld+json"]');
  for (var i = 0; i < scripts.length; i++) {
    try {
      var data = JSON.parse(scripts[i].textContent);
      var items = [].concat(data["@graph"] || data);
      for (var j = 0; j < items.length; j++) {
        var item = items[j];
        if (item && item["@type"] === "BreadcrumbList" && item.itemListElement) {
          var names = [].concat(item.itemListElement).map(function (entry) {
            return clean(entry.name || (entry.item && entry.item.name));
          }).filter(Boolean);
          if (names.length) return names;
        }
      }
    } catch (error) {}
  }
  var nav = document.querySelector('nav[aria-label*="readcrumb" i], [class*="breadcrumb" i], [data-testid*="breadcrumb" i]');
  if (!nav) return [];
  return [].map.call(nav.querySelectorAll("a"), function (link) { return clean(link.textContent); })
    .filter(function (text) { return text && text.length < 60; });
})()"#;

/// Titles of lists and reviews, which name dupes but sell nothing.
const ARTICLE_WORDS: [&str; 9] = [
    "best ",
    " vs",
    "review",
    "dupe",
    "alternative",
    "top 10",
    "guide",
    "how to",
    "reddit",
];

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Default)]
#[serde(default, rename_all = "camelCase")]
pub struct Dupe {
    pub title: String,
    pub store: String,
    pub price: Option<f64>,
    pub currency: String,
    pub url: String,
    /// Product image from the store page.
    pub image_url: String,
    pub shipping: String,
    /// Why it is similar, when the assistant picked it.
    pub note: String,
    /// Share of the product's name words found in this title, 0 to 100.
    pub similarity: u32,
    /// The price is under the price of the product on the open page.
    pub cheaper: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(default, rename_all = "camelCase")]
pub struct ShoppingDupes {
    /// Price read from the page, when it has structured product data.
    pub product: Option<ProductPrice>,
    /// Product name that was searched for.
    pub query: String,
    /// Host of the current store, without `www.`.
    pub store: String,
    pub summary: String,
    /// Cheapest first.
    pub dupes: Vec<Dupe>,
    pub sources: Vec<SearchResult>,
    pub ai_available: bool,
    pub checked_at: u64,
    pub cached: bool,
    /// Canonical product key shared with price tracking.
    pub key: String,
    /// Pages read, and which engines were skipped.
    pub search_note: String,
    /// Store pages opened to read a price.
    pub pages_read: u32,
}

/// A store page worth opening, with the reason the assistant gave for it.
struct Candidate {
    url: String,
    reason: String,
}

/// What the dupe search knows about the product on the open page.
struct Wanted<'a> {
    page_url: &'a str,
    brand: String,
    /// Name words without the brand, used to score titles.
    words: Vec<String>,
    /// Words of the kind of product, such as `espresso` and `machines`.
    kind_words: Vec<String>,
    facts: &'a prices::ProductFacts,
    price: Option<f64>,
}

pub fn find_dupes(app: &AppHandle, id: u32, force: bool) -> Result<ShoppingDupes, String> {
    let page_url = tabs::tab_page_url(app, id).unwrap_or_default();
    let _guard = crate::search_stop::start("dupes", &page_url);
    crate::search_stop::check()?;
    let store =
        shopping::store_host(&page_url).ok_or("Open a store's product page to find dupes.")?;
    let product = tools::read_page_price(app, id).ok();
    let name = match product.as_ref().map(|item| item.title.trim()) {
        Some(title) if !title.is_empty() => shopping::clean_name(title),
        _ => shopping::clean_name(&shopping::page_name(app, id)?),
    };
    if name.trim().is_empty() {
        return Err("Couldn't tell which product this page is for.".into());
    }
    let key = prices::product_key(&page_url, &name);
    if !force {
        if let Some(cached) = fresh_cache(app, &key) {
            crate::search_stop::check()?;
            return Ok(cached);
        }
    }
    crate::search_stop::check()?;
    let facts = shopping::page_facts(app, id);
    let current = settings::get(app);
    let region = current.shopping_region.trim().to_string();
    let ai_available = crate::ai::available(app, &current);
    let price = product
        .as_ref()
        .map(|item| item.price)
        .filter(|price| *price > 0.0);
    let currency = product
        .as_ref()
        .map(|item| item.currency.clone())
        .unwrap_or_default();
    let brand = if facts.brand.is_empty() {
        name.split_whitespace().next().unwrap_or("").to_string()
    } else {
        facts.brand.clone()
    };
    let short = short_name(&name);
    let generic = without_brand(&short, &brand);
    let kind = breadcrumb_kind(&page_crumbs(app, id), &short).unwrap_or_else(|| category(&generic));
    let report = DealReporter::new(app, "dupes", &page_url, &store, &currency);

    let mut queries = build_queries(&short, &kind, &store, price);
    if ai_available {
        report.send(
            "planning",
            "Asking the assistant how to search for dupes".into(),
            "",
            "",
            |_| {},
        );
        queries = add_ai_queries(app, &current, &name, &brand, price, &currency, queries);
        crate::search_stop::check()?;
    }
    let matching_steps = usize::from(ai_available);
    report.send(
        "planning",
        format!(
            "Searching {} queries for products like “{short}”",
            queries.len()
        ),
        "",
        "",
        |progress| progress.steps = queries.len() + matching_steps + shopping::READ_LIMIT,
    );
    let readers: Vec<Reader> = (0..shopping::READERS)
        .map_while(|_| Reader::open(app).ok())
        .collect();
    crate::coupons::watch_stop(&readers);
    let gathered = shopping::gather_reported(&readers, &queries, &region, &report)?;
    if gathered.sources.is_empty() {
        let message = gathered
            .failure
            .unwrap_or_else(|| "The web search found nothing like this product.".into());
        report.send("error", message.clone(), "", "blocked", |_| {});
        return Err(message);
    }
    let mut sources = gathered.sources;
    let mut skipped = gathered.skipped;
    let words = shopping::name_tokens(&generic);
    let kind_words = shopping::name_tokens(&kind);
    let mut summary = String::new();
    let mut candidates: Vec<Candidate> = Vec::new();

    if ai_available {
        report.send(
            "matching",
            format!(
                "Asking the assistant which of {} results are dupes",
                sources.len().min(30)
            ),
            "",
            "",
            |_| {},
        );
        let mut named = Vec::new();
        crate::search_stop::check()?;
        if let Some(reply) = ai_pick(app, &current, &name, &brand, price, &currency, &sources) {
            crate::search_stop::check()?;
            summary = shopping::field(&reply, "summary");
            candidates = picked(&reply, &sources);
            named = named_dupes(&reply);
        }
        let step = report.step() + 1;
        report.send(
            "matching",
            match (candidates.len(), named.len()) {
                (0, 0) => "The assistant found no dupes in the results".to_string(),
                (pages, 0) => format!("The assistant picked {pages} store pages"),
                (pages, names) => {
                    format!("The assistant picked {pages} store pages and named {names} more dupes")
                }
            },
            "",
            if candidates.is_empty() && named.is_empty() {
                "empty"
            } else {
                "ok"
            },
            |progress| progress.step = step,
        );
        if !named.is_empty() {
            let extra: Vec<String> = named.iter().map(|item| format!("{item} price")).collect();
            report.send(
                "searching",
                format!("Looking up {} named dupes", named.len()),
                "",
                "",
                |progress| progress.steps += extra.len(),
            );
            let more = shopping::gather_reported(&readers, &extra, &region, &report)?;
            for name in more.skipped {
                if !skipped.contains(&name) {
                    skipped.push(name);
                }
            }
            for item in &named {
                let item_words = shopping::name_tokens(item);
                for source in rank(&more.sources, &page_url, &item_words, &kind_words, &store)
                    .into_iter()
                    .take(PAGES_PER_NAMED)
                {
                    add_candidate(
                        &mut candidates,
                        source.url,
                        format!("Named as a dupe: {item}"),
                    );
                }
            }
            for source in more.sources {
                if !sources.iter().any(|kept| kept.url == source.url) {
                    sources.push(source);
                }
            }
        }
    }
    if candidates.len() < shopping::READ_LIMIT {
        for source in rank(&sources, &page_url, &words, &kind_words, &store) {
            add_candidate(&mut candidates, source.url, String::new());
        }
    }
    candidates.truncate(shopping::READ_LIMIT);

    let read_from = report.step();
    report.send(
        "reading",
        if candidates.is_empty() {
            "No store pages in the results to open".to_string()
        } else {
            format!(
                "Opening {} store pages for prices and photos",
                candidates.len()
            )
        },
        "",
        "",
        |progress| progress.steps = read_from + candidates.len(),
    );
    let wanted = Wanted {
        page_url: &page_url,
        brand: brand.to_ascii_lowercase(),
        words,
        kind_words,
        facts: &facts,
        price,
    };
    let urls: Vec<String> = candidates.iter().map(|item| item.url.clone()).collect();
    let mut dupes: Vec<Dupe> = Vec::new();
    let pages_read =
        shopping::read_store_pages(&readers, &urls, &report, |fetched, page_facts, host| {
            let reason = candidates
                .iter()
                .find(|item| shopping::same_url(&item.url, &fetched.url))
                .map(|item| item.reason.clone());
            let note = record_dupe(&mut dupes, fetched, page_facts, reason, &wanted, host);
            let cheaper: Vec<f64> = dupes
                .iter()
                .filter(|dupe| dupe.cheaper)
                .filter_map(|dupe| dupe.price)
                .collect();
            report.tally(
                dupes.len(),
                cheaper.len(),
                cheaper.iter().copied().min_by(f64::total_cmp),
            );
            note
        })?;
    drop(readers);
    dupes.sort_by(|left, right| match (left.price, right.price) {
        (Some(left), Some(right)) => left.total_cmp(&right),
        _ => std::cmp::Ordering::Equal,
    });
    dupes.truncate(DUPE_LIMIT);
    report.send("done", done_message(&dupes), "", "ok", |progress| {
        progress.step = progress.steps
    });
    let result = ShoppingDupes {
        product,
        query: name,
        store,
        summary,
        dupes,
        sources,
        ai_available,
        checked_at: shopping::now_ms(),
        cached: false,
        key,
        search_note: search_note(pages_read, &skipped),
        pages_read,
    };
    remember(app, &result)?;
    Ok(result)
}

/// Adds a dupe from one store page, and describes it for the progress list.
fn record_dupe(
    dupes: &mut Vec<Dupe>,
    fetched: shopping::FetchedOffer,
    page_facts: &prices::ProductFacts,
    reason: Option<String>,
    wanted: &Wanted,
    host: &str,
) -> (String, &'static str) {
    if prices::canonical_url(&fetched.url).is_some()
        && prices::canonical_url(&fetched.url) == prices::canonical_url(wanted.page_url)
    {
        return (format!("{host}: the page you are on"), "empty");
    }
    if dupes.iter().any(|dupe| dupe.url == fetched.url) {
        return (format!("{host}: already checked"), "empty");
    }
    if shopping::same_catalog(wanted.facts, page_facts) {
        return (format!("{host}: the same product, skipped"), "empty");
    }
    let title = fetched.title.trim().to_string();
    let similarity = similarity_of(&wanted.words, &title);
    let same_brand = !wanted.brand.is_empty() && title.to_ascii_lowercase().contains(&wanted.brand);
    if same_brand && similarity >= SAME_PRODUCT {
        return (format!("{host}: looks like this same product"), "empty");
    }
    let picked = reason.as_ref().is_some_and(|reason| !reason.is_empty());
    if !picked && similarity == 0 && similarity_of(&wanted.kind_words, &title) == 0 {
        return (
            format!("{host}: {} is not a similar product", clip(&title, 40)),
            "empty",
        );
    }
    let cheaper = wanted.price.is_some_and(|price| fetched.price < price);
    let mut message = format!(
        "{host}: {} at {}",
        clip(&title, 48),
        shopping::price_label(fetched.price, &fetched.currency)
    );
    if let Some(price) = wanted.price {
        message.push_str(if fetched.price < price {
            ", cheaper"
        } else {
            ", pricier"
        });
    }
    dupes.push(Dupe {
        title,
        store: shopping::store_host(&fetched.url).unwrap_or_default(),
        price: Some(fetched.price),
        currency: fetched.currency,
        url: fetched.url,
        image_url: fetched.image_url,
        shipping: fetched.shipping,
        note: reason.unwrap_or_default(),
        similarity,
        cheaper,
    });
    (message, "ok")
}

fn add_candidate(candidates: &mut Vec<Candidate>, url: String, reason: String) {
    if candidates
        .iter()
        .any(|item| shopping::same_url(&item.url, &url))
    {
        return;
    }
    candidates.push(Candidate { url, reason });
}

fn words_of(text: &str) -> Vec<&str> {
    text.split_whitespace()
        .filter(|word| word.chars().any(char::is_alphanumeric))
        .collect()
}

/// The part of a product title before its feature list, at most ten words. A cut that would
/// leave only the brand, as in `Ninja - Luxe Café`, is passed over.
fn short_name(name: &str) -> String {
    let lower = name.to_ascii_lowercase();
    let mut cuts: Vec<usize> = NAME_CUTS
        .iter()
        .flat_map(|mark| lower.match_indices(mark).map(|(index, _)| index))
        .collect();
    cuts.sort_unstable();
    let cut = cuts
        .into_iter()
        .find(|index| words_of(&name[..*index]).len() >= 3)
        .unwrap_or(name.len());
    words_of(&name[..cut])
        .into_iter()
        .take(10)
        .collect::<Vec<_>>()
        .join(" ")
}

fn without_brand(short: &str, brand: &str) -> String {
    let brand = brand.to_ascii_lowercase();
    short
        .split_whitespace()
        .filter(|word| {
            let word = word.to_ascii_lowercase();
            word != "the" && !brand.split_whitespace().any(|part| part == word)
        })
        .collect::<Vec<_>>()
        .join(" ")
}

/// The kind of product when the page has no breadcrumb: the last two plain words of its name.
fn category(generic: &str) -> String {
    let words: Vec<&str> = words_of(generic)
        .into_iter()
        .filter(|word| {
            !word.chars().any(|character| character.is_ascii_digit())
                && !KIND_FILLER.contains(&word.to_ascii_lowercase().as_str())
        })
        .collect();
    let start = words.len().saturating_sub(2);
    words[start..].join(" ")
}

/// The kind of product from the page's breadcrumb, such as `Espresso Machines`. The last crumb
/// is often the product itself, so crumbs that share most of its name are passed over.
fn breadcrumb_kind(crumbs: &[String], short: &str) -> Option<String> {
    let product = shopping::name_tokens(short);
    crumbs
        .iter()
        .rev()
        .map(|crumb| crumb.trim())
        .find_map(|crumb| {
            let lower = crumb.to_ascii_lowercase();
            let words = shopping::name_tokens(crumb);
            let shared = words.iter().filter(|word| product.contains(word)).count();
            let usable = !crumb.is_empty()
                && crumb.len() <= 40
                && !words.is_empty()
                && !matches!(lower.as_str(), "home" | "shop" | "all" | "products")
                && shared * 2 <= words.len().max(1)
                && words.len() <= 5;
            usable.then(|| crumb.to_string())
        })
}

fn page_crumbs(app: &AppHandle, id: u32) -> Vec<String> {
    let Some(webview) = tabs::page_view(app, id) else {
        return Vec::new();
    };
    webview2::evaluate(&webview, CRUMBS_SCRIPT, Duration::from_secs(8), "")
        .ok()
        .and_then(|value| serde_json::from_value::<Vec<String>>(value).ok())
        .unwrap_or_default()
}

fn build_queries(short: &str, kind: &str, store: &str, price: Option<f64>) -> Vec<String> {
    let mut queries = vec![
        format!("{short} dupe"),
        format!("{short} alternative"),
        format!("cheaper alternative to {short}"),
    ];
    if !kind.is_empty() {
        if let Some(price) = price {
            queries.push(format!("best {kind} under ${}", round_up(price)));
        }
        for shop in shopping::STORES.iter().take(4) {
            if !store.contains(shop) {
                queries.push(format!("{kind} {shop}"));
            }
        }
    }
    queries
}

/// A round budget at or above `price`, such as 600 for 549.99.
fn round_up(price: f64) -> u64 {
    let step = if price >= 1000.0 {
        100.0
    } else if price >= 100.0 {
        50.0
    } else {
        10.0
    };
    ((price / step).ceil() * step) as u64
}

/// Results that look like a store's page for a product like `words` or of the kind
/// `kind_words`, best first.
fn rank(
    sources: &[SearchResult],
    page_url: &str,
    words: &[String],
    kind_words: &[String],
    store: &str,
) -> Vec<SearchResult> {
    let mut ranked: Vec<(i32, &SearchResult)> = sources
        .iter()
        .filter(|source| {
            !shopping::same_url(&source.url, page_url) && !shopping::skip_host(&source.url)
        })
        .filter(|source| {
            let title = source.title.to_ascii_lowercase();
            !ARTICLE_WORDS.iter().any(|word| title.contains(word))
        })
        .filter_map(|source| {
            let host = shopping::store_host(&source.url).unwrap_or_default();
            let overlap =
                similarity_of(words, &source.title).max(similarity_of(kind_words, &source.title));
            let priced = shopping::snippet_price(&source.snippet)
                .or_else(|| shopping::snippet_price(&source.title))
                .is_some();
            let known = shopping::STORES.iter().any(|shop| host.contains(shop)) || host == store;
            let score = (overlap / 25) as i32 + if priced { 2 } else { 0 } + i32::from(known);
            (overlap > 0 && score >= 2).then_some((score, source))
        })
        .collect();
    ranked.sort_by(|left, right| right.0.cmp(&left.0));
    ranked
        .into_iter()
        .take(shopping::READ_LIMIT)
        .map(|(_, source)| source.clone())
        .collect()
}

/// `machines` and `machine` count as the same word.
fn stem(word: &str) -> &str {
    if word.len() > 3 && word.ends_with('s') && !word.ends_with("ss") {
        &word[..word.len() - 1]
    } else {
        word
    }
}

/// Share of `words` found in `title`, 0 to 100.
fn similarity_of(words: &[String], title: &str) -> u32 {
    if words.is_empty() {
        return 0;
    }
    let title: Vec<String> = shopping::name_tokens(title)
        .iter()
        .map(|word| stem(word).to_string())
        .collect();
    let found = words
        .iter()
        .filter(|word| title.iter().any(|other| other == stem(word)))
        .count();
    (found * 100 / words.len()) as u32
}

fn clip(text: &str, limit: usize) -> String {
    if text.chars().count() <= limit {
        return text.to_string();
    }
    let kept: String = text.chars().take(limit).collect();
    format!("{}…", kept.trim_end())
}

fn done_message(dupes: &[Dupe]) -> String {
    let cheaper: Vec<&Dupe> = dupes.iter().filter(|dupe| dupe.cheaper).collect();
    let found = match dupes.len() {
        0 => return "No similar product with a price was found".into(),
        1 => "Found 1 similar product".to_string(),
        count => format!("Found {count} similar products"),
    };
    match cheaper.first() {
        Some(best) => format!(
            "{found}, {} cheaper. Lowest is {} at {}",
            cheaper.len(),
            shopping::price_label(best.price.unwrap_or_default(), &best.currency),
            if best.store.is_empty() {
                "another store"
            } else {
                best.store.as_str()
            }
        ),
        None => format!("{found}, none cheaper than this one"),
    }
}

fn search_note(pages_read: u32, skipped: &[String]) -> String {
    let mut parts = Vec::new();
    match pages_read {
        0 => parts.push("No store page could be read.".to_string()),
        1 => parts.push("Read 1 store page.".to_string()),
        count => parts.push(format!("Read {count} store pages.")),
    }
    if skipped.len() == 1 {
        parts.push(format!("{} was skipped.", skipped[0]));
    } else if skipped.len() > 1 {
        parts.push(format!("{} were skipped.", skipped.join(", ")));
    }
    parts.join(" ")
}

fn price_text(price: Option<f64>, currency: &str) -> String {
    price
        .map(|price| shopping::price_label(price, currency))
        .unwrap_or_else(|| "unknown".into())
}

fn add_ai_queries(
    app: &AppHandle,
    current: &settings::BrowserSettings,
    name: &str,
    brand: &str,
    price: Option<f64>,
    currency: &str,
    mut queries: Vec<String>,
) -> Vec<String> {
    let prompt = format!(
        "Product: {name}\nBrand: {brand}\nPrice: {}\n\
Reply with one JSON object {{\"queries\": [\"...\"]}} of up to 5 short web searches that find similar products from other brands, or cheaper models, sold at online stores. Do not include URLs.",
        price_text(price, currency)
    );
    let Ok(reply) = tools::chat(
        app,
        current,
        &current.shopping_model,
        "You write web searches for shoppers looking for a dupe of a product. Reply with one JSON object and nothing else.",
        &prompt,
        true,
        Duration::from_secs(25),
    ) else {
        return queries;
    };
    let Some(items) = shopping::parse_reply(&reply).and_then(|parsed| {
        parsed
            .get("queries")
            .and_then(|item| item.as_array())
            .cloned()
    }) else {
        return queries;
    };
    for item in items.iter().take(5) {
        let Some(query) = item.as_str().map(str::trim) else {
            continue;
        };
        if query.is_empty() || query.len() > 120 || query.contains("://") {
            continue;
        }
        if !queries.iter().any(|kept| kept.eq_ignore_ascii_case(query)) {
            queries.push(query.to_string());
        }
    }
    queries.truncate(MAX_QUERIES);
    queries
}

fn ai_pick(
    app: &AppHandle,
    current: &settings::BrowserSettings,
    name: &str,
    brand: &str,
    price: Option<f64>,
    currency: &str,
    sources: &[SearchResult],
) -> Option<serde_json::Value> {
    let mut results = String::new();
    for (index, result) in sources.iter().take(30).enumerate() {
        results.push_str(&format!(
            "[{}] {}\nURL: {}\n{}\n\n",
            index + 1,
            result.title,
            result.url,
            result.snippet
        ));
    }
    let prompt = format!(
        "Product: {name}\nBrand: {brand}\nPrice: {}\n\nSearch results:\n{results}\
Return a JSON object with these keys:\n\
- \"summary\": one or two sentences naming the best dupe and how it compares on price.\n\
- \"picks\": a list of {{\"url\", \"reason\"}} for result URLs that are a store's page for one different product that does the same job, not this product itself, a review, a list or an accessory. \"reason\" says in under 12 words how it is similar.\n\
- \"named\": up to {NAMED_LIMIT} product names that the results call a dupe of, or alternative to, this product.\n\
Use only the results above. Do not invent URLs.",
        price_text(price, currency)
    );
    let reply = tools::chat(
        app,
        current,
        &current.shopping_model,
        "You find dupes: similar products from other brands. Reply with one JSON object and nothing else.",
        &prompt,
        true,
        Duration::from_secs(45),
    )
    .ok()?;
    shopping::parse_reply(&reply)
}

/// Picks that point at a search result. Invented URLs are dropped.
fn picked(reply: &serde_json::Value, sources: &[SearchResult]) -> Vec<Candidate> {
    let mut out = Vec::new();
    let Some(items) = reply.get("picks").and_then(|item| item.as_array()) else {
        return out;
    };
    for item in items {
        let url = shopping::field(item, "url");
        let Some(source) = sources
            .iter()
            .find(|source| shopping::same_url(&source.url, &url))
        else {
            continue;
        };
        let reason = clip(&shopping::field(item, "reason"), 90);
        add_candidate(
            &mut out,
            source.url.clone(),
            if reason.is_empty() {
                "Picked as a dupe".into()
            } else {
                reason
            },
        );
    }
    out
}

fn named_dupes(reply: &serde_json::Value) -> Vec<String> {
    reply
        .get("named")
        .and_then(|item| item.as_array())
        .map(|items| {
            items
                .iter()
                .filter_map(|item| item.as_str().map(str::trim))
                .filter(|name| !name.is_empty() && name.len() <= 80 && !name.contains("://"))
                .take(NAMED_LIMIT)
                .map(str::to_string)
                .collect()
        })
        .unwrap_or_default()
}

fn fresh_cache(app: &AppHandle, key: &str) -> Option<ShoppingDupes> {
    let file = shopping::load_shopping(app);
    let entry = file.dupes.iter().find(|entry| entry.key == key)?;
    if shopping::now_ms().saturating_sub(entry.checked_at) > CACHE_MS || entry.dupes.is_empty() {
        return None;
    }
    let mut cached = entry.clone();
    cached.cached = true;
    Some(cached)
}

fn remember(app: &AppHandle, dupes: &ShoppingDupes) -> Result<(), String> {
    let mut file = shopping::load_shopping(app);
    file.dupes.retain(|entry| entry.key != dupes.key);
    file.dupes.insert(0, dupes.clone());
    file.dupes.truncate(MAX_STORED);
    shopping::save_shopping(app, &file)
}

#[cfg(test)]
mod tests {
    use super::{
        Dupe, breadcrumb_kind, build_queries, category, done_message, rank, round_up, short_name,
        similarity_of, without_brand,
    };
    use crate::shopping::{SearchResult, name_tokens};

    #[test]
    fn the_name_is_cut_to_the_product_and_its_kind() {
        let name =
            "Breville the Barista Express Espresso Machine with 15 bars of pressure, Milk Frother";
        let short = short_name(name);
        assert_eq!(short, "Breville the Barista Express Espresso Machine");
        let generic = without_brand(&short, "Breville");
        assert_eq!(generic, "Barista Express Espresso Machine");
        assert_eq!(category(&generic), "Espresso Machine");
        assert_eq!(category("Blue Mug 12oz"), "Blue Mug");
    }

    #[test]
    fn queries_look_for_dupes_and_the_same_kind_at_stores() {
        let queries = build_queries("Acme Blue Mug", "Blue Mug", "amazon.com", Some(18.5));
        assert!(queries.contains(&"Acme Blue Mug dupe".to_string()));
        assert!(queries.contains(&"best Blue Mug under $20".to_string()));
        assert!(queries.contains(&"Blue Mug walmart".to_string()));
        assert!(!queries.iter().any(|query| query.ends_with("amazon")));
        assert_eq!(round_up(549.99), 600);
        assert_eq!(round_up(1210.0), 1300);
    }

    #[test]
    fn lists_and_unrelated_results_are_not_opened() {
        let result = |title: &str, url: &str, snippet: &str| SearchResult {
            title: title.into(),
            url: url.into(),
            snippet: snippet.into(),
        };
        let sources = [
            result(
                "Best espresso machine dupes of 2026",
                "https://blog.test/dupes",
                "$299",
            ),
            result(
                "Gevi Espresso Machine with Grinder",
                "https://www.walmart.com/ip/1",
                "$249.99",
            ),
            result("Garden hose 50 ft", "https://www.target.com/p/2", "$19.99"),
            result("Espresso Machine", "https://shop.test/this", "$549.99"),
        ];
        let words = name_tokens("Espresso Machine");
        let urls: Vec<String> = rank(&sources, "https://shop.test/this", &[], &words, "shop.test")
            .into_iter()
            .map(|source| source.url)
            .collect();
        assert_eq!(urls, ["https://www.walmart.com/ip/1"]);
        assert_eq!(similarity_of(&words, "Gevi Espresso Machine"), 100);
        assert_eq!(
            similarity_of(&name_tokens("Espresso Machines"), "Gevi Espresso Machine"),
            100
        );
        assert_eq!(similarity_of(&words, "Garden hose"), 0);
    }

    #[test]
    fn a_brand_before_a_dash_keeps_the_product_name() {
        let short = short_name(
            "Ninja - Luxe Café Pro Series 4 in 1 Espresso, Drip Coffee, Cold & Hot Brew",
        );
        assert_eq!(short, "Ninja Luxe Café Pro Series 4 in 1 Espresso");
        assert_eq!(
            without_brand(&short, "Ninja"),
            "Luxe Café Pro Series 4 in 1 Espresso"
        );
    }

    #[test]
    fn the_kind_comes_from_the_breadcrumb_not_the_product_crumb() {
        let crumbs: Vec<String> = [
            "Best Buy",
            "Appliances",
            "Small Kitchen Appliances",
            "Coffee, Tea & Espresso",
            "Espresso Machines",
            "Ninja Luxe Café Pro Series Espresso",
        ]
        .map(String::from)
        .to_vec();
        assert_eq!(
            breadcrumb_kind(&crumbs, "Ninja Luxe Café Pro Series Espresso").as_deref(),
            Some("Espresso Machines")
        );
        assert_eq!(breadcrumb_kind(&[], "Blue Mug"), None);
    }

    #[test]
    fn the_done_message_names_the_cheapest_dupe() {
        let dupe = |price: f64, cheaper: bool| Dupe {
            store: "walmart.com".into(),
            price: Some(price),
            currency: "USD".into(),
            cheaper,
            ..Dupe::default()
        };
        assert_eq!(
            done_message(&[dupe(249.0, true), dupe(600.0, false)]),
            "Found 2 similar products, 1 cheaper. Lowest is $249.00 at walmart.com"
        );
        assert_eq!(
            done_message(&[]),
            "No similar product with a price was found"
        );
    }
}
