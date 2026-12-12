//! Coupons and better prices for the product in a tab, from web search results read by the assistant.

use std::cell::RefCell;
use std::collections::HashMap;
use std::sync::Mutex;
use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Emitter};

use crate::coupons::{self, Reader};
use crate::prices;
use crate::tools::{self, ProductPrice};
use crate::{files, paths, settings, tabs, webview2};

const SEARCH_URL: &str = "https://html.duckduckgo.com/html/";
const BING_URL: &str = "https://www.bing.com/search";
const BRAVE_URL: &str = "https://search.brave.com/search";
const RESULTS_PER_QUERY: usize = 14;
const MAX_QUERIES: usize = 18;
/// Offers shown after the search.
const CONFIRM_LIMIT: usize = 20;
/// Store pages opened to confirm a price.
pub(crate) const READ_LIMIT: usize = 30;
/// Pages that refused a plain request and are opened again in the browser.
const BROWSER_LIMIT: usize = 18;
/// Background pages open at once.
pub(crate) const READERS: usize = 3;
const READ_TIMEOUT: Duration = Duration::from_secs(20);
const FETCH_BATCH: usize = 4;
pub(crate) const STORES: [&str; 10] = [
    "amazon",
    "walmart",
    "bestbuy",
    "target",
    "ebay",
    "newegg",
    "bhphotovideo",
    "costco",
    "homedepot",
    "rei",
];
pub(crate) const USER_AGENT: &str = "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/130.0 Safari/537.36";

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Default)]
#[serde(default, rename_all = "camelCase")]
pub struct SearchResult {
    pub title: String,
    pub url: String,
    pub snippet: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Default)]
#[serde(default, rename_all = "camelCase")]
pub struct Coupon {
    pub code: String,
    pub description: String,
    pub source: String,
    pub expiry: String,
    pub tried_at: u64,
    pub worked: bool,
    pub failed: bool,
    /// How many pages list this code.
    pub sources: u32,
    /// Amount taken off the order total when the code was tried on the page.
    pub saving: Option<f64>,
    pub currency: String,
    /// When the code was last applied on the page by `try_coupons`.
    pub tested_at: u64,
    /// Where the code came from: `store`, `site`, `community`, `guess`, or empty.
    pub origin: String,
    /// Parsed short discount label such as `20% off` or `Free shipping`.
    pub discount: String,
    /// Accepted by checkout (e.g. free shipping or perk) even if subtotal did not drop.
    pub accepted: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Default)]
#[serde(default, rename_all = "camelCase")]
pub struct Offer {
    pub store: String,
    pub price: Option<f64>,
    pub currency: String,
    pub url: String,
    pub note: String,
    pub verified: bool,
    pub variant_mismatch: bool,
    pub shipping: String,
    /// Product image from the other page. Empty until that page is read.
    pub image_url: String,
    /// The confirmed price is under the tracked price.
    pub lower: bool,
    /// Title read from the offer page or aggregator listing.
    pub title: String,
    /// Availability string such as `InStock` or `OutOfStock`.
    pub availability: String,
    /// Condition such as `new`, `refurbished`, `open_box`, or `used`.
    pub condition: String,
    /// Explicit numeric shipping cost when available (`0.0` for free shipping).
    pub shipping_cost: Option<f64>,
    /// True when the offer page reports out of stock.
    pub out_of_stock: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(default, rename_all = "camelCase")]
pub struct ShoppingDeals {
    /// Price read from the page, when it has structured product data.
    pub product: Option<ProductPrice>,
    /// Product name that was searched for.
    pub query: String,
    /// Host of the current store, without `www.`.
    pub store: String,
    pub summary: String,
    pub coupons: Vec<Coupon>,
    pub offers: Vec<Offer>,
    pub sources: Vec<SearchResult>,
    pub ai_available: bool,
    pub checked_at: u64,
    pub cached: bool,
    /// Canonical product key shared with price tracking.
    pub key: String,
    /// Which identifier was searched, and which engines were skipped.
    pub search_note: String,
    /// Store pages opened to confirm a price.
    pub pages_read: u32,
}

#[derive(Debug, Clone, Serialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct DealSearchProgress {
    /// `prices` for Compare Prices, `dupes` for Find Dupes.
    pub kind: String,
    /// Page whose product is being compared.
    pub url: String,
    pub store: String,
    /// `planning`, `searching`, `matching`, `reading`, `done` or `error`.
    pub stage: String,
    pub message: String,
    /// Steps finished so far, out of `steps`.
    pub step: usize,
    pub steps: usize,
    /// Engine that answered, or the host of the page being read.
    pub source: String,
    /// `ok`, `empty` or `blocked` for a finished step. Empty while the step runs.
    pub outcome: String,
    /// Search results kept so far.
    pub results: usize,
    /// Prices confirmed on other stores' pages so far.
    pub prices: usize,
    /// Confirmed prices under the price on this page.
    pub lower: usize,
    pub best_price: Option<f64>,
    pub currency: String,
    /// Live confirmed offers discovered so far.
    pub offers: Vec<Offer>,
}

pub(crate) struct DealReporter<'a> {
    app: &'a AppHandle,
    progress: RefCell<DealSearchProgress>,
}

impl<'a> DealReporter<'a> {
    pub(crate) fn new(
        app: &'a AppHandle,
        kind: &str,
        url: &str,
        store: &str,
        currency: &str,
    ) -> Self {
        Self {
            app,
            progress: RefCell::new(DealSearchProgress {
                kind: kind.to_string(),
                url: url.to_string(),
                store: store.to_string(),
                currency: currency.to_string(),
                ..DealSearchProgress::default()
            }),
        }
    }

    /// Updates the running counts without sending a step.
    pub(crate) fn tally(&self, prices: usize, lower: usize, best: Option<f64>) {
        let mut progress = self.progress.borrow_mut();
        progress.prices = prices;
        progress.lower = lower;
        progress.best_price = best;
    }

    pub(crate) fn push_offers(&self, offers: &[Offer]) {
        let mut sorted = offers.to_vec();
        sort_offers(&mut sorted);
        sorted.truncate(CONFIRM_LIMIT);
        self.progress.borrow_mut().offers = sorted;
    }

    pub(crate) fn send(
        &self,
        stage: &str,
        message: String,
        source: &str,
        outcome: &str,
        update: impl FnOnce(&mut DealSearchProgress),
    ) {
        let mut progress = self.progress.borrow_mut();
        progress.stage = stage.to_string();
        progress.message = message;
        progress.source = source.to_string();
        progress.outcome = outcome.to_string();
        update(&mut progress);
        let _ = self.app.emit("deal-search-progress", &*progress);
    }

    pub(crate) fn step(&self) -> usize {
        self.progress.borrow().step
    }
}

const PAGE_HTML_SCRIPT: &str = r#"(function () {
  var html = document.documentElement ? document.documentElement.outerHTML : "";
  return html.length > 2000000 ? html.slice(0, 2000000) : html;
})()"#;

const NAME_SCRIPT: &str = r#"(function () {
  var og = document.querySelector('meta[property="og:title"]');
  var h1 = document.querySelector("h1");
  return (og && og.content) || (h1 && h1.innerText) || document.title || "";
})()"#;

const CACHE_MS: u64 = 60 * 60 * 1000;
const SHOPPING_FILE: &str = "shopping.json";

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(default)]
pub(crate) struct ShoppingFile {
    pub(crate) entries: Vec<ShoppingEntry>,
    /// Store-wide coupon searches, keyed by store host.
    pub(crate) stores: Vec<crate::coupons::StoreCoupons>,
    /// Find Dupes searches, keyed by product key.
    pub(crate) dupes: Vec<crate::dupes::ShoppingDupes>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(default, rename_all = "camelCase")]
pub(crate) struct ShoppingEntry {
    pub(crate) key: String,
    pub(crate) checked_at: u64,
    pub(crate) deals: ShoppingDeals,
    pub(crate) feedback: Vec<CouponFeedback>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(default, rename_all = "camelCase")]
pub(crate) struct CouponFeedback {
    pub(crate) code: String,
    pub(crate) tried_at: u64,
    pub(crate) worked: bool,
    pub(crate) failed: bool,
    pub(crate) saving: Option<f64>,
    pub(crate) accepted: bool,
}

pub fn find_deals(app: &AppHandle, id: u32, force: bool) -> Result<ShoppingDeals, String> {
    let page_url = tabs::tab_page_url(app, id).unwrap_or_default();
    let _guard = crate::search_stop::start("prices", &page_url);
    crate::search_stop::check()?;
    let product = tools::read_page_price(app, id).ok();
    crate::search_stop::check()?;
    let name = match product.as_ref().map(|item| item.title.trim()) {
        Some(title) if !title.is_empty() => clean_name(title),
        _ => clean_name(&page_name(app, id)?),
    };
    crate::search_stop::check()?;
    let mut facts = page_facts_with_url(app, id, &page_url);
    if facts.mpn.is_empty() {
        if let Some(model) = prices::extract_model_number(&name) {
            facts.mpn = model;
        }
    }
    crate::search_stop::check()?;
    run_deals(app, &page_url, &name, product, facts, force)
}

/// Brand, GTIN and MPN from the open tab, so other stores can be searched by identifier.
pub(crate) fn page_facts(app: &AppHandle, id: u32) -> prices::ProductFacts {
    let page_url = tabs::tab_page_url(app, id).unwrap_or_default();
    page_facts_with_url(app, id, &page_url)
}

fn page_facts_with_url(app: &AppHandle, id: u32, page_url: &str) -> prices::ProductFacts {
    let Some(webview) = tabs::page_view(app, id) else {
        return prices::ProductFacts::default();
    };
    webview2::evaluate(&webview, PAGE_HTML_SCRIPT, Duration::from_secs(8), "")
        .ok()
        .and_then(|value| {
            value
                .as_str()
                .map(|html| prices::product_facts_with_url(page_url, html))
        })
        .unwrap_or_default()
}

pub fn find_deals_for_product(
    app: &AppHandle,
    url: &str,
    title: &str,
    force: bool,
) -> Result<ShoppingDeals, String> {
    let _guard = crate::search_stop::start("prices", url);
    crate::search_stop::check()?;
    let loaded = prices::preview_page(url).ok();
    crate::search_stop::check()?;
    let facts = loaded
        .as_ref()
        .map(|page| page.facts.clone())
        .unwrap_or_default();
    let name = match loaded.as_ref().map(|page| page.product.title.trim()) {
        Some(title) if !title.is_empty() => clean_name(title),
        _ => clean_name(title),
    };
    let product = loaded.map(|page| page.product);
    run_deals(app, url, &name, product, facts, force)
}

pub fn set_coupon_feedback(
    app: &AppHandle,
    key: &str,
    code: &str,
    action: &str,
) -> Result<ShoppingDeals, String> {
    let code = code.trim();
    if code.is_empty() {
        return Err("That coupon has no code.".into());
    }
    let mut file = load_shopping(app);
    let entry = file
        .entries
        .iter_mut()
        .find(|entry| entry.key == key)
        .ok_or("Find deals for this product before marking a code.")?;
    let now = now_ms();
    let feedback = entry
        .feedback
        .iter_mut()
        .find(|item| item.code.eq_ignore_ascii_case(code));
    match action {
        "tried" => {
            if let Some(item) = feedback {
                item.tried_at = now;
            } else {
                entry.feedback.push(CouponFeedback {
                    code: code.to_string(),
                    tried_at: now,
                    ..CouponFeedback::default()
                });
            }
        }
        "worked" => {
            if let Some(item) = feedback {
                item.tried_at = now;
                item.worked = true;
                item.failed = false;
            } else {
                entry.feedback.push(CouponFeedback {
                    code: code.to_string(),
                    tried_at: now,
                    worked: true,
                    ..CouponFeedback::default()
                });
            }
        }
        "failed" => {
            if let Some(item) = feedback {
                item.tried_at = now;
                item.worked = false;
                item.failed = true;
            } else {
                entry.feedback.push(CouponFeedback {
                    code: code.to_string(),
                    tried_at: now,
                    failed: true,
                    ..CouponFeedback::default()
                });
            }
        }
        _ => return Err("Choose tried, worked, or failed.".into()),
    }
    let deals = apply_feedback(&entry.deals, &entry.feedback, true);
    save_shopping(app, &file)?;
    Ok(deals)
}

