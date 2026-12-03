//! Coupons and gift cards the user saved for a site, in `wallet.json`, and the reminder shown
//! when a tab opens a site that has some.

use std::collections::HashMap;
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Emitter};

use crate::{files, paths, settings, shopping, tabs};

const WALLET: &str = "wallet.json";
const CODE_MAX: usize = 64;
const NOTES_MAX: usize = 500;
const AMOUNT_MAX: f64 = 10_000_000.0;
/// A site is not reminded about again within this long, whichever tab opens it.
const PROMPT_COOLDOWN: Duration = Duration::from_secs(30 * 60);

#[derive(Debug, Clone, Serialize, Deserialize, Default, PartialEq)]
#[serde(default, rename_all = "camelCase")]
pub struct SavedCoupon {
    pub id: String,
    pub domain: String,
    pub code: String,
    pub notes: String,
    pub added_at: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default, PartialEq)]
#[serde(default, rename_all = "camelCase")]
pub struct SavedGiftCard {
    pub id: String,
    pub domain: String,
    pub amount: f64,
    /// ISO code such as `USD`. Empty uses the locale's currency in the UI.
    pub currency: String,
    pub notes: String,
    pub added_at: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default, PartialEq)]
#[serde(default, rename_all = "camelCase")]
pub struct Wallet {
    pub coupons: Vec<SavedCoupon>,
    pub gift_cards: Vec<SavedGiftCard>,
    /// Sites the reminder skips. A muted site also mutes its subdomains.
    pub muted_domains: Vec<String>,
}

#[derive(Debug, Clone, Deserialize, Default)]
#[serde(default, rename_all = "camelCase")]
pub struct WalletCouponInput {
    /// Set to edit a saved coupon.
    pub id: Option<String>,
    pub domain: String,
    pub code: String,
    pub notes: String,
}

#[derive(Debug, Clone, Deserialize, Default)]
#[serde(default, rename_all = "camelCase")]
pub struct WalletGiftCardInput {
    /// Set to edit a saved gift card.
    pub id: Option<String>,
    pub domain: String,
    pub amount: f64,
    pub currency: String,
    pub notes: String,
}

/// Lowercase host without `www.` from an address or a bare host. None when it is not a site.
pub fn normalize_domain(raw: &str) -> Option<String> {
    let raw = raw.trim();
    if raw.is_empty() {
        return None;
    }
    let host = if raw.contains("://") {
        shopping::store_host(raw)?
    } else {
        shopping::store_host(&format!("https://{raw}"))?
    };
    let host = host.trim_end_matches('.').to_string();
    let valid = host.contains('.')
        && !host.starts_with('.')
        && !host.contains("..")
        && host.chars().all(|character| {
            character.is_ascii_alphanumeric() || character == '-' || character == '.'
        });
    valid.then_some(host)
}

/// `host` is the saved site or one of its subdomains.
pub fn matches(saved: &str, host: &str) -> bool {
    !saved.is_empty() && (host == saved || host.ends_with(&format!(".{saved}")))
}

pub fn is_muted(wallet: &Wallet, host: &str) -> bool {
    wallet
        .muted_domains
        .iter()
        .any(|muted| matches(muted, host))
}

/// Saved items for the page host `host`.
pub fn for_host(wallet: &Wallet, host: &str) -> Wallet {
    Wallet {
        coupons: wallet
            .coupons
            .iter()
            .filter(|coupon| matches(&coupon.domain, host))
            .cloned()
            .collect(),
        gift_cards: wallet
            .gift_cards
            .iter()
            .filter(|card| matches(&card.domain, host))
            .cloned()
            .collect(),
        muted_domains: wallet
            .muted_domains
            .iter()
            .filter(|muted| matches(muted, host))
            .cloned()
            .collect(),
    }
}

/// The broadest saved site that covers `host`, so muting it covers every match.
fn prompt_domain(wallet: &Wallet, host: &str) -> Option<String> {
    wallet
        .coupons
        .iter()
        .map(|coupon| coupon.domain.as_str())
        .chain(wallet.gift_cards.iter().map(|card| card.domain.as_str()))
        .filter(|domain| matches(domain, host))
        .min_by_key(|domain| domain.len())
        .map(str::to_string)
}

