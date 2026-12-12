use std::cell::RefCell;
use std::time::Duration;

use serde::Serialize;
use tauri::{AppHandle, Emitter};

use super::browse::{Page, Reader};
use super::{CouponSearch, StoreCoupons};
use crate::shopping::{self, Coupon, SearchResult};
use crate::{settings, tools};

const PAGE_LIMIT: usize = 14;
const FETCH_BATCH: usize = 4;
/// Background pages open at once.
const READERS: usize = 3;
const READ_TIMEOUT: Duration = Duration::from_secs(20);
const ENGINE_TIMEOUT: Duration = Duration::from_secs(15);
/// Searches typed back to back look like a bot, and DuckDuckGo starts asking for a check.
const ENGINE_PAUSE_MS: std::ops::Range<u64> = 1500..3000;
const COUPON_LIMIT: usize = 60;
const AI_LIMIT: usize = 45;
const CONTEXT: usize = 120;

const COUPON_SITES: [&str; 24] = [
    "retailmenot.com",
    "couponsolver.com",
    "couponfollow.com",
    "slickdeals.net",
    "coupons.com",
    "dealspotr.com",
    "knoji.com",
    "couponbirds.com",
    "wethrift.com",
    "joinhoney.com",
    "dontpayfull.com",
    "savings.com",
    "groupon.com",
    "couponcabin.com",
    "promocodes.com",
    "simplycodes.com",
    "reddit.com",
    "capitaloneshopping.com",
    "tenereteam.com",
    "worthpenny.com",
    "goodshop.com",
    "offers.com",
    "hotdeals.com",
    "rebatesme.com",
];

/// Uppercase words that pass `code_tokens` but are page text, not codes.
const COMMON_WORDS: &[&str] = &[
    "ABOUT",
    "AFTERPAY",
    "AMAZON",
    "APPLY",
    "AUTUMN",
    "BLACK",
    "BONUS",
    "CANCEL",
    "CASHBACK",
    "CHECKOUT",
    "CHRISTMAS",
    "CLEARANCE",
    "CLICK",
    "CLOSE",
    "CODES",
    "CONTACT",
    "COOKIE",
    "COOKIES",
    "COPIED",
    "COUPON",
    "COUPONS",
    "CYBER",
    "DEALS",
    "DECEMBER",
    "DETAILS",
    "DISCOUNT",
    "DISCOUNTS",
    "EASTER",
    "EMAIL",
    "ENDS",
    "ENTER",
    "EXCLUSIVE",
    "EXPIRED",
    "EXPIRES",
    "FAQS",
    "FEBRUARY",
    "FIRST",
    "FREESHIPPING",
    "FRIDAY",
    "GROUPON",
    "HOLIDAY",
    "HONEY",
    "HTTPS",
    "INSTORE",
    "JANUARY",
    "KLARNA",
    "LABOR",
    "LIMITED",
    "LOGIN",
    "MEMORIAL",
    "MILITARY",
    "MONDAY",
    "NOVEMBER",
    "NURSE",
    "OCTOBER",
    "OFFER",
    "OFFERS",
    "ONLINE",
    "ORDER",
    "ORDERS",
    "PAYPAL",
    "POINTS",
    "POLICY",
    "PRIME",
    "PRINTABLE",
    "PRIVACY",
    "PROMO",
    "PROMOS",
    "REBATE",
    "REDDIT",
    "REDEEM",
    "REGISTER",
    "RETAILMENOT",
    "REVEAL",
    "REWARD",
    "REWARDS",
    "SALES",
    "SAVINGS",
    "SENIOR",
    "SEPTEMBER",
    "SHIPPING",
    "SHOPS",
    "SIGNIN",
    "SIGNUP",
    "SITEWIDE",
    "SLICKDEALS",
    "SPRING",
    "STORE",
    "STORES",
    "STUDENT",
    "SUBMIT",
    "SUMMER",
    "TEACHER",
    "TERMS",
    "TODAY",
    "UPDATED",
    "VERIFIED",
    "VISIT",
    "WALMART",
    "WINTER",
    "RIGHT",
    "WEEKS",
    "WEEK",
    "DAYS",
    "HOURS",
    "MONTHS",
    "YEARS",
    "NIGHT",
    "TONIGHT",
    "SHOPPER",
    "WORKING",
    "WORKS",
    "HTML5",
    "UTF8",
    "COVID19",
    "MP3",
    "MP4",
    "USB3",
    "H264",
    "H265",
    "TRUE",
    "FALSE",
    "NULL",
    "UNDEFINED",
    "NONE",
    "JSON",
    "ERROR",
    "DEFAULT",
    "ACTIVE",
    "HIDDEN",
    "PUBLIC",
    "STRING",
    "NUMBER",
    "OBJECT",
    "ARRAY",
    "WIDGET",
    "BUTTON",
    "HEADER",
    "FOOTER",
    "MODAL",
    "POPUP",
    "SCRIPT",
    "STYLE",
    "INPUT",
    "LABEL",
    "VALUE",
    "INDEX",
    "ITEMS",
    "TOTAL",
    "SHARE",
    "TITLE",
    "IMAGE",
    "COLOR",
    "WIDTH",
    "HEIGHT",
    "CLASS",
    "BLOCK",
    "TABLE",
];

const UNITS: &[&str] = &[
    "ST", "ND", "RD", "TH", "PM", "AM", "MM", "CM", "KG", "LB", "LBS", "OZ", "GB", "TB", "MB",
    "HZ", "MHZ", "GHZ", "W", "V", "K", "X", "PCS", "PC", "ML", "IN", "FT", "MAH", "MP", "P",
];

const ATTRIBUTES: [&str; 12] = [
    "data-code",
    "data-clipboard-text",
    "data-coupon",
    "data-coupon-code",
    "data-promo",
    "data-promo-code",
    "data-copy",
    "data-copy-text",
    "data-coupon-value",
    "data-offer-code",
    "data-voucher",
    "data-deal-code",
];

const KEYWORDS: [&str; 10] = [
    "code",
    "coupon",
    "promo",
    "voucher",
    "use ",
    "enter ",
    "discount code",
    "offer code",
    "apply code",
    "referral",
];

#[derive(Debug, Clone, Serialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct CouponSearchProgress {
    pub tab_id: u32,
    pub store: String,
    /// `searching`, `reading`, `describing`, `done` or `error`.
    pub stage: String,
    pub message: String,
    /// Steps finished so far, out of `steps`.
    pub step: usize,
    pub steps: usize,
    /// Engine that answered, or the host of the page being read.
    pub source: String,
    /// `ok`, `empty` or `blocked` for a finished step. Empty while the step runs.
    pub outcome: String,
    /// Codes found so far.
    pub codes: usize,
    /// Search results kept so far.
    pub results: usize,
    /// Web search run for this step. Empty for a page read.
    pub query: String,
    /// Page opened for this step. Empty for a web search.
    pub page_url: String,
    /// Addresses kept from this search step.
    pub result_urls: Vec<String>,
    /// Snapshot of top coupons found so far for live streaming.
    pub found_coupons: Vec<Coupon>,
}

struct Reporter<'a> {
    app: &'a AppHandle,
    progress: RefCell<CouponSearchProgress>,
}

impl Reporter<'_> {
    fn send(
        &self,
        stage: &str,
        message: String,
        source: &str,
        outcome: &str,
        update: impl FnOnce(&mut CouponSearchProgress),
    ) {
        let mut progress = self.progress.borrow_mut();
        progress.stage = stage.to_string();
        progress.message = message;
        progress.source = source.to_string();
        progress.outcome = outcome.to_string();
        progress.query.clear();
        progress.page_url.clear();
        progress.result_urls.clear();
        update(&mut progress);
        let _ = self.app.emit("coupon-search-progress", &*progress);
    }
}

