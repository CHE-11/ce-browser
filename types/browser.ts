/** Timing pairs contain age at dispatch and duration, both in microseconds. */
export type StartupSample = {
  counters: [commits: number, ipc: number, tasks: number, blockedUs: number, maxInputUs: number, bookmarksUs: number];
  frames: [number, number][];
  inputs: [number, number][];
  pointers: [number, number][];
};

export type TabInfo = {
  id: number;
  /** Display URL. Internal pages use `ce://<page>`. */
  url: string;
  title: string;
  favicon: string | null;
  pinned: boolean;
  loading: boolean;
  canGoBack: boolean;
  canGoForward: boolean;
  zoom: number;
  /** False for restored tabs whose page has not been loaded yet. */
  loaded: boolean;
  /** Browser window that shows this tab. The first window is `main`. */
  window: string;
  /** The page is playing sound. */
  audible: boolean;
  /** Muted by the user. Background muting from settings does not set this. */
  muted: boolean;
  /** The page is suspended until the tab is shown again. */
  sleeping: boolean;
  groupId: number | null;
  workspace: string;
  /** Seconds between automatic reloads. Zero is off. */
  refreshSecs: number;
  /** Compare the page text before each reload and mark the tab when it differs. */
  watchChanges: boolean;
  /** The watched page changed since this tab was last selected. */
  changed: boolean;
  /** An InPrivate tab. It is not saved and it is left out of history. */
  ephemeral: boolean;
  /** Page errors since the last navigation. */
  errors: number;
  /** A site notification arrived since this tab was last selected. */
  notified: boolean;
  /** The page stopped answering. Cleared on the next navigation, or once it recovers. */
  unresponsive: boolean;
  /** `#rrggbb` from the site's theme color or favicon. */
  accent: string | null;
  /** Registrable domain of an http(s) page, such as `example.co.uk`. Empty for other pages. */
  site: string;
  /** When the tab was last selected, in milliseconds since 1970. Zero until it is shown. */
  lastActive: number;
  /** Load progress from 0 to 100. */
  progress: number;
  /** Why the page can't be shown. The browser UI draws this in place of the page. */
  failure: TabFailure | null;
  /** Bytes the page used just before it went to sleep. Zero while awake or when unknown. */
  sleepSaved: number;
};

/** One tab's place in a strip, in screen CSS pixels along the strip axis. */
export type TabStripSlot = {
  /** Strip index, the way `moveTab` counts it. */
  index: number;
  start: number;
  end: number;
};

/** Where a window's tab strip is on screen, so a dragged tab can land on it. */
export type TabStripLayout = {
  /** `x` for the top strip, `y` for the sidebar. */
  axis: "x" | "y";
  x: number;
  y: number;
  width: number;
  height: number;
  slots: TabStripSlot[];
};

/** Pointer position while a tab is dragged, in screen CSS pixels. `id` is null when the drag ends. */
export type TabDragHover = {
  id: number | null;
  x: number;
  y: number;
  /** Later events replace earlier ones. */
  token: number;
};

export type TabFailureKind = "crashed" | "offline" | "dns" | "certificate" | "timeout" | "refused" | "other";

export type TabFailure = {
  kind: TabFailureKind;
  /** Address that failed, so Retry can load it again. */
  url: string;
  /** WebView2 error name, for example `HOST_NAME_NOT_RESOLVED`. */
  code: string;
  /** Extra text, such as the certificate issuer and expiry. */
  detail: string;
};

/** One tab as it was when it closed. */
export type ClosedTab = {
  url: string;
  title: string;
  favicon: string | null;
  pinned: boolean;
  index: number;
  window: string;
  workspace: string;
};

export type ClosedGroup = {
  name: string;
  color: TabGroupColor;
  container: string;
};

/** A closed tab, a closed group, or tabs closed together. Restored as one. */
export type ClosedEntry = {
  id: number;
  /** Milliseconds since 1970. */
  closedAt: number;
  kind: "tab" | "group" | "batch";
  group: ClosedGroup | null;
  tabs: ClosedTab[];
};

export type SplitView = {
  left: number;
  right: number;
  /** Share of the page area the left tab takes, 0.2 to 0.8. */
  ratio: number;
};

export type DevtoolsDock = {
  /** Share of the page area the pages keep. Either panel can shrink to 10% of the window width. */
  ratio: number;
  /** The column is on screen. Fullscreen keeps the dock open with this false. */
  visible: boolean;
};

export type PageViewport = {
  /** CSS pixels. The page view is this size. */
  width: number;
  height: number;
  /** Black cutout over the top of the page. */
  cutout: boolean;
  /** Home indicator along the bottom of the page. */
  homeBar: boolean;
  /** Installed standalone web app. The page extends under the status bar and home indicator. */
  installed: boolean;
  /** An iOS keyboard slides up over the page when a text field is focused, and its keys type into that field. */
  keyboard: boolean;
};

export type WindowTabs = {
  label: string;
  activeId: number | null;
  fullscreen: boolean;
  workspace: string;
  split: SplitView | null;
  /** Docked page inspector. Null until the user opens it. */
  devtools: DevtoolsDock | null;
  /** Address of the open peek, if any. */
  peekUrl: string | null;
  /** Fixed CSS size of the tab that has DevTools open. Null on every other tab. */
  viewport: PageViewport | null;
  /** The scripting panel is in the dock, including while its rail is collapsed. */
  scriptingPanel: boolean;
  /** The shopping panel is in the dock, including while its rail is collapsed. */
  shoppingPanel: boolean;
  /** First extension id in the dock. Empty when no extension panel is open. */
  hostPanel: string;
  /** Sum of the docked columns, in CSS pixels. Zero when the dock is closed. */
  sidePanelWidth: number;
  /** `left` or `right` when every open column shares that side. Empty when the dock is closed or split across both sides. */
  sidePanelEdge: "" | "left" | "right";
  /** Open panels, nearest to the page first within each edge. */
  sidePanels: SidePanelInfo[];
};

/** One docked panel. `width` is the expanded column; a collapsed panel is a rail. */
export type SidePanelInfo = {
  id: string;
  title: string;
  edge: "left" | "right";
  width: number;
  collapsed: boolean;
  extensionId: string;
  resizable: boolean;
  /** Open on every tab in the window, including tabs opened later. */
  pinned: boolean;
  /** The panel's document has finished its initial load and is ready on screen. */
  loaded: boolean;
};

export type RewriteRule = {
  id: number;
  enabled: boolean;
  contains: string;
  action: "block" | "redirect" | "file";
  target: string;
};

export type ExternalBrowser = {
  id: string;
  name: string;
};

export type SiteCookie = {
  name: string;
  value: string;
  domain: string;
  path: string;
};

export type ReadingStats = {
  words: number;
  minutes: number;
  ease: number;
};

/** Live adapter throughput. Rates are bytes per second for the whole adapter. */
export type NetworkSpeed = {
  online: boolean;
  name: string;
  kind: "wifi" | "ethernet" | "other" | "offline";
  downBps: number;
  upBps: number;
  /** Negotiated link speed, bits per second. Zero when unknown. */
  linkBps: number;
  /** Wi-Fi signal 0–100. Null on a wired link. */
  signal: number | null;
  /** Round trip to the default gateway, milliseconds. Null until a probe lands. */
  rttMs: number | null;
  /** Round trip to 1.1.1.1, milliseconds. Null until a probe lands. */
  pingMs: number | null;
  /** Mean gap between consecutive public pings, milliseconds. Null until two land. */
  jitterMs: number | null;
  /** IPv4 of the connected adapter, or IPv6 when it has no IPv4. */
  ipAddress: string | null;
  /** Address a public server sees for this connection. */
  externalIp: string | null;
};

export type SpeedTestPhase = "latency" | "download" | "upload";

export type SpeedTestProgress = {
  phase: SpeedTestPhase;
  bytes: number;
  /** Bytes per second for the phase in progress. */
  bps: number;
};

/** Finished capacity test. Rates are bytes per second. */
export type SpeedTestResult = {
  downBps: number;
  upBps: number;
  latencyMs: number | null;
  /** Unix milliseconds when the test finished. */
  at: number;
};

export type AiProviderId = "openai" | "claude" | "custom" | "local";

export type AiProviderSlot = {
  endpoint: string;
  model: string;
  /** `low`, `medium`, or `high`. Empty keeps the provider default. */
  thinking: string;
};

export type AiProviders = {
  openai: AiProviderSlot;
  claude: AiProviderSlot;
  custom: AiProviderSlot;
  local: AiProviderSlot;
};

/** Whether a provider key is saved. The key itself never crosses the bridge. */
export type AiKeyStatus = {
  approvedOrigin: string | null;
  hasKey: boolean;
  /** Last four characters, when a saved key could be read. */
  hint: string;
  /** A matching environment variable is set and no saved key is in use. */
  fromEnv: boolean;
  /** Ciphertext is present but this Windows user cannot read it. */
  unreadable: boolean;
};

export type PricePoint = {
  at: number;
  price: number;
  currency: string;
  availability: string;
};

export type ProductPrice = {
  id: string;
  url: string;
  title: string;
  price: number;
  currency: string;
  availability: string;
  imageUrl: string;
  store: string;
  trackedAt: number;
  lastCheckedAt: number;
  lastError: string;
  /** `fetch` or `tab` when the last check succeeded. */
  lastMethod: string;
  targetPrice: number | null;
  alertOnDrop: boolean;
  alertBelowTarget: boolean;
  alertBackInStock: boolean;
  alertDropArmed: boolean;
  alertTargetArmed: boolean;
  alertStockArmed: boolean;
  checkIntervalHours: number;
  paused: boolean;
  note: string;
  tags: string[];
  listPrice: number | null;
  history: PricePoint[];
  previousPrice: number | null;
  previousAvailability: string;
  dropped: boolean;
  stockChanged: boolean;
};