fn run_deals(
    app: &AppHandle,
    page_url: &str,
    name: &str,
    product: Option<ProductPrice>,
    facts: prices::ProductFacts,
    force: bool,
) -> Result<ShoppingDeals, String> {
    let store = store_host(page_url).ok_or("Open a store's product page to find deals.")?;
    if name.trim().is_empty() {
        return Err("Couldn't tell which product this page is for.".into());
    }
    let key = prices::product_key(page_url, name);
    if !force {
        if let Some(cached) = fresh_cache(app, &key) {
            crate::search_stop::check()?;
            return Ok(cached);
        }
    }
    crate::search_stop::check()?;
    let current = settings::get(app);
    let region = current.shopping_region.trim().to_string();
    let ai_available = crate::ai::available(app, &current);
    let current_price = product.as_ref().map(|item| item.price);
    let current_currency = product
        .as_ref()
        .map(|item| item.currency.as_str())
        .unwrap_or("")
        .to_string();
    let report = DealReporter::new(app, "prices", page_url, &store, &current_currency);
    let room = if ai_available {
        MAX_QUERIES - 6
    } else {
        MAX_QUERIES
    };
    let mut queries = build_queries(name, &store, &facts, &current.shopping_competitors, room);
    if ai_available {
        report.send(
            "planning",
            "Asking the assistant for more searches".into(),
            "",
            "",
            |_| {},
        );
        queries = add_ai_queries(app, &current, name, &store, &facts, queries);
        crate::search_stop::check()?;
    }
    let matching_steps = usize::from(ai_available);
    report.send(
        "planning",
        match facts.identifier() {
            Some((kind, value)) => format!(
                "Searching {} queries, including {kind} {value}",
                queries.len()
            ),
            None => format!("Searching {} queries for “{name}”", queries.len()),
        },
        "",
        "",
        |progress| {
            progress.steps = queries.len() + 2 + matching_steps + READ_LIMIT;
        },
    );
    let readers: Vec<Reader> = (0..READERS).map_while(|_| Reader::open(app).ok()).collect();
    coupons::watch_stop(&readers);
    let gathered = gather_reported(&readers, &queries, &region, &report)?;
    let agg = aggregator_search(
        &readers,
        name,
        &store,
        page_url,
        &facts,
        current_price,
        &current_currency,
        &report,
    )?;
    if gathered.sources.is_empty() && agg.sources.is_empty() && agg.offers.is_empty() {
        let message = gathered
            .failure
            .unwrap_or_else(|| "The web search found nothing for this product.".into());
        report.send("error", message.clone(), "", "blocked", |_| {});
        return Err(message);
    }
    let mut sources = gathered.sources;
    for extra in agg.sources {
        if !sources.iter().any(|kept| same_url(&kept.url, &extra.url)) {
            sources.push(extra);
        }
    }
    let skipped = gathered.skipped;

    let store_sources: Vec<SearchResult> = sources
        .iter()
        .filter(|source| !is_non_store_result(source))
        .cloned()
        .collect();
    let mut coupons = extract_coupons(&sources);
    let mut summary = String::new();
    let mut picked = None;
    if ai_available && !store_sources.is_empty() {
        report.send(
            "matching",
            format!(
                "Asking the assistant which of {} results sell this product",
                store_sources.len().min(45)
            ),
            "",
            "",
            |_| {},
        );
        crate::search_stop::check()?;
        if let Some(parsed) = ai_pick(app, &current, name, &store, &facts, &store_sources) {
            crate::search_stop::check()?;
            summary = parsed
                .get("summary")
                .and_then(|item| item.as_str())
                .unwrap_or("")
                .trim()
                .to_string();
            let grounded = grounded_coupons(&parsed, &sources);
            if !grounded.is_empty() {
                coupons = grounded;
            }
            let urls = picked_urls(&parsed, &store_sources);
            if !urls.is_empty() {
                picked = Some(urls);
            }
        }
        let step = report.step() + 1;
        report.send(
            "matching",
            match &picked {
                Some(urls) => format!("The assistant picked {} store pages", urls.len()),
                None => "The assistant picked no pages, so every store result will be read".into(),
            },
            "",
            if picked.is_some() { "ok" } else { "empty" },
            |progress| progress.step = step,
        );
    }
    let ranked = rank_candidates(&store_sources, page_url, &facts);
    let candidates = match picked {
        Some(picked) => with_priced_results(picked, &ranked),
        None => ranked,
    };
    let read_from = report.step();
    report.send(
        "reading",
        if candidates.is_empty() {
            "No store pages in the results to open".to_string()
        } else {
            format!("Opening {} store pages to confirm prices", candidates.len())
        },
        "",
        "",
        |progress| progress.steps = read_from + candidates.len(),
    );
    let confirmed = confirm_offers(
        &readers,
        &candidates,
        page_url,
        current_price,
        &current_currency,
        name,
        &facts,
        &report,
    )?;
    drop(readers);
    let mut offers = confirmed.offers;
    let pages_read = confirmed.pages_read + agg.pages_read;
    append_unverified_offers(
        &mut offers,
        &agg.offers,
        &store_sources,
        page_url,
        current_price,
        &current_currency,
        name,
    );
    report.send(
        "done",
        done_message(&offers, current_price),
        "",
        "ok",
        |progress| progress.step = progress.steps,
    );
    let search_note = search_note(&facts, &skipped, offers.is_empty(), pages_read);
    let checked_at = now_ms();
    let mut deals = ShoppingDeals {
        product,
        query: name.to_string(),
        store,
        summary,
        coupons,
        offers,
        sources,
        ai_available,
        checked_at,
        cached: false,
        key: key.clone(),
        search_note,
        pages_read,
    };
    let feedback = remember(app, &key, &deals)?;
    deals = apply_feedback(&deals, &feedback, false);
    Ok(deals)
}

fn fresh_cache(app: &AppHandle, key: &str) -> Option<ShoppingDeals> {
    let file = load_shopping(app);
    let entry = file.entries.iter().find(|entry| entry.key == key)?;
    if entry.checked_at == 0 || now_ms().saturating_sub(entry.checked_at) > CACHE_MS {
        return None;
    }
    if entry.deals.coupons.is_empty()
        && entry.deals.offers.is_empty()
        && entry.deals.sources.is_empty()
    {
        return None;
    }
    Some(apply_feedback(&entry.deals, &entry.feedback, true))
}

fn remember(
    app: &AppHandle,
    key: &str,
    deals: &ShoppingDeals,
) -> Result<Vec<CouponFeedback>, String> {
    let mut file = load_shopping(app);
    let feedback = file
        .entries
        .iter()
        .find(|entry| entry.key == key)
        .map(|entry| entry.feedback.clone())
        .unwrap_or_default();
    file.entries.retain(|entry| entry.key != key);
    file.entries.insert(
        0,
        ShoppingEntry {
            key: key.to_string(),
            checked_at: deals.checked_at,
            deals: deals.clone(),
            feedback: feedback.clone(),
        },
    );
    file.entries.truncate(200);
    save_shopping(app, &file)?;
    Ok(feedback)
}

fn apply_feedback(
    deals: &ShoppingDeals,
    feedback: &[CouponFeedback],
    cached: bool,
) -> ShoppingDeals {
    let mut deals = deals.clone();
    deals.cached = cached;
    for coupon in &mut deals.coupons {
        if let Some(item) = feedback
            .iter()
            .find(|item| item.code.eq_ignore_ascii_case(&coupon.code))
        {
            coupon.tried_at = item.tried_at;
            coupon.worked = item.worked;
            coupon.failed = item.failed;
            coupon.saving = item.saving.or(coupon.saving);
        }
    }
    deals.coupons.sort_by(|left, right| {
        right
            .worked
            .cmp(&left.worked)
            .then(right.tried_at.cmp(&left.tried_at))
    });
    deals
}

pub(crate) fn load_shopping(app: &AppHandle) -> ShoppingFile {
    files::read_json(&paths::data_file(app, SHOPPING_FILE))
}

pub(crate) fn save_shopping(app: &AppHandle, file: &ShoppingFile) -> Result<(), String> {
    files::write_json(&paths::data_file(app, SHOPPING_FILE), file)
}

pub(crate) fn now_ms() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|duration| duration.as_millis() as u64)
        .unwrap_or(0)
}

pub(crate) fn extract_coupons(sources: &[SearchResult]) -> Vec<Coupon> {
    let mut out: Vec<Coupon> = Vec::new();
    for source in sources {
        let text = format!("{} {}", source.title, source.snippet);
        for code in code_tokens(&text) {
            if out
                .iter()
                .any(|kept: &Coupon| kept.code.eq_ignore_ascii_case(&code))
            {
                continue;
            }
            if !source.title.contains(&code) && !source.snippet.contains(&code) {
                continue;
            }
            out.push(Coupon {
                code,
                description: String::new(),
                source: source.url.clone(),
                expiry: expiry_hint(&source.title, &source.snippet),
                ..Coupon::default()
            });
        }
    }
    out
}

pub(crate) fn code_tokens(text: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut current = String::new();
    for character in text.chars() {
        if character.is_ascii_alphanumeric() || character == '-' || character == '_' {
            current.push(character);
        } else {
            consider_code(&mut out, &current);
            current.clear();
        }
    }
    consider_code(&mut out, &current);
    out
}

fn consider_code(out: &mut Vec<String>, raw: &str) {
    let token = raw.trim_matches(|c: char| c == '-' || c == '_');
    if token.len() < 3 || token.len() > 30 || token.chars().any(char::is_whitespace) {
        return;
    }
    if token.contains("--") || token.contains("__") {
        return;
    }
    if token
        .chars()
        .all(|character| character.is_ascii_digit() || character == '-' || character == '_')
    {
        return;
    }
    let letters_upper = token
        .chars()
        .all(|character| !character.is_ascii_lowercase());
    let has_digit = token.chars().any(|character| character.is_ascii_digit());
    if !(letters_upper && (has_digit || token.len() >= 5)) {
        return;
    }
    if out.iter().any(|kept| kept.eq_ignore_ascii_case(token)) {
        return;
    }
    out.push(token.to_string());
}

pub(crate) fn expiry_hint(title: &str, snippet: &str) -> String {
    let text = format!("{title} {snippet}").to_ascii_lowercase();
    if text.contains("expired") {
        return "May be expired".into();
    }
    if text.contains("until ") || text.contains("expires") || text.contains("valid through") {
        return "Mentions a date".into();
    }
    String::new()
}

fn extract_offers(
    sources: &[SearchResult],
    page_url: &str,
    current_price: Option<f64>,
) -> Vec<Offer> {
    let mut out: Vec<Offer> = Vec::new();
    for source in sources {
        if same_url(&source.url, page_url) || out.iter().any(|kept| kept.url == source.url) {
            continue;
        }
        let Some(price) = snippet_price(&source.snippet).or_else(|| snippet_price(&source.title))
        else {
            continue;
        };
        if let Some(current) = current_price {
            if price >= current {
                continue;
            }
        }
        out.push(Offer {
            store: store_host(&source.url).unwrap_or_default(),
            price: Some(price),
            currency: currency_hint(&format!("{} {}", source.title, source.snippet)),
            url: source.url.clone(),
            note: String::new(),
            verified: false,
            ..Offer::default()
        });
    }
    out.sort_by(|left, right| match (left.price, right.price) {
        (Some(left), Some(right)) => left.total_cmp(&right),
        _ => std::cmp::Ordering::Equal,
    });
    out
}

pub(crate) fn snippet_price(text: &str) -> Option<f64> {
    let chars: Vec<char> = text.chars().collect();
    for (index, character) in chars.iter().enumerate() {
        if matches!(character, '$' | '£' | '€') {
            let rest: String = chars[index + 1..].iter().collect();
            if let Some(price) = leading_amount(&rest) {
                return Some(price);
            }
        }
    }
    None
}

fn leading_amount(text: &str) -> Option<f64> {
    let trimmed = text.trim_start();
    let mut raw = String::new();
    for character in trimmed.chars() {
        if character.is_ascii_digit() || character == '.' || character == ',' {
            raw.push(character);
        } else {
            break;
        }
    }
    if raw.is_empty() {
        return None;
    }
    let normalized = if raw.contains(',') && raw.contains('.') {
        raw.replace(',', "")
    } else if raw.matches(',').count() == 1
        && raw
            .split(',')
            .next_back()
            .is_some_and(|part| part.len() == 2)
    {
        raw.replace(',', ".")
    } else {
        raw.replace(',', "")
    };
    let value: f64 = normalized.parse().ok()?;
    (value > 0.0).then_some(value)
}

fn currency_hint(text: &str) -> String {
    if text.contains('$') {
        "USD".into()
    } else if text.contains('£') {
        "GBP".into()
    } else if text.contains('€') {
        "EUR".into()
    } else {
        String::new()
    }
}

struct Confirmed {
    offers: Vec<Offer>,
    pages_read: u32,
}

fn confirm_offers(
    readers: &[Reader],
    candidates: &[SearchResult],
    page_url: &str,
    current_price: Option<f64>,
    current_currency: &str,
    name: &str,
    facts: &prices::ProductFacts,
    report: &DealReporter,
) -> Result<Confirmed, String> {
    let urls: Vec<String> = candidates.iter().map(|source| source.url.clone()).collect();
    let mut kept: Vec<Offer> = Vec::new();
    let pages_read = read_store_pages(readers, &urls, report, |fetched, page_facts, host| {
        let note = record_offer(
            &mut kept,
            fetched,
            page_facts,
            page_url,
            current_price,
            current_currency,
            name,
            facts,
            host,
        );
        let lower: Vec<f64> = kept
            .iter()
            .filter(|offer| offer.lower && !offer.out_of_stock)
            .filter_map(|offer| offer.price)
            .collect();
        report.tally(
            kept.len(),
            lower.len(),
            lower.iter().copied().min_by(f64::total_cmp),
        );
        report.push_offers(&kept);
        note
    })?;
    sort_offers(&mut kept);
    kept.truncate(CONFIRM_LIMIT);
    Ok(Confirmed {
        offers: kept,
        pages_read,
    })
}