pub fn find_coupons(app: &AppHandle, id: u32, force: bool) -> Result<CouponSearch, String> {
    let page_url = crate::tabs::tab_page_url(app, id).unwrap_or_default();
    let page_host = shopping::store_host(&page_url).unwrap_or_default();
    let _guard = crate::search_stop::start("coupons", &page_host);
    crate::search_stop::check()?;
    let store = super::resolve_store(app, id)?;
    crate::search_stop::check()?;
    let current = settings::get(app);
    let ai_available = crate::ai::available(app, &current);
    if !force {
        if let Some(cached) = super::fresh(app, &store, ai_available) {
            return Ok(cached);
        }
    }
    let product = tools::read_page_price(app, id)
        .ok()
        .map(|item| shopping::clean_name(&item.title))
        .filter(|name| usable_product(name));
    crate::search_stop::check()?;
    // `checkout.store.com` is the same shop as `store.com`. Searching the full host makes
    // engines treat "checkout" as the query and return checkout.com.
    let lookup = apex_host(&store);
    let names = store_names(&lookup, page_brand(app, id).as_deref());
    let queries = build_queries(&names, product.as_deref());
    let label = store_label(&lookup);
    let mut direct = direct_pages(&lookup, &label);
    if let Some(brand) = names.first().filter(|n| !n.eq_ignore_ascii_case(&label)) {
        let encoded = url::form_urlencoded::byte_serialize(brand.as_bytes()).collect::<String>();
        direct.push(format!(
            "https://old.reddit.com/search.json?q=%22{encoded}%22%20code&sort=new&limit=35"
        ));
    }
    let shown = names
        .first()
        .map(|name| format!("{name} ({lookup})"))
        .unwrap_or_else(|| lookup.clone());
    let report = Reporter {
        app,
        progress: RefCell::new(CouponSearchProgress {
            tab_id: id,
            store: store.clone(),
            steps: direct.len() + queries.len() + PAGE_LIMIT + usize::from(ai_available),
            ..CouponSearchProgress::default()
        }),
    };
    let file = shopping::load_shopping(app);
    let feedback = super::store_feedback(&file, &store);
    let found = RefCell::new(Found::default());
    for entry in file
        .entries
        .iter()
        .filter(|entry| entry.deals.store == store)
    {
        for coupon in entry
            .deals
            .coupons
            .iter()
            .filter(|coupon| worth_keeping(coupon, &label, &feedback))
        {
            found.borrow_mut().add_known(coupon);
        }
    }
    if !page_url.is_empty() {
        let before = found.borrow().items.len();
        scan_open_store_page(app, id, &page_url, &label, &mut found.borrow_mut());
        let after = found.borrow().items.len();
        if after > before {
            let snap = found.borrow().snapshot();
            report.send(
                "reading",
                format!("Found {} code(s) on this store page", after - before),
                &store,
                "ok",
                |progress| {
                    progress.codes = after;
                    progress.page_url = page_url.clone();
                    progress.found_coupons = snap;
                },
            );
        }
    }

    crate::search_stop::check()?;
    report.send(
        "reading",
        "Reading coupon sites and community threads".into(),
        "",
        "",
        |_| {},
    );
    let readers: Vec<Reader> = (0..READERS).map_while(|_| Reader::open(app).ok()).collect();
    super::watch_stop(&readers);
    let mut pages_read = 0;
    let mut read_urls: Vec<String> = Vec::new();
    let mut read_hosts_with_codes: Vec<String> = Vec::new();
    let mut extra_reddit_threads: Vec<String> = Vec::new();
    let mut step = 0;
    read_pages(&readers, &direct, true, &label, |url, page| {
        step += 1;
        let host = host_of(url);
        let mut found_mut = found.borrow_mut();
        let before = found_mut.items.len();
        let (message, outcome) = match page {
            Ok(page) if url.contains("reddit.com") && url.contains(".json") => {
                pages_read += 1;
                if let Some(canonical) = crate::prices::canonical_url(url) {
                    read_urls.push(canonical);
                }
                let threads = found_mut.add_reddit_json(&page.html, &label, &names);
                for thread in threads {
                    if !extra_reddit_threads.contains(&thread) && extra_reddit_threads.len() < 2 {
                        extra_reddit_threads.push(thread);
                    }
                }
                (
                    read_message(&host, found_mut.items.len() - before),
                    outcome_of(found_mut.items.len() - before),
                )
            }
            Ok(page) if !matches_store_page(&page.url, &page.html, &label, &names) => {
                (format!("{host} has no page for {lookup}"), "empty")
            }
            Ok(page) => {
                pages_read += 1;
                if let Some(canonical) = crate::prices::canonical_url(url) {
                    read_urls.push(canonical);
                }
                found_mut.add_page_with_extra(&shown_url(url), &page.html, &page.extra, &label);
                let added = found_mut.items.len() - before;
                if added > 0 && !read_hosts_with_codes.contains(&host) {
                    read_hosts_with_codes.push(host.clone());
                }
                (read_message(&host, added), outcome_of(added))
            }
            Err(error) if error.contains("answered 404") || error.contains("answered 410") => {
                (format!("{host} has no page for {lookup}"), "empty")
            }
            Err(_) => (format!("{host} asked for a check"), "blocked"),
        };
        let codes = found_mut.items.len();
        let snap = if codes > before {
            found_mut.snapshot()
        } else {
            Vec::new()
        };
        drop(found_mut);
        report.send("reading", message, &host, outcome, |progress| {
            progress.step = step;
            progress.codes = codes;
            progress.page_url = shown_url(url);
            if !snap.is_empty() {
                progress.found_coupons = snap;
            }
        });
    })?;
    if !extra_reddit_threads.is_empty() {
        read_pages(
            &readers,
            &extra_reddit_threads,
            true,
            &label,
            |url, page| {
                let mut found_mut = found.borrow_mut();
                let before = found_mut.items.len();
                if let Ok(page) = page {
                    pages_read += 1;
                    found_mut.add_reddit_json(&page.html, &label, &names);
                }
                let codes = found_mut.items.len();
                if codes > before {
                    let snap = found_mut.snapshot();
                    drop(found_mut);
                    report.send(
                        "reading",
                        read_message("reddit.com", codes - before),
                        "reddit.com",
                        "ok",
                        |progress| {
                            progress.codes = codes;
                            progress.page_url = shown_url(url);
                            progress.found_coupons = snap;
                        },
                    );
                }
            },
        )?;
    }

    let region = current.shopping_region.trim().to_string();
    let offset = direct.len();
    let gathered = shopping::gather_with(
        &queries,
        |query| search_everywhere(&readers, query, &region),
        |index, query| {
            report.send(
                "searching",
                format!("Searching for “{query}”"),
                "",
                "",
                |progress| {
                    progress.step = offset + index;
                    progress.query = query.to_string();
                },
            );
        },
        |done| {
            let mut found_mut = found.borrow_mut();
            let before = found_mut.items.len();
            for source in done.results {
                found_mut.add_snippet(source, &label);
            }
            let codes = found_mut.items.len();
            let snap = if codes > before {
                found_mut.snapshot()
            } else {
                Vec::new()
            };
            drop(found_mut);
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
            let result_urls: Vec<String> = done
                .results
                .iter()
                .map(|source| source.url.clone())
                .collect();
            report.send("searching", message, source, outcome, |progress| {
                progress.step = offset + done.index + 1;
                progress.codes = codes;
                progress.results += done.results.len();
                progress.query = done.query.to_string();
                progress.result_urls = result_urls;
                if !snap.is_empty() {
                    progress.found_coupons = snap;
                }
            });
        },
    )?;
    let mut found = found.into_inner();
    if gathered.sources.is_empty() && found.items.is_empty() && pages_read == 0 {
        let message = no_results(&shown, &gathered.skipped);
        report.send("error", message.clone(), "", "blocked", |_| {});
        return Err(message);
    }

    let pages: Vec<String> = coupon_pages(&gathered.sources, &lookup)
        .into_iter()
        .map(|source| source.url)
        .filter(|url| {
            let host = host_of(url);
            let canonical = crate::prices::canonical_url(url);
            let already_read_url = canonical.as_ref().is_some_and(|c| read_urls.contains(c));
            let is_community = host.contains("reddit.com") || host.contains("slickdeals.net");
            !already_read_url && (is_community || !read_hosts_with_codes.contains(&host))
        })
        .collect();
    let page_step = offset + queries.len();
    report.send(
        "reading",
        if pages.is_empty() {
            "No coupon sites in the results to open".to_string()
        } else {
            format!("Opening {} coupon pages", pages.len())
        },
        "",
        "",
        |progress| {
            progress.steps = page_step + pages.len() + usize::from(ai_available);
            progress.step = page_step;
        },
    );
    let mut pages_done = 0;
    read_pages(&readers, &pages, true, &label, |url, page| {
        pages_done += 1;
        let host = host_of(url);
        let before = found.items.len();
        let (message, outcome) = match page {
            Ok(page) => {
                pages_read += 1;
                found.add_page_with_extra(url, &page.html, &page.extra, &label);
                (
                    read_message(&host, found.items.len() - before),
                    outcome_of(found.items.len() - before),
                )
            }
            Err(_) => (format!("Couldn't open {host}"), "blocked"),
        };
        let codes = found.items.len();
        let snap = if codes > before {
            found.snapshot()
        } else {
            Vec::new()
        };
        report.send("reading", message, &host, outcome, |progress| {
            progress.step = page_step + pages_done;
            progress.codes = codes;
            progress.page_url = url.to_string();
            if !snap.is_empty() {
                progress.found_coupons = snap;
            }
        });
    })?;
    drop(readers);
    crate::search_stop::check()?;

    let mut coupons = found.into_coupons();
    let mut summary = String::new();
    if ai_available && !coupons.is_empty() {
        report.send(
            "describing",
            format!(
                "Asking the assistant about {} codes",
                coupons.len().min(AI_LIMIT)
            ),
            "",
            "",
            |_| {},
        );
        crate::search_stop::check()?;
        if let Some(reply) = ai_describe(app, &current, &shown, &coupons) {
            crate::search_stop::check()?;
            summary = shopping::field(&reply, "summary");
            let mut keep: Vec<String> = feedback
                .iter()
                .filter(|item| item.worked)
                .map(|item| item.code.clone())
                .collect();
            for coupon in coupons.iter().filter(|c| c.origin == "store") {
                keep.push(coupon.code.clone());
            }
            apply_ai(&reply, &mut coupons, &keep);
        }
    }
    append_common_guesses(&mut coupons, &label, &lookup);
    super::sort_coupons(&mut coupons);
    coupons.truncate(COUPON_LIMIT);
    let codes = coupons.len();
    report.send(
        "done",
        match codes {
            0 => format!("No codes found for {shown}"),
            1 => format!("Found 1 code for {shown}"),
            count => format!("Found {count} codes for {shown}"),
        },
        "",
        "ok",
        |progress| {
            progress.step = progress.steps;
            progress.codes = codes;
            progress.found_coupons = coupons.iter().take(20).cloned().collect();
        },
    );
    let entry = StoreCoupons {
        store: store.clone(),
        checked_at: shopping::now_ms(),
        coupons,
        sources: gathered.sources,
        summary,
        search_note: search_note(pages_read, &gathered.skipped),
        pages_read,
        feedback: Vec::new(),
    };
    super::remember(app, entry, ai_available)
}

/// A host label that is the cart or account, not the shop. `checkout.alpackaraft.com` is Alpacka.
const SERVICE_SUBDOMAINS: &[&str] = &[
    "checkout", "cart", "basket", "shop", "store", "secure", "pay", "payment", "account",
    "accounts", "order", "orders", "m", "mobile", "app", "my", "billing", "buy", "www",
];

/// Words a checkout page puts in the title instead of the shop's name.
const PAGE_NOISE: &[&str] = &[
    "checkout",
    "check",
    "out",
    "cart",
    "shopping",
    "my",
    "your",
    "basket",
    "payment",
    "payments",
    "secure",
    "order",
    "orders",
    "sign",
    "log",
    "login",
    "account",
    "home",
    "shop",
    "store",
    "page",
    "information",
    "shipping",
    "delivery",
    "contact",
    "billing",
    "review",
    "confirmation",
    "customer",
    "details",
    "address",
    "method",
    "summary",
    "processing",
    "success",
    "thanks",
    "thank",
    "continue",
];

/// Tail words a domain can be split on, longest first at match time. `alpackaraft` is Alpacka Raft.
const TAIL_WORDS: &[&str] = &[
    "rafts", "raft", "shops", "shop", "stores", "store", "outdoors", "outdoor", "supplies",
    "supply", "apparel", "clothing", "boards", "board", "packs", "pack", "shoes", "boots",
    "sports", "bikes", "bike", "coffee", "kitchen", "motors", "motor", "parts", "tools", "gear",
    "wear", "works", "outlet", "house", "world", "market", "mart", "direct", "paddle",
];

const BRAND_SCRIPT: &str = r#"(function () {
  function text(value) { return (value || "").replace(/\s+/g, " ").trim(); }
  var site = document.querySelector('meta[property="og:site_name"]');
  var app = document.querySelector('meta[name="application-name"]');
  return { site: text(site && site.content), title: text(document.title), app: text(app && app.content) };
})()"#;