export type PriceCheckProgress = {
  checked: number;
  total: number;
  done: boolean;
};

/** A coupon code the user saved for a site. `domain` also covers its subdomains. */
export type SavedCoupon = {
  id: string;
  domain: string;
  code: string;
  notes: string;
  /** Milliseconds since the Unix epoch. */
  addedAt: number;
};

/** A gift card balance the user saved for a site. */
export type SavedGiftCard = {
  id: string;
  domain: string;
  amount: number;
  /** ISO code such as `USD`. Empty uses the locale's currency. */
  currency: string;
  notes: string;
  /** Milliseconds since the Unix epoch. */
  addedAt: number;
};

/** Every saved coupon and gift card, and the sites whose reminder is muted. */
export type Wallet = {
  coupons: SavedCoupon[];
  giftCards: SavedGiftCard[];
  mutedDomains: string[];
};

/** Adds a coupon, or edits the one with `id`. */
export type WalletCouponInput = {
  id?: string | null;
  domain: string;
  code: string;
  notes: string;
};

/** Adds a gift card, or edits the one with `id`. */
export type WalletGiftCardInput = {
  id?: string | null;
  domain: string;
  amount: number;
  currency: string;
  notes: string;
};

export type TrackedPricePatch = {
  id: string;
  targetPrice?: number | null;
  clearTarget?: boolean;
  alertOnDrop?: boolean;
  alertBelowTarget?: boolean;
  alertBackInStock?: boolean;
  checkIntervalHours?: number;
  paused?: boolean;
  note?: string;
  tags?: string[];
};

export type SearchResult = {
  title: string;
  url: string;
  snippet: string;
};

export type Coupon = {
  code: string;
  description: string;
  /** Search result that shows the code. */
  source: string;
  expiry: string;
  triedAt: number;
  worked: boolean;
  failed: boolean;
  /** How many pages list this code. */
  sources: number;
  /** Amount taken off the order total when the code was tried on the page. */
  saving: number | null;
  currency: string;
  /** When the code was last applied on the page by `tryCoupons`. */
  testedAt: number;
  /** Where the code came from: `store`, `site`, `community`, `guess`, or empty. */
  origin?: string;
  /** Parsed short discount label such as `20% off` or `Free shipping`. */
  discount?: string;
  /** Accepted by checkout even if subtotal did not drop. */
  accepted?: boolean;
};

/** Store-wide coupon search from web results and coupon pages. */
export type CouponSearch = {
  /** Host of the store, without `www.`. */
  store: string;
  /** Worked codes first, failed codes last. */
  coupons: Coupon[];
  sources: SearchResult[];
  summary: string;
  aiAvailable: boolean;
  checkedAt: number;
  cached: boolean;
  /** Pages read, and which engines were skipped. */
  searchNote: string;
  /** Coupon pages opened and read in full. */
  pagesRead: number;
};

export type CouponSearchStage = "searching" | "reading" | "describing" | "done" | "error";

/** One step of `findCoupons`, sent as `coupon-search-progress`. */
export type CouponSearchProgress = {
  tabId: number;
  store: string;
  stage: CouponSearchStage;
  message: string;
  /** Steps finished so far, out of `steps`. */
  step: number;
  steps: number;
  /** Engine that answered, or the host of the page being read. */
  source: string;
  /** `ok`, `empty` or `blocked` for a finished step. Empty while the step runs. */
  outcome: "" | "ok" | "empty" | "blocked";
  /** Codes found so far. */
  codes: number;
  /** Search results kept so far. */
  results: number;
  /** Web search run for this step. Empty for a page read. */
  query: string;
  /** Page opened for this step. Empty for a web search. */
  pageUrl: string;
  /** Addresses kept from this search step. */
  resultUrls: string[];
  /** Snapshot of top coupons found so far for live streaming. */
  foundCoupons?: Coupon[];
};

export type CouponTryStatus = "trying" | "worked" | "accepted" | "failed" | "done" | "cancelled" | "error";

/** One step of `tryCoupons`, sent as `coupon-try-progress`. */
export type CouponTryProgress = {
  tabId: number;
  /** Zero-based position of `code` in the run. */
  index: number;
  total: number;
  code: string;
  status: CouponTryStatus;
  saving: number | null;
  bestCode: string;
  bestSaving: number | null;
  currency: string;
  message: string;
};

export type CouponField = {
  /** A coupon field, or a link that opens one, is on the page. */
  found: boolean;
  total: number | null;
  currency: string;
};

export type Offer = {
  store: string;
  price: number | null;
  currency: string;
  url: string;
  note: string;
  verified: boolean;
  variantMismatch: boolean;
  shipping: string;
  /** Product image from the other page. Empty until that page is read. */
  imageUrl: string;
  /** The confirmed price is under the tracked price. */
  lower: boolean;
  /** Title read from the offer page or aggregator listing. */
  title?: string;
  /** Availability string such as `InStock` or `OutOfStock`. */
  availability?: string;
  /** Condition such as `new`, `refurbished`, `open_box`, or `used`. */
  condition?: string;
  /** Explicit numeric shipping cost when available (`0.0` for free shipping). */
  shippingCost?: number | null;
  /** True when the offer page reports out of stock. */
  outOfStock?: boolean;
};

export type ShoppingDeals = {
  /** Price read from the page, when it has structured product data. */
  product: ProductPrice | null;
  /** Product name that was searched for. */
  query: string;
  /** Host of the current store, without `www.`. */
  store: string;
  summary: string;
  coupons: Coupon[];
  /** Confirmed prices elsewhere, cheapest first. */
  offers: Offer[];
  sources: SearchResult[];
  aiAvailable: boolean;
  checkedAt: number;
  cached: boolean;
  /** Canonical product key shared with price tracking. */
  key: string;
  /** Which identifier was searched, and which engines were skipped. */
  searchNote: string;
  /** Store pages opened to confirm a price. */
  pagesRead: number;
};

export type DealSearchStage = "planning" | "searching" | "matching" | "reading" | "done" | "error";

/** A similar product from another brand or model, read from its store page. */
export type Dupe = {
  title: string;
  store: string;
  price: number | null;
  currency: string;
  url: string;
  /** Product image from the store page. May be relative to `url`. */
  imageUrl: string;
  shipping: string;
  /** Why it is similar, when the assistant picked it. */
  note: string;
  /** Share of the product's name words found in this title, 0 to 100. */
  similarity: number;
  /** The price is under the price of the product on the open page. */
  cheaper: boolean;
};

/** Result of `findDupes`: similar products at their own prices. */
export type ShoppingDupes = {
  product: ProductPrice | null;
  query: string;
  store: string;
  summary: string;
  /** Cheapest first. */
  dupes: Dupe[];
  sources: SearchResult[];
  aiAvailable: boolean;
  checkedAt: number;
  cached: boolean;
  key: string;
  searchNote: string;
  pagesRead: number;
};

/** One step of `findDeals`, `findDealsForProduct` or `findDupes`, sent as `deal-search-progress`. */
export type DealSearchProgress = {
  kind: "prices" | "dupes";
  /** Page whose product is being compared. */
  url: string;
  store: string;
  stage: DealSearchStage;
  message: string;
  /** Steps finished so far, out of `steps`. */
  step: number;
  steps: number;
  /** Engine that answered, or the host of the page being read. */
  source: string;
  /** `ok`, `empty` or `blocked` for a finished step. Empty while the step runs. */
  outcome: "" | "ok" | "empty" | "blocked";
  /** Search results kept so far. */
  results: number;
  /** Prices confirmed on other stores' pages so far. */
  prices: number;
  /** Confirmed prices under the price on this page. */
  lower: number;
  bestPrice: number | null;
  currency: string;
  /** Live confirmed offers discovered so far. */
  offers?: Offer[];
};

export type StoragePair = {
  key: string;
  value: string;
};

/** Result of clearing a site's cookies, storage and service workers. */
export type SiteDataCleared = {
  /** Registrable domain whose data was removed, such as `example.com`. */
  site: string;
  cookies: number;
};

export type TabGroupColor = "grey" | "blue" | "red" | "yellow" | "green" | "pink" | "purple" | "cyan" | "orange";

export type TabGroup = {
  id: number;
  name: string;
  color: TabGroupColor;
  collapsed: boolean;
  window: string;
  /** Empty uses the default profile. */
  container: string;
};

export type Workspace = {
  id: string;
  name: string;
  color: TabGroupColor;
};

export type TabsSnapshot = {
  tabs: TabInfo[];
  activeId: number | null;
  /** Selected tabs in strip order. Includes the active tab whenever one is open. */
  selectedIds: number[];
  canReopen: boolean;
  fullscreen: boolean;
  /** One entry per browser window, with that window's active tab. */
  windows: WindowTabs[];
  groups: TabGroup[];
  workspaces: Workspace[];
};

export type DarkMode = {
  enabled: boolean;
  /** Percent, 50 to 150. */
  brightness: number;
  contrast: number;
};