pub(crate) fn sort_offers(offers: &mut [Offer]) {
    offers.sort_by(|left, right| {
        left.verified
            .cmp(&right.verified)
            .reverse()
            .then(left.out_of_stock.cmp(&right.out_of_stock))
            .then(left.variant_mismatch.cmp(&right.variant_mismatch))
            .then_with(|| {
                let left_total = left
                    .price
                    .map(|p| p + left.shipping_cost.unwrap_or(0.0))
                    .unwrap_or(f64::MAX);
                let right_total = right
                    .price
                    .map(|p| p + right.shipping_cost.unwrap_or(0.0))
                    .unwrap_or(f64::MAX);
                left_total.total_cmp(&right_total)
            })
    });
}

/// Opens each store page with a plain request, then reopens the ones that refused in the
/// browser, where stores see a normal visitor. `record` describes each priced page, and every
/// page is reported as it finishes. Returns how many pages were read.
pub(crate) fn read_store_pages(
    readers: &[Reader],
    urls: &[String],
    report: &DealReporter,
    mut record: impl FnMut(FetchedOffer, &prices::ProductFacts, &str) -> (String, &'static str),
) -> Result<u32, String> {
    let mut pages_read = 0;
    let mut finish = |url: &str, page: Result<(FetchedOffer, prices::ProductFacts), OfferError>| {
        let host = store_host(url).unwrap_or_else(|| url.to_string());
        let (message, outcome) = match page {
            Ok((fetched, page_facts)) => {
                pages_read += 1;
                record(fetched, &page_facts, &host)
            }
            Err(OfferError::NoPrice) => {
                pages_read += 1;
                (format!("{host}: no price on the page"), "empty")
            }
            Err(OfferError::Blocked) => (format!("{host} asked for a check"), "blocked"),
            Err(OfferError::Unreachable) => (format!("Couldn't open {host}"), "blocked"),
            Err(OfferError::Stopped) => (String::new(), "empty"),
        };
        let step = report.step() + 1;
        report.send("reading", message, &host, outcome, |progress| {
            progress.step = step;
        });
    };

    let mut retry: Vec<String> = Vec::new();
    for chunk in urls.chunks(FETCH_BATCH) {
        crate::search_stop::check()?;
        let fetched = std::thread::scope(|scope| {
            let handles: Vec<_> = chunk
                .iter()
                .map(|url| scope.spawn(move || (url.as_str(), fetch_offer(url))))
                .collect();
            handles
                .into_iter()
                .filter_map(|handle| handle.join().ok())
                .collect::<Vec<_>>()
        });
        for (url, page) in fetched {
            match page {
                Err(_) if !readers.is_empty() && retry.len() < BROWSER_LIMIT => {
                    retry.push(url.to_string());
                }
                page => finish(url, page),
            }
        }
    }

    if !retry.is_empty() {
        report.send(
            "reading",
            format!(
                "Opening {} pages in the browser that refused a plain request",
                retry.len()
            ),
            "",
            "",
            |_| {},
        );
    }
    for chunk in retry.chunks(readers.len().max(1)) {
        crate::search_stop::check()?;
        let pages = std::thread::scope(|scope| {
            let handles: Vec<_> = chunk
                .iter()
                .zip(readers)
                .map(|(url, reader)| {
                    scope.spawn(move || {
                        let page = reader
                            .read_with_script(url, READ_TIMEOUT, Some(prices::STORE_PRICE_SCRIPT))
                            .map_err(|error| {
                                if crate::search_stop::is_stopped(&error) {
                                    OfferError::Stopped
                                } else if error.contains("asked for a check") {
                                    OfferError::Blocked
                                } else {
                                    OfferError::Unreachable
                                }
                            });
                        let page = page.and_then(|page| {
                            offer_from_html(page.url.clone(), &page.html)
                                .or_else(|_| offer_from_script(page.url, &page.html, &page.extra))
                        });
                        (url.as_str(), page)
                    })
                })
                .collect();
            handles
                .into_iter()
                .filter_map(|handle| handle.join().ok())
                .collect::<Vec<_>>()
        });
        for (url, page) in pages {
            if matches!(page, Err(OfferError::Stopped)) {
                return Err(crate::search_stop::STOPPED.into());
            }
            finish(url, page);
        }
    }
    Ok(pages_read)
}

fn currencies_compatible(left: &str, right: &str) -> bool {
    let left = left.trim();
    let right = right.trim();
    left.is_empty() || right.is_empty() || left.eq_ignore_ascii_case(right)
}

/// Adds the price read from one store page, and describes it for the progress list.
#[allow(clippy::too_many_arguments)]
fn record_offer(
    kept: &mut Vec<Offer>,
    fetched: FetchedOffer,
    page_facts: &prices::ProductFacts,
    page_url: &str,
    current_price: Option<f64>,
    current_currency: &str,
    name: &str,
    facts: &prices::ProductFacts,
    host: &str,
) -> (String, &'static str) {
    if prices::canonical_url(&fetched.url).is_some()
        && prices::canonical_url(&fetched.url) == prices::canonical_url(page_url)
    {
        return (format!("{host}: the page you are on"), "empty");
    }
    if kept.iter().any(|offer| same_url(&offer.url, &fetched.url)) {
        return (format!("{host}: already checked"), "empty");
    }
    let same = same_catalog(facts, page_facts);
    let mismatch = !same && variant_mismatch(name, &fetched.title);
    let out_of_stock = prices::is_out_of_stock(&fetched.availability);
    let same_currency = currencies_compatible(&fetched.currency, current_currency);
    let lower = !out_of_stock
        && same_currency
        && current_price.is_some_and(|current| fetched.price < current);
    let mut message = format!("{host}: {}", price_label(fetched.price, &fetched.currency));
    if out_of_stock {
        message.push_str(", out of stock");
    } else if !same_currency {
        message.push_str(", different currency");
    } else if lower {
        message.push_str(", lower");
    } else if current_price.is_some() {
        message.push_str(", not lower");
    }
    if same {
        message.push_str(" · same item");
    } else if mismatch {
        message.push_str(" · may be a different variant");
    }
    let outcome = if lower || (current_price.is_none() && !out_of_stock) {
        "ok"
    } else {
        "empty"
    };
    kept.push(Offer {
        store: store_host(&fetched.url).unwrap_or_default(),
        price: Some(fetched.price),
        currency: fetched.currency,
        url: fetched.url,
        note: if same {
            "Same item".into()
        } else {
            String::new()
        },
        verified: true,
        variant_mismatch: mismatch,
        shipping: fetched.shipping,
        image_url: fetched.image_url,
        lower,
        title: fetched.title,
        availability: fetched.availability,
        condition: fetched.condition,
        shipping_cost: fetched.shipping_cost,
        out_of_stock,
    });
    (message, outcome)
}

pub(crate) fn price_label(price: f64, currency: &str) -> String {
    match currency {
        "USD" => format!("${price:.2}"),
        "GBP" => format!("£{price:.2}"),
        "EUR" => format!("€{price:.2}"),
        "" => format!("{price:.2}"),
        other => format!("{price:.2} {other}"),
    }
}

/// The line the progress list ends on.
fn done_message(offers: &[Offer], current_price: Option<f64>) -> String {
    let lower: Vec<&Offer> = offers
        .iter()
        .filter(|offer| offer.lower && !offer.out_of_stock)
        .collect();
    if let (Some(best), Some(current)) = (lower.first(), current_price) {
        let price = best.price.unwrap_or(current);
        let store = if best.store.is_empty() {
            "another store"
        } else {
            best.store.as_str()
        };
        let count = match lower.len() {
            1 => "1 lower price".to_string(),
            count => format!("{count} lower prices"),
        };
        return format!(
            "Found {count}. Best is {} at {store}, {} less",
            price_label(price, &best.currency),
            price_label(current - price, &best.currency)
        );
    }
    match (offers.len(), current_price) {
        (0, _) => "No price could be confirmed at another store".into(),
        (1, Some(_)) => "Confirmed 1 price, not lower than this page".into(),
        (count, Some(_)) => format!("Confirmed {count} prices, none lower than this page"),
        (1, None) => "Confirmed 1 price at another store".into(),
        (count, None) => format!("Confirmed {count} prices at other stores"),
    }
}

/// The assistant's picks, then other results whose snippet shows a price, up to `READ_LIMIT`.
fn with_priced_results(
    mut picked: Vec<SearchResult>,
    ranked: &[SearchResult],
) -> Vec<SearchResult> {
    for source in ranked {
        if picked.len() >= READ_LIMIT {
            break;
        }
        let priced = snippet_price(&source.snippet)
            .or_else(|| snippet_price(&source.title))
            .is_some();
        if priced && !picked.iter().any(|kept| same_url(&kept.url, &source.url)) {
            picked.push(source.clone());
        }
    }
    picked.truncate(READ_LIMIT);
    picked
}

pub(crate) fn same_catalog(want: &prices::ProductFacts, got: &prices::ProductFacts) -> bool {
    (!want.gtin.is_empty() && want.gtin == got.gtin)
        || (!want.mpn.is_empty() && want.mpn.eq_ignore_ascii_case(&got.mpn))
}

pub(crate) struct FetchedOffer {
    pub(crate) url: String,
    pub(crate) title: String,
    pub(crate) price: f64,
    pub(crate) currency: String,
    pub(crate) shipping: String,
    pub(crate) image_url: String,
    pub(crate) availability: String,
    pub(crate) condition: String,
    pub(crate) shipping_cost: Option<f64>,
}

enum OfferError {
    Unreachable,
    Blocked,
    NoPrice,
    Stopped,
}

fn fetch_offer(url: &str) -> Result<(FetchedOffer, prices::ProductFacts), OfferError> {
    let response = ureq::get(url)
        .timeout(Duration::from_secs(12))
        .set("User-Agent", USER_AGENT)
        .set("Accept-Language", "en-US,en;q=0.9")
        .call()
        .map_err(|error| match error {
            ureq::Error::Status(403 | 429 | 503, _) => OfferError::Blocked,
            _ => OfferError::Unreachable,
        })?;
    let final_url = response.get_url().to_string();
    let body = response
        .into_string()
        .map_err(|_| OfferError::Unreachable)?;
    offer_from_html(final_url, &body).map_err(|error| match error {
        OfferError::NoPrice if blocked_page(&body) => OfferError::Blocked,
        error => error,
    })
}

fn offer_from_html(
    url: String,
    html: &str,
) -> Result<(FetchedOffer, prices::ProductFacts), OfferError> {
    let product = prices::parse_price(html)
        .filter(|product| product.price > 0.0)
        .ok_or(OfferError::NoPrice)?;
    let facts = prices::product_facts_with_url(&url, html);
    let shipping = prices::shipping_hint(html);
    let shipping_cost = prices::shipping_cost(html);
    let condition = prices::condition_hint(&product.title, html);
    Ok((
        FetchedOffer {
            url,
            title: product.title,
            price: product.price,
            currency: product.currency,
            shipping,
            image_url: product.image_url,
            availability: product.availability,
            condition,
            shipping_cost,
        },
        facts,
    ))
}

fn offer_from_script(
    url: String,
    html: &str,
    extra: &serde_json::Value,
) -> Result<(FetchedOffer, prices::ProductFacts), OfferError> {
    let price = extra
        .get("price")
        .and_then(|v| v.as_f64())
        .filter(|price| *price > 0.0)
        .ok_or(OfferError::NoPrice)?;
    let title = field(extra, "title");
    let mut facts = prices::product_facts_with_url(&url, html);
    if facts.gtin.is_empty() {
        let gtin = field(extra, "gtin");
        if (8..=14).contains(&gtin.len()) {
            facts.gtin = gtin;
        }
    }
    if facts.mpn.is_empty() {
        facts.mpn = field(extra, "mpn");
    }
    if facts.brand.is_empty() {
        facts.brand = field(extra, "brand");
    }
    let condition = {
        let from_script = field(extra, "condition");
        if from_script.is_empty() {
            prices::condition_hint(&title, html)
        } else {
            from_script
        }
    };
    let shipping = {
        let from_script = field(extra, "shipping");
        if from_script.is_empty() {
            prices::shipping_hint(html)
        } else {
            from_script
        }
    };
    Ok((
        FetchedOffer {
            url,
            title,
            price,
            currency: field(extra, "currency"),
            shipping,
            image_url: field(extra, "imageUrl"),
            availability: field(extra, "availability"),
            condition,
            shipping_cost: prices::shipping_cost(html),
        },
        facts,
    ))
}

pub fn variant_mismatch(product: &str, title: &str) -> bool {
    let left = name_tokens(product);
    let right = name_tokens(title);
    if left.is_empty() || right.is_empty() {
        return false;
    }
    let overlap = left
        .iter()
        .filter(|token| right.iter().any(|other| other == *token))
        .count();
    overlap * 2 < left.len()
}

fn accept_confirmed_price(confirmed: f64, current: Option<f64>) -> bool {
    confirmed > 0.0 && current.is_none_or(|current| confirmed < current)
}

pub(crate) fn name_tokens(text: &str) -> Vec<String> {
    text.split(|character: char| !character.is_ascii_alphanumeric())
        .filter(|token| token.len() > 2)
        .map(|token| token.to_ascii_lowercase())
        .collect()
}

pub(crate) fn page_name(app: &AppHandle, id: u32) -> Result<String, String> {
    let webview = tabs::page_view(app, id).ok_or("This page is not loaded yet.")?;
    let value = webview2::evaluate(
        &webview,
        NAME_SCRIPT,
        Duration::from_secs(8),
        "Couldn't read this page.",
    )?;
    Ok(value.as_str().unwrap_or("").to_string())
}

pub(crate) fn store_host(url: &str) -> Option<String> {
    let parsed = url::Url::parse(url).ok()?;
    if !matches!(parsed.scheme(), "http" | "https") {
        return None;
    }
    let host = parsed.host_str()?.to_ascii_lowercase();
    Some(host.strip_prefix("www.").unwrap_or(&host).to_string())
}

/// Drops a trailing `| Store` segment and limits the length so the search stays focused.
pub(crate) fn clean_name(title: &str) -> String {
    let first = title.split(" | ").next().unwrap_or(title);
    first
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .chars()
        .take(120)
        .collect()
}

pub(crate) struct Gathered {
    pub(crate) sources: Vec<SearchResult>,
    pub(crate) skipped: Vec<String>,
    pub(crate) failure: Option<String>,
}

/// Strips store suffixes and promo noise into a concise 4-8 word search title.
pub(crate) fn concise_name(name: &str, brand: &str) -> String {
    let mut base = name
        .split(" | ")
        .next()
        .unwrap_or(name)
        .split(" : ")
        .next()
        .unwrap_or(name);
    for suffix in [
        " - Amazon.com",
        " - Walmart.com",
        " - Best Buy",
        " - Target",
        " - eBay",
        " - Newegg.com",
        " - B&H Photo",
        " - Costco",
    ] {
        if let Some(idx) = base.to_ascii_lowercase().find(&suffix.to_ascii_lowercase()) {
            base = &base[..idx];
        }
    }
    let mut cleaned = String::with_capacity(base.len());
    let mut depth = 0usize;
    for ch in base.chars() {
        match ch {
            '(' | '[' => depth += 1,
            ')' | ']' => depth = depth.saturating_sub(1),
            _ if depth == 0 => cleaned.push(ch),
            _ => {}
        }
    }
    let words: Vec<&str> = cleaned.split_whitespace().take(8).collect();
    let mut joined = words.join(" ");
    let brand = brand.trim();
    if !brand.is_empty()
        && !joined
            .to_ascii_lowercase()
            .contains(&brand.to_ascii_lowercase())
    {
        joined = format!("{brand} {joined}");
    }
    joined.chars().take(68).collect()
}

fn build_queries(
    name: &str,
    store: &str,
    facts: &prices::ProductFacts,
    competitors: &[String],
    limit: usize,
) -> Vec<String> {
    let concise = concise_name(name, &facts.brand);
    let core = if concise.is_empty() {
        name.to_string()
    } else {
        concise
    };
    let mut queries = Vec::new();
    if let Some((kind, identifier)) = facts.identifier() {
        queries.push(identifier.to_string());
        if kind != "SKU" {
            queries.push(format!("\"{identifier}\" price -site:{store}"));
        }
    }
    if !facts.mpn.is_empty() {
        let model = if facts.brand.is_empty() {
            format!("\"{}\" price", facts.mpn)
        } else {
            format!("{} \"{}\" price", facts.brand, facts.mpn)
        };
        if !queries.contains(&model) {
            queries.push(model);
        }
    }
    for candidate in [
        format!("{core} price -site:{store}"),
        format!("{core} buy -site:{store}"),
        format!("\"{core}\" -site:{store}"),
    ] {
        if !queries.iter().any(|q| q.eq_ignore_ascii_case(&candidate)) {
            queries.push(candidate);
        }
    }
    for host in competitors {
        if queries.len() >= limit {
            break;
        }
        let host = host.trim();
        if host.is_empty() || store.contains(host) {
            continue;
        }
        queries.push(format!("{core} {host}"));
    }
    for shop in STORES {
        if queries.len() >= limit {
            break;
        }
        if store.contains(shop) {
            continue;
        }
        queries.push(format!("{core} {shop}"));
    }
    queries.truncate(limit);
    queries
}

fn add_ai_queries(
    app: &AppHandle,
    current: &settings::BrowserSettings,
    name: &str,
    store: &str,
    facts: &prices::ProductFacts,
    mut queries: Vec<String>,
) -> Vec<String> {
    let identifier = facts
        .identifier()
        .map(|(kind, value)| format!("{kind} {value}"))
        .unwrap_or_else(|| "none".into());
    let prompt = format!(
        "Product: {name}\nBrand: {}\nIdentifier: {identifier}\nCurrent store: {store}\n\
Reply with one JSON object {{\"queries\": [\"...\"]}} of up to 6 short web searches to find this exact product at category-specific authorized retailers, discount outlets, or reputable open-box/refurbished sellers (e.g. B&H, Adorama, Back Market, REI, Home Depot, Newegg, Swappa when relevant). Do not include prices, coupons, or URLs.",
        if facts.brand.is_empty() {
            "unknown"
        } else {
            facts.brand.as_str()
        }
    );
    let Ok(reply) = tools::chat(
        app,
        current,
        &current.shopping_model,
        "You write web searches for one product. Reply with one JSON object and nothing else.",
        &prompt,
        true,
        Duration::from_secs(25),
    ) else {
        return queries;
    };
    let Some(parsed) = parse_reply(&reply) else {
        return queries;
    };
    let Some(items) = parsed.get("queries").and_then(|item| item.as_array()) else {
        return queries;
    };
    for item in items.iter().take(6) {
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

/// Runs `queries` through every engine, falling back to the browser, and reports each one.
/// Steps continue from where `report` is.
pub(crate) fn gather_reported(
    readers: &[Reader],
    queries: &[String],
    region: &str,
    report: &DealReporter,
) -> Result<Gathered, String> {
    let offset = report.step();
    gather_with(
        queries,
        |query| coupons::search_everywhere(readers, query, region),
        |index, query| {
            report.send(
                "searching",
                format!("Searching for “{query}”"),
                "",
                "",
                |progress| progress.step = offset + index,
            );
        },
        |done| {
            let (message, source, outcome) = match done.engine {
                Some(engine) => (
                    format!(
                        "{engine}: {} results for “{}”",
                        done.results.len(),
                        done.query
                    ),
                    engine,
                    "ok",
                ),
                None if !done.skipped.is_empty() => (
                    format!(
                        "{} asked for a check on “{}”",
                        done.skipped.join(", "),
                        done.query
                    ),
                    "",
                    "blocked",
                ),
                None => (
                    format!("Nothing relevant for “{}”", done.query),
                    "",
                    "empty",
                ),
            };
            report.send("searching", message, source, outcome, |progress| {
                progress.step = offset + done.index + 1;
                progress.results += done.results.len();
            });
        },
    )
}

/// One finished query, passed to the `after` callback of `gather_with`.
pub(crate) struct QueryReport<'a> {
    pub(crate) index: usize,
    pub(crate) query: &'a str,
    /// Engine that answered. `None` when every engine was blocked or had nothing relevant.
    pub(crate) engine: Option<&'a str>,
    pub(crate) results: &'a [SearchResult],
    pub(crate) skipped: &'a [String],
}

/// `gather` with its own `search`, calling `before` as each query starts and `after` when it finishes.
pub(crate) fn gather_with(
    queries: &[String],
    search: impl Fn(&str) -> Searched,
    mut before: impl FnMut(usize, &str),
    mut after: impl FnMut(QueryReport),
) -> Result<Gathered, String> {
    let mut sources = Vec::new();
    let mut skipped = Vec::new();
    let mut failure = None;
    for (index, query) in queries.iter().enumerate() {
        crate::search_stop::check()?;
        before(index, query);
        let searched = search(query);
        crate::search_stop::check()?;
        after(QueryReport {
            index,
            query,
            engine: searched.engine.as_deref(),
            results: &searched.results,
            skipped: &searched.skipped,
        });
        for name in searched.skipped {
            if !skipped.iter().any(|kept| kept == &name) {
                skipped.push(name);
            }
        }
        if searched.results.is_empty() {
            failure = Some(engine_failure(&skipped));
            continue;
        }
        for result in searched.results {
            if !sources
                .iter()
                .any(|kept: &SearchResult| kept.url == result.url)
            {
                sources.push(result);
            }
        }
    }
    Ok(Gathered {
        sources,
        skipped,
        failure,
    })
}

pub(crate) fn engine_failure(skipped: &[String]) -> String {
    if skipped.is_empty() {
        "The web search found nothing for this product.".into()
    } else if skipped.len() == 1 {
        format!(
            "{} asked for a check and the other searches found nothing. Wait a minute, then choose Search again.",
            skipped[0]
        )
    } else {
        format!(
            "{} asked for a check and no search found this product. Wait a minute, then choose Search again.",
            skipped.join(", ")
        )
    }
}

pub(crate) struct Searched {
    pub(crate) results: Vec<SearchResult>,
    pub(crate) skipped: Vec<String>,
    pub(crate) engine: Option<String>,
}

pub(crate) type Attempt<'a> = (
    &'static str,
    &'a dyn Fn() -> Result<Vec<SearchResult>, String>,
);

pub(crate) type SyncAttempt<'a> = (
    &'static str,
    &'a (dyn Fn() -> Result<Vec<SearchResult>, String> + Sync),
);