pub fn list(app: &AppHandle) -> Wallet {
    let path = paths::data_file(app, WALLET);
    let mut wallet: Wallet = files::read_json(&path);
    let mut copy = wallet.clone();
    if migrate(&mut copy) {
        match files::update_json(&path, |stored: &mut Wallet| {
            migrate(stored);
            stored.clone()
        }) {
            Ok(saved) => wallet = saved,
            Err(error) => {
                eprintln!("wallet: {error}");
                wallet = copy;
            }
        }
    }
    wallet
}

pub fn save_coupon(app: &AppHandle, input: WalletCouponInput) -> Result<Wallet, String> {
    change(app, |wallet| apply_coupon(wallet, input, now_ms()))
}

pub fn save_gift_card(app: &AppHandle, input: WalletGiftCardInput) -> Result<Wallet, String> {
    change(app, |wallet| apply_gift_card(wallet, input, now_ms()))
}

pub fn delete_item(app: &AppHandle, id: &str) -> Result<Wallet, String> {
    change(app, |wallet| {
        let before = wallet.coupons.len() + wallet.gift_cards.len();
        wallet.coupons.retain(|coupon| coupon.id != id);
        wallet.gift_cards.retain(|card| card.id != id);
        if wallet.coupons.len() + wallet.gift_cards.len() == before {
            return Err("That item is no longer saved.".into());
        }
        Ok(())
    })
}

pub fn set_muted(app: &AppHandle, domain: &str, muted: bool) -> Result<Wallet, String> {
    let domain = normalize_domain(domain).ok_or("Enter a site such as shop.com.")?;
    change(app, |wallet| {
        apply_muted(wallet, &domain, muted);
        Ok(())
    })
}

fn apply_muted(wallet: &mut Wallet, domain: &str, muted: bool) {
    if muted {
        if !wallet.muted_domains.iter().any(|kept| kept == domain) {
            wallet.muted_domains.push(domain.to_string());
        }
    } else {
        // Unmuting a site also clears a broader mute that covered it.
        wallet
            .muted_domains
            .retain(|kept| !matches(kept, domain) && !matches(domain, kept));
    }
}

/// Reads, changes and saves the wallet under its lock, then announces the new snapshot.
/// A rejected change leaves the file as it was.
fn change(
    app: &AppHandle,
    edit: impl FnOnce(&mut Wallet) -> Result<(), String>,
) -> Result<Wallet, String> {
    let path = paths::data_file(app, WALLET);
    let wallet = files::update_json(&path, |wallet: &mut Wallet| {
        migrate(wallet);
        let before = wallet.clone();
        match edit(wallet) {
            Ok(()) => Ok(wallet.clone()),
            Err(error) => {
                *wallet = before;
                Err(error)
            }
        }
    })??;
    let _ = app.emit("wallet-changed", &wallet);
    Ok(wallet)
}

fn clean_notes(notes: &str) -> String {
    notes.trim().chars().take(NOTES_MAX).collect()
}

fn apply_coupon(wallet: &mut Wallet, input: WalletCouponInput, now: u64) -> Result<(), String> {
    let domain = normalize_domain(&input.domain).ok_or("Enter a site such as shop.com.")?;
    let code = input.code.trim().to_string();
    if code.is_empty() {
        return Err("Enter a coupon code.".into());
    }
    if code.chars().any(char::is_whitespace) {
        return Err("A coupon code can't contain spaces.".into());
    }
    if code.chars().count() > CODE_MAX {
        return Err(format!(
            "A coupon code can be at most {CODE_MAX} characters."
        ));
    }
    let editing = input.id.filter(|id| !id.is_empty());
    let duplicate = wallet.coupons.iter().any(|coupon| {
        coupon.domain == domain
            && coupon.code.eq_ignore_ascii_case(&code)
            && editing.as_deref() != Some(coupon.id.as_str())
    });
    if duplicate {
        return Err(format!("That code is already saved for {domain}."));
    }
    let notes = clean_notes(&input.notes);
    match editing {
        Some(id) => {
            let coupon = wallet
                .coupons
                .iter_mut()
                .find(|coupon| coupon.id == id)
                .ok_or("That coupon is no longer saved.")?;
            coupon.domain = domain;
            coupon.code = code;
            coupon.notes = notes;
        }
        None => wallet.coupons.insert(
            0,
            SavedCoupon {
                id: new_id(),
                domain,
                code,
                notes,
                added_at: now,
            },
        ),
    }
    Ok(())
}