/** Controls stored for one site. A rule for a host also covers its subdomains. */
export type SiteControl = {
  forceInteraction: boolean;
  cleanPage: boolean;
  dark: DarkMode;
  /** Empty keeps the browser's normal user agent. */
  userAgent: string;
  /** 1 leaves the page's own speed. */
  videoSpeed: number;
  blockScript: boolean;
  blockImages: boolean;
  blockFonts: boolean;
  /** CSS selectors hidden by the element zapper. */
  hidden: string[];
  /** `default`, `none`, `origin` or `same-origin`. */
  referrer: ReferrerMode;
  /** Page zoom in percent remembered for this site. Zero follows the default page zoom. */
  zoom: number;
  /** Ctrl+scroll over the page does not zoom this site. Older files omit this. */
  pageZoomDomain: boolean;
  /** Full addresses on this site where Ctrl+scroll over the page does not zoom. */
  pageZoomUrls: string[];
};

export type ReferrerMode = "default" | "none" | "origin" | "same-origin";

export type UserScript = {
  id: string;
  name: string;
  enabled: boolean;
  /** Empty matches every site. */
  hosts: string[];
  css: string;
  js: string;
};

export type ScriptLanguage = "javascript" | "typescript" | "python" | "css";

/** `domain` runs on every page of the host. `url` runs only on the stored address. */
export type ScriptScope = "domain" | "url";

/** One script stored for a site in `scripting.json`. */
export type PageScript = {
  id: string;
  name: string;
  /** Host without a leading `www.`. Subdomains of this host match too. */
  domain: string;
  /** Full page address, without a hash or a trailing slash. */
  url: string;
  /** Where the script runs. Older files omit this and run on the whole domain. */
  scope: ScriptScope;
  language: ScriptLanguage;
  enabled: boolean;
  /** Run again each time a matching page loads. */
  runOnLoad: boolean;
  source: string;
  /** JavaScript emitted for JavaScript and TypeScript. The stylesheet for CSS. Empty for Python. */
  compiled: string;
};

export type ScriptFile = {
  scripts: PageScript[];
};

export type ScriptLog = {
  level: string;
  text: string;
};

export type ScriptRun = {
  logs: ScriptLog[];
  value: string | null;
  error: string | null;
};

export type PageRules = {
  sites: Record<string, SiteControl>;
  scripts: UserScript[];
};

/** Absent fields stay as they are. */
export type SitePatch = {
  forceInteraction?: boolean;
  cleanPage?: boolean;
  darkEnabled?: boolean;
  brightness?: number;
  contrast?: number;
  userAgent?: string;
  videoSpeed?: number;
  blockScript?: boolean;
  blockImages?: boolean;
  blockFonts?: boolean;
  hide?: string;
  clearHidden?: boolean;
  referrer?: ReferrerMode;
  /** Percent. Zero forgets the site's zoom. */
  zoom?: number;
  /** Ctrl+scroll over the page does not zoom this site. */
  pageZoomDomain?: boolean;
  /**
   * When set, `pageUrl` is added to or removed from the full-address list.
   * `true` turns page zoom off for that address.
   */
  pageZoomUrl?: boolean;
  /** Full page address used with `pageZoomUrl`. */
  pageUrl?: string;
};

export type PeekInfo = {
  window: string;
  url: string;
  title: string;
  favicon: string | null;
};

export type ProfileMode = { ephemeral: boolean; minimal: boolean };

export type BrowserCommand =
  | `status-action:${string}`
  | "guest-print"
  | "exit-guest"
  | `address-action:${string}`
  | `activate-extension:${string}`
  | "focus-address"
  | "new-tab"
  | "find"
  | "find-all"
  | "bookmark"
  | "downloads"
  | "palette"
  | "tab-search"
  | "shortcut-sheet"
  | "tab-switcher"
  | "tab-switcher-back"
  | "tab-overview";

export type PopupKind =
  | "guest-menu"
  | "guest-tab"
  | "downloads"
  | "history"
  | "bookmark-edit"
  | "bookmark-folder"
  | "bookmarks-bar-menu"
  | "bookmarks-bar-overflow"
  | "bookmark-add"
  | "bookmark-rename"
  | "tab-menu"
  | "address-bar-ellipsis-menu"
  | "address-overflow"
  | "extensions-menu"
  | "status"
  | "status-bar"
  | "omnibox"
  | "command-palette"
  | "extension"
  | "host"
  | "print-pdf"
  | "page-capture"
  | "webpage-markdown"
  | "media-hub"
  | "media-grid"
  | "what-runs"
  | "extract"
  | "ad-blocker"
  | "extension-pin"
  | "pin-menu"
  | "tab-group"
  | "tab-group-menu"
  | "workspaces"
  | "page-controls"
  | "clear-site-data"
  | "network"
  | "network-speed"
  | "translate"
  | "password"
  | "rewrite"
  | "reading"
  | "toast"
  | "tab-search"
  | "tab-switcher"
  | "tab-overview"
  | "tab-hover"
  | "shortcut-sheet"
  | "unresponsive"
  | "site-info"
  | "http-confirm"
  | "find-all"
  | "selection-translate"
  | "boards"
  | "board-images"
  | "board-drop"
  | "theme-picker"
  | "style-picker"
  | "font-picker"
  | "profile-switcher"
  | "permission"
  | "shopping-saved"
  | "closing";

export type ClosingPhase = "syncing" | "backing-up" | "copying-files" | "error";

export type ClosingDialogState = {
  phase: ClosingPhase;
  problem: string | null;
  profileTitle: string;
};

/** Windows app theme. Sites that support `prefers-color-scheme` follow this. */
export type WindowsColorScheme = "light" | "dark";

/** A theme shown over the saved one. `commit` stores it before the settings file catches up. */
export type ThemePreview = {
  theme: string | null;
  commit: boolean;
};

/** A UI font shown over the saved one. `commit` stores it before the settings file catches up. */
export type FontPreview = {
  font: string | null;
  commit: boolean;
};

/**
 * Where a popup sits against its anchor. `bottom-*` hangs below (or above, near the bottom of
 * the screen), `right-start`/`left-start` sit beside it with matching tops, `point` puts the
 * top-left corner on a click, and `center` puts the popup in the middle of the window.
 */
export type PopupPlacement =
  | "bottom-start"
  | "bottom-end"
  | "bottom-center"
  | "right-start"
  | "left-start"
  | "point"
  | "center";

/** Logical px in the webview that asks for the popup. */
export type PopupRect = {
  x: number;
  y: number;
  width: number;
  height: number;
};

export type PopupRequest = {
  kind: PopupKind;
  /** URL query string read by the popup page. For `extension` it is the extension id. */
  params?: string;
  /** Button or point the popup hangs from. A point has no width or height. */
  anchor: PopupRect;
  placement?: PopupPlacement;
  /** Popups that take focus close when they lose it. */
  focus?: boolean;
  /** Opens beside the popup that asks instead of replacing it. */
  child?: boolean;
  /** Replaces the popup that asks and keeps the menus under it. */
  replace?: boolean;
  /** Logical px. The popup is at least this wide. */
  minWidth?: number;
};

/** What a popup window shows. Its size report carries `token`. */
export type PopupShow = {
  kind: PopupKind;
  params: string;
  token: number;
  /** 0 for a popup opened from the browser UI, one more for each submenu. */
  level: number;
};

export type PopupChange = {
  kind: PopupKind | null;
  params: string | null;
};

export type BookmarkChatAnswer = {
  text: string;
  resultCount: number;
};

export type BookmarkNode = {
  id: string;
  title: string;
  /** Null for folders and dividers. */
  url: string | null;
  /** Null for links and dividers. */
  children: BookmarkNode[] | null;
  /** A divider has no address and no children. */
  separator: boolean;
  addedAt: number;
};

export type BookmarkTree = {
  bar: BookmarkNode;
  other: BookmarkNode;
};

/** One-shot order for the bookmarks directly inside a folder. */
export type BookmarkSort = "name" | "foldersTop" | "foldersBottom";

/** A reusable copy or a one-time move of the listed live bookmarks. */
export type BookmarkClipboard = {
  kind: "link" | "folder" | "divider";
  title: string;
  cutIds: string[];
};

/** A cached site icon. `host` is the lowercase URL hostname. `dataUrl` is a PNG data URL. */
export type SiteFavicon = {
  host: string;
  dataUrl: string;
};

export type DownloadState = "inProgress" | "paused" | "completed" | "cancelled" | "interrupted";

export type DownloadItem = {
  id: number;
  url: string;
  fileName: string;
  path: string;
  mimeType: string;
  totalBytes: number | null;
  receivedBytes: number;
  state: DownloadState;
  startedAt: number;
  finishedAt: number | null;
  canResume: boolean;
  /** Saved with range requests instead of the single WebView2 download. */
  accelerated: boolean;
  ranges: { start: number; end: number; received: number }[];
  /** Windows name of the computer that saved this file. Empty when an older list could not tell. */
  computerName: string;
  /** The finished file is no longer on this computer. */
  missing: boolean;
};

export type LocalEntry = {
  name: string;
  path: string;
  directory: boolean;
  size: number;
  kind: string;
};

export type BrowseResult =
  | { type: "directory"; path: string; parent: string | null; entries: LocalEntry[] }
  | {
      type: "file";
      path: string;
      parent: string | null;
      name: string;
      kind: string;
      text: string;
      tooBig: boolean;
      size: number;
    };

export type HistoryItem = {
  id: number;
  url: string;
  title: string;
  visitCount: number;
  lastVisited: number;
  /** Visits that began with the address typed into the address bar. */
  typedCount: number;
};