pub(crate) const DUCKDUCKGO: &str = "DuckDuckGo";
pub(crate) const BING: &str = "Bing";
pub(crate) const BRAVE: &str = "Brave";

/// Asking an engine again while it shows a check keeps the block going, so it rests for a while.
const ENGINE_REST: Duration = Duration::from_secs(300);

fn resting() -> &'static Mutex<HashMap<&'static str, Instant>> {
    static RESTING: std::sync::OnceLock<Mutex<HashMap<&'static str, Instant>>> =
        std::sync::OnceLock::new();
    RESTING.get_or_init(Default::default)
}

/// Runs `run` unless `key` asked for a check in the last few minutes.
pub(crate) fn guarded(
    key: &'static str,
    run: impl Fn() -> Result<Vec<SearchResult>, String>,
) -> impl Fn() -> Result<Vec<SearchResult>, String> {
    move || {
        let blocked_at = resting().lock().ok().and_then(|map| map.get(key).copied());
        if blocked_at.is_some_and(|at| at.elapsed() < ENGINE_REST) {
            return Err(format!("{key} is resting after a check."));
        }
        let outcome = run();
        if let Err(error) = &outcome
            && error.contains("asked for")
            && let Ok(mut map) = resting().lock()
        {
            map.insert(key, Instant::now());
        }
        outcome
    }
}

/// Engines are asked in order and the first with relevant results wins. A blocked engine is skipped.
pub(crate) fn search_query(query: &str, region: &str) -> Searched {
    let duckduckgo = guarded("duckduckgo-http", || search_duckduckgo(query, region));
    let bing = guarded("bing-http", || search_bing(query, region));
    let brave = guarded("brave-http", || search_brave(query, region));
    combine_engines(
        query,
        &[(DUCKDUCKGO, &duckduckgo), (BING, &bing), (BRAVE, &brave)],
    )
}

/// Queries DuckDuckGo, Bing, and Brave in parallel over HTTP and merges deduplicated relevant results.
pub(crate) fn search_query_multi(query: &str, region: &str) -> Searched {
    let duckduckgo = guarded("duckduckgo-http", || search_duckduckgo(query, region));
    let bing = guarded("bing-http", || search_bing(query, region));
    let brave = guarded("brave-http", || search_brave(query, region));
    combine_engines_multi(
        query,
        &[(DUCKDUCKGO, &duckduckgo), (BING, &bing), (BRAVE, &brave)],
    )
}