/// Drops a cart or checkout label from the front of `host`. `checkout.alpackaraft.com` becomes
/// `alpackaraft.com`. A two-label host such as `checkout.com` is left as it is.
fn apex_host(host: &str) -> String {
    let mut parts: Vec<&str> = host.split('.').filter(|part| !part.is_empty()).collect();
    while parts.len() >= 3 && SERVICE_SUBDOMAINS.contains(&parts[0]) && parts[1].len() > 3 {
        parts.remove(0);
    }
    parts.join(".")
}

fn page_brand(app: &AppHandle, id: u32) -> Option<String> {
    let webview = crate::tabs::page_view(app, id)?;
    let value =
        crate::webview2::evaluate(&webview, BRAND_SCRIPT, Duration::from_secs(8), "").ok()?;
    let site = value
        .get("site")
        .and_then(|item| item.as_str())
        .unwrap_or("");
    let app_name = value
        .get("app")
        .and_then(|item| item.as_str())
        .unwrap_or("");
    let title = value
        .get("title")
        .and_then(|item| item.as_str())
        .unwrap_or("");
    let combined = [site, app_name, title]
        .into_iter()
        .filter(|item| !item.is_empty())
        .collect::<Vec<_>>()
        .join(" | ");
    (!combined.is_empty()).then_some(combined)
}

/// The shop name in a page title. A checkout step such as "Information" is skipped, and the
/// segment that belongs to `label` wins, so "Information - Alpacka Raft - Checkout" is Alpacka Raft.
fn brand_from_title(title: &str, label: &str) -> Option<String> {
    title
        .split(['|', '–', '—', ':', '·'])
        .flat_map(|part| part.split(" - "))
        .map(str::trim)
        .filter(|part| !part.is_empty() && !noisy(part))
        .map(clean_brand)
        .filter(|name| !name.is_empty())
        .find(|name| matches_label(name, label))
}

/// True when `name` is this store, not a checkout step that happens to be in the title.
fn matches_label(name: &str, label: &str) -> bool {
    let label = label.to_ascii_lowercase();
    if label.len() < 3 {
        return false;
    }
    let compact: String = name
        .chars()
        .filter(|character| character.is_ascii_alphanumeric())
        .flat_map(|character| character.to_lowercase())
        .collect();
    if compact.len() >= 3 && (compact.contains(&label) || label.contains(&compact)) {
        return true;
    }
    name.split_whitespace().any(|word| {
        let word: String = word
            .chars()
            .filter(|character| character.is_ascii_alphanumeric())
            .flat_map(|character| character.to_lowercase())
            .collect();
        word.len() >= 4 && label.contains(&word)
    })
}

fn noisy(part: &str) -> bool {
    let lower = part.to_ascii_lowercase();
    let words: Vec<&str> = lower.split_whitespace().collect();
    words.is_empty()
        || words
            .iter()
            .all(|word| word.len() <= 2 || PAGE_NOISE.contains(word))
}

fn clean_brand(part: &str) -> String {
    let mixed = part.chars().any(|character| character.is_lowercase())
        && part.chars().any(|character| character.is_uppercase());
    let name = if mixed {
        part.split_whitespace().collect::<Vec<_>>().join(" ")
    } else {
        part.split_whitespace()
            .map(title_word)
            .collect::<Vec<_>>()
            .join(" ")
    };
    name.chars().take(60).collect()
}

fn title_word(word: &str) -> String {
    let mut chars = word.chars();
    let Some(first) = chars.next() else {
        return String::new();
    };
    let mut out = first.to_ascii_uppercase().to_string();
    out.extend(chars.flat_map(|character| character.to_lowercase()));
    out
}

/// Names worth searching: the page's brand, a singular or plural variant, and the domain label.
fn store_names(host: &str, page_name: Option<&str>) -> Vec<String> {
    let label = store_label(host);
    let mut names = Vec::new();
    if let Some(brand) = page_name.and_then(|title| brand_from_title(title, &label)) {
        add_name(&mut names, brand);
    }
    if let Some(spaced) = split_label(&label) {
        if let Some(plural) = name_variant(&spaced).filter(|variant| variant.len() > spaced.len()) {
            add_name(&mut names, plural);
        }
        add_name(&mut names, spaced);
    }
    let variants: Vec<String> = names
        .iter()
        .take(2)
        .filter_map(|name| name_variant(name))
        .collect();
    for variant in variants {
        add_name(&mut names, variant);
    }
    names.truncate(3);
    add_name(&mut names, label);
    names
}

fn add_name(names: &mut Vec<String>, name: String) {
    let trimmed = name.trim();
    if trimmed.is_empty() || names.iter().any(|kept| kept.eq_ignore_ascii_case(trimmed)) {
        return;
    }
    names.push(trimmed.to_string());
}

/// `alpackaraft` splits into `Alpacka Raft` when it ends in a known word.
fn split_label(label: &str) -> Option<String> {
    let lower = label.to_ascii_lowercase();
    let mut tails: Vec<&str> = TAIL_WORDS.to_vec();
    tails.sort_by_key(|word| std::cmp::Reverse(word.len()));
    for tail in tails {
        let Some(head) = lower.strip_suffix(tail) else {
            continue;
        };
        if head.len() < 3
            || !head
                .chars()
                .all(|character| character.is_ascii_alphabetic())
        {
            continue;
        }
        return Some(format!("{} {}", title_word(head), title_word(tail)));
    }
    None
}

/// `Alpacka Raft` also searches as `Alpacka Rafts`, and the other way around.
fn name_variant(name: &str) -> Option<String> {
    let mut words: Vec<String> = name.split_whitespace().map(str::to_string).collect();
    if words.len() < 2 {
        return None;
    }
    let last = words.last()?.clone();
    let alt = if last.ends_with('s') && !last.ends_with("ss") && last.len() > 4 {
        last.trim_end_matches('s').to_string()
    } else if !last.ends_with('s') && last.len() > 2 {
        format!("{last}s")
    } else {
        return None;
    };
    if alt.len() < 3 {
        return None;
    }
    *words.last_mut()? = title_word(&alt);
    Some(words.join(" "))
}

fn quoted(name: &str) -> String {
    if name.contains(' ') {
        format!("\"{name}\"")
    } else {
        name.to_string()
    }
}

fn usable_product(name: &str) -> bool {
    !name.trim().is_empty() && !noisy(name)
}

fn build_queries(names: &[String], product: Option<&str>) -> Vec<String> {
    if names.is_empty() {
        return Vec::new();
    }
    let kinds = [
        "coupon code",
        "promo code",
        "discount code",
        "free shipping code",
        "slickdeals",
        "reddit promo code",
        "voucher code",
    ];
    let mut queries = Vec::new();
    for (index, kind) in kinds.iter().enumerate() {
        let name = &names[index % names.len()];
        queries.push(format!("{} {kind}", quoted(name)));
    }
    if let Some(second) = names.get(1) {
        let extra = format!("{} coupon code", quoted(second));
        if !queries
            .iter()
            .any(|query| query.eq_ignore_ascii_case(&extra))
        {
            queries.push(extra);
        }
    }
    if let Some(name) = product {
        queries.push(format!("{name} coupon"));
    }
    queries
}

/// First label of the host, for example `mugshop` from `shop.mugshop.co.uk` style hosts.
fn store_label(store: &str) -> String {
    let parts: Vec<&str> = store.split('.').collect();
    let pick = match parts.len() {
        0 | 1 => store,
        2 => parts[0],
        _ if parts[parts.len() - 2].len() <= 3 => parts[parts.len() - 3],
        _ => parts[parts.len() - 2],
    };
    pick.to_ascii_lowercase()
}

fn coupon_site(url: &str) -> bool {
    shopping::store_host(url).is_some_and(|host| {
        COUPON_SITES
            .iter()
            .any(|site| host == *site || host.ends_with(&format!(".{site}")))
    })
}

/// The results most likely to list codes for this store, best first.
fn coupon_pages(sources: &[SearchResult], store: &str) -> Vec<SearchResult> {
    let label = store_label(store);
    let mut ranked: Vec<(i32, &SearchResult)> = sources
        .iter()
        .filter_map(|source| {
            let title = source.title.to_ascii_lowercase();
            let mut score = 0;
            if coupon_site(&source.url) {
                score += 3;
            }
            if ["coupon", "promo", "discount code", "voucher"]
                .iter()
                .any(|word| title.contains(word))
            {
                score += 2;
            }
            if title.contains(&label) || source.url.to_ascii_lowercase().contains(&label) {
                score += 2;
            }
            if !shopping::code_tokens(&format!("{} {}", source.title, source.snippet)).is_empty() {
                score += 1;
            }
            (score >= 3).then_some((score, source))
        })
        .collect();
    ranked.sort_by(|left, right| right.0.cmp(&left.0));
    ranked
        .into_iter()
        .take(PAGE_LIMIT)
        .map(|(_, source)| source.clone())
        .collect()
}

/// Product searches also picked up title words such as `TRUCKER`, so an earlier code needs a digit,
/// a coupon site, or a mark from the user.
fn worth_keeping(
    coupon: &Coupon,
    label: &str,
    feedback: &[crate::shopping::CouponFeedback],
) -> bool {
    if !plausible(&coupon.code, label) {
        return false;
    }
    coupon
        .code
        .chars()
        .any(|character| character.is_ascii_digit())
        || coupon_site(&coupon.source)
        || feedback
            .iter()
            .any(|item| item.code.eq_ignore_ascii_case(&coupon.code))
}

fn host_of(url: &str) -> String {
    shopping::store_host(url).unwrap_or_else(|| url.to_string())
}

/// Coupon sites that keep a store's codes at a fixed address, read without a search.
fn direct_pages(store: &str, label: &str) -> Vec<String> {
    vec![
        format!("https://www.retailmenot.com/view/{store}"),
        format!("https://couponfollow.com/site/{store}"),
        format!("https://dealspotr.com/promo-codes/{store}"),
        format!("https://www.couponbirds.com/codes/{store}"),
        format!("https://simplycodes.com/store/{store}"),
        format!("https://www.couponsolver.com/promo-codes/{store}"),
        format!("https://www.wethrift.com/{label}"),
        format!("https://knoji.com/promo-codes/{store}/"),
        format!("https://www.dontpayfull.com/at/{store}"),
        format!("https://www.couponcabin.com/coupons/{label}/"),
        format!("https://www.coupons.com/coupon-codes/{store}"),
        format!("https://slickdeals.net/coupons/{label}/"),
        format!("https://www.tenereteam.com/coupons/{label}"),
        format!("https://www.worthpenny.com/coupons/{label}"),
        format!("https://capitaloneshopping.com/s/{store}/coupon"),
        format!("https://old.reddit.com/search.json?q={label}%20code&sort=new&limit=35"),
    ]
}