export type HostExtensionPage = {
  id: string;
  title: string;
};

export type HostPanelSide = "left" | "right";

/**
 * Side and size of a host extension's docked panel. Widths are CSS pixels from the
 * manifest. `side` is the user's choice, or the manifest side when they have not chosen.
 */
export type HostPanelLayout = {
  side: HostPanelSide;
  resizable: boolean;
  minWidth: number;
  maxWidth: number;
  defaultWidth: number;
};

export type HostExtensionSurfaces = {
  toolbar: boolean;
  popup: boolean;
  panel: boolean;
  pages: HostExtensionPage[];
  bookmarksBar: boolean;
  downloads: boolean;
  contentScripts: boolean;
  background: boolean;
  popout: boolean;
  /** A strip the extension draws around the page. */
  pageToolbar: boolean;
};

/** Edge and CSS-pixel thickness of a host extension's page toolbar. */
export type HostPageToolbar = {
  side: ToolbarSide;
  thickness: number;
  /** False after the toolbar's close control hides it. The extension stays enabled. */
  open: boolean;
};

/** A folder of HTML, CSS, and JavaScript loaded by the browser, not a Chrome extension. */
export type HostExtensionInfo = {
  id: string;
  name: string;
  version: string;
  description: string;
  enabled: boolean;
  icon: string | null;
  permissions: string[];
  surfaces: HostExtensionSurfaces;
  /** Present when the extension has a side panel. */
  panel: HostPanelLayout | null;
  /** Present when the extension draws a toolbar around the page. */
  pageToolbar: HostPageToolbar | null;
};

/** How a store extension with a popup opens from its toolbar button. */
export type ExtensionOpenAs = "popover" | "panel";

/** A manifest command that names a suggested shortcut. */
export type ExtensionCommand = {
  name: string;
  description: string;
  /** Suggested shortcut, such as `Ctrl+Shift+Y`. */
  shortcut: string;
};

export type ExtensionInfo = {
  id: string;
  name: string;
  version: string;
  description: string;
  enabled: boolean;
  icon: string | null;
  popup: string | null;
  optionsPage: string | null;
  /** Toolbar tooltip from `action.default_title`. Empty uses the extension name. */
  defaultTitle: string;
  /** Side panel document. Edge's legacy sidebar page is used when `side_panel` is absent. */
  sidePanel: string | null;
  /** New tab page this package supplies. The most recently enabled one is opened. */
  newTab: string | null;
  /** Commands that name a suggested shortcut. WebView2 does not deliver them. */
  commands: ExtensionCommand[];
  folder: string | null;
  /** `chrome` or `edge` when the package can be updated from that store. */
  store: "chrome" | "edge" | null;
  updateGroup: string;
  /** Newer store version waiting for the user to install it. */
  updateVersion: string | null;
};

/**
 * Page-specific toolbar icon or badge. A null field keeps the extension-wide value.
 * An empty icon uses the manifest icon. An empty badge hides the badge on that page.
 */
export type ExtensionActionTab = {
  url: string;
  icon: string | null;
  badge: string | null;
  badgeColor: string | null;
  badgeTextColor: string | null;
  title: string | null;
};

/** Icon, badge, and tooltip an extension set for its toolbar button. */
export type ExtensionActionState = {
  /** Store extension id, or `host:` plus a host extension id. */
  id: string;
  /** Data URL drawn instead of the manifest icon. Null keeps the manifest icon. */
  icon: string | null;
  /** Badge text. Empty hides the badge. */
  badge: string;
  badgeColor: string;
  badgeTextColor: string;
  /** Tooltip. Empty keeps the manifest title. */
  title: string;
  tabs: ExtensionActionTab[];
};

export type SearchEngine =
  | "google"
  | "bing"
  | "duckduckgo"
  | "brave"
  | "startpage"
  | "kagi"
  | "mojeek"
  | "custom";

/** How one file type opens inside the browser. */
export type FileHandler = {
  /** Lowercase extension without a dot, such as `pdf`. */
  extension: string;
  /** Page opened in a tab. The file is placed on that page's file input. Empty when `native` is set. */
  url: string;
  /** Element id of the file input. Empty uses the first file input on the page. */
  inputId: string;
  /** Profile id that opens this type when another program opens the file. Empty uses an open profile, or the default profile. A file opened from this profile, including its downloads, stays in this window. */
  profile: string;
  /** Opens the file in Edge's PDF viewer. Only pdf uses this. */
  native: boolean;
};

/** Edge of the window where the tools toolbar sits. */
export type ToolbarSide = "top" | "right" | "bottom" | "left";

/** Where folders and bookmarks sit on the bookmarks bar. */
export type BookmarksBarAlign = "left" | "center" | "right";

/** Width preset of the bookmark editor. */
export type BookmarkEditorSize = "small" | "medium" | "large";

/** The bookmark the editor last placed, or the folder created after it. */
export type BookmarkEditorLastPlace = {
  parentId: string;
  /** Empty when a folder was just created: the next bookmark goes at the end of `parentId`. */
  bookmarkId: string;
  /** Index of that bookmark. The next one uses this when the bookmark is gone. */
  index: number;
};

/** Stroke of a bookmark divider. */
export type BookmarkDividerLine = "solid" | "dashed" | "dotted" | "double";

/** Ends of a bookmark divider. */
export type BookmarkDividerShape = "square" | "round" | "pill";

/** Default pin for one built-in tool. A profile records this when it has no choice of its own yet. */
export type BuiltinToolbarSeed = {
  id: string;
  /** Shown next to the address bar when this profile has not saved a pin. Otherwise the tools toolbar. */
  address: boolean;
};

/** Where a tool or extension is shown. Any combination can be set. All clear means unpinned. */
export type ToolbarPlacement = {
  /** Shown next to the address bar. */
  primary: boolean;
  /** Shown on the tools toolbar. */
  secondary: boolean;
  /** Shown inside the address field, to the left of the bookmark star. */
  ab: boolean;
};