fn apply_gift_card(
    wallet: &mut Wallet,
    input: WalletGiftCardInput,
    now: u64,
) -> Result<(), String> {
    let domain = normalize_domain(&input.domain).ok_or("Enter a site such as shop.com.")?;
    if !input.amount.is_finite() || input.amount <= 0.0 || input.amount >= AMOUNT_MAX {
        return Err("Enter an amount above zero.".into());
    }
    let amount = (input.amount * 100.0).round() / 100.0;
    let currency = input.currency.trim().to_ascii_uppercase();
    if !currency.is_empty()
        && (currency.len() != 3
            || !currency
                .chars()
                .all(|character| character.is_ascii_alphabetic()))
    {
        return Err("Use a 3-letter currency code, for example USD.".into());
    }
    let notes = clean_notes(&input.notes);
    match input.id.filter(|id| !id.is_empty()) {
        Some(id) => {
            let card = wallet
                .gift_cards
                .iter_mut()
                .find(|card| card.id == id)
                .ok_or("That gift card is no longer saved.")?;
            card.domain = domain;
            card.amount = amount;
            card.currency = currency;
            card.notes = notes;
        }
        None => wallet.gift_cards.insert(
            0,
            SavedGiftCard {
                id: new_id(),
                domain,
                amount,
                currency,
                notes,
                added_at: now,
            },
        ),
    }
    Ok(())
}

/// Fills missing ids and dates and drops entries without a usable site. Returns true when
/// anything changed, so a current file is never rewritten.
fn migrate(wallet: &mut Wallet) -> bool {
    let mut changed = false;
    let before = wallet.coupons.len();
    wallet.coupons.retain_mut(|coupon| {
        let Some(domain) = normalize_domain(&coupon.domain) else {
            return false;
        };
        let code = coupon.code.trim();
        if code.is_empty() {
            return false;
        }
        if coupon.domain != domain || coupon.code != code {
            coupon.code = code.to_string();
            coupon.domain = domain;
            changed = true;
        }
        if coupon.id.is_empty() {
            coupon.id = new_id();
            changed = true;
        }
        true
    });
    changed |= wallet.coupons.len() != before;

    let before = wallet.gift_cards.len();
    wallet.gift_cards.retain_mut(|card| {
        let Some(domain) = normalize_domain(&card.domain) else {
            return false;
        };
        if !card.amount.is_finite() || card.amount <= 0.0 {
            return false;
        }
        if card.domain != domain {
            card.domain = domain;
            changed = true;
        }
        if card.id.is_empty() {
            card.id = new_id();
            changed = true;
        }
        true
    });
    changed |= wallet.gift_cards.len() != before;

    let mut muted: Vec<String> = Vec::new();
    for domain in &wallet.muted_domains {
        if let Some(domain) = normalize_domain(domain)
            && !muted.contains(&domain)
        {
            muted.push(domain);
        }
    }
    if muted != wallet.muted_domains {
        wallet.muted_domains = muted;
        changed = true;
    }
    changed
}

/// Which site each tab was last reminded about, and when each site was last reminded about.
#[derive(Default)]
struct PromptMemory {
    by_tab: HashMap<u32, String>,
    at: HashMap<String, Instant>,
}

impl PromptMemory {
    fn allows(&self, tab: u32, domain: &str, now: Instant) -> bool {
        if self.by_tab.get(&tab).is_some_and(|kept| kept == domain) {
            return false;
        }
        !self
            .at
            .get(domain)
            .is_some_and(|at| now.duration_since(*at) < PROMPT_COOLDOWN)
    }

    fn record(&mut self, tab: u32, domain: &str, now: Instant) {
        self.by_tab.insert(tab, domain.to_string());
        self.at.insert(domain.to_string(), now);
    }

    /// The tab left the site, so coming back may remind again once the cooldown has passed.
    fn left(&mut self, tab: u32) {
        self.by_tab.remove(&tab);
    }
}

fn memory() -> &'static Mutex<PromptMemory> {
    static MEMORY: OnceLock<Mutex<PromptMemory>> = OnceLock::new();
    MEMORY.get_or_init(Default::default)
}

/// Called when a page finishes loading. The check and the popup run off the main thread.
pub fn on_navigated(app: &AppHandle, tab: u32) {
    let app = app.clone();
    std::thread::spawn(move || {
        if let Err(error) = remind(&app, tab) {
            eprintln!("wallet reminder: {error}");
        }
    });
}