const STORE_PROMO_SCRIPT: &str = r#"(function () {
  function clean(s) { return (s || "").replace(/\s+/g, " ").trim(); }
  var out = [];
  var sel = '[class*="announcement" i], [class*="promo" i], [class*="banner" i], [role="banner"], header, [class*="modal" i], [class*="coupon" i], [class*="offer" i]';
  var nodes = document.querySelectorAll(sel);
  for (var i = 0; i < nodes.length && out.length < 30; i++) {
    var txt = clean(nodes[i].innerText);
    if (txt && txt.length <= 280) out.push(txt);
  }
  var body = document.body ? clean(document.body.innerText).slice(0, 12000) : "";
  return { snippets: out, body: body };
})()"#;

const COUPON_PAGE_SCRIPT: &str = r#"(function () {
  function clean(s) { return (s || "").replace(/\s+/g, " ").trim(); }
  var out = [];
  var nodes = document.querySelectorAll('code, kbd, input[readonly], [class*="coupon-code" i], [class*="promo-code" i], [data-code], [data-clipboard-text]');
  for (var i = 0; i < nodes.length && out.length < 40; i++) {
    var el = nodes[i];
    var code = clean(el.getAttribute("data-code") || el.getAttribute("data-clipboard-text") || el.value || el.innerText);
    if (!code || code.length < 3 || code.length > 30 || /\s/.test(code)) continue;
    var parent = el.closest("li, article, section, div");
    var ctx = clean(el.getAttribute("data-title") || el.getAttribute("aria-label") || (parent ? parent.innerText : "")).slice(0, 180);
    out.push({ code: code, context: ctx });
  }
  return out;
})()"#;

fn scan_open_store_page(app: &AppHandle, id: u32, page_url: &str, label: &str, found: &mut Found) {
    let Some(webview) = crate::tabs::page_view(app, id) else {
        return;
    };
    let Ok(value) =
        crate::webview2::evaluate(&webview, STORE_PROMO_SCRIPT, Duration::from_secs(6), "")
    else {
        return;
    };
    if let Some(snippets) = value.get("snippets").and_then(|v| v.as_array()) {
        for item in snippets {
            if let Some(text) = item.as_str() {
                for (code, ctx) in text_codes(text)
                    .into_iter()
                    .chain(explicit_keyword_codes(text))
                {
                    let code = unwrap_code(&code);
                    if plausible(&code, label) {
                        found.add_with_origin(&code, page_url, &ctx, "store");
                    }
                }
            }
        }
    }
    if let Some(body) = value.get("body").and_then(|v| v.as_str()) {
        for (code, ctx) in explicit_keyword_codes(body) {
            let code = unwrap_code(&code);
            if plausible(&code, label) {
                found.add_with_origin(&code, page_url, &ctx, "store");
            }
        }
    }
}

/// Checks if a redirected page actually belongs to this store (ignoring hyphens/spaces/plurals).
fn matches_store_page(url: &str, html: &str, label: &str, names: &[String]) -> bool {
    let compact = |s: &str| -> String {
        s.chars()
            .filter(char::is_ascii_alphanumeric)
            .flat_map(char::to_lowercase)
            .collect()
    };
    let compact_label = compact(label);
    let url_compact = compact(url);
    if !compact_label.is_empty() && url_compact.contains(&compact_label) {
        return true;
    }
    let lower = html.to_ascii_lowercase();
    let title = between(&lower, "<title", "</title>").unwrap_or_default();
    let h1 = between(&lower, "<h1", "</h1>").unwrap_or_default();
    let head_compact = compact(&format!("{title} {h1}"));
    if !compact_label.is_empty() && head_compact.contains(&compact_label) {
        return true;
    }
    names.iter().any(|name| {
        let c = compact(name);
        c.len() >= 3 && (url_compact.contains(&c) || head_compact.contains(&c))
    })
}

fn between<'a>(text: &'a str, open_tag: &str, close_tag: &str) -> Option<&'a str> {
    let start = text.find(open_tag)?;
    let gt = text[start..].find('>')? + start + 1;
    let end = text[gt..].find(close_tag)? + gt;
    Some(&text[gt..end])
}

/// The address to show for a page that was read. Reddit is read as JSON but shown as a search.
fn shown_url(url: &str) -> String {
    url.replacen("/search.json?", "/search?", 1)
}

fn read_message(host: &str, added: usize) -> String {
    match added {
        0 => format!("Read {host}: no new codes"),
        1 => format!("Read {host}: 1 new code"),
        count => format!("Read {host}: {count} new codes"),
    }
}

fn outcome_of(added: usize) -> &'static str {
    if added > 0 { "ok" } else { "empty" }
}

/// Reads `urls`, a batch at a time, calling `done` for each. With `http_first` a plain request is
/// tried first and pages that block, or JS-heavy pages with no codes, fall back to the browser.
fn read_pages(
    readers: &[Reader],
    urls: &[String],
    http_first: bool,
    label: &str,
    mut done: impl FnMut(&str, Result<Page, String>),
) -> Result<(), String> {
    let mut left: Vec<String> = Vec::new();
    if http_first || readers.is_empty() {
        for chunk in urls.chunks(FETCH_BATCH) {
            crate::search_stop::check()?;
            let pages = std::thread::scope(|scope| {
                let handles: Vec<_> = chunk
                    .iter()
                    .map(|url| scope.spawn(move || (url, http_page(url))))
                    .collect();
                handles
                    .into_iter()
                    .filter_map(|handle| handle.join().ok())
                    .collect::<Vec<_>>()
            });
            for (url, page) in pages {
                match page {
                    Err(_) if !readers.is_empty() && left.len() < 10 => left.push(url.clone()),
                    Ok(ref ok_page)
                        if !readers.is_empty()
                            && left.len() < 10
                            && !url.contains(".json")
                            && needs_browser_render(url, &ok_page.html, label) =>
                    {
                        left.push(url.clone());
                    }
                    page => done(url, page),
                }
            }
        }
    } else {
        left = urls.to_vec();
    }
    if readers.is_empty() {
        return Ok(());
    }
    for chunk in left.chunks(readers.len()) {
        crate::search_stop::check()?;
        let pages = std::thread::scope(|scope| {
            let handles: Vec<_> = chunk
                .iter()
                .zip(readers)
                .map(|(url, reader)| {
                    scope.spawn(move || {
                        (
                            url,
                            reader.read_with_script(url, READ_TIMEOUT, Some(COUPON_PAGE_SCRIPT)),
                        )
                    })
                })
                .collect();
            handles
                .into_iter()
                .filter_map(|handle| handle.join().ok())
                .collect::<Vec<_>>()
        });
        for (url, page) in pages {
            if page
                .as_ref()
                .is_err_and(|error| crate::search_stop::is_stopped(error))
            {
                return Err(crate::search_stop::STOPPED.into());
            }
            done(url, page);
        }
    }
    Ok(())
}

fn needs_browser_render(url: &str, html: &str, label: &str) -> bool {
    let host = host_of(url);
    let js_heavy = [
        "retailmenot.com",
        "simplycodes.com",
        "couponfollow.com",
        "dealspotr.com",
        "wethrift.com",
        "capitaloneshopping.com",
    ]
    .iter()
    .any(|h| host.contains(h));
    if !js_heavy {
        return false;
    }
    let mut probe = Found::default();
    probe.add_page(url, html, label);
    probe.items.is_empty()
}

fn http_page(url: &str) -> Result<Page, String> {
    let response = ureq::get(url)
        .timeout(Duration::from_secs(10))
        .set("User-Agent", shopping::USER_AGENT)
        .set("Accept-Language", "en-US,en;q=0.9")
        .call()
        .map_err(|_| "Couldn't open that coupon page.".to_string())?;
    let url = response.get_url().to_string();
    let html = response
        .into_string()
        .map_err(|_| "Couldn't read that coupon page.".to_string())?;
    if shopping::blocked_page(&html) && html.len() < 20_000 {
        return Err("The page asked for a check.".into());
    }
    Ok(Page::plain(url, html))
}

/// Parallel HTTP multi-engine search first; falls back to browser engines when HTTP returns fewer than 4 results.
pub(crate) fn search_everywhere(
    readers: &[Reader],
    query: &str,
    region: &str,
) -> shopping::Searched {
    let plain = shopping::search_query_multi(query, region);
    if crate::search_stop::halted() {
        return plain;
    }
    let Some(reader) = readers.first() else {
        return plain;
    };
    if plain.results.len() >= 4 {
        return plain;
    }
    let in_browser = |engine: &'static str| {
        move || {
            let pause = rand::Rng::gen_range(&mut rand::thread_rng(), ENGINE_PAUSE_MS);
            let deadline = std::time::Instant::now() + Duration::from_millis(pause);
            while std::time::Instant::now() < deadline {
                crate::search_stop::check()?;
                let slice = Duration::from_millis(200)
                    .min(deadline.saturating_duration_since(std::time::Instant::now()));
                if !slice.is_zero() {
                    std::thread::sleep(slice);
                }
            }
            crate::search_stop::check()?;
            let page = reader.read(&shopping::engine_url(engine, query, region), ENGINE_TIMEOUT)?;
            shopping::engine_results(engine, &page.html)
        }
    };
    let duckduckgo = shopping::guarded("duckduckgo-browser", in_browser(shopping::DUCKDUCKGO));
    let brave = shopping::guarded("brave-browser", in_browser(shopping::BRAVE));
    let bing = shopping::guarded("bing-browser", in_browser(shopping::BING));
    let browsed = shopping::combine_engines(
        query,
        &[
            (shopping::DUCKDUCKGO, &duckduckgo),
            (shopping::BRAVE, &brave),
            (shopping::BING, &bing),
        ],
    );
    let mut results = plain.results;
    for item in browsed.results {
        if !results
            .iter()
            .any(|kept| shopping::same_url(&kept.url, &item.url))
        {
            results.push(item);
        }
    }
    let mut skipped = plain.skipped;
    for name in browsed.skipped {
        if !skipped.contains(&name) {
            skipped.push(name);
        }
    }
    let engine = match (plain.engine, browsed.engine) {
        (Some(a), Some(b)) if a == b => Some(a),
        (Some(a), Some(b)) => Some(format!("{a} + {b}")),
        (Some(a), None) => Some(a),
        (None, Some(b)) => Some(b),
        (None, None) => None,
    };
    shopping::Searched {
        results,
        skipped,
        engine,
    }
}