export type BrowserSettings = {
  searchEngine: SearchEngine;
  customSearchUrl: string;
  homePage: string;
  startup: "restore" | "home";
  /** URLs pinned every time this profile starts. */
  pinnedTabs: string[];
  /** Empty means the system Downloads folder. */
  downloadDir: string;
  askWhereToSave: boolean;
  /** Files of 8 MB or more use four connections when the server accepts ranges. */
  accelerateDownloads: boolean;
  /** Empty keeps the name the site suggested. */
  downloadNameTemplate: string;
  showBookmarksBar: boolean;
  /** Folder icons on the bookmarks bar. Off leaves folder titles only. Site favicons always show. */
  bookmarksBarFolderIcons: boolean;
  /** Where folders and bookmarks sit on the bookmarks bar. */
  bookmarksBarAlign: BookmarksBarAlign;
  /** Text size of bookmarks on the bar, in rem. */
  bookmarksBarTextSize: number;
  /** Side padding of bookmarks on the bar, in rem. Top and bottom get half. */
  bookmarksBarPadding: number;
  /** Text size of rows in a bookmark folder menu, in rem. */
  bookmarkFolderTextSize: number;
  /** Side padding of rows in a bookmark folder menu, in rem. Top and bottom get half. */
  bookmarkFolderPadding: number;
  /** Text size of the bookmarks bar context menu, in rem. */
  bookmarksBarMenuTextSize: number;
  /** Side padding of rows in the bookmarks bar context menu, in rem. Top and bottom get half. */
  bookmarksBarMenuPadding: number;
  /** Favicon and folder icon on the bookmarks bar, in rem. */
  bookmarksBarIconSize: number;
  /** Minimum height of a bookmarks bar item, in rem. */
  bookmarksBarHeight: number;
  /** Space on each side of a vertical divider on the bookmarks bar, in rem. */
  bookmarksBarDividerPadding: number;
  /** Width of a vertical divider on the bookmarks bar, in CSS pixels. */
  bookmarksBarDividerThickness: number;
  /** How much of the bar height a vertical divider fills, as a percent. */
  bookmarksBarDividerLength: number;
  /** Stroke of a vertical divider on the bookmarks bar. */
  bookmarksBarDividerLine: BookmarkDividerLine;
  /** Ends of a vertical divider on the bookmarks bar. */
  bookmarksBarDividerShape: BookmarkDividerShape;
  /** Icon in a bookmark folder menu, in rem. */
  bookmarkFolderIconSize: number;
  /** Retired single padding above and below a plain horizontal divider. */
  bookmarkDividerPadding: number;
  /** Space above a plain horizontal divider, in rem. */
  bookmarkDividerPaddingTop: number;
  /** Space below a plain horizontal divider, in rem. */
  bookmarkDividerPaddingBottom: number;
  /** Space above a horizontal divider that has a label, in rem. */
  bookmarkDividerLabelPaddingTop: number;
  /** Space below a horizontal divider that has a label, in rem. */
  bookmarkDividerLabelPaddingBottom: number;
  /** Space at each end of a horizontal bookmark divider, in rem. */
  bookmarkDividerInset: number;
  /** Width of a horizontal bookmark divider, in CSS pixels. */
  bookmarkDividerThickness: number;
  /** How much of the row a horizontal bookmark divider fills, as a percent. */
  bookmarkDividerLength: number;
  /** Stroke of a horizontal bookmark divider. */
  bookmarkDividerLine: BookmarkDividerLine;
  /** Ends of a horizontal bookmark divider. */
  bookmarkDividerShape: BookmarkDividerShape;
  /** Icon in the bookmarks bar context menu, in rem. */
  bookmarksBarMenuIconSize: number;
  /** Width of the bookmarks bar context menu, in CSS pixels at 100% UI size. */
  bookmarksBarMenuWidth: number;
  /** Active width preset of the bookmark editor. */
  bookmarkEditorSize: BookmarkEditorSize;
  /** Text size of the bookmark editor, in rem. */
  bookmarkEditorTextSize: number;
  /** Padding around the bookmark editor, in rem. */
  bookmarkEditorPadding: number;
  /** Side padding of a row in the bookmark editor, in rem. Top and bottom get half. */
  bookmarkEditorRowPadding: number;
  /** Favicon in the bookmark editor's place list, in rem. */
  bookmarkEditorIconSize: number;
  /** Height of the place list in the bookmark editor, in rem. */
  bookmarkEditorListHeight: number;
  /** Small width of the bookmark editor, in CSS pixels at 100% UI size. */
  bookmarkEditorSmallWidth: number;
  /** Medium width of the bookmark editor, in CSS pixels at 100% UI size. */
  bookmarkEditorWidth: number;
  /** Large width of the bookmark editor, in CSS pixels at 100% UI size. */
  bookmarkEditorLargeWidth: number;
  /**
   * Bookmark the editor last saved. A new bookmark is placed beside it.
   * Null when the editor has not saved one yet. An older file omits this.
   */
  bookmarkEditorLastPlace: BookmarkEditorLastPlace | null;
  /** The status bar under every page. */
  showStatusBar: boolean;
  statusBarOrder: string[];
  statusWidgets: StatusWidget[] | null;
  statusClock24: boolean;
  statusNotes: string;
  /** Memory, time and the other status readings. Off leaves the version and zoom. */
  statusStats: boolean;
  theme: string;
  colorMode: "dark" | "light" | "system";
  /** Browser UI font. `system` keeps Segoe UI. */
  uiFont: string;
  uiZoom: number;
  /** Default website zoom, as a percent. */
  pageZoom: number;
  /** Shared sync folder. Empty when sync is off. This path stays on this computer. */
  syncFolder: string;
  /** Last choices in the Print to PDF editor. */
  printEditor: PrintEditorSettings;
  /** Last choices in the Page to PNG popover. */
  pageCapture: PageCaptureSettings;
  /** Last choices in the Webpage to Markdown popover. */
  pageMarkdown: PageMarkdownSettings;
  /** Extension ids left off the toolbars. Empty means every enabled extension stays pinned. */
  hiddenToolbarExtensions: string[];
  /** Explicit pins. A missing id keeps the old default: built-in tools on the tools toolbar, extensions on the address bar. */
  toolbarPlacements: Record<string, ToolbarPlacement>;
  /**
   * How a store extension opens. A missing id opens as a popover.
   * An older file omits this map.
   */
  extensionOpenAs: Record<string, ExtensionOpenAs>;
  /**
   * Which edge a store extension's panel uses. A missing id docks on the right.
   * An older file omits this map.
   */
  extensionPanelSide: Record<string, HostPanelSide>;
  /**
   * CSS pixels a store extension's panel opens at. A missing id uses 380.
   * An older file omits this map.
   */
  extensionPanelWidth: Record<string, number>;
  /**
   * `false` turns off dragging a store extension's panel. A missing id stays resizable.
   * An older file omits this map.
   */
  extensionPanelResizable: Record<string, boolean>;
  /** Order of pinned toolbar icons. Empty keeps the built-in order, then extensions. */
  toolbarOrder: string[];
  /** Built-in tool ids the user turned off. Empty means every built-in tool stays on. */
  disabledBuiltinTools: string[];
  /** Host extension id that replaces the bookmarks bar. Empty keeps the built-in bar. */
  hostBookmarksBar: string;
  /** Host extension id that replaces downloads. Empty keeps the built-in downloads UI. */
  hostDownloads: string;
  /** Built-in tools sit on the right. Off lays that toolbar out above the bookmarks bar. */
  verticalToolbar: boolean;
  /** Edge where the tools toolbar sits. Empty until an older file is read, which uses `verticalToolbar`. */
  toolbarSide: ToolbarSide | "";
  /** Retired. Pinned extensions stay next to the address bar. */
  verticalToolbarExtensions: boolean;
  /** Short names under icons on the tools toolbar. */
  verticalToolbarLabels: boolean;
  /** The tools toolbar is visible. Ctrl+Shift+T toggles it. */
  showToolsToolbar: boolean;
  /** Tint the active tab and address bar from the site's color. */
  siteAccent: boolean;
  /** Site theme color or favicon along the top of pinned tabs. */
  pinTabBorder: boolean;
  /** Target language code for the translate tool. */
  translateLanguage: string;
  /** Provider URL. `%s` is the text and `%t` is the language. */
  translateUrl: string;
  /** Active Shopping summary provider. */
  aiProvider: AiProviderId;
  /** Endpoint and model remembered for each provider. Keys are not included. */
  aiProviders: AiProviders;
  /** DuckDuckGo region for shopping searches, for example `us-en`. */
  shoppingRegion: string;
  /** Model override for Shopping summaries. Blank uses the active provider's model. */
  shoppingModel: string;
  /** Store hosts added to one extra deal search. Empty skips that query. */
  shoppingCompetitors: string[];
  /** Shows a reminder when a tab opens a site with saved coupons or gift cards. */
  shoppingSavedPrompt: boolean;
  /** Restores the window and focuses the address bar. */
  summonHotkey: string;
  /** On battery, background tabs sleep sooner and the visible page stays near 30 frames a second. */
  batterySaver: boolean;
  /** Built-in ad blocker. */
  adblock: AdblockSettings;
  /** The workspace button on the tab strip. Off hides switching. */
  workspacesEnabled: boolean;
  /** `horizontal` puts tabs above the address bar, `vertical` in a sidebar on the left. */
  tabLayout: "horizontal" | "vertical";
  /** The vertical sidebar shows icons only. */
  verticalTabsCollapsed: boolean;
  /** Width of the expanded vertical sidebar in CSS pixels, 160 to 400. */
  verticalTabsWidth: number;
  /** Tabs that are not on screen are muted. */
  muteBackgroundTabs: boolean;
  /** Shift+click on a link opens it in a peek instead of a new tab. */
  peekOnShiftClick: boolean;
  tabSleep: TabSleepSettings;
  /** Closing the last tab in a window closes that window. The last window quits. On unless turned off. */
  closeWindowWithLastTab: boolean;
  /** Drop `utm_*` and other click identifiers from URLs. */
  stripTracking: boolean;
  /** Add stable noise to canvas, WebGL and audio reads. */
  fingerprintShield: boolean;
  /** Load `http` pages over `https` unless the site is excepted. */
  httpsOnly: boolean;
  /** Hosts that may stay on `http`. */
  httpsExceptions: string[];
  /** Save page text on this computer so history search can match words from the page. */
  indexPageText: boolean;
  /** Save and suggest text typed into fields across the browser and websites. */
  formAutofill: boolean;
  /** Ctrl+Tab order: `strip` follows the tab strip, `recent` goes to the last used tab first. */
  tabCycleOrder: "strip" | "recent";
  /** In recent order, Ctrl+Tab shows a switcher with thumbnails until Ctrl is released. */
  tabSwitcher: boolean;
  /** Windows draws this behind the tab strip and toolbars. */
  windowBackdrop: "none" | "mica" | "acrylic";
  /** Check for a new version at startup and once a day. */
  autoUpdate: boolean;
  /** Version that last ran. */
  lastSeenVersion: string;
  /** Resting on a tab shows a small preview of its page. */
  tabHoverPreview: boolean;
  /** Console errors on a page draw the red line along the bottom of its tab. */
  tabConsoleErrors: boolean;
  /** Preferred width of a horizontal tab, in CSS pixels. Tabs shrink when the strip is full. */
  tabWidth: number;
  /** Text size of a tab title, in rem. */
  tabItemTextSize: number;
  /** Side padding of a tab, in rem. Top and bottom get half. */
  tabItemPadding: number;
  /** Text size of the tab context menu, in rem. */
  tabMenuTextSize: number;
  /** Side padding of rows in the tab context menu, in rem. Top and bottom get half. */
  tabMenuPadding: number;
  /** Minimum height of a horizontal tab, in rem. */
  tabItemHeight: number;
  /** Favicon on a tab, in rem. The close icon is 0.875 times this. */
  tabIconSize: number;
  /** Icon in the tab context menu, in rem. */
  tabMenuIconSize: number;
  /** Minimum height of a tab context menu row, in rem. Zero keeps the height of the text and padding. */
  tabMenuHeight: number;
  /** Width of the tab context menu, in CSS pixels at 100% UI size. */
  tabMenuWidth: number;
  /** Text size of shared menu rows, in rem. */
  menuTextSize: number;
  /** Side padding of shared menu rows, in rem. */
  menuPadding: number;
  /** Height of a shared menu row, in rem. */
  menuHeight: number;
  /** Icon in a shared menu row, in rem. */
  menuIconSize: number;
  /** Height of the address bar, in rem. */
  toolbarHeight: number;
  /** Address-bar and side-strip buttons, in rem. */
  toolbarButtonSize: number;
  /** Icons in those buttons, in rem. */
  toolbarIconSize: number;
  /** Height of the address field, in rem. */
  addressHeight: number;
  /** Text in the address field, in rem. */
  addressTextSize: number;
  /** Height of an omnibox suggestion, in rem. */
  omniboxRowHeight: number;
  /** Title in an omnibox suggestion, in rem. */
  omniboxTextSize: number;
  /** Icon in an omnibox suggestion, in rem. */
  omniboxIconSize: number;
  /** Address beside an omnibox title, in rem. */
  omniboxUrlSize: number;
  /** Width of the downloads panel, in CSS pixels at 100% UI size. */
  downloadsPanelWidth: number;
  /** File name in the downloads panel, in rem. */
  downloadsTextSize: number;
  /** Side padding of a downloads panel row, in rem. */
  downloadsPadding: number;
  /** Top and bottom padding of a downloads panel row, in rem. */
  downloadsRowPadding: number;
  /** File icon in the downloads panel, in rem. */
  downloadsIconSize: number;
  /** Width of the history popover, in CSS pixels at 100% UI size. */
  historyPanelWidth: number;
  /** Title in the history popover, in rem. */
  historyTextSize: number;
  /** Host and time in the history popover, in rem. */
  historyMetaSize: number;
  /** Side padding of a history popover row, in rem. */
  historyPadding: number;
  /** Top and bottom padding of a history popover row, in rem. */
  historyRowPadding: number;
  /** Favicon in the history popover, in rem. */
  historyIconSize: number;
  /** Width of the command palette, in CSS pixels at 100% UI size. */
  commandPaletteWidth: number;
  /** Height of the command palette search field, in rem. */
  commandPaletteInputHeight: number;
  /** Height of a command palette row, in rem. */
  commandPaletteRowHeight: number;
  /** Title in a command palette row, in rem. */
  commandPaletteTextSize: number;
  /** Hint in a command palette row, in rem. */
  commandPaletteHintSize: number;
  /** Corner or edge of the page area where toasts appear. */
  toastPosition: ToastPosition;
  /** Opens these file types in a browser tab. */
  fileHandlers: FileHandler[];
  /** Width of the docked side column, in CSS pixels. Shared by built-in panels. */
  dockPanelWidth: number;
  /** Hosts blocked for AI and extraction. */
  aiBlockedSites: string[];
  /** Tokens of prompt text sent to the model. Older text is shortened to fit. 256 to 1,000,000. Default 32768. */
  aiMaxInputTokens: number;
  /** Tokens a reply may use. 64 to 128,000. Default 4096. On Claude, thinking raises a number under 8192. */
  aiMaxOutputTokens: number;
};