/// Queries every attempt in parallel and merges unique relevant results by canonical URL.
pub(crate) fn combine_engines_multi(query: &str, attempts: &[SyncAttempt]) -> Searched {
    let terms = query_terms(query);
    let halted = std::sync::atomic::AtomicBool::new(crate::search_stop::halted());
    let outcomes: Vec<(&'static str, Result<Vec<SearchResult>, String>)> =
        std::thread::scope(|scope| {
            let handles: Vec<_> = attempts
                .iter()
                .map(|(name, run)| {
                    scope.spawn(|| {
                        if halted.load(std::sync::atomic::Ordering::Acquire) {
                            return (*name, Err(crate::search_stop::STOPPED.to_string()));
                        }
                        (*name, run())
                    })
                })
                .collect();
            handles
                .into_iter()
                .filter_map(|handle| handle.join().ok())
                .collect()
        });
    let mut merged: Vec<SearchResult> = Vec::new();
    let mut skipped: Vec<String> = Vec::new();
    let mut engines: Vec<&'static str> = Vec::new();
    for (name, outcome) in outcomes {
        match outcome {
            Err(error) if crate::search_stop::is_stopped(&error) => {
                return Searched {
                    results: Vec::new(),
                    skipped,
                    engine: None,
                };
            }
            Ok(results) => {
                let mut any = false;
                for result in results
                    .into_iter()
                    .filter(|result| relevant(result, &terms))
                {
                    let dup = merged.iter().any(|kept| {
                        same_url(&kept.url, &result.url)
                            || (prices::canonical_url(&kept.url).is_some()
                                && prices::canonical_url(&kept.url)
                                    == prices::canonical_url(&result.url))
                    });
                    if !dup {
                        merged.push(result);
                        any = true;
                    }
                }
                if any {
                    engines.push(name);
                }
            }
            Err(_) => {
                if !skipped.iter().any(|skip| skip == name) {
                    skipped.push(name.to_string());
                }
            }
        }
    }
    for name in &engines {
        skipped.retain(|skip| skip != name);
    }
    Searched {
        results: merged,
        skipped,
        engine: (!engines.is_empty()).then(|| engines.join(" + ")),
    }
}

/// Engines can answer a bot with unrelated pages, so results must mention the query.
pub(crate) fn combine_engines(query: &str, attempts: &[Attempt]) -> Searched {
    let terms = query_terms(query);
    let mut skipped: Vec<String> = Vec::new();
    for (name, run) in attempts {
        if crate::search_stop::halted() {
            return Searched {
                results: Vec::new(),
                skipped,
                engine: None,
            };
        }
        match run() {
            Err(error) if crate::search_stop::is_stopped(&error) => {
                return Searched {
                    results: Vec::new(),
                    skipped,
                    engine: None,
                };
            }
            Ok(results) => {
                let kept: Vec<SearchResult> = results
                    .into_iter()
                    .filter(|result| relevant(result, &terms))
                    .collect();
                if !kept.is_empty() {
                    skipped.retain(|skip| skip != name);
                    return Searched {
                        results: kept,
                        skipped,
                        engine: Some((*name).to_string()),
                    };
                }
            }
            Err(_) => {
                if !skipped.iter().any(|skip| skip == name) {
                    skipped.push((*name).to_string());
                }
            }
        }
    }
    Searched {
        results: Vec::new(),
        skipped,
        engine: None,
    }
}

const QUERY_STOP_WORDS: [&str; 22] = [
    "com", "net", "org", "www", "http", "https", "coupon", "coupons", "code", "codes", "promo",
    "discount", "free", "shipping", "reddit", "price", "buy", "the", "and", "for", "with", "deals",
];

/// Words a relevant result must contain. Empty for a bare identifier search, which is not filtered.
fn query_terms(query: &str) -> Vec<String> {
    let mut terms: Vec<String> = Vec::new();
    for word in query.split_whitespace() {
        if word.starts_with("-site:") || word.starts_with("site:") {
            continue;
        }
        for token in word.split(|character: char| !character.is_ascii_alphanumeric()) {
            let token = token.to_ascii_lowercase();
            if token.len() >= 3
                && !QUERY_STOP_WORDS.contains(&token.as_str())
                && !terms.contains(&token)
            {
                terms.push(token);
            }
        }
    }
    if terms
        .iter()
        .all(|term| term.chars().all(|character| character.is_ascii_digit()))
    {
        return Vec::new();
    }
    terms
}

fn relevant(result: &SearchResult, terms: &[String]) -> bool {
    if terms.is_empty() {
        return true;
    }
    let blob = format!("{} {} {}", result.title, result.snippet, result.url).to_ascii_lowercase();
    let needed = terms.len().div_ceil(3).max(1);
    terms
        .iter()
        .filter(|term| blob.contains(term.as_str()))
        .count()
        >= needed
}

fn search_duckduckgo(query: &str, region: &str) -> Result<Vec<SearchResult>, String> {
    engine_results(
        DUCKDUCKGO,
        &fetch_search(&engine_url(DUCKDUCKGO, query, region))?,
    )
}

fn search_bing(query: &str, region: &str) -> Result<Vec<SearchResult>, String> {
    engine_results(BING, &fetch_search(&engine_url(BING, query, region))?)
}

fn search_brave(query: &str, region: &str) -> Result<Vec<SearchResult>, String> {
    engine_results(BRAVE, &fetch_search(&engine_url(BRAVE, query, region))?)
}

/// Address of an engine's results page for `query`.
pub(crate) fn engine_url(engine: &str, query: &str, region: &str) -> String {
    let base = match engine {
        DUCKDUCKGO => SEARCH_URL,
        BING => BING_URL,
        _ => BRAVE_URL,
    };
    let mut url = url::Url::parse(base).expect("search URLs are valid");
    url.query_pairs_mut().append_pair("q", query);
    if engine == DUCKDUCKGO && !region.is_empty() {
        url.query_pairs_mut().append_pair("kl", region);
    } else if engine == BING && !region.is_empty() {
        let country = region.split('-').next().unwrap_or("").trim();
        if country.len() == 2 {
            url.query_pairs_mut().append_pair("cc", country);
        }
    }
    url.to_string()
}

/// Results from an engine's page. A check page with no results is an error.
pub(crate) fn engine_results(engine: &str, body: &str) -> Result<Vec<SearchResult>, String> {
    let results = match engine {
        DUCKDUCKGO => parse_results(body, RESULTS_PER_QUERY),
        BING => parse_bing(body, RESULTS_PER_QUERY),
        _ => parse_brave(body, RESULTS_PER_QUERY),
    };
    let blocked = if engine == DUCKDUCKGO {
        body.contains("anomaly") || blocked_page(body)
    } else {
        blocked_page(body)
    };
    if results.is_empty() && blocked {
        return Err(format!("{engine} asked for a check."));
    }
    Ok(results)
}

fn fetch_search(url: &str) -> Result<String, String> {
    ureq::get(url)
        .timeout(Duration::from_secs(12))
        .set("User-Agent", USER_AGENT)
        .set(
            "Accept",
            "text/html,application/xhtml+xml,application/xml;q=0.9,*/*;q=0.8",
        )
        .set("Accept-Language", "en-US,en;q=0.9")
        .call()
        .map_err(|error| match error {
            ureq::Error::Status(403 | 429, _) => "The web search asked for a check.".to_string(),
            error => format!("Couldn't reach the web search. {error}"),
        })?
        .into_string()
        .map_err(|error| error.to_string())
}

pub(crate) fn blocked_page(body: &str) -> bool {
    let lower = body.to_ascii_lowercase();
    lower.contains("cf-challenge")
        || lower.contains("captcha")
        || lower.contains("unusual traffic")
        || lower.contains("just a moment")
}

/// The result address behind a Bing `/ck/a` tracking link, which carries it as `u=a1<base64url>`.
fn bing_target(href: &str) -> Option<String> {
    use base64::Engine;
    let parsed = url::Url::parse(href).ok()?;
    if !parsed
        .host_str()
        .is_some_and(|host| host.ends_with("bing.com"))
    {
        return Some(href.to_string());
    }
    let encoded = parsed
        .query_pairs()
        .find(|(key, _)| key == "u")
        .map(|(_, value)| value.into_owned())?;
    let bytes = base64::engine::general_purpose::URL_SAFE_NO_PAD
        .decode(encoded.strip_prefix("a1")?.trim_end_matches('='))
        .ok()?;
    let target = String::from_utf8(bytes).ok()?;
    (target.starts_with("http://") || target.starts_with("https://")).then_some(target)
}

fn parse_bing(html: &str, limit: usize) -> Vec<SearchResult> {
    parse_blocks(html, "class=\"b_algo\"", limit, |block| {
        let heading = block
            .find("<h2")
            .map(|index| &block[index..])
            .unwrap_or(block);
        let href = bing_target(&first_href(heading)?)?;
        if store_host(&href).is_some_and(|host| host.contains("bing.com")) {
            return None;
        }
        let title = anchor_text(heading).unwrap_or_default();
        let snippet = paragraph_text(block);
        (!title.is_empty()).then_some(SearchResult {
            title,
            url: href,
            snippet,
        })
    })
}

fn parse_brave(html: &str, limit: usize) -> Vec<SearchResult> {
    parse_blocks(html, "data-type=\"web\"", limit, |block| {
        let href = first_href(block)?;
        if store_host(&href).is_some_and(|host| host.contains("brave.com")) {
            return None;
        }
        let title = marked_text(block, "class=\"title").or_else(|| anchor_text(block))?;
        let snippet = marked_text(block, "snippet-description").unwrap_or_default();
        (!title.is_empty()).then_some(SearchResult {
            title,
            url: href,
            snippet,
        })
    })
}

fn parse_blocks(
    html: &str,
    marker: &str,
    limit: usize,
    read: impl Fn(&str) -> Option<SearchResult>,
) -> Vec<SearchResult> {
    let mut out = Vec::new();
    let mut offset = 0;
    while out.len() < limit {
        let Some(found) = html[offset..].find(marker) else {
            break;
        };
        let at = offset + found;
        let next = html[at + marker.len()..]
            .find(marker)
            .map(|index| at + marker.len() + index)
            .unwrap_or(html.len());
        if let Some(result) = read(&html[at..next]) {
            if !out.iter().any(|kept: &SearchResult| kept.url == result.url) {
                out.push(result);
            }
        }
        offset = at + marker.len();
    }
    out
}

fn first_href(block: &str) -> Option<String> {
    let start = block.find("href=\"")? + 6;
    let end = block[start..].find('"')? + start;
    let href = decode_entities(&block[start..end]);
    if href.starts_with("http://") || href.starts_with("https://") {
        Some(href)
    } else {
        None
    }
}

fn anchor_text(block: &str) -> Option<String> {
    let start = block.find("href=\"")?;
    let open = block[start..].find('>')? + start + 1;
    let end = block[open..].find("</a>")? + open;
    let title = text(&block[open..end]);
    (!title.is_empty()).then_some(title)
}

fn paragraph_text(block: &str) -> String {
    let Some(start) = block.find("<p") else {
        return String::new();
    };
    let Some(open) = block[start..].find('>').map(|index| start + index + 1) else {
        return String::new();
    };
    let end = block[open..]
        .find("</p>")
        .map(|index| open + index)
        .unwrap_or(block.len());
    text(&block[open..end])
}

fn marked_text(block: &str, marker: &str) -> Option<String> {
    let start = block.find(marker)?;
    let open = block[start..].find('>')? + start + 1;
    let end = block[open..]
        .find('<')
        .map(|index| open + index)
        .unwrap_or(block.len());
    let value = text(&block[open..end]);
    (!value.is_empty()).then_some(value)
}

fn rank_candidates(
    sources: &[SearchResult],
    page_url: &str,
    facts: &prices::ProductFacts,
) -> Vec<SearchResult> {
    let current = store_host(page_url);
    let identifier = facts
        .identifier()
        .map(|(_, value)| value.to_ascii_lowercase())
        .unwrap_or_default();
    let mut ranked: Vec<(i32, &SearchResult)> = sources
        .iter()
        .filter(|source| {
            !same_url(&source.url, page_url)
                && store_host(&source.url) != current
                && !skip_host(&source.url)
        })
        .map(|source| {
            let blob = format!("{} {}", source.title, source.url).to_ascii_lowercase();
            let mut score = 0;
            if !identifier.is_empty() && blob.contains(&identifier) {
                score += 2;
            }
            if snippet_price(&source.snippet)
                .or_else(|| snippet_price(&source.title))
                .is_some()
            {
                score += 1;
            }
            (score, source)
        })
        .collect();
    ranked.sort_by(|left, right| right.0.cmp(&left.0));
    ranked
        .into_iter()
        .take(READ_LIMIT)
        .map(|(_, source)| source.clone())
        .collect()
}

pub(crate) fn skip_host(url: &str) -> bool {
    store_host(url).is_some_and(|host| {
        [
            "reddit.com",
            "youtube.com",
            "facebook.com",
            "pinterest.com",
            "wikipedia.org",
            "rtings.com",
            "wirecutter.com",
            "cnet.com",
            "techradar.com",
            "tomsguide.com",
            "theverge.com",
            "engadget.com",
            "pcmag.com",
            "consumerreports.org",
            "retailmenot.com",
            "couponfollow.com",
            "dealspotr.com",
            "couponbirds.com",
            "simplycodes.com",
            "wethrift.com",
            "knoji.com",
            "dontpayfull.com",
            "coupons.com",
            "slickdeals.net",
            "groupon.com",
        ]
        .iter()
        .any(|blocked| host == *blocked || host.ends_with(&format!(".{blocked}")))
    })
}

pub(crate) fn is_non_store_result(source: &SearchResult) -> bool {
    if skip_host(&source.url) {
        return true;
    }
    let lower_url = source.url.to_ascii_lowercase();
    let lower_title = source.title.to_ascii_lowercase();
    ["/review/", "/reviews/", "/best-"]
        .iter()
        .any(|seg| lower_url.contains(seg))
        || (lower_title.contains(" review") && !lower_title.contains("customer review"))
}

struct Aggregated {
    sources: Vec<SearchResult>,
    offers: Vec<Offer>,
    pages_read: u32,
}

const AGGREGATOR_SCRIPT: &str = r#"(function () {
  var items = [];
  var bingCards = document.querySelectorAll(".br-item, .br-card, [data-tag='product'], li.br-item");
  for (var i = 0; i < bingCards.length && items.length < 18; i++) {
    var card = bingCards[i];
    var link = card.querySelector("a[href^='http']");
    var titleEl = card.querySelector(".br-title, h3, [title], a[href^='http']");
    var priceEl = card.querySelector(".br-price, .pd-price, [class*='price' i]");
    var sellerEl = card.querySelector(".br-seller, .br-sellers, [class*='seller' i], [class*='merchant' i]");
    var img = card.querySelector("img[src^='http']");
    if (!link || !priceEl) continue;
    items.push({
      url: link.href,
      title: ((titleEl && (titleEl.getAttribute("title") || titleEl.innerText)) || "").replace(/\s+/g, " ").trim(),
      priceText: (priceEl.innerText || "").replace(/\s+/g, " ").trim(),
      seller: ((sellerEl && sellerEl.innerText) || "").replace(/\s+/g, " ").trim(),
      imageUrl: img ? img.src : ""
    });
  }
  var ebayItems = document.querySelectorAll("li.s-item, li.s-card");
  for (var j = 0; j < ebayItems.length && items.length < 28; j++) {
    var row = ebayItems[j];
    var a = row.querySelector("a.s-item__link, a.s-card__link");
    var t = row.querySelector(".s-item__title, .s-card__title");
    var p = row.querySelector(".s-item__price, .s-card__price");
    var s = row.querySelector(".s-item__shipping, .s-item__logisticsCost, [class*='shipping' i]");
    var c = row.querySelector(".SECONDARY_INFO, [class*='subtitle' i]");
    var eImg = row.querySelector("img");
    if (!a || !p) continue;
    var title = (t && t.innerText || "").replace(/^New Listing/i, "").replace(/\s+/g, " ").trim();
    if (!title || /^shop on ebay/i.test(title)) continue;
    items.push({
      url: a.href.split("?")[0],
      title: title,
      priceText: (p.innerText || "").replace(/\s+/g, " ").trim(),
      seller: "ebay.com",
      shippingText: (s && s.innerText || "").replace(/\s+/g, " ").trim(),
      conditionText: (c && c.innerText || "").replace(/\s+/g, " ").trim(),
      imageUrl: eImg ? (eImg.src || "") : ""
    });
  }
  return items;
})()"#;