#[derive(Default)]
struct Found {
    items: Vec<FoundCode>,
}

struct FoundCode {
    code: String,
    description: String,
    source: String,
    expiry: String,
    urls: Vec<String>,
    origin: String,
    discount: String,
}

impl Found {
    fn add(&mut self, code: &str, url: &str, context: &str) {
        self.add_with_origin(code, url, context, "");
    }

    fn add_with_origin(&mut self, code: &str, url: &str, context: &str, origin: &str) {
        let description = clip(context, 140);
        let discount = discount_badge(context);
        let resolved_origin = if !origin.is_empty() {
            origin.to_string()
        } else if host_of(url).contains("reddit.com") || host_of(url).contains("slickdeals.net") {
            "community".to_string()
        } else if coupon_site(url) {
            "site".to_string()
        } else {
            String::new()
        };
        match self
            .items
            .iter_mut()
            .find(|item| item.code.eq_ignore_ascii_case(code))
        {
            Some(item) => {
                if !item.urls.iter().any(|kept| host_of(kept) == host_of(url)) {
                    item.urls.push(url.to_string());
                }
                if item.description.is_empty() {
                    item.description = description;
                }
                if item.discount.is_empty() && !discount.is_empty() {
                    item.discount = discount;
                }
                if item.origin.is_empty() || resolved_origin == "store" {
                    item.origin = resolved_origin;
                }
            }
            None => self.items.push(FoundCode {
                code: code.to_string(),
                expiry: shopping::expiry_hint(context, ""),
                description,
                source: url.to_string(),
                urls: vec![url.to_string()],
                origin: resolved_origin,
                discount,
            }),
        }
    }

    fn snapshot(&self) -> Vec<Coupon> {
        let mut coupons: Vec<Coupon> = self
            .items
            .iter()
            .map(|item| Coupon {
                code: item.code.clone(),
                description: item.description.clone(),
                source: item.source.clone(),
                expiry: item.expiry.clone(),
                sources: item.urls.len() as u32,
                origin: item.origin.clone(),
                discount: item.discount.clone(),
                ..Coupon::default()
            })
            .collect();
        super::sort_coupons(&mut coupons);
        coupons.truncate(20);
        coupons
    }

    /// A code an earlier product search for this store found, so a new search never loses it.
    fn add_known(&mut self, coupon: &Coupon) {
        if coupon.code.trim().is_empty() {
            return;
        }
        let context = if coupon.description.is_empty() {
            coupon.expiry.as_str()
        } else {
            coupon.description.as_str()
        };
        self.add_with_origin(&coupon.code, &coupon.source, context, &coupon.origin);
        if let Some(item) = self
            .items
            .iter_mut()
            .find(|item| item.code.eq_ignore_ascii_case(&coupon.code))
        {
            if item.expiry.is_empty() {
                item.expiry = coupon.expiry.clone();
            }
            if item.discount.is_empty() {
                item.discount = coupon.discount.clone();
            }
        }
    }

    fn add_snippet(&mut self, source: &SearchResult, label: &str) {
        let text = format!("{} {}", source.title, source.snippet);
        for code in shopping::code_tokens(&text) {
            if plausible(&code, label) && contains_token(&text, &code) {
                self.add(&code, &source.url, &source.snippet);
            }
        }
        for (code, ctx) in explicit_keyword_codes(&text) {
            if plausible(&code, label) {
                self.add(&code, &source.url, &ctx);
            }
        }
    }

    fn add_page(&mut self, url: &str, html: &str, label: &str) {
        let html = own_section(html);
        for (code, context) in attribute_codes(html) {
            let code = unwrap_code(&code);
            if plausible(&code, label) && !for_other_store(&context, label) {
                self.add(&code, url, &context);
            }
        }
        for (code, context) in json_codes(html) {
            let code = unwrap_code(&code);
            if plausible(&code, label) && !for_other_store(&context, label) {
                self.add(&code, url, &context);
            }
        }
        for (code, context) in tag_codes(html) {
            let code = unwrap_code(&code);
            if plausible(&code, label) && !for_other_store(&context, label) {
                self.add(&code, url, &context);
            }
        }
        let text = page_text(html);
        for (code, context) in text_codes(&text)
            .into_iter()
            .chain(explicit_keyword_codes(&text))
        {
            let code = unwrap_code(&code);
            if plausible(&code, label) {
                self.add(&code, url, &context);
            }
        }
    }

    fn add_page_with_extra(
        &mut self,
        url: &str,
        html: &str,
        extra: &serde_json::Value,
        label: &str,
    ) {
        self.add_page(url, html, label);
        if let Some(items) = extra.as_array() {
            for item in items {
                let code = unwrap_code(&shopping::field(item, "code"));
                let context = shopping::field(item, "context");
                if plausible(&code, label) && !for_other_store(&context, label) {
                    self.add(&code, url, &context);
                }
            }
        }
    }

    /// Parses Reddit search/thread JSON (`listing` or `[post, comments]`), returning top matching thread `.json` URLs.
    fn add_reddit_json(&mut self, json_str: &str, label: &str, names: &[String]) -> Vec<String> {
        let Ok(value) = serde_json::from_str::<serde_json::Value>(json_str) else {
            return Vec::new();
        };
        let mut threads = Vec::new();
        let listings: Vec<&serde_json::Value> = if let Some(arr) = value.as_array() {
            arr.iter().collect()
        } else {
            vec![&value]
        };
        for listing in listings {
            let Some(children) = listing
                .get("data")
                .and_then(|d| d.get("children"))
                .and_then(|c| c.as_array())
            else {
                continue;
            };
            for child in children {
                let Some(data) = child.get("data") else {
                    continue;
                };
                let title = shopping::field(data, "title");
                let selftext = shopping::field(data, "selftext");
                let body = shopping::field(data, "body");
                let permalink = shopping::field(data, "permalink");
                let combined = format!("{title} {selftext} {body}");
                let lower = combined.to_ascii_lowercase();
                let mentions_store = (!label.is_empty()
                    && lower.contains(&label.to_ascii_lowercase()))
                    || names
                        .iter()
                        .any(|n| !n.is_empty() && lower.contains(&n.to_ascii_lowercase()));
                if !title.is_empty() && !mentions_store {
                    continue;
                }
                let post_url = if permalink.starts_with('/') {
                    format!("https://www.reddit.com{permalink}")
                } else {
                    "https://www.reddit.com".to_string()
                };
                if !title.is_empty()
                    && !permalink.is_empty()
                    && (lower.contains("code")
                        || lower.contains("coupon")
                        || lower.contains("promo"))
                {
                    let thread_json = format!("https://old.reddit.com{permalink}.json?limit=25");
                    if !threads.contains(&thread_json) {
                        threads.push(thread_json);
                    }
                }
                for (code, ctx) in text_codes(&combined)
                    .into_iter()
                    .chain(explicit_keyword_codes(&combined))
                {
                    let code = unwrap_code(&code);
                    if plausible(&code, label) {
                        self.add_with_origin(&code, &post_url, &ctx, "community");
                    }
                }
                for code in shopping::code_tokens(&combined) {
                    if plausible(&code, label) && contains_token(&combined, &code) {
                        self.add_with_origin(&code, &post_url, &combined, "community");
                    }
                }
            }
        }
        threads
    }

    fn into_coupons(self) -> Vec<Coupon> {
        self.items
            .into_iter()
            .map(|item| Coupon {
                code: item.code,
                description: item.description,
                source: item.source,
                expiry: item.expiry,
                sources: item.urls.len() as u32,
                origin: item.origin,
                discount: item.discount,
                ..Coupon::default()
            })
            .collect()
    }
}

fn plausible(code: &str, label: &str) -> bool {
    if !(3..=30).contains(&code.len()) {
        return false;
    }
    if !code
        .chars()
        .all(|character| character.is_ascii_alphanumeric() || character == '-' || character == '_')
    {
        return false;
    }
    if code.chars().all(|character| character.is_ascii_digit()) {
        return false;
    }
    let upper = code.to_ascii_uppercase();
    if COMMON_WORDS.contains(&upper.as_str())
        || (!label.is_empty() && upper == label.to_ascii_uppercase())
    {
        return false;
    }
    let number = upper.trim_end_matches(|character: char| character.is_ascii_alphabetic());
    let suffix = &upper[number.len()..];
    if !number.is_empty()
        && number.chars().all(|character| character.is_ascii_digit())
        && UNITS.contains(&suffix)
    {
        return false;
    }
    true
}

/// `code` appears in `text` as a whole word, not inside a longer token.
fn contains_token(text: &str, code: &str) -> bool {
    text.match_indices(code).any(|(start, _)| {
        let before = text[..start].chars().next_back();
        let after = text[start + code.len()..].chars().next();
        !before.is_some_and(|character| character.is_ascii_alphanumeric())
            && !after.is_some_and(|character| character.is_ascii_alphanumeric())
    })
}

/// Codes held in attributes, each with the title its element gives it.
fn attribute_codes(html: &str) -> Vec<(String, String)> {
    let mut out: Vec<(String, String)> = Vec::new();
    for name in ATTRIBUTES {
        for quote in ['"', '\''] {
            let needle = format!("{name}={quote}");
            let mut offset = 0;
            while let Some(found) = html[offset..].find(&needle) {
                let start = offset + found + needle.len();
                let Some(length) = html[start..].find(quote) else {
                    break;
                };
                let value = shopping::decode_entities(html[start..start + length].trim());
                if !value.is_empty()
                    && !out
                        .iter()
                        .any(|(kept, _)| kept.eq_ignore_ascii_case(&value))
                {
                    out.push((value, tag_title(html, start)));
                }
                offset = start + length;
            }
        }
    }
    out
}

/// The title of the tag around byte `at`, such as `data-title="15% off at Katin"`.
fn tag_title(html: &str, at: usize) -> String {
    let open = html[..at].rfind('<').unwrap_or(at);
    let close = html[at..]
        .find('>')
        .map(|index| at + index)
        .unwrap_or(html.len());
    let tag = &html[open..close];
    ["data-title", "aria-label", "title", "data-description"]
        .iter()
        .filter_map(|name| shopping::attribute(tag, name))
        .find(|value| !value.trim().is_empty())
        .unwrap_or_default()
}

/// Headings coupon sites put above codes for other stores.
const OTHER_STORES: [&str; 11] = [
    "similar",
    "competitor",
    "reseller",
    "other stores",
    "related",
    "popular stores",
    "also selling",
    "you may also like",
    "alternatives",
    "stores like",
    "people also",
];