export type ToastPosition = "top-left" | "top-center" | "top-right" | "bottom-left" | "bottom-center" | "bottom-right";

/** One on-screen page in a status snapshot. */
export type StatusPage = {
  id: number;
  /** Renderer working set, in bytes. Null when it could not be matched. */
  tabUsed: number | null;
  /** Another open tab can share this renderer. */
  tabShared: boolean;
  /** JavaScript heap, in bytes, when the renderer process was not matched. */
  tabHeap: number | null;
  siteHost: string;
  siteAllTimeMs: number;
  tabSessionMs: number;
  /** The page is on screen, so the clocks keep counting from this snapshot. */
  shown: boolean;
};

/** Memory and time for the status bar. The flat fields are the focused window's active tab. */
export type StatusSnapshot = {
  version: string;
  startedAt: number;
  systemUsed: number;
  systemTotal: number;
  appUsed: number;
  tabUsed: number | null;
  tabShared: boolean;
  tabHeap: number | null;
  siteHost: string;
  siteAllTimeMs: number;
  tabSessionMs: number;
  batterySaver: boolean;
  pages: StatusPage[];
};

export type StatusWidget = {
  id: string;
  display: "both" | "icon" | "text";
  visibility: "always" | "active" | "hidden";
};

export type PageScroll = number;

export type StatusText = {
  tabId: number;
  text: string;
};

/** Choices kept for the password generator, in the profile's `password.json`. */
export type PasswordSettings = {
  length: number;
  upper: boolean;
  lower: boolean;
  digits: boolean;
  symbols: boolean;
  minSymbols: number;
  avoidAmbiguous: boolean;
  /** Characters to leave out, separated by commas. */
  exclude: string;
};

export type RewriteFormality = "business" | "formal" | "neutral" | "informal";

export type RewriteFormat = "concise" | "detailed" | "bullets" | "shorter";

/** Presets last picked in the Rewrite popover. */
export type RewriteSettings = {
  formality: RewriteFormality;
  format: RewriteFormat;
  /** Model id from the active provider. Blank uses the model from Settings. */
  model: string;
};

export type RewriteContextKind = "note" | "page" | "selection";

/** Background attached to a rewrite. The model reads it but only rewrites the main text. */
export type RewriteContext = {
  kind: RewriteContextKind;
  label: string;
  text: string;
};

export type Keyword = {
  keyword: string;
  title: string;
  /** `%s` is replaced with the query. */
  url: string;
};

export type ShortcutBinding = {
  action: string;
  label: string;
  /** One token, or two for a chord. Empty unbinds the action. */
  keys: string[];
  /** Cheat sheet heading. Filled by the browser and never saved. */
  category?: string;
};

export type TabSleepSettings = {
  enabled: boolean;
  /** Minutes a tab stays off screen before it sleeps, 5 to 720. */
  minutes: number;
  /** Older settings files may still contain this. Pinned tabs never sleep, and load clears it. */
  sleepPinned: boolean;
  /** Hosts that never sleep, lowercase and without a leading `www.`. */
  neverSleepSites: string[];
};

export type PermissionGrant = {
  origin: string;
  kind: "camera" | "microphone" | "location" | "notifications" | string;
  /** `allow` (every visit), `session` (until the browser exits), `deny`, or `asked`. */
  state: "allow" | "deny" | "session" | "asked" | string;
  /** WASAPI endpoint id. Empty uses the Windows default capture device. */
  deviceId: string;
  /** Friendly name matched against the page's device list. */
  deviceLabel: string;
};

export type MicrophoneDevice = {
  id: string;
  label: string;
  isDefault: boolean;
};

export type MicrophoneLevel = {
  deviceId: string;
  /** Peak from 0 to 1. */
  level: number;
};

export type MicrophoneCapture = {
  tabId: number;
  active: boolean;
};

export type Container = {
  id: string;
  name: string;
  color: TabGroupColor;
};

export type NetworkHeader = {
  name: string;
  value: string;
};

export type NetworkEntry = {
  id: number;
  method: string;
  url: string;
  kind: string;
  status: number | null;
  /** Unix milliseconds when the response arrived. */
  time: number;
  /** Milliseconds from the request start until the response, when the start was seen. */
  durationMs: number | null;
  requestHeaders: NetworkHeader[];
  responseHeaders: NetworkHeader[];
};

export type AdblockSettings = {
  enabled: boolean;
  /** Hosts where blocking is paused, lowercase and without a leading `www.`. */
  allowedSites: string[];
  sponsoredDisabledSites: string[];
  elementRules: Record<string, string[]>;
};

export type AdblockElementAction = "pick" | "preview" | "clear" | "apply";
export type AdblockElementResult = { choices?: string[]; matches?: number };

/** One kind of request blocked from a host, such as scripts or images. */
export type AdblockKind = {
  kind: string;
  count: number;
};

/** A host with requests blocked on the current page. */
export type AdblockHost = {
  host: string;
  count: number;
  /** Blocklist domain that matched. Same as `host` when the host itself is listed. */
  rule: string;
  kinds: AdblockKind[];
};

/** Requests blocked in a tab since its current page started loading. */
export type AdblockStats = {
  tabId: number;
  blocked: number;
  hosts: AdblockHost[];
};

export type PrintMode = "article" | "full";
export type PrintImageSize = "original" | "large" | "medium" | "small" | "none";
export type PrintFont =
  | "original"
  | "serif"
  | "georgia"
  | "cambria"
  | "constantia"
  | "palatino"
  | "times"
  | "sans"
  | "segoe"
  | "calibri"
  | "aptos"
  | "arial"
  | "verdana"
  | "candara"
  | "trebuchet"
  | "consolas"
  | "cascadia"
  | "courier";
export type PaperSize =
  | "letter"
  | "legal"
  | "tabloid"
  | "statement"
  | "executive"
  | "folio"
  | "a3"
  | "a4"
  | "a5"
  | "a6"
  | "b5"
  | "photo4x6"
  | "photo5x7"
  | "photo8x10"
  | "iphone16"
  | "iphone16Plus"
  | "iphone16Pro"
  | "iphone16ProMax"
  | "iphoneSe"
  | "pixel9"
  | "pixel9ProXl"
  | "galaxyS24"
  | "galaxyS24Ultra"
  | "ipadMini"
  | "ipad"
  | "ipadAir13"
  | "ipadPro11"
  | "ipadPro13"
  | "galaxyTabS9";
/** A catalog size, or the one custom size stored beside it. */
export type PrintPaper = PaperSize | "custom";
export type PrintMargins = "none" | "narrow" | "normal" | "wide";
/** Where `2/12` sits along the bottom of each page. */
export type PrintPageNumberLocation = "left" | "center" | "right";