fn remind(app: &AppHandle, tab: u32) -> Result<(), String> {
    let url = tabs::tab_page_url(app, tab).unwrap_or_default();
    let host = shopping::store_host(&url);
    let wallet = list(app);
    let domain = host
        .as_deref()
        .filter(|host| !is_muted(&wallet, host))
        .and_then(|host| prompt_domain(&wallet, host));
    let (Some(host), Some(domain)) = (host, domain) else {
        if let Ok(mut memory) = memory().lock() {
            memory.left(tab);
        }
        return Ok(());
    };
    if !settings::get(app).shopping_saved_prompt {
        return Ok(());
    }
    let now = Instant::now();
    if !memory()
        .lock()
        .map_err(|error| error.to_string())?
        .allows(tab, &domain, now)
    {
        return Ok(());
    }
    if tabs::show_wallet_prompt(app, tab, &prompt_params(tab, &host, &domain), false)? {
        memory()
            .lock()
            .map_err(|error| error.to_string())?
            .record(tab, &domain, now);
    }
    Ok(())
}

/// Shows the reminder for the page in `tab` now, ignoring the setting, mutes and the cooldown.
pub fn show_prompt(app: &AppHandle, tab: u32) -> Result<(), String> {
    let url = tabs::tab_page_url(app, tab).unwrap_or_default();
    let host = shopping::store_host(&url).ok_or("Open a site to preview its reminder.")?;
    let domain = prompt_domain(&list(app), &host).ok_or("Nothing is saved for this site yet.")?;
    tabs::show_wallet_prompt(app, tab, &prompt_params(tab, &host, &domain), true).map(|_| ())
}

fn prompt_params(tab: u32, host: &str, domain: &str) -> String {
    url::form_urlencoded::Serializer::new(String::new())
        .append_pair("id", &tab.to_string())
        .append_pair("host", host)
        .append_pair("domain", domain)
        .finish()
}

fn new_id() -> String {
    use rand::RngCore;
    let mut bytes = [0u8; 8];
    rand::thread_rng().fill_bytes(&mut bytes);
    bytes.iter().map(|byte| format!("{byte:02x}")).collect()
}