/// The part of a coupon page about its own store: from the main heading to the first heading
/// that introduces codes for other stores.
fn own_section(html: &str) -> &str {
    let lower = html.to_ascii_lowercase();
    let mut offset = lower.find("<h1").unwrap_or(0);
    while let Some(found) = lower[offset..].find("<h") {
        let at = offset + found;
        offset = at + 2;
        if !matches!(lower.as_bytes().get(at + 2), Some(b'2'..=b'4')) {
            continue;
        }
        let Some(end) = lower[at..].find("</h").map(|index| at + index) else {
            break;
        };
        let heading = lower[at..end]
            .find('>')
            .map(|index| &lower[at + index + 1..end])
            .unwrap_or("");
        if OTHER_STORES.iter().any(|word| heading.contains(word)) {
            return &html[..at];
        }
    }
    html
}

/// A title like "10% off at Hobie Surf Shop" names a store other than this one.
fn for_other_store(title: &str, label: &str) -> bool {
    let Some(index) = title.to_ascii_lowercase().rfind(" at ") else {
        return false;
    };
    let after = &title[index + 4..];
    if !after.starts_with(|character: char| character.is_ascii_uppercase()) {
        return false;
    }
    let name: String = after
        .split(['(', ',', '-', '|'])
        .next()
        .unwrap_or_default()
        .chars()
        .filter(char::is_ascii_alphanumeric)
        .collect::<String>()
        .to_ascii_lowercase();
    let generic = [
        "checkout",
        "cart",
        "sitewide",
        "storewide",
        "online",
        "instore",
        "select",
    ];
    !name.is_empty()
        && !generic.iter().any(|word| name.starts_with(word))
        && !name.contains(label)
        && !label.contains(&name)
}

/// Some sites hide codes as base64, for example `U1VSRjIw` for `SURF20`.
fn unwrap_code(code: &str) -> String {
    use base64::Engine;
    let mixed = code.chars().any(|character| character.is_ascii_lowercase())
        && code.chars().any(|character| character.is_ascii_uppercase());
    if !mixed || code.len() < 8 || code.len() % 4 != 0 {
        return code.to_string();
    }
    base64::engine::general_purpose::STANDARD
        .decode(code)
        .ok()
        .and_then(|bytes| String::from_utf8(bytes).ok())
        .filter(|decoded| {
            decoded.len() >= 4
                && decoded
                    .chars()
                    .all(|character| character.is_ascii_uppercase() || character.is_ascii_digit())
        })
        .unwrap_or_else(|| code.to_string())
}

/// Visible text of a page, without scripts, styles and markup.
fn page_text(html: &str) -> String {
    let mut out = String::with_capacity(html.len() / 2);
    let lower = html.to_ascii_lowercase();
    let mut offset = 0;
    while offset < html.len() {
        let next = ["<script", "<style", "<noscript", "<svg"]
            .iter()
            .filter_map(|tag| {
                lower[offset..]
                    .find(tag)
                    .map(|index| (offset + index, *tag))
            })
            .min_by_key(|(index, _)| *index);
        let Some((start, tag)) = next else {
            out.push_str(&html[offset..]);
            break;
        };
        out.push_str(&html[offset..start]);
        out.push(' ');
        let close = format!("</{}", &tag[1..]);
        offset = match lower[start..].find(&close) {
            Some(index) => {
                let end = start + index;
                lower[end..]
                    .find('>')
                    .map(|index| end + index + 1)
                    .unwrap_or(html.len())
            }
            None => html.len(),
        };
    }
    shopping::text(&out.replace('>', "> "))
}

/// Codes that sit near a coupon word, with the text around them.
fn text_codes(text: &str) -> Vec<(String, String)> {
    let lower = text.to_ascii_lowercase();
    let mut out: Vec<(String, String)> = Vec::new();
    for keyword in KEYWORDS {
        for (at, _) in lower.match_indices(keyword) {
            let mut start = word_start(text, at.saturating_sub(40));
            let mut end = word_end(text, (at + keyword.len() + 40).min(text.len()));
            if let Some(stop) = text[start..at].rfind(". ") {
                start += stop + 2;
            }
            if let Some(stop) = text[at..end].find(". ") {
                end = at + stop + 1;
            }
            let window = &text[start..end];
            for code in shopping::code_tokens(window) {
                if out.iter().any(|(kept, _)| kept.eq_ignore_ascii_case(&code)) {
                    continue;
                }
                let position = start + window.find(&code).unwrap_or(0);
                if !code.chars().any(|character| character.is_ascii_digit())
                    && !right_after(position, at + keyword.len())
                {
                    continue;
                }
                out.push((code, context_of(text, position)));
            }
        }
    }
    out
}

/// Headings such as "TYPICAL SAVINGS" read like codes, so a code with no digit must follow its
/// keyword closely, as in "Use code WELCOME".
fn right_after(position: usize, keyword_end: usize) -> bool {
    position >= keyword_end && position - keyword_end <= 12
}

/// Extracts coupon codes stored inside JSON blobs (`__NEXT_DATA__`, JSON-LD, inline hydration).
fn json_codes(html: &str) -> Vec<(String, String)> {
    const JSON_KEYS: [&str; 6] = [
        "couponCode",
        "promoCode",
        "voucherCode",
        "discountCode",
        "codeText",
        "code",
    ];
    let mut out: Vec<(String, String)> = Vec::new();
    for key in JSON_KEYS {
        for quote in ['"', '\''] {
            let needle = format!("{quote}{key}{quote}:");
            let mut offset = 0;
            while let Some(found) = html[offset..].find(&needle) {
                let start = offset + found + needle.len();
                offset = start;
                let rest = html[start..].trim_start();
                let Some(val_quote) = rest.chars().next().filter(|c| *c == '"' || *c == '\'')
                else {
                    continue;
                };
                let inner = &rest[1..];
                let Some(end) = inner.find(val_quote) else {
                    continue;
                };
                if end > 30 || end < 3 {
                    continue;
                }
                let raw = inner[..end].trim();
                if raw.chars().any(char::is_whitespace) || raw.contains('\\') || raw.contains('/') {
                    continue;
                }
                let has_digit = raw.chars().any(|c| c.is_ascii_digit());
                let all_upper = raw.chars().all(|c| !c.is_ascii_lowercase());
                // Bare `"code"` key is noisy in JS bundles; require digits or all-uppercase >= 5 chars.
                if key == "code" && !(all_upper && (has_digit || raw.len() >= 5)) {
                    continue;
                }
                if !all_upper && !has_digit {
                    continue;
                }
                if out.iter().any(|(kept, _)| kept.eq_ignore_ascii_case(raw)) {
                    continue;
                }
                let ctx_start = boundary(html, (offset).saturating_sub(240), false);
                let ctx_end = boundary(html, (offset + 240).min(html.len()), true);
                let context = json_adjacent_context(&html[ctx_start..ctx_end]);
                out.push((raw.to_string(), context));
            }
        }
    }
    out
}

fn json_adjacent_context(slice: &str) -> String {
    for key in ["title", "description", "label", "offerTitle", "headline"] {
        let needle = format!("\"{key}\":");
        if let Some(pos) = slice.find(&needle) {
            let rest = slice[pos + needle.len()..].trim_start();
            if let Some(after_q) = rest.strip_prefix('"') {
                if let Some(end) = after_q.find('"') {
                    let text = shopping::decode_entities(after_q[..end].trim());
                    if !text.is_empty() && text.len() <= 140 {
                        return text;
                    }
                }
            }
        }
    }
    String::new()
}

/// Extracts coupon codes from `<code>`, `<kbd>`, and readonly `<input value="...">` elements.
fn tag_codes(html: &str) -> Vec<(String, String)> {
    let lower = html.to_ascii_lowercase();
    let mut out: Vec<(String, String)> = Vec::new();
    for tag in ["<code", "<kbd"] {
        let close = if tag == "<code" { "</code>" } else { "</kbd>" };
        let mut offset = 0;
        while let Some(found) = lower[offset..].find(tag) {
            let start = offset + found;
            let Some(gt) = lower[start..].find('>') else {
                break;
            };
            let content_start = start + gt + 1;
            let Some(end) = lower[content_start..].find(close) else {
                break;
            };
            let raw = shopping::text(&html[content_start..content_start + end]);
            offset = content_start + end + close.len();
            let raw = raw.trim();
            if (3..=30).contains(&raw.len())
                && !raw.chars().any(char::is_whitespace)
                && raw
                    .chars()
                    .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
                && raw.chars().all(|c| !c.is_ascii_lowercase())
                && !out.iter().any(|(kept, _)| kept.eq_ignore_ascii_case(raw))
            {
                let ctx_start = boundary(html, start.saturating_sub(180), false);
                let ctx_end = boundary(html, (offset + 180).min(html.len()), true);
                let context = shopping::text(&html[ctx_start..ctx_end]);
                out.push((raw.to_string(), clip(&context, 140)));
            }
        }
    }
    out
}

/// Catches mixed-case/lowercase codes and 4-letter codes immediately after explicit trigger phrases,
/// such as `use code welcome10` or `promo code: SAVE`.
fn explicit_keyword_codes(text: &str) -> Vec<(String, String)> {
    const PHRASES: [&str; 9] = [
        "use code ",
        "use promo code ",
        "use coupon code ",
        "promo code: ",
        "coupon code: ",
        "discount code: ",
        "offer code: ",
        "enter code ",
        "apply code ",
    ];
    let lower = text.to_ascii_lowercase();
    let mut out: Vec<(String, String)> = Vec::new();
    for phrase in PHRASES {
        for (at, _) in lower.match_indices(phrase) {
            let after_start = boundary(text, at + phrase.len(), true);
            let after = text[after_start..].trim_start();
            let after = after
                .strip_prefix("is ")
                .unwrap_or(after)
                .trim_start_matches([':', '-', '"', '\'', '“', '‘']);
            let token: String = after
                .chars()
                .take_while(|c| c.is_ascii_alphanumeric() || *c == '-' || *c == '_')
                .collect();
            let clean = token.trim_matches(|c: char| c == '-' || c == '_');
            if !(4..=24).contains(&clean.len()) {
                continue;
            }
            let has_digit = clean.chars().any(|c| c.is_ascii_digit());
            let upper = clean.to_ascii_uppercase();
            if !has_digit && COMMON_WORDS.contains(&upper.as_str()) {
                continue;
            }
            if !out
                .iter()
                .any(|(kept, _)| kept.eq_ignore_ascii_case(&upper))
            {
                out.push((upper, context_of(text, after_start)));
            }
        }
    }
    out
}