fn aggregator_search(
    readers: &[Reader],
    name: &str,
    store: &str,
    page_url: &str,
    facts: &prices::ProductFacts,
    current_price: Option<f64>,
    current_currency: &str,
    report: &DealReporter,
) -> Result<Aggregated, String> {
    let mut out = Aggregated {
        sources: Vec::new(),
        offers: Vec::new(),
        pages_read: 0,
    };
    if readers.is_empty() {
        return Ok(out);
    }
    let query = match facts.identifier() {
        Some(("GTIN", gtin)) => gtin.to_string(),
        _ => concise_name(name, &facts.brand),
    };
    let mut targets: Vec<(&'static str, String)> = Vec::new();
    if let Ok(mut bing_shop) = url::Url::parse("https://www.bing.com/shop") {
        bing_shop.query_pairs_mut().append_pair("q", &query);
        targets.push(("Bing Shopping", bing_shop.to_string()));
    }
    if !store.contains("ebay.") {
        if let Ok(mut ebay) = url::Url::parse("https://www.ebay.com/sch/i.html") {
            ebay.query_pairs_mut()
                .append_pair("_nkw", &query)
                .append_pair("_sop", "15")
                .append_pair("LH_BIN", "1");
            targets.push(("eBay", ebay.to_string()));
        }
    }
    for (label, target_url) in targets {
        crate::search_stop::check()?;
        let step = report.step() + 1;
        report.send(
            "searching",
            format!("Checking {label} for “{query}”"),
            label,
            "",
            |_| {},
        );
        let Some(reader) = readers.first() else {
            break;
        };
        let page = reader.read_with_script(&target_url, READ_TIMEOUT, Some(AGGREGATOR_SCRIPT));
        match page {
            Ok(page) => {
                out.pages_read += 1;
                let parsed = parse_aggregator_items(
                    &page.html,
                    &page.extra,
                    label,
                    page_url,
                    current_price,
                    current_currency,
                    name,
                );
                let count = parsed.sources.len() + parsed.offers.len();
                for s in parsed.sources {
                    if !out.sources.iter().any(|kept| same_url(&kept.url, &s.url)) {
                        out.sources.push(s);
                    }
                }
                for o in parsed.offers {
                    if !out.offers.iter().any(|kept| same_url(&kept.url, &o.url)) {
                        out.offers.push(o);
                    }
                }
                report.send(
                    "searching",
                    format!("{label}: {count} merchant listings"),
                    label,
                    if count > 0 { "ok" } else { "empty" },
                    |progress| progress.step = step,
                );
            }
            Err(error) if crate::search_stop::is_stopped(&error) => {
                return Err(crate::search_stop::STOPPED.into());
            }
            Err(_) => {
                report.send(
                    "searching",
                    format!("{label} asked for a check"),
                    label,
                    "blocked",
                    |progress| progress.step = step,
                );
            }
        }
    }
    Ok(out)
}

fn parse_aggregator_items(
    html: &str,
    extra: &serde_json::Value,
    label: &str,
    page_url: &str,
    current_price: Option<f64>,
    current_currency: &str,
    name: &str,
) -> Aggregated {
    let mut out = Aggregated {
        sources: Vec::new(),
        offers: Vec::new(),
        pages_read: 0,
    };
    let mut raw_items: Vec<(String, String, String, String, String, String, String)> = Vec::new();
    if let Some(items) = extra.as_array() {
        for item in items {
            let url = field(item, "url");
            let title = field(item, "title");
            let price_text = field(item, "priceText");
            let seller = field(item, "seller");
            let shipping_text = field(item, "shippingText");
            let condition_text = field(item, "conditionText");
            let image_url = field(item, "imageUrl");
            if !url.is_empty() && !title.is_empty() && !price_text.is_empty() {
                raw_items.push((
                    url,
                    title,
                    price_text,
                    seller,
                    shipping_text,
                    condition_text,
                    image_url,
                ));
            }
        }
    }
    if raw_items.is_empty() && label == "eBay" {
        for block in parse_ebay_html(html, 12) {
            raw_items.push(block);
        }
    }
    let current_host = store_host(page_url);
    for (raw_url, title, price_text, seller, shipping_text, condition_text, image_url) in raw_items
    {
        let url = bing_target(&raw_url).unwrap_or(raw_url);
        let Some(host) = store_host(&url) else {
            continue;
        };
        if same_url(&url, page_url) || Some(host.clone()) == current_host {
            continue;
        }
        let Some(price) = snippet_price(&price_text) else {
            continue;
        };
        let currency = currency_hint(&price_text);
        let mismatch = variant_mismatch(name, &title);
        if mismatch {
            continue;
        }
        let shipping_lower = shipping_text.to_ascii_lowercase();
        let (shipping, shipping_cost) = if shipping_lower.contains("free") {
            ("Free shipping".to_string(), Some(0.0))
        } else if let Some(cost) = snippet_price(&shipping_text) {
            (format!("+${cost:.2} shipping"), Some(cost))
        } else {
            (String::new(), None)
        };
        let condition = prices::condition_hint(&format!("{title} {condition_text}"), "");
        let lower = currencies_compatible(&currency, current_currency)
            && current_price.is_some_and(|current| price < current);
        let store_name = if !host.contains("bing.com") {
            host.clone()
        } else if !seller.is_empty() {
            seller.clone()
        } else {
            host.clone()
        };
        if !host.contains("bing.com") {
            out.sources.push(SearchResult {
                title: title.clone(),
                url: url.clone(),
                snippet: format!("{price_text} {shipping}").trim().to_string(),
            });
        }
        out.offers.push(Offer {
            store: store_name,
            price: Some(price),
            currency,
            url,
            note: format!("Via {label}"),
            verified: false,
            variant_mismatch: false,
            shipping,
            image_url,
            lower,
            title,
            availability: String::new(),
            condition,
            shipping_cost,
            out_of_stock: false,
        });
    }
    out
}

fn parse_ebay_html(
    html: &str,
    limit: usize,
) -> Vec<(String, String, String, String, String, String, String)> {
    let mut out = Vec::new();
    let mut offset = 0;
    while out.len() < limit {
        let Some(found) = html[offset..].find("s-item__title") else {
            break;
        };
        let at = offset + found;
        let block_start = html[..at].rfind("<li").unwrap_or(at);
        let block_end = html[at..]
            .find("</li>")
            .map(|len| at + len)
            .unwrap_or(html.len());
        let block = &html[block_start..block_end];
        offset = at + 13;
        let Some(url) = first_href(block) else {
            continue;
        };
        let title = marked_text(block, "s-item__title").unwrap_or_default();
        if title.is_empty() || title.to_ascii_lowercase().starts_with("shop on ebay") {
            continue;
        }
        let price_text = marked_text(block, "s-item__price").unwrap_or_default();
        let shipping_text = marked_text(block, "s-item__shipping").unwrap_or_default();
        let condition_text = marked_text(block, "SECONDARY_INFO").unwrap_or_default();
        if !price_text.is_empty() {
            out.push((
                url,
                title,
                price_text,
                "ebay.com".into(),
                shipping_text,
                condition_text,
                String::new(),
            ));
        }
    }
    out
}

fn append_unverified_offers(
    offers: &mut Vec<Offer>,
    aggregator_offers: &[Offer],
    sources: &[SearchResult],
    page_url: &str,
    current_price: Option<f64>,
    current_currency: &str,
    name: &str,
) {
    let mut added = 0usize;
    for agg in aggregator_offers {
        if added >= 6 {
            break;
        }
        if same_url(&agg.url, page_url)
            || offers.iter().any(|kept| {
                same_url(&kept.url, &agg.url) || (!agg.store.is_empty() && kept.store == agg.store)
            })
        {
            continue;
        }
        offers.push(agg.clone());
        added += 1;
    }
    for source in sources {
        if added >= 6 {
            break;
        }
        let Some(host) = store_host(&source.url) else {
            continue;
        };
        if same_url(&source.url, page_url)
            || offers
                .iter()
                .any(|kept| same_url(&kept.url, &source.url) || kept.store == host)
        {
            continue;
        }
        let Some(price) = snippet_price(&source.snippet).or_else(|| snippet_price(&source.title))
        else {
            continue;
        };
        if variant_mismatch(name, &source.title) {
            continue;
        }
        let currency = currency_hint(&format!("{} {}", source.title, source.snippet));
        let lower = currencies_compatible(&currency, current_currency)
            && current_price.is_some_and(|current| price < current);
        offers.push(Offer {
            store: host,
            price: Some(price),
            currency,
            url: source.url.clone(),
            note: "From search snippet".into(),
            verified: false,
            variant_mismatch: false,
            shipping: String::new(),
            image_url: String::new(),
            lower,
            title: source.title.clone(),
            availability: String::new(),
            condition: prices::condition_hint(&source.title, ""),
            shipping_cost: None,
            out_of_stock: false,
        });
        added += 1;
    }
}

fn picked_urls(reply: &serde_json::Value, sources: &[SearchResult]) -> Vec<SearchResult> {
    let Some(items) = reply.get("urls").and_then(|item| item.as_array()) else {
        return Vec::new();
    };
    let mut out = Vec::new();
    for item in items {
        let Some(url) = item.as_str() else {
            continue;
        };
        let Some(source) = sources.iter().find(|source| same_url(&source.url, url)) else {
            continue;
        };
        if !out
            .iter()
            .any(|kept: &SearchResult| same_url(&kept.url, &source.url))
        {
            out.push(source.clone());
        }
        if out.len() >= CONFIRM_LIMIT {
            break;
        }
    }
    out
}

fn ai_pick(
    app: &AppHandle,
    current: &settings::BrowserSettings,
    name: &str,
    store: &str,
    facts: &prices::ProductFacts,
    sources: &[SearchResult],
) -> Option<serde_json::Value> {
    let identifier = facts
        .identifier()
        .map(|(kind, value)| format!("{kind} {value}"))
        .unwrap_or_else(|| "none".into());
    let mut results = String::new();
    for (index, result) in sources.iter().take(45).enumerate() {
        let snippet: String = result.snippet.chars().take(140).collect();
        results.push_str(&format!(
            "[{}] {}\nURL: {}\n{}\n\n",
            index + 1,
            result.title,
            result.url,
            snippet
        ));
    }
    let prompt = format!(
        "Product: {name}\nBrand: {}\nIdentifier: {identifier}\nCurrent store: {store}\n\nSearch results:\n{results}\
Return a JSON object with these keys:\n\
- \"summary\": one or two sentences on whether another store sells this product.\n\
- \"coupons\": a list of {{\"code\", \"description\", \"source\"}} for coupon codes that appear word for word in the results. \"source\" is that result's URL.\n\
- \"urls\": the result URLs that are this same product sold by another store, not a review, an accessory, or {store}.\n\
Use only the results above. Do not invent codes or URLs.",
        if facts.brand.is_empty() {
            "unknown"
        } else {
            facts.brand.as_str()
        }
    );
    let reply = tools::chat(
        app,
        current,
        &current.shopping_model,
        "You match a product to web search results. Reply with one JSON object and nothing else.",
        &prompt,
        true,
        Duration::from_secs(45),
    )
    .ok()?;
    parse_reply(&reply)
}

fn search_note(
    facts: &prices::ProductFacts,
    skipped: &[String],
    none_confirmed: bool,
    pages_read: u32,
) -> String {
    let mut parts = Vec::new();
    if let Some((kind, value)) = facts.identifier() {
        parts.push(format!("Searched {kind} {value}."));
    }
    match pages_read {
        0 => {}
        1 => parts.push("Read 1 store page.".into()),
        count => parts.push(format!("Read {count} store pages.")),
    }
    if skipped.len() == 1 {
        parts.push(format!("{} was skipped.", skipped[0]));
    } else if skipped.len() > 1 {
        parts.push(format!("{} were skipped.", skipped.join(", ")));
    }
    if none_confirmed {
        parts.push("No price could be confirmed.".into());
    }
    parts.join(" ")
}

/// Reads organic results from a DuckDuckGo HTML results page. Ads are skipped.
fn parse_results(html: &str, limit: usize) -> Vec<SearchResult> {
    const TITLE: &str = "class=\"result__a\"";
    const SNIPPET: &str = "class=\"result__snippet\"";
    let mut out = Vec::new();
    let mut offset = 0;
    while out.len() < limit {
        let Some(found) = html[offset..].find(TITLE) else {
            break;
        };
        let at = offset + found;
        let next = html[at + TITLE.len()..]
            .find(TITLE)
            .map(|index| at + TITLE.len() + index)
            .unwrap_or(html.len());
        offset = at + TITLE.len();

        let Some(tag_start) = html[..at].rfind('<') else {
            continue;
        };
        let Some(tag_end) = html[at..].find('>').map(|index| at + index) else {
            break;
        };
        let Some(url) =
            attribute(&html[tag_start..tag_end], "href").and_then(|href| target_url(&href))
        else {
            continue;
        };
        let title_end = html[tag_end..]
            .find("</a>")
            .map(|index| tag_end + index)
            .unwrap_or(tag_end + 1);
        let title = text(&html[tag_end + 1..title_end]);

        let block = &html[title_end..next];
        let snippet = block
            .find(SNIPPET)
            .and_then(|index| {
                let start = block[index..].find('>')? + index + 1;
                let end = ["</a>", "</div>", "</td>"]
                    .iter()
                    .filter_map(|close| block[start..].find(close))
                    .min()
                    .map(|length| start + length)
                    .unwrap_or(block.len());
                Some(text(&block[start..end]))
            })
            .unwrap_or_default();

        if !title.is_empty() && !out.iter().any(|kept: &SearchResult| kept.url == url) {
            out.push(SearchResult {
                title,
                url,
                snippet,
            });
        }
    }
    out
}

pub(crate) fn attribute(tag: &str, name: &str) -> Option<String> {
    for quote in ['"', '\''] {
        let needle = format!("{name}={quote}");
        if let Some(index) = tag.find(&needle) {
            let start = index + needle.len();
            let end = tag[start..].find(quote)? + start;
            return Some(decode_entities(&tag[start..end]));
        }
    }
    None
}

/// The real address behind a result link. DuckDuckGo wraps it in `/l/?uddg=`.
fn target_url(href: &str) -> Option<String> {
    let absolute = if href.starts_with("//") {
        format!("https:{href}")
    } else {
        href.to_string()
    };
    let parsed = url::Url::parse(&absolute).ok()?;
    let host = parsed.host_str().unwrap_or("");
    if host.ends_with("duckduckgo.com") {
        if parsed.path() != "/l/" {
            return None;
        }
        let target = parsed
            .query_pairs()
            .find(|(key, _)| key == "uddg")
            .map(|(_, value)| value.into_owned())?;
        return target_url(&target);
    }
    matches!(parsed.scheme(), "http" | "https").then(|| parsed.to_string())
}

pub(crate) fn text(html: &str) -> String {
    let mut out = String::new();
    let mut inside = false;
    for character in html.chars() {
        match character {
            '<' => inside = true,
            '>' => inside = false,
            _ if !inside => out.push(character),
            _ => {}
        }
    }
    decode_entities(&out)
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
}

pub(crate) fn decode_entities(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(start) = rest.find('&') {
        out.push_str(&rest[..start]);
        rest = &rest[start..];
        let Some(end) = rest.find(';').filter(|end| *end <= 10) else {
            out.push('&');
            rest = &rest[1..];
            continue;
        };
        let entity = &rest[1..end];
        let decoded = match entity {
            "amp" => Some('&'),
            "lt" => Some('<'),
            "gt" => Some('>'),
            "quot" => Some('"'),
            "apos" => Some('\''),
            "nbsp" => Some(' '),
            _ => entity
                .strip_prefix("#x")
                .or_else(|| entity.strip_prefix("#X"))
                .and_then(|hex| u32::from_str_radix(hex, 16).ok())
                .or_else(|| {
                    entity
                        .strip_prefix('#')
                        .and_then(|number| number.parse().ok())
                })
                .and_then(char::from_u32),
        };
        match decoded {
            Some(character) => {
                out.push(character);
                rest = &rest[end + 1..];
            }
            None => {
                out.push('&');
                rest = &rest[1..];
            }
        }
    }
    out.push_str(rest);
    out
}

pub(crate) fn parse_reply(reply: &str) -> Option<serde_json::Value> {
    let start = reply.find('{')?;
    let end = reply.rfind('}')?;
    if end <= start {
        return None;
    }
    serde_json::from_str::<serde_json::Value>(&reply[start..=end])
        .ok()
        .filter(serde_json::Value::is_object)
}

pub(crate) fn field(value: &serde_json::Value, key: &str) -> String {
    value
        .get(key)
        .and_then(|item| item.as_str())
        .unwrap_or("")
        .trim()
        .to_string()
}

pub(crate) fn same_url(left: &str, right: &str) -> bool {
    let left = left.trim().trim_end_matches('/');
    let right = right.trim().trim_end_matches('/');
    !left.is_empty() && left.eq_ignore_ascii_case(right)
}

/// Keeps codes that appear verbatim in a search result, credited to a result that shows them.
fn grounded_coupons(reply: &serde_json::Value, sources: &[SearchResult]) -> Vec<Coupon> {
    let mut out: Vec<Coupon> = Vec::new();
    let Some(items) = reply.get("coupons").and_then(|item| item.as_array()) else {
        return out;
    };
    for item in items {
        let code = field(item, "code");
        if code.len() < 3
            || code.len() > 30
            || code.chars().any(char::is_whitespace)
            || !code
                .chars()
                .any(|character| character.is_ascii_digit() || character.is_ascii_uppercase())
            || out.iter().any(|kept| kept.code.eq_ignore_ascii_case(&code))
        {
            continue;
        }
        let shows =
            |result: &&SearchResult| result.title.contains(&code) || result.snippet.contains(&code);
        let claimed = field(item, "source");
        let source = sources
            .iter()
            .filter(shows)
            .find(|result| same_url(&result.url, &claimed))
            .or_else(|| sources.iter().find(shows));
        if let Some(source) = source {
            out.push(Coupon {
                code,
                description: field(item, "description"),
                source: source.url.clone(),
                expiry: expiry_hint(&source.title, &source.snippet),
                ..Coupon::default()
            });
        }
    }
    out
}

/// Keeps offers that link to a search result other than this page, cheapest first.
/// When the page price is known, offers that cost the same or more are dropped.
fn grounded_offers(
    reply: &serde_json::Value,
    sources: &[SearchResult],
    page_url: &str,
    current_price: Option<f64>,
) -> Vec<Offer> {
    let mut out: Vec<Offer> = Vec::new();
    let Some(items) = reply.get("offers").and_then(|item| item.as_array()) else {
        return out;
    };
    for item in items {
        let claimed = field(item, "url");
        let Some(source) = sources
            .iter()
            .find(|result| same_url(&result.url, &claimed))
        else {
            continue;
        };
        if same_url(&source.url, page_url) || out.iter().any(|kept| kept.url == source.url) {
            continue;
        }
        let price = item
            .get("price")
            .and_then(offer_price)
            .filter(|value| *value > 0.0);
        if let (Some(price), Some(current)) = (price, current_price) {
            if price >= current {
                continue;
            }
        }
        let store = field(item, "store");
        out.push(Offer {
            store: if store.is_empty() {
                store_host(&source.url).unwrap_or_default()
            } else {
                store
            },
            price,
            currency: field(item, "currency"),
            url: source.url.clone(),
            note: field(item, "note"),
            ..Offer::default()
        });
    }
    out.sort_by(|left, right| match (left.price, right.price) {
        (Some(left), Some(right)) => left.total_cmp(&right),
        (Some(_), None) => std::cmp::Ordering::Less,
        (None, Some(_)) => std::cmp::Ordering::Greater,
        (None, None) => std::cmp::Ordering::Equal,
    });
    out
}

fn offer_price(value: &serde_json::Value) -> Option<f64> {
    if let Some(number) = value.as_f64() {
        return Some(number);
    }
    let digits: String = value
        .as_str()?
        .chars()
        .filter(|character| character.is_ascii_digit() || *character == '.')
        .collect();
    digits.parse().ok()
}

#[cfg(test)]
mod tests {
    use super::{
        SearchResult, accept_confirmed_price, build_queries, clean_name, combine_engines,
        extract_coupons, extract_offers, grounded_coupons, grounded_offers, parse_bing,
        parse_brave, parse_reply, parse_results, search_note, target_url, variant_mismatch,
    };

    const PAGE: &str = r#"
<div class="result results_links results_links_deep result--ad">
  <a rel="nofollow" class="result__a" href="https://duckduckgo.com/y.js?ad_domain=ads.test&amp;u3=x">Sponsored mug</a>
  <a class="result__snippet" href="https://duckduckgo.com/y.js?x">Buy now</a>
</div>
<div class="result results_links results_links_deep web-result">
  <h2 class="result__title">
    <a rel="nofollow" class="result__a" href="//duckduckgo.com/l/?uddg=https%3A%2F%2Fcoupons.test%2Fmugshop&amp;rut=abc">Mug Shop <b>Coupon</b> Codes &amp; Deals</a>
  </h2>
  <a class="result__snippet" href="//duckduckgo.com/l/?uddg=x">Use code <b>SAVE20</b> for 20% off at mugshop.test.</a>
</div>
<div class="result results_links results_links_deep web-result">
  <h2 class="result__title">
    <a rel="nofollow" class="result__a" href="//duckduckgo.com/l/?uddg=https%3A%2F%2Fother.test%2Fmug">Blue Mug - Other Store</a>
  </h2>
  <a class="result__snippet" href="//duckduckgo.com/l/?uddg=x">Blue Mug for $9.99 with free shipping.</a>
</div>
"#;

    fn sources() -> Vec<SearchResult> {
        parse_results(PAGE, 8)
    }

    #[test]
    fn results_skip_ads_and_decode_titles_and_snippets() {
        let results = sources();
        assert_eq!(results.len(), 2);
        assert_eq!(results[0].url, "https://coupons.test/mugshop");
        assert_eq!(results[0].title, "Mug Shop Coupon Codes & Deals");
        assert_eq!(
            results[0].snippet,
            "Use code SAVE20 for 20% off at mugshop.test."
        );
        assert_eq!(results[1].url, "https://other.test/mug");
    }

    #[test]
    fn a_wrapped_link_resolves_to_the_target() {
        assert_eq!(
            target_url("//duckduckgo.com/l/?uddg=https%3A%2F%2Fexample.com%2Fa%3Fb%3D1&rut=x")
                .as_deref(),
            Some("https://example.com/a?b=1")
        );
        assert_eq!(target_url("https://duckduckgo.com/y.js?ad_domain=x"), None);
        assert_eq!(target_url("javascript:alert(1)"), None);
    }

    #[test]
    fn invented_codes_and_unknown_links_are_dropped() {
        let reply = parse_reply(
            r#"Here you go: {"summary":"Found one.","coupons":[
              {"code":"SAVE20","description":"20% off","source":"https://made-up.test"},
              {"code":"FAKE50","description":"50% off","source":"https://coupons.test/mugshop"}
            ],"offers":[
              {"store":"Other Store","price":"$9.99","currency":"USD","url":"https://other.test/mug","note":""},
              {"store":"Nowhere","price":5,"currency":"USD","url":"https://nowhere.test/mug","note":""}
            ]}"#,
        )
        .expect("reply");
        let coupons = grounded_coupons(&reply, &sources());
        assert_eq!(coupons.len(), 1);
        assert_eq!(coupons[0].code, "SAVE20");
        assert_eq!(coupons[0].source, "https://coupons.test/mugshop");

        let offers = grounded_offers(
            &reply,
            &sources(),
            "https://mugshop.test/blue-mug",
            Some(14.0),
        );
        assert_eq!(offers.len(), 1);
        assert_eq!(offers[0].price, Some(9.99));
        assert!(
            grounded_offers(
                &reply,
                &sources(),
                "https://mugshop.test/blue-mug",
                Some(8.0)
            )
            .is_empty()
        );
    }

    #[test]
    fn a_store_suffix_is_removed_from_the_name() {
        assert_eq!(clean_name("Blue  Mug 12oz | Mug Shop"), "Blue Mug 12oz");
    }

    #[test]
    fn codes_and_prices_are_read_without_a_provider() {
        let sources = sources();
        let coupons = extract_coupons(&sources);
        assert_eq!(coupons.len(), 1);
        assert_eq!(coupons[0].code, "SAVE20");
        assert_eq!(coupons[0].source, "https://coupons.test/mugshop");
        let offers = extract_offers(&sources, "https://mugshop.test/blue-mug", Some(14.0));
        assert_eq!(offers.len(), 1);
        assert_eq!(offers[0].price, Some(9.99));
        assert!(!offers[0].verified);
        assert!(extract_offers(&sources, "https://mugshop.test/blue-mug", Some(8.0)).is_empty());
    }

    #[test]
    fn a_different_variant_is_flagged() {
        assert!(variant_mismatch(
            "Blue ceramic mug 12oz",
            "Stainless travel tumbler"
        ));
        assert!(!variant_mismatch(
            "Blue ceramic mug 12oz",
            "Blue ceramic mug 12oz at Other Store"
        ));
    }

    #[test]
    fn queries_include_the_identifier_and_other_stores() {
        let facts = crate::prices::ProductFacts {
            gtin: "0012345678905".into(),
            ..crate::prices::ProductFacts::default()
        };
        let queries = build_queries(
            "Blue Mug",
            "mugshop.test",
            &facts,
            &["bhphotovideo.com".into()],
            12,
        );
        assert!(queries.iter().any(|query| query == "0012345678905"));
        assert!(queries.iter().any(|query| query.contains("amazon")));
        assert!(
            queries
                .iter()
                .any(|query| query.contains("-site:mugshop.test"))
        );
        assert!(
            queries
                .iter()
                .any(|query| query.contains("bhphotovideo.com"))
        );
    }

    #[test]
    fn a_blocked_engine_is_skipped_when_another_returns_results() {
        let hit = SearchResult {
            title: "Blue Mug".into(),
            url: "https://other.test/mug".into(),
            snippet: "$9.99".into(),
        };
        let blocked = || Err("captcha".to_string());
        let found = move || Ok(vec![hit.clone()]);
        let searched = combine_engines(
            "\"Blue Mug\" price",
            &[
                ("DuckDuckGo", &blocked),
                ("Bing", &found),
                ("Brave", &blocked),
            ],
        );
        assert_eq!(searched.results.len(), 1);
        assert_eq!(searched.results[0].url, "https://other.test/mug");
        assert_eq!(searched.skipped, vec!["DuckDuckGo".to_string()]);
        assert_eq!(searched.engine.as_deref(), Some("Bing"));
    }

    #[test]
    fn every_blocked_engine_is_named() {
        let blocked = || Err("captcha".to_string());
        let searched = combine_engines(
            "Blue Mug",
            &[
                ("DuckDuckGo", &blocked),
                ("Bing", &blocked),
                ("Brave", &blocked),
            ],
        );
        assert!(searched.results.is_empty());
        assert_eq!(searched.skipped, vec!["DuckDuckGo", "Bing", "Brave"]);
        assert_eq!(searched.engine, None);
    }

    #[test]
    fn unrelated_results_fall_through_to_the_next_engine() {
        let junk = || {
            Ok(vec![SearchResult {
                title: "Changing your pickup location".into(),
                url: "https://help.uber.com/riders".into(),
                snippet: "Update where your driver meets you.".into(),
            }])
        };
        let real = || {
            Ok(vec![SearchResult {
                title: "Katin USA Promo Codes".into(),
                url: "https://coupons.test/katinusa".into(),
                snippet: "Use code SAVE20.".into(),
            }])
        };
        let searched = combine_engines(
            "site:retailmenot.com katinusa.com",
            &[("Bing", &junk), ("Brave", &real)],
        );
        assert_eq!(searched.engine.as_deref(), Some("Brave"));
        assert_eq!(searched.results[0].url, "https://coupons.test/katinusa");
        assert!(super::query_terms("0012345678905").is_empty());
    }

    #[test]
    fn bing_and_brave_results_keep_the_product_link() {
        let bing = r#"<li class="b_algo"><h2><a href="https://other.test/mug">Blue Mug</a></h2><div class="b_caption"><p>Blue Mug for $9.99</p></div></li>"#;
        let parsed = parse_bing(bing, 8);
        assert_eq!(parsed.len(), 1);
        assert_eq!(parsed[0].url, "https://other.test/mug");
        assert_eq!(parsed[0].title, "Blue Mug");
        assert!(parsed[0].snippet.contains("9.99"));

        let tracked = r#"<li class="b_algo"><h2><a href="https://www.bing.com/ck/a?!&amp;&amp;p=abc&amp;u=a1aHR0cHM6Ly9vdGhlci50ZXN0L211Zw&amp;ntb=1">Blue Mug</a></h2><p>Blue Mug for $9.99</p></li>"#;
        let parsed = parse_bing(tracked, 8);
        assert_eq!(parsed.len(), 1);
        assert_eq!(parsed[0].url, "https://other.test/mug");

        let brave = r#"<div class="snippet" data-type="web"><a href="https://other.test/mug"><div class="title">Blue Mug</div></a><div class="snippet-description">Blue Mug for $9.99</div></div>"#;
        let parsed = parse_brave(brave, 8);
        assert_eq!(parsed.len(), 1);
        assert_eq!(parsed[0].url, "https://other.test/mug");
        assert_eq!(parsed[0].title, "Blue Mug");
        assert!(parsed[0].snippet.contains("9.99"));
    }

    #[test]
    fn the_search_note_names_the_identifier_and_a_skipped_engine() {
        let facts = crate::prices::ProductFacts {
            gtin: "0012345678905".into(),
            ..crate::prices::ProductFacts::default()
        };
        let note = search_note(&facts, &["DuckDuckGo".into()], true, 3);
        assert!(note.contains("GTIN 0012345678905"));
        assert!(note.contains("Read 3 store pages"));
        assert!(note.contains("DuckDuckGo was skipped"));
        assert!(note.contains("No price could be confirmed"));
    }

    #[test]
    fn the_done_message_names_the_best_lower_price() {
        let offer = |store: &str, price: f64, lower: bool| super::Offer {
            store: store.into(),
            price: Some(price),
            currency: "USD".into(),
            lower,
            ..super::Offer::default()
        };
        let offers = [
            offer("other.test", 9.5, true),
            offer("far.test", 12.0, true),
        ];
        assert_eq!(
            super::done_message(&offers, Some(14.0)),
            "Found 2 lower prices. Best is $9.50 at other.test, $4.50 less"
        );
        assert_eq!(
            super::done_message(&[offer("other.test", 16.0, false)], Some(14.0)),
            "Confirmed 1 price, not lower than this page"
        );
        assert_eq!(
            super::done_message(&[], Some(14.0)),
            "No price could be confirmed at another store"
        );
    }

    #[test]
    fn the_assistant_picks_are_topped_up_with_priced_results() {
        let result = |url: &str, snippet: &str| SearchResult {
            title: "Blue Mug".into(),
            url: url.into(),
            snippet: snippet.into(),
        };
        let picked = vec![result("https://a.test/mug", "")];
        let ranked = [
            result("https://a.test/mug", "$9.99"),
            result("https://b.test/mug", "$10.49"),
            result("https://review.test/mug", "A great mug"),
        ];
        let urls: Vec<String> = super::with_priced_results(picked, &ranked)
            .into_iter()
            .map(|source| source.url)
            .collect();
        assert_eq!(urls, ["https://a.test/mug", "https://b.test/mug"]);
    }

    #[test]
    fn the_model_number_is_searched_with_the_brand() {
        let facts = crate::prices::ProductFacts {
            brand: "Acme".into(),
            mpn: "MUG-12".into(),
            ..crate::prices::ProductFacts::default()
        };
        let queries = build_queries("Blue Mug", "mugshop.test", &facts, &[], 14);
        assert!(queries.iter().any(|query| query == "Acme \"MUG-12\" price"));
    }

    #[test]
    fn a_confirmed_price_that_is_not_lower_is_dropped() {
        assert!(!accept_confirmed_price(14.0, Some(14.0)));
        assert!(!accept_confirmed_price(16.0, Some(14.0)));
        assert!(accept_confirmed_price(9.5, Some(14.0)));
        assert!(!accept_confirmed_price(0.0, Some(14.0)));
    }

    #[test]
    fn multi_engine_merges_and_deduplicates_results() {
        let a = || {
            Ok(vec![
                SearchResult {
                    title: "Blue Mug A".into(),
                    url: "https://a.test/mug?utm_source=1".into(),
                    snippet: "$9.99".into(),
                },
                SearchResult {
                    title: "Blue Mug B".into(),
                    url: "https://b.test/mug".into(),
                    snippet: "$10.50".into(),
                },
            ])
        };
        let b = || {
            Ok(vec![
                SearchResult {
                    title: "Blue Mug A dup".into(),
                    url: "https://www.a.test/mug".into(),
                    snippet: "$9.99".into(),
                },
                SearchResult {
                    title: "Blue Mug C".into(),
                    url: "https://c.test/mug".into(),
                    snippet: "$8.99".into(),
                },
            ])
        };
        let blocked = || Err("captcha".to_string());
        let merged = super::combine_engines_multi(
            "Blue Mug price",
            &[("DuckDuckGo", &a), ("Bing", &b), ("Brave", &blocked)],
        );
        assert_eq!(merged.results.len(), 3);
        assert_eq!(merged.engine.as_deref(), Some("DuckDuckGo + Bing"));
        assert_eq!(merged.skipped, vec!["Brave"]);
    }

    #[test]
    fn compare_prices_skips_coupon_queries_and_concises_titles() {
        let concise = super::concise_name(
            "WH-1000XM5 Wireless Industry Leading Noise Canceling Headphones (Black, 2025) - Amazon.com",
            "Sony",
        );
        assert!(concise.starts_with("Sony "));
        assert!(!concise.contains("Amazon"));
        assert!(!concise.contains("Black, 2025"));

        let queries = build_queries(
            "Sony WH-1000XM5 Wireless Headphones",
            "amazon.com",
            &crate::prices::ProductFacts::default(),
            &[],
            12,
        );
        assert!(queries.iter().all(|q| !q.contains("coupon")));
    }

    #[test]
    fn non_store_results_and_currency_mismatch_are_handled() {
        assert!(super::is_non_store_result(&SearchResult {
            title: "Sony WH-1000XM5 Review".into(),
            url: "https://www.rtings.com/headphones/reviews/sony/wh-1000xm5".into(),
            snippet: "Great headphones".into(),
        }));
        assert!(super::currencies_compatible("USD", ""));
        assert!(super::currencies_compatible("USD", "usd"));
        assert!(!super::currencies_compatible("GBP", "USD"));
        assert!(super::code_tokens("Use SAVE-20 or VIP_15").contains(&"SAVE-20".to_string()));
        assert!(super::code_tokens("Use SAVE-20 or VIP_15").contains(&"VIP_15".to_string()));
    }

    #[test]
    fn ebay_html_listings_are_parsed() {
        let html = r#"<ul><li class="s-item"><a href="https://www.ebay.com/itm/123">View</a><div class="s-item__title">Blue Ceramic Mug 12oz</div><span class="s-item__price">$11.99</span><span class="s-item__shipping">Free shipping</span><span class="SECONDARY_INFO">Open box</span></li></ul>"#;
        let parsed = super::parse_ebay_html(html, 5);
        assert_eq!(parsed.len(), 1);
        assert_eq!(parsed[0].0, "https://www.ebay.com/itm/123");
        assert_eq!(parsed[0].2, "$11.99");
        assert_eq!(parsed[0].4, "Free shipping");
        assert_eq!(parsed[0].5, "Open box");
    }
}