/** A named recipe for Quick clean PDF. */
export type PrintPreset = {
  id: string;
  name: string;
  /** `article` keeps the main content only. `full` keeps the whole page. */
  mode: PrintMode;
  removeAds: boolean;
  removeNavigation: boolean;
  removePopups: boolean;
  removeSocial: boolean;
  removeMedia: boolean;
  /** Remove sign-in gates and bring back article text the page loaded but hid. */
  showFullArticle: boolean;
  /** Percent of the page's text size, 70 to 150. */
  textSize: number;
  imageSize: PrintImageSize;
  removeBackgrounds: boolean;
  font: PrintFont;
  /** Title, source URL and date above the content. */
  showHeader: boolean;
  paper: PrintPaper;
  /** Custom page width in inches when `paper` is `custom`. `0` means it is not set. */
  customWidth: number;
  /** Custom page height in inches when `paper` is `custom`. `0` means it is not set. */
  customHeight: number;
  landscape: boolean;
  margins: PrintMargins;
  /** WebView2's own header and footer on every page. */
  headerFooter: boolean;
  /** `current/total`, such as `2/12`, along the bottom of every page. */
  showPageNumbers: boolean;
  /** Where the page number sits. Used when `showPageNumbers` is on. */
  pageNumberLocation: PrintPageNumberLocation;
  printBackgrounds: boolean;
  /**
   * Suggested PDF file name. Placeholders such as `{title}`, `{author}`, and `{article}` fill in from the page.
   * Empty uses the page title.
   */
  fileNameTemplate: string;
};

export type PrintEditorSettings = {
  /** `article` keeps the main content only. `full` keeps the whole page. */
  mode: PrintMode;
  removeAds: boolean;
  removeNavigation: boolean;
  removePopups: boolean;
  removeSocial: boolean;
  removeMedia: boolean;
  /** Remove sign-in gates and bring back article text the page loaded but hid. */
  showFullArticle: boolean;
  /** Percent of the page's text size, 70 to 150. */
  textSize: number;
  imageSize: PrintImageSize;
  removeBackgrounds: boolean;
  font: PrintFont;
  /** Title, source URL and date above the content. */
  showHeader: boolean;
  paper: PrintPaper;
  /** Sizes listed in the print editor. Empty means Letter, Tabloid, and Legal. */
  paperChoices: string[];
  /** Custom page width in inches. `0` means it is not set. */
  customWidth: number;
  /** Custom page height in inches. `0` means it is not set. */
  customHeight: number;
  landscape: boolean;
  margins: PrintMargins;
  /** WebView2's own header and footer on every page. */
  headerFooter: boolean;
  /** `current/total`, such as `2/12`, along the bottom of every page. */
  showPageNumbers: boolean;
  /** Where the page number sits. Used when `showPageNumbers` is on. */
  pageNumberLocation: PrintPageNumberLocation;
  printBackgrounds: boolean;
  openAfterSave: boolean;
  /** Named recipes for Quick clean PDF. Empty uses the editor's last choices. */
  presets: PrintPreset[];
};

export type PageCaptureSettings = {
  /** The whole document, not only what is on screen. */
  fullPage: boolean;
  /** Scroll through the page first so lazy images load. */
  loadLazy: boolean;
};

/** `article` keeps the main content. `page` keeps the whole document. */
export type MarkdownScope = "article" | "page";

export type PageMarkdownSettings = {
  scope: MarkdownScope;
  images: boolean;
  links: boolean;
  /** Title and source URL above the content. */
  header: boolean;
};

export type RecordingStatus = {
  running: boolean;
  secondsLeft: number;
  path: string | null;
  error: string | null;
};

export type MediaElement = {
  tabId: number;
  index: number;
  kind: string;
  /** Media address. Often a blob URL. */
  label: string;
  /** Title or accessible name on the element itself. */
  title: string;
  /** Poster image address, when the page set one. */
  poster: string;
  current: number;
  duration: number;
  paused: boolean;
  muted: boolean;
  /** 0 to 1. */
  volume: number;
  playbackRate: number;
  width: number;
  height: number;
  ended: boolean;
  tabTitle: string;
  tabUrl: string;
  favicon: string | null;
  site: string;
};

export type PageMedia = {
  url: string;
  kind: string;
  width: number;
  height: number;
};

export type PageCaptureResult = {
  /** Set when the image was saved to a file. */
  path: string | null;
  width: number;
  height: number;
  /** The page was taller than the capture limit, so the image stops early. */
  truncated: boolean;
};

/**
 * Sent by a built-in extension popover to its toolbar button. The button runs the job in the
 * browser UI, because a save dialog takes focus and closes the popover.
 */
export type PageToolRequest =
  | {
      tool: "page-capture";
      action:
        | "save"
        | "copy"
        | "region"
        | "edit"
        | "record-tab"
        | "record-area"
        | "record-window"
        | "stop-record"
        | "media"
        | "save-html"
        | "save-markdown"
        | "ocr"
        | "ocr-region";
      /** Browser window whose toolbar should run the job. */
      window: string;
      tabId: number;
      title: string;
      url: string;
      fullPage: boolean;
      loadLazy: boolean;
    }
  | {
      tool: "print-pdf";
      action: "quick" | "as-is";
      /** Named quick-clean recipe. Empty uses the editor's last choices. */
      presetId: string;
      window: string;
      tabId: number;
      title: string;
      url: string;
    }
  | {
      tool: "webpage-markdown";
      action: "download" | "copy";
      window: string;
      tabId: number;
      title: string;
      url: string;
      scope: MarkdownScope;
      images: boolean;
      links: boolean;
      header: boolean;
    }
  | {
      tool: "boards";
      action: "page" | "full-page" | "region" | "element" | "link" | "images";
      window: string;
      tabId: number;
      title: string;
      url: string;
      /** Empty saves to the last folder used. */
      folderId: string;
    };

export type PinKind = "page" | "region" | "element" | "link" | "image" | "file";

export type FolderColor =
  | "gray"
  | "red"
  | "orange"
  | "yellow"
  | "green"
  | "aqua"
  | "blue"
  | "purple"
  | "pink";

export type PinSort =
  | "newest"
  | "oldest"
  | "title"
  | "kind"
  | "size"
  | "rating"
  | "dimensions"
  | "extension";

/** One file, image or link sent to `import_board_items`. */
export type BoardImportItem = {
  name: string;
  mime: string;
  url: string;
  /** Base64 file bytes. Empty when `path` or `url` is set. */
  data: string;
  /** Local path from the file picker. Empty for a drop, paste or link. */
  path: string;
  /** Folder path inside the target ("a/b") for files dropped as part of a folder. */
  relativeDir?: string;
};

export type BoardImportResult = {
  pins: Pin[];
  /** Files skipped because the same file is already in that folder. */
  duplicates: number;
  failed: number;
};

/** Sent as `board-import-progress` while a folder or Eagle library import runs. */
export type BoardImportProgress = {
  jobId: string;
  total: number;
  done: number;
  imported: number;
  duplicates: number;
  failed: number;
  /** File being read, or a step such as "Reading folders". */
  current: string;
  finished: boolean;
  cancelled: boolean;
  /** First error, when a file couldn't be added. */
  error: string;
  /** Folder made for the first picked folder, to open when the import ends. */
  folderId: string | null;
};

/** A folder on `ce://boards`. Folders nest and hold pins; `parentId` is null at the top level. */
export type BoardFolder = {
  id: string;
  name: string;
  parentId: string | null;
  createdAt: number;
  updatedAt: number;
  description: string;
  /** One of `FOLDER_COLORS`, or empty for the default. */
  color: FolderColor | "";
  /** A lucide icon name, or empty for the folder icon. */
  icon: string;
  /** Pin whose image shows for the folder. Null uses the newest pins. */
  coverPinId: string | null;
  /** One of `PIN_SORTS`, or empty to use the page's sort. */
  sort: PinSort | "";
  /** The folder view also lists pins in its subfolders. */
  showSubfolders: boolean;
};

export type PaletteColor = {
  /** `#rrggbb`. */
  color: string;
  /** Share of the image, 0 to 1. */
  ratio: number;
};

/** One saved item. Times are milliseconds since the epoch. */
export type Pin = {
  id: string;
  kind: PinKind;
  title: string;
  /** Page the pin was saved from. */
  pageUrl: string;
  /** Link target for link pins, image address for image pins. */
  linkUrl: string;
  /** Section text or link description. */
  text: string;
  note: string;
  /** The stored original is an image the app can decode. */
  hasImage: boolean;
  /** A file pin with a thumbnail from Windows. */
  hasThumb: boolean;
  width: number;
  height: number;
  createdAt: number;
  /** Original name for a file pin, and for an image added from a file. */
  fileName: string;
  mime: string;
  /** Empty means Uncategorized. */
  folderIds: string[];
  tags: string[];
  /** 0 to 5 stars. */
  rating: number;
  palette: PaletteColor[];
  /** Extension of the stored original, lowercase without the dot. */
  ext: string;
  /** Bytes of the stored original. */
  size: number;
  /** Same hash, same file. Empty until the file has been read. */
  hash: string;
  fileModifiedAt: number;
  lastOpenedAt: number;
  /** Set while the pin is in the trash. */
  deletedAt: number | null;
};

export type BoardsSnapshot = {
  folders: BoardFolder[];
  /** Newest first. */
  pins: Pin[];
  /** Folder the toolbar and the page menu save to. Null saves to Uncategorized. */
  lastFolderId: string | null;
};

/** Changes to a folder. Fields left out stay as they are. */
export type FolderPatch = {
  name?: string;
  description?: string;
  color?: FolderColor | "";
  icon?: string;
  sort?: PinSort | "";
  showSubfolders?: boolean;
  /** An empty id clears the cover. */
  coverPinId?: string;
};