pub(crate) fn discount_badge(text: &str) -> String {
    let lower = text.to_ascii_lowercase();
    if lower.contains("free shipping") || lower.contains("free delivery") {
        return "Free shipping".into();
    }
    if lower.contains("buy one get one") || lower.contains("bogo") {
        return "BOGO".into();
    }
    // Look for `XX% off`
    if let Some(pct_idx) = lower.find('%') {
        let before = lower[..pct_idx].trim_end();
        let digits: String = before
            .chars()
            .rev()
            .take_while(|c| c.is_ascii_digit())
            .collect::<String>()
            .chars()
            .rev()
            .collect();
        if let Ok(pct) = digits.parse::<u32>() {
            if (1..=95).contains(&pct) {
                return format!("{pct}% off");
            }
        }
    }
    // Look for `$XX off`
    if let Some(dollar_idx) = lower.find('$') {
        let after = &lower[dollar_idx + 1..];
        let digits: String = after
            .chars()
            .take_while(|c| c.is_ascii_digit() || *c == '.')
            .collect();
        if let Ok(amount) = digits.parse::<f64>() {
            let tail = &after[digits.len()..];
            if amount > 0.0 && amount < 1000.0 && tail.trim_start().starts_with("off") {
                return if amount.fract() == 0.0 {
                    format!("${:.0} off", amount)
                } else {
                    format!("${:.2} off", amount)
                };
            }
        }
    }
    String::new()
}

pub(crate) fn discount_score(badge: &str) -> i32 {
    let lower = badge.to_ascii_lowercase();
    if lower.contains('%') {
        let digits: String = lower.chars().take_while(|c| c.is_ascii_digit()).collect();
        if let Ok(pct) = digits.parse::<i32>() {
            return pct * 10;
        }
    }
    if let Some(rest) = lower.strip_prefix('$') {
        let digits: String = rest.chars().take_while(|c| c.is_ascii_digit()).collect();
        if let Ok(amt) = digits.parse::<i32>() {
            return amt * 3;
        }
    }
    if lower.contains("free shipping") {
        return 50;
    }
    if lower.contains("bogo") {
        return 120;
    }
    0
}

fn append_common_guesses(coupons: &mut Vec<Coupon>, label: &str, lookup: &str) {
    let upper_label: String = label
        .chars()
        .filter(|c| c.is_ascii_alphanumeric())
        .flat_map(char::to_uppercase)
        .collect();
    let mut guesses = vec![
        "WELCOME10".to_string(),
        "WELCOME15".to_string(),
        "SAVE10".to_string(),
        "SAVE15".to_string(),
        "FIRST10".to_string(),
        "NEW10".to_string(),
        "FREESHIP".to_string(),
    ];
    if upper_label.len() >= 3 && upper_label.len() <= 14 {
        guesses.push(format!("{upper_label}10"));
        guesses.push(format!("{upper_label}15"));
        guesses.push(format!("{upper_label}20"));
    }
    let limit = if coupons.len() < 10 { 10 } else { 6 };
    let mut added = 0usize;
    for code in guesses {
        if added >= limit {
            break;
        }
        if !plausible(&code, label) || coupons.iter().any(|c| c.code.eq_ignore_ascii_case(&code)) {
            continue;
        }
        coupons.push(Coupon {
            code,
            description: format!("Common store code to try on {lookup}"),
            source: String::new(),
            origin: "guess".into(),
            ..Coupon::default()
        });
        added += 1;
    }
}

fn boundary(text: &str, mut index: usize, forward: bool) -> usize {
    index = index.min(text.len());
    while !text.is_char_boundary(index) {
        if forward {
            index += 1;
        } else {
            index -= 1;
        }
    }
    index
}

fn word_start(text: &str, index: usize) -> usize {
    let index = boundary(text, index, false);
    text[..index]
        .rfind(char::is_whitespace)
        .map(|space| space + 1)
        .unwrap_or(0)
}

fn word_end(text: &str, index: usize) -> usize {
    let index = boundary(text, index, true);
    text[index..]
        .find(char::is_whitespace)
        .map(|space| index + space)
        .unwrap_or(text.len())
}

/// The sentence around `at`, at most `CONTEXT` bytes either side.
fn context_of(text: &str, at: usize) -> String {
    let start = boundary(text, at.saturating_sub(CONTEXT), false);
    let end = boundary(text, (at + CONTEXT).min(text.len()), true);
    let before = &text[start..at.max(start)];
    let after = &text[at.max(start)..end];
    let from = before
        .rfind(['.', '!', '?', '|'])
        .map(|index| start + index + 1)
        .unwrap_or(start);
    let to = after
        .find(['.', '!', '?', '|'])
        .map(|index| at + index + 1)
        .unwrap_or(end);
    text[from..to.max(from)].trim().to_string()
}

fn clip(text: &str, limit: usize) -> String {
    let text = text.split_whitespace().collect::<Vec<_>>().join(" ");
    if text.len() <= limit {
        return text;
    }
    let end = boundary(&text, limit, false);
    format!("{}…", text[..end].trim_end())
}

fn no_results(store: &str, skipped: &[String]) -> String {
    match skipped.len() {
        0 => format!("The web search found no coupons for {store}."),
        1 => format!(
            "{} asked for a check and the other searches found no coupons for {store}. Wait a minute, then search again.",
            skipped[0]
        ),
        _ => format!(
            "{} asked for a check, so no coupons for {store} could be found. Wait a minute, then search again.",
            skipped.join(", ")
        ),
    }
}

fn search_note(pages_read: u32, skipped: &[String]) -> String {
    let mut parts = Vec::new();
    match pages_read {
        0 => parts
            .push("No coupon page could be opened; codes come from search results.".to_string()),
        1 => parts.push("Read 1 coupon page.".to_string()),
        count => parts.push(format!("Read {count} coupon pages.")),
    }
    if skipped.len() == 1 {
        parts.push(format!("{} was skipped.", skipped[0]));
    } else if skipped.len() > 1 {
        parts.push(format!("{} were skipped.", skipped.join(", ")));
    }
    parts.join(" ")
}

fn ai_describe(
    app: &AppHandle,
    current: &settings::BrowserSettings,
    store: &str,
    coupons: &[Coupon],
) -> Option<serde_json::Value> {
    let mut list = String::new();
    for coupon in coupons.iter().take(AI_LIMIT) {
        list.push_str(&format!(
            "- {} (on {} pages): {}\n",
            coupon.code,
            coupon.sources,
            if coupon.description.is_empty() {
                "no text"
            } else {
                coupon.description.as_str()
            }
        ));
    }
    let prompt = format!(
        "Store: {store}\n\nCodes found on coupon pages, each with the text around it:\n{list}\n\
Return a JSON object with these keys:\n\
- \"summary\": one sentence naming the code to try first and why.\n\
- \"coupons\": a list of {{\"code\", \"description\"}}. \"description\" says what the code gives, for example \"20% off orders over $50\" or \"Free shipping\", using only the text given.\n\
- \"notCodes\": codes from the list that are not coupon codes for {store}, such as a product model, a heading, a brand or a code for another store.\n\
Use only codes from the list. Do not invent codes."
    );
    let reply = tools::chat(
        app,
        current,
        &current.shopping_model,
        "You read coupon code listings. Reply with one JSON object and nothing else.",
        &prompt,
        true,
        Duration::from_secs(30),
    )
    .ok()?;
    shopping::parse_reply(&reply)
}

/// Adds descriptions from the assistant and drops entries it says are not codes, except codes in `keep`.
/// Codes it invents are ignored.
fn apply_ai(reply: &serde_json::Value, coupons: &mut Vec<Coupon>, keep: &[String]) {
    if let Some(items) = reply.get("coupons").and_then(|item| item.as_array()) {
        for item in items {
            let code = shopping::field(item, "code");
            let description = shopping::field(item, "description");
            if description.is_empty() {
                continue;
            }
            if let Some(coupon) = coupons
                .iter_mut()
                .find(|coupon| coupon.code.eq_ignore_ascii_case(&code))
            {
                coupon.description = clip(&description, 140);
                if coupon.discount.is_empty() {
                    coupon.discount = discount_badge(&coupon.description);
                }
            }
        }
    }
    if let Some(items) = reply.get("notCodes").and_then(|item| item.as_array()) {
        let dropped: Vec<&str> = items.iter().filter_map(|item| item.as_str()).collect();
        coupons.retain(|coupon| {
            coupon.origin == "store"
                || coupon.origin == "guess"
                || keep
                    .iter()
                    .any(|code| code.eq_ignore_ascii_case(&coupon.code))
                || !dropped
                    .iter()
                    .any(|code| code.trim().eq_ignore_ascii_case(&coupon.code))
        });
    }
}

#[cfg(test)]
mod tests {
    use super::{
        Found, apex_host, apply_ai, attribute_codes, build_queries, coupon_site, direct_pages,
        for_other_store, page_text, plausible, shown_url, store_label, store_names, text_codes,
        unwrap_code, usable_product,
    };
    use crate::shopping::SearchResult;

    #[test]
    fn codes_are_read_from_coupon_attributes() {
        let html = r#"<button data-code="SAVE20" data-title="20% off">Show code</button><div data-clipboard-text='FREESHIP50'></div><a data-code="save20">x</a>"#;
        let found = attribute_codes(html);
        let codes: Vec<&str> = found.iter().map(|(code, _)| code.as_str()).collect();
        assert_eq!(codes, ["SAVE20", "FREESHIP50"]);
        assert_eq!(found[0].1, "20% off");
    }

    #[test]
    fn codes_for_other_stores_are_left_out() {
        let html = r#"<h2>Katin</h2><h3>Similar Deals</h3><h1>Katin promo codes</h1>
            <button data-code="KATIN15" data-title="15% off at Katin">x</button>
            <button data-code="VIP30" data-title="30% off at Frankies Bikinis">x</button>
            <h2>Codes for Authorized Katin Resellers</h2>
            <button data-code="hobie10" data-title="10% off at Hobie Surf Shop">x</button>"#;
        let mut found = Found::default();
        found.add_page(
            "https://dealspotr.com/promo-codes/katinusa.com",
            html,
            "katinusa",
        );
        let codes: Vec<String> = found
            .into_coupons()
            .into_iter()
            .map(|coupon| coupon.code)
            .collect();
        assert_eq!(codes, ["KATIN15"]);
        assert!(!for_other_store("15% off at checkout", "katinusa"));
        assert!(!for_other_store("15% off at Checkout", "katinusa"));
        assert!(!for_other_store(
            "15% off at Katin USA (min $50)",
            "katinusa"
        ));
    }