fn now_ms() -> u64 {
    shopping::now_ms()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn coupon(domain: &str, code: &str) -> WalletCouponInput {
        WalletCouponInput {
            id: None,
            domain: domain.into(),
            code: code.into(),
            notes: String::new(),
        }
    }

    #[test]
    fn an_old_or_partial_file_still_loads() {
        let wallet: Wallet =
            serde_json::from_str(r#"{"coupons":[{"domain":"shop.com","code":"SAVE10"}]}"#)
                .expect("partial file");
        assert_eq!(wallet.coupons[0].code, "SAVE10");
        assert!(wallet.gift_cards.is_empty());
        assert!(wallet.muted_domains.is_empty());
        let empty: Wallet = serde_json::from_str("{}").expect("empty file");
        assert_eq!(empty, Wallet::default());
    }

    #[test]
    fn domains_are_normalized_and_subdomains_match() {
        assert_eq!(
            normalize_domain("https://WWW.Shop.com/cart?x=1").as_deref(),
            Some("shop.com")
        );
        assert_eq!(
            normalize_domain(" shop.com/path ").as_deref(),
            Some("shop.com")
        );
        assert_eq!(
            normalize_domain("checkout.shop.co.uk").as_deref(),
            Some("checkout.shop.co.uk")
        );
        assert_eq!(normalize_domain("localhost"), None);
        assert_eq!(normalize_domain("ftp://shop.com"), None);
        assert_eq!(normalize_domain(""), None);
        assert!(matches("shop.com", "shop.com"));
        assert!(matches("shop.com", "checkout.shop.com"));
        assert!(!matches("shop.com", "myshop.com"));
        assert!(!matches("checkout.shop.com", "shop.com"));
    }

    #[test]
    fn a_duplicate_code_is_rejected_but_editing_it_is_not() {
        let mut wallet = Wallet::default();
        apply_coupon(&mut wallet, coupon("shop.com", "SAVE10"), 1).expect("first");
        let error = apply_coupon(&mut wallet, coupon("www.shop.com", "save10"), 2).unwrap_err();
        assert!(error.contains("already saved for shop.com"));
        apply_coupon(&mut wallet, coupon("other.com", "SAVE10"), 3).expect("other site");
        assert!(apply_coupon(&mut wallet, coupon("shop.com", "SAVE 10"), 4).is_err());

        let id = wallet.coupons[1].id.clone();
        let edit = WalletCouponInput {
            id: Some(id.clone()),
            notes: "  20% off shoes ".into(),
            ..coupon("shop.com", "SAVE10")
        };
        apply_coupon(&mut wallet, edit, 9).expect("edit");
        let edited = wallet
            .coupons
            .iter()
            .find(|coupon| coupon.id == id)
            .unwrap();
        assert_eq!(edited.notes, "20% off shoes");
        assert_eq!(edited.added_at, 1);
    }

    #[test]
    fn gift_card_amounts_are_checked_and_rounded() {
        let mut wallet = Wallet::default();
        let card = |amount: f64, currency: &str| WalletGiftCardInput {
            domain: "shop.com".into(),
            amount,
            currency: currency.into(),
            ..WalletGiftCardInput::default()
        };
        assert!(apply_gift_card(&mut wallet, card(0.0, ""), 1).is_err());
        assert!(apply_gift_card(&mut wallet, card(-5.0, ""), 1).is_err());
        assert!(apply_gift_card(&mut wallet, card(f64::NAN, ""), 1).is_err());
        assert!(apply_gift_card(&mut wallet, card(25.0, "dollars"), 1).is_err());
        apply_gift_card(&mut wallet, card(25.555, "usd"), 1).expect("card");
        assert_eq!(wallet.gift_cards[0].amount, 25.56);
        assert_eq!(wallet.gift_cards[0].currency, "USD");
    }

    #[test]
    fn migration_fills_ids_once_and_drops_broken_entries() {
        let mut wallet: Wallet = serde_json::from_str(
            r#"{"coupons":[{"domain":"WWW.Shop.com","code":"SAVE10"},{"domain":"","code":"X"}],
                "giftCards":[{"domain":"shop.com","amount":0},{"domain":"shop.com","amount":10}],
                "mutedDomains":["shop.com","Shop.com","nope"]}"#,
        )
        .expect("file");
        assert!(migrate(&mut wallet));
        assert_eq!(wallet.coupons.len(), 1);
        assert_eq!(wallet.coupons[0].domain, "shop.com");
        assert!(!wallet.coupons[0].id.is_empty());
        assert_eq!(wallet.gift_cards.len(), 1);
        assert_eq!(wallet.muted_domains, vec!["shop.com".to_string()]);
        assert!(!migrate(&mut wallet));
    }

    #[test]
    fn the_reminder_picks_the_broadest_site_and_respects_mutes() {
        let mut wallet = Wallet::default();
        apply_coupon(&mut wallet, coupon("checkout.shop.com", "A1B2"), 1).unwrap();
        apply_coupon(&mut wallet, coupon("shop.com", "SAVE10"), 1).unwrap();
        assert_eq!(
            prompt_domain(&wallet, "checkout.shop.com").as_deref(),
            Some("shop.com")
        );
        assert_eq!(prompt_domain(&wallet, "other.com"), None);
        assert_eq!(for_host(&wallet, "shop.com").coupons.len(), 1);
        assert_eq!(for_host(&wallet, "checkout.shop.com").coupons.len(), 2);
        apply_muted(&mut wallet, "shop.com", true);
        assert!(is_muted(&wallet, "checkout.shop.com"));
        apply_muted(&mut wallet, "checkout.shop.com", false);
        assert!(!is_muted(&wallet, "shop.com"));
    }

    #[test]
    fn a_site_reminds_once_per_tab_visit_and_once_per_cooldown() {
        let mut memory = PromptMemory::default();
        let start = Instant::now();
        assert!(memory.allows(1, "shop.com", start));
        memory.record(1, "shop.com", start);
        assert!(!memory.allows(1, "shop.com", start + Duration::from_secs(3600)));
        assert!(!memory.allows(2, "shop.com", start + Duration::from_secs(60)));
        assert!(memory.allows(2, "shop.com", start + PROMPT_COOLDOWN));
        memory.left(1);
        assert!(!memory.allows(1, "shop.com", start + Duration::from_secs(60)));
        assert!(memory.allows(1, "shop.com", start + PROMPT_COOLDOWN));
    }
}