/** Changes to a pin. Fields left out stay as they are. */
export type PinPatch = {
  title?: string;
  note?: string;
  linkUrl?: string;
  rating?: number;
  tags?: string[];
};

/** A tab's document copied for the print editor: no scripts, absolute URLs. */
export type ExtractedPage = {
  title: string;
  url: string;
  html: string;
  lang: string;
  byline: string;
  siteName: string;
  published: string;
  /** JSON-LD, `__NEXT_DATA__` and hydration state the page shipped. Scripts are not in `html`. */
  embeddedData: string[];
};

/** Title, author and date read from a page, so a print preset can preview its file name. */
export type PrintPageFacts = {
  title: string;
  url: string;
  lang: string;
  byline: string;
  siteName: string;
  published: string;
};

export type TechnologyCategory =
  | "platform"
  | "framework"
  | "language"
  | "library"
  | "ui"
  | "cms"
  | "analytics"
  | "server"
  | "hosting"
  | "build"
  | "other";

/** One technology the What runs scan found on a page. */
export type DetectedTechnology = {
  name: string;
  category: TechnologyCategory;
  /** Null when the page does not expose a version. */
  version: string | null;
  /** Project home page, shown as a link. */
  url: string | null;
};

export type PageTechnologies = {
  technologies: DetectedTechnology[];
};

/** Paper and layout for a PDF. Sizes are inches and describe the page in portrait. */
export type PdfOptions = {
  pageWidth: number;
  pageHeight: number;
  landscape: boolean;
  margin: number;
  backgrounds: boolean;
  headerFooter: boolean;
  /** `current/total`, such as `2/12`, along the bottom of every page. */
  pageNumbers: boolean;
  /** Where the page number sits. Used when `pageNumbers` is on. */
  pageNumberLocation: PrintPageNumberLocation;
  /** Text size percent. Page numbers are 85% of the body size this scales. */
  textSize: number;
  scale: number;
  title: string;
  url: string;
};

export type UserStyles = {
  css: string;
  /** Path of this profile's styles.css. */
  path: string;
};

export type SyncStatus = {
  folder: string;
  error: string | null;
  /** True when `error` is a failure to write one of the files in the sync folder. */
  saveError: boolean;
  /** The Default profile chooses the folder. Other profiles follow it. */
  editable: boolean;
  /** When the sync folder was last checked, to the minute. */
  syncedAt: number | null;
  /** Files with changes that have not been copied yet. */
  waiting: number;
};

export type SyncConflict = {
  id: string;
  path: string;
  label: string;
  time: number;
  summary: string;
  canMerge: boolean;
  /** Numbered extra such as `history-text(1).json`. Empty for an edit conflict. */
  copy: string;
  /** True when the extra file matches the real file. */
  identical: boolean;
  /** False when the numbered file is the only copy. */
  canonicalPresent: boolean;
};

export type ImportedProfile = {
  id: string;
  name: string;
};

export type HistoryHit = HistoryItem & {
  /** Words from the page around the match. Empty when the title or address matched. */
  snippet: string;
};

export type BookmarkHealthBookmark = {
  id: string;
  title: string;
  url: string;
};

export type BookmarkDuplicateGroup = {
  url: string;
  bookmarks: BookmarkHealthBookmark[];
};

export type BookmarkHealthLink = {
  id: string;
  title: string;
  url: string;
  /** `dead`, `blocked`, or `unreachable`. */
  status: string;
  detail: string;
};

export type BookmarkHealthReport = {
  duplicates: BookmarkDuplicateGroup[];
  failed: BookmarkHealthLink[];
  checked: number;
};

export type BookmarkHealthProgress = {
  done: number;
  total: number;
};

/**
 * One part of a profile the copy dialog can include.
 * Keep this list in step with `COPY_PARTS` in `src-tauri/src/profiles.rs`.
 */
export type ProfileCopyPart =
  | "search"
  | "history"
  | "appearance"
  | "downloads"
  | "bookmarks"
  | "extensions"
  | "cookies"
  | "logins"
  | "siteData"
  | "tabs"
  | "startup"
  | "openTabs"
  | "privacy"
  | "adblock"
  | "ai"
  | "shopping"
  | "translate"
  | "system"
  | "shortcuts"
  | "rewrites"
  | "boards"
  | "passwords"
  | "datasets"
  | "print"
  | "window"
  | "icon";

export type BrowserProfile = {
  id: string;
  name: string;
  current: boolean;
  /** A Start menu shortcut exists for this profile. */
  startMenu: boolean;
  /** A taskbar shortcut exists for this profile. */
  taskbar: boolean;
  /** `default`, a preset id, `custom`, or `guest`. */
  iconId: string;
  /** PNG data URL of the icon used for the window, Start menu, and taskbar. */
  icon: string;
  /** Background color id. Empty keeps the icon's own color. */
  iconColor: string;
  /** Guest is a temporary private window. It is not saved with the other profiles. */
  ephemeral: boolean;
};

export type ProfileIconChoice = {
  id: string;
  label: string;
  /** PNG data URL. */
  icon: string;
  /** Background colors apply. Browser marks keep their own colors. */
  colorable: boolean;
};

export type OmniboxSuggestion = {
  kind: "search" | "url" | "bookmark" | "tab" | "history" | "answer" | "command";
  commandId?: string;
  group?: string;
  hint?: string;
  title: string;
  url: string;
  /** Set for `tab` suggestions: switching selects the open tab. */
  tabId?: number;
  /** Name of the other workspace an open tab is in. */
  workspace?: string;
  /** Set for `history` suggestions, so Shift+Delete can remove the entry. */
  historyId?: number;
};

export type UpdateStatus = {
  current: string;
  /** A newer version that is ready to install. */
  available: string | null;
  /** Release notes for `available`. */
  notes: string;
  checking: boolean;
  installing: boolean;
  error: string | null;
  /** Milliseconds since 1970 of the last finished check. Zero before the first one. */
  checkedAt: number;
};

export type ReleaseNotes = {
  version: string;
  name: string;
  /** Markdown from the release page. */
  body: string;
  publishedAt: string;
  url: string;
};

export type BackdropSupport = {
  mica: boolean;
  acrylic: boolean;
  /** The setting asks for a backdrop the open window was not created for. A restart shows it. */
  restartNeeded: boolean;
};

/** One match for the results panel. */
export type FindHit = {
  index: number;
  before: string;
  text: string;
  after: string;
  /** A heading, a line in an editor, or how far down the page the match is. */
  location: string;
};

/** Text matches on one page. `index` is the highlighted match, or -1. */
export type FindResult = {
  count: number;
  index: number;
  /** Filled when the results panel is open. */
  hits?: FindHit[];
};

/** Matches in one tab for "Find in all tabs". */
export type FindTabResult = {
  id: number;
  title: string;
  url: string;
  /** Null when the tab was not searched. */
  count: number | null;
  /** Why the tab was not searched, such as `Not loaded`. */
  skipped: string;
};

export type CertificateInfo = {
  subject: string;
  issuer: string;
  /** Seconds since 1970. */
  validFrom: number;
  validTo: number;
  /** For example `TLS 1.3`. */
  protocol: string;
  cipher: string;
  keyExchange: string;
};

/** Connection, permissions and stored data for the site in one tab. */
export type SiteInfo = {
  url: string;
  host: string;
  /** `https://example.com`. Empty for pages that are not http or https. */
  origin: string;
  security: "secure" | "neutral" | "insecure" | "insecure-broken" | "unknown" | string;
  certificate: CertificateInfo | null;
  /** The certificate error for this host was passed this session. */
  certificateException: boolean;
  permissions: PermissionGrant[];
  /** Null when the page is not loaded. */
  cookies: number | null;
  /** Bytes in local storage, IndexedDB and caches. Null when unknown. */
  storageBytes: number | null;
  adsBlocked: number;
};

export type OmniboxState = {
  suggestions: OmniboxSuggestion[];
  selected: number;
};

export type ModelPrice = { input: number; output: number; local: boolean };

export type DatasetInfo = {
  id: string;
  name: string;
  /** Page the rows came from. */
  source: string;
  columns: string[];
  rows: number;
  created: number;
  updated: number;
};

export type Dataset = DatasetInfo & {
  data: Record<string, string>[];
};

export type ExtractField = {
  name: string;
  /** CSS selector inside each item. Empty uses the item itself. */
  selector: string;
  /** `text`, `href`, `src`, `value`, or an attribute name. */
  attr: string;
};

export type ExtractSpec = {
  /** CSS selector that matches every item in the list. */
  item: string;
  fields: ExtractField[];
};

export type ExtractPick = {
  spec: ExtractSpec;
  preview: Record<string, string>[];
};

export type ExtractOptions = {
  name: string;
  /** Pages to follow through the list's Next link. 1 reads only this page. */
  pages: number;
  /** Text of the Next link. Blank finds it automatically. */
  nextText: string;
};

export type SniffedEndpoint = {
  url: string;
  /** `fetch` or `xmlhttprequest`. */
  kind: string;
};

export type DatasetFormat = "csv" | "json" | "tsv";

export type DebugConsoleLevel = "error" | "warn" | "uncaught" | "rejection";

/** A console message or uncaught error from a frontend webview, before the backend logs it. */
export type DebugConsoleEntry = {
  level: DebugConsoleLevel;
  text: string;
  /** Unix ms. */
  at: number;
  /** `file:line:column` when the browser gave one. Empty otherwise. */
  source: string;
};