    #[test]
    fn a_word_code_must_follow_its_keyword() {
        let text = page_text(
            "<p>TYPICAL SAVINGS with a promo code are 15%.</p><p>Use code WELCOME today.</p>",
        );
        let codes: Vec<String> = text_codes(&text)
            .into_iter()
            .map(|(code, _)| code)
            .collect();
        assert_eq!(codes, ["WELCOME"]);
    }

    #[test]
    fn base64_codes_are_decoded() {
        assert_eq!(unwrap_code("U1VSRjIw"), "SURF20");
        assert_eq!(unwrap_code("TUFLRTIw"), "MAKE20");
        assert_eq!(unwrap_code("SAVE2026"), "SAVE2026");
        assert_eq!(unwrap_code("lap8xaw7"), "lap8xaw7");
    }

    #[test]
    fn one_site_counts_once() {
        let mut found = Found::default();
        found.add_page(
            "https://dealspotr.com/promo-codes/a",
            "<p>Use code SAVE20.</p>",
            "mugshop",
        );
        found.add_page(
            "https://dealspotr.com/promo-codes/a?ref=1",
            "<p>Use code SAVE20.</p>",
            "mugshop",
        );
        assert_eq!(found.into_coupons()[0].sources, 1);
    }

    #[test]
    fn codes_are_read_from_text_near_a_coupon_word() {
        let html = "<script>var CODE = 'NOTME99';</script><p>Use code <b>MUG15</b> at checkout for 15% off.</p><p>Model ABC123 ships free.</p>";
        let text = page_text(html);
        assert!(!text.contains("NOTME99"));
        let found = text_codes(&text);
        assert_eq!(found.len(), 1);
        assert_eq!(found[0].0, "MUG15");
        assert!(found[0].1.contains("15% off"));
    }

    #[test]
    fn everyday_words_units_and_the_store_are_rejected() {
        let label = store_label("www.mugshop.test");
        assert_eq!(label, "mugshop");
        assert!(!plausible("PROMO", &label));
        assert!(!plausible("SHIPPING", &label));
        assert!(!plausible("MUGSHOP", &label));
        assert!(!plausible("128GB", &label));
        assert!(!plausible("2026", &label));
        assert!(plausible("SAVE20", &label));
        assert!(plausible("20OFF", &label));
        assert_eq!(store_label("mugshop.co.uk"), "mugshop");
    }

    #[test]
    fn a_code_on_several_pages_counts_each_page_once() {
        let mut found = Found::default();
        let snippet = SearchResult {
            title: "Mug Shop coupons".into(),
            url: "https://coupons.test/a".into(),
            snippet: "Use code SAVE20 for 20% off.".into(),
        };
        found.add_snippet(&snippet, "mugshop");
        found.add_page(
            "https://coupons.test/a",
            "<p>Use code SAVE20 today.</p>",
            "mugshop",
        );
        found.add_page(
            "https://deals.test/b",
            r#"<p>Promo code: SAVE20</p><i data-code="TEN10"></i>"#,
            "mugshop",
        );
        let coupons = found.into_coupons();
        assert_eq!(coupons.len(), 2);
        assert_eq!(coupons[0].code, "SAVE20");
        assert_eq!(coupons[0].sources, 2);
        assert_eq!(coupons[1].code, "TEN10");
    }

    #[test]
    fn the_assistant_cannot_add_codes() {
        let mut found = Found::default();
        found.add_page(
            "https://coupons.test/a",
            "<p>Use code SAVE20 or code ABC123.</p>",
            "mugshop",
        );
        let mut coupons = found.into_coupons();
        let reply = serde_json::json!({
            "coupons": [
                {"code": "SAVE20", "description": "20% off"},
                {"code": "FAKE50", "description": "50% off"}
            ],
            "notCodes": ["ABC123"]
        });
        apply_ai(&reply, &mut coupons, &[]);
        assert_eq!(coupons.len(), 1);
        assert_eq!(coupons[0].code, "SAVE20");
        assert_eq!(coupons[0].description, "20% off");

        let mut found = Found::default();
        found.add_page(
            "https://coupons.test/a",
            "<p>Use code ABC123.</p>",
            "mugshop",
        );
        let mut coupons = found.into_coupons();
        apply_ai(&reply, &mut coupons, &["abc123".into()]);
        assert_eq!(coupons.len(), 1, "a code that worked here is never dropped");
    }

    #[test]
    fn codes_from_earlier_product_searches_are_kept() {
        let mut found = Found::default();
        found.add_known(&crate::shopping::Coupon {
            code: "RAKUTEN50".into(),
            source: "https://coupons.test/katin".into(),
            description: "50% off with Rakuten".into(),
            ..crate::shopping::Coupon::default()
        });
        found.add_page(
            "https://deals.test/b",
            "<p>Promo code: RAKUTEN50</p>",
            "katinusa",
        );
        let coupons = found.into_coupons();
        assert_eq!(coupons.len(), 1);
        assert_eq!(coupons[0].sources, 2);
        assert_eq!(coupons[0].description, "50% off with Rakuten");
    }

    #[test]
    fn queries_cover_coupon_sites_and_the_product() {
        let names = store_names("mugshop.test", None);
        let queries = build_queries(&names, Some("Blue Mug"));
        assert!(
            queries.iter().all(|query| !query.contains("site:")),
            "engines ask for a check on site: searches"
        );
        assert!(queries.iter().any(|query| query.contains("slickdeals")));
        assert!(queries.iter().any(|query| query == "Blue Mug coupon"));
        assert!(build_queries(&names, None).len() >= 5);
        let direct = direct_pages("mugshop.test", "mugshop");
        assert!(direct.contains(&"https://www.retailmenot.com/view/mugshop.test".to_string()));
        assert!(direct.iter().all(|url| coupon_site(url)));
        assert_eq!(
            shown_url("https://old.reddit.com/search.json?q=mugshop%20code"),
            "https://old.reddit.com/search?q=mugshop%20code"
        );
    }

    #[test]
    fn a_checkout_subdomain_is_searched_as_the_brand() {
        assert_eq!(apex_host("checkout.alpackaraft.com"), "alpackaraft.com");
        assert_eq!(
            apex_host("checkout.shop.alpackaraft.com"),
            "alpackaraft.com"
        );
        assert_eq!(apex_host("checkout.com"), "checkout.com");
        assert_eq!(apex_host("checkout.co.uk"), "checkout.co.uk");
        assert!(!usable_product("Checkout"));
        assert!(!usable_product("Information"));
        assert!(usable_product("Blue Mug"));

        let from_title = store_names(
            "alpackaraft.com",
            Some("Information - Alpacka Raft - Checkout"),
        );
        assert_eq!(from_title[0], "Alpacka Raft");
        assert!(from_title.iter().any(|name| name == "Alpacka Rafts"));
        assert!(from_title.iter().any(|name| name == "alpackaraft"));
        let titled = build_queries(&from_title, None);
        let titled_text = titled.join("\n").to_ascii_lowercase();
        assert!(!titled_text.contains("information"));
        assert!(!titled_text.contains("checkout"));

        let from_host = store_names("checkout.alpackaraft.com", None);
        assert_eq!(from_host, ["Alpacka Rafts", "Alpacka Raft", "alpackaraft"]);
        let queries = build_queries(&from_host, None);
        let joined = queries.join("\n").to_ascii_lowercase();
        assert!(!joined.contains("checkout"));
        assert!(joined.contains("alpacka rafts"));
        assert!(joined.contains("free shipping code"));
        assert!(
            queries
                .iter()
                .all(|query| !query.contains("alpackaraft.com"))
        );

        let host = apex_host("checkout.alpackaraft.com");
        let direct = direct_pages(&host, &store_label(&host));
        assert!(direct.iter().all(|url| !url.contains("checkout.")));
        assert!(direct.iter().any(|url| url.contains("alpackaraft.com")));
    }

    #[test]
    fn json_tags_and_lowercase_explicit_codes_are_extracted() {
        let html = r#"<script id="__NEXT_DATA__" type="application/json">{"props":{"offers":[{"title":"25% off sitewide","promoCode":"SPRING25"}]}}</script>
            <p>Use code welcome10 at checkout for 10% off.</p>
            <p>Or use code SAVE today.</p>
            <code>VIP-15</code>"#;
        let mut found = Found::default();
        found.add_page("https://wethrift.com/mugshop", html, "mugshop");
        let coupons = found.into_coupons();
        let codes: Vec<String> = coupons.iter().map(|c| c.code.clone()).collect();
        assert!(codes.contains(&"SPRING25".to_string()));
        assert!(codes.contains(&"WELCOME10".to_string()));
        assert!(codes.contains(&"SAVE".to_string()));
        assert!(codes.contains(&"VIP-15".to_string()));
        let spring = coupons.iter().find(|c| c.code == "SPRING25").unwrap();
        assert_eq!(spring.discount, "25% off");
    }

    #[test]
    fn redirect_slug_matching_and_reddit_json_parsing_work() {
        assert!(super::matches_store_page(
            "https://wethrift.com/alpacka-raft",
            "<title>Alpacka Raft Promo Codes</title>",
            "alpackaraft",
            &["Alpacka Raft".into()]
        ));
        let reddit = r#"{"data":{"children":[{"data":{"title":"Alpacka Raft promo code?","selftext":"Try code PADDLE15 for 15% off.","permalink":"/r/packrafting/comments/abc/alpacka"}} ]}}"#;
        let mut found = Found::default();
        let threads = found.add_reddit_json(reddit, "alpackaraft", &["Alpacka Raft".into()]);
        assert_eq!(threads.len(), 1);
        let coupons = found.into_coupons();
        assert_eq!(coupons[0].code, "PADDLE15");
        assert_eq!(coupons[0].origin, "community");
    }

    #[test]
    fn discount_badge_and_common_guesses_work() {
        assert_eq!(super::discount_badge("Save 20% off orders"), "20% off");
        assert_eq!(super::discount_badge("$15 off $75+"), "$15 off");
        assert_eq!(
            super::discount_badge("Get free shipping today"),
            "Free shipping"
        );
        assert!(super::discount_score("20% off") > super::discount_score("Free shipping"));

        let mut coupons = Vec::new();
        super::append_common_guesses(&mut coupons, "mugshop", "mugshop.com");
        assert!(
            coupons
                .iter()
                .any(|c| c.code == "WELCOME10" && c.origin == "guess")
        );
        assert!(
            coupons
                .iter()
                .any(|c| c.code == "MUGSHOP10" && c.origin == "guess")
        );
    }
}
