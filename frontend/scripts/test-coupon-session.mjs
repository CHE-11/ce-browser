import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { test } from "node:test";
import { createContext, runInContext } from "node:vm";
import ts from "typescript";

// Exercise the real session controller without a running Tauri checkout.
const source = readFileSync(new URL("../src/built_in_extensions/shopping/coupon-session.ts", import.meta.url), "utf8");
const compiled = ts.transpileModule(source, {
  compilerOptions: { module: ts.ModuleKind.CommonJS, target: ts.ScriptTarget.ES2022 },
}).outputText;
const tick = () => new Promise((resolve) => setImmediate(resolve));
function deferred() {
  let resolve, reject;
  const promise = new Promise((yes, no) => { resolve = yes; reject = no; });
  return { promise, resolve, reject };
}
function setup() {
  const search = deferred(), trying = deferred();
  const calls = [];
  let onSearch, onTry;
  const client = {
    onCouponSearchProgress: (handler) => { onSearch = handler; return Promise.resolve(() => {}); },
    onCouponTryProgress: (handler) => { onTry = handler; return Promise.resolve(() => {}); },
    findCoupons: (...args) => { calls.push(["find", ...args]); return search.promise; },
    tryCoupons: (...args) => { calls.push(["try", ...args]); return trying.promise; },
    cancelShoppingSearch: (...args) => { calls.push(["stop-search", ...args]); return Promise.resolve(); },
    cancelCouponTry: () => { calls.push(["stop-try"]); return Promise.resolve(); },
  };
  const exports = {};
  runInContext(compiled, createContext({ exports, require: (name) => {
    if (name === "@/lib/browser-client") return client;
    if (name === "../use-page-tool") return { errorText: String };
    throw new Error(`Unexpected import: ${name}`);
  } }));
  return { ...exports, search, trying, calls, emitSearch: (p) => onSearch(p), emitTry: (p) => onTry(p) };
}
const coupon = (code) => ({ code, worked: false, failed: false, triedAt: 0, saving: null, currency: "USD" });
const result = (store = "merchant.com") => ({ store, coupons: [coupon("SAVE10"), coupon("SAVE20")], sources: [] });
const found = (tabId, coupons) => ({ tabId, store: "merchant.com", stage: "reading", outcome: "ok", foundCoupons: coupons });

test("hosted checkout streams and completes under its initiating host", async () => {
  const s = setup();
  const pending = s.searchCoupons("checkout.shopify.com", 7, false);
  await tick();
  s.emitSearch(found(8, [coupon("WRONG-TAB")]));
  assert.equal(s.readSession("checkout.shopify.com").liveCoupons.length, 0);
  s.emitSearch(found(7, [coupon("SAVE10")]));
  assert.equal(s.readSession("checkout.shopify.com").liveCoupons[0].code, "SAVE10");
  s.search.resolve(result());
  await pending;
  assert.equal(s.readSession("checkout.shopify.com").busy, false);
  assert.equal(s.readSession("checkout.shopify.com").search.store, "merchant.com");
});

test("panel remount sees progress and completion from the existing run", async () => {
  const s = setup();
  let updates = 0;
  const unmount = s.subscribeCoupons(() => {});
  const pending = s.searchCoupons("merchant.com", 7, false);
  await tick();
  unmount();
  s.emitSearch(found(7, [coupon("SAVE10")]));
  s.subscribeCoupons(() => updates++);
  assert.equal(s.readSession("merchant.com").liveCoupons.length, 1);
  s.search.resolve(result());
  await pending;
  assert.ok(updates > 0);
  assert.equal(s.readSession("merchant.com").busy, false);
});

test("Stop retains discoveries and prevents Find & Try from continuing after a late success", async () => {
  const s = setup();
  const pending = s.searchCoupons("checkout.shopify.com", 7, false);
  await tick();
  s.emitSearch(found(7, [coupon("SAVE10")]));
  s.stopCoupons("checkout.shopify.com");
  assert.equal(s.calls.at(-1).join("/"), "stop-search/coupons/checkout.shopify.com");
  s.emitSearch(found(7, [coupon("LATE")]));
  s.search.resolve(result());
  assert.equal(await pending, null);
  assert.equal(s.readSession("checkout.shopify.com").liveCoupons[0].code, "SAVE10");
  assert.equal(s.readSession("checkout.shopify.com").stopping, false);
  assert.equal(s.readSession("checkout.shopify.com").error, "");
});

test("Stop before listeners are ready never starts the backend search", async () => {
  const s = setup();
  const pending = s.searchCoupons("merchant.com", 7, false);
  s.stopCoupons("merchant.com");
  assert.equal(await pending, null);
  assert.equal(s.calls.length, 0);
});

test("testing updates each coupon immediately and Stop cancels testing", async () => {
  const s = setup();
  s.writeSession("checkout.shopify.com", { search: result() });
  const pending = s.testCoupons("checkout.shopify.com", 7, ["SAVE10", "SAVE20"], "USD");
  await tick();
  s.emitTry({ tabId: 7, code: "save10", status: "failed", saving: null, currency: "USD" });
  assert.equal(s.readSession("checkout.shopify.com").search.coupons[0].failed, true);
  s.emitTry({ tabId: 7, code: "SAVE20", status: "worked", saving: 20, currency: "USD" });
  assert.equal(s.readSession("checkout.shopify.com").search.coupons[1].saving, 20);
  s.stopCoupons("checkout.shopify.com");
  assert.equal(s.calls.at(-1)[0], "stop-try");
  s.emitTry({ tabId: 7, code: "", status: "cancelled", message: "Stopped." });
  s.trying.resolve(result());
  await pending;
  assert.equal(s.readSession("checkout.shopify.com").trying, false);
  assert.equal(s.readSession("checkout.shopify.com").progress.status, "cancelled");
});

test("failed search preserves streamed coupons and rejects overlapping searches", async () => {
  const s = setup();
  const pending = s.searchCoupons("merchant.com", 7, false);
  await tick();
  assert.equal(await s.searchCoupons("merchant.com", 7, true), null);
  s.emitSearch(found(7, [coupon("SAVE10")]));
  s.search.reject("network error");
  assert.equal(await pending, null);
  assert.equal(s.readSession("merchant.com").liveCoupons.length, 1);
  assert.equal(s.readSession("merchant.com").error, "network error");
  assert.equal(s.readSession("merchant.com").busy, false);
});

test("saved and custom codes appear before the first checkout result", async () => {
  const s = setup();
  const pending = s.testCoupons("merchant.com", 7, ["CUSTOM10"], "USD");
  assert.equal(s.readSession("merchant.com").search.coupons[0].code, "CUSTOM10");
  await tick();
  s.emitTry({ tabId: 7, code: "CUSTOM10", status: "accepted", saving: null, currency: "USD" });
  assert.equal(s.readSession("merchant.com").search.coupons[0].accepted, true);
  s.trying.resolve(result());
  await pending;
});
