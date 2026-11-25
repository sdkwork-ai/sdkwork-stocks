import assert from "node:assert/strict";
import test from "node:test";

import {
  eastmoneyMarketPrefix,
  mapQuote,
  percentToBps,
  quoteClock,
  ratioToBps,
  secid,
  toIntegerString,
  toMinor,
} from "../../tools/stock_quote_import.mjs";

const A_SHARE = {
  id: "stock-instrument-cn-000001",
  tenantId: "100001",
  marketCode: "CN_A",
  exchangeCode: "SZSE",
  ticker: "000001",
  currencyCode: "CNY",
};

test("quote units convert major units to minor-unit strings", () => {
  assert.equal(toMinor(12.34), "1234");
  assert.equal(toMinor("-"), null);
  assert.equal(toMinor(null), null);
  assert.equal(toIntegerString(1234.6), "1235");
  assert.equal(toIntegerString("-"), null);
});

test("percentage and ratio fields use basis points", () => {
  assert.equal(percentToBps(1.23), 123);
  assert.equal(percentToBps("-"), null);
  assert.equal(ratioToBps(5.6), 56000);
  assert.equal(ratioToBps(0), 0);
});

test("venue mapping derives the Eastmoney market prefix", () => {
  assert.equal(eastmoneyMarketPrefix("CN_A", "SSE"), "1");
  assert.equal(eastmoneyMarketPrefix("CN_A", "SZSE"), "0");
  assert.equal(eastmoneyMarketPrefix("CN_A", "BSE"), "0");
  assert.equal(eastmoneyMarketPrefix("HK", "HKEX"), "116");
  assert.equal(eastmoneyMarketPrefix("US", "NASDAQ"), "105");
  assert.equal(eastmoneyMarketPrefix("US", "NYSE"), "106");
  assert.equal(eastmoneyMarketPrefix("US", "NYSE_AMERICAN"), "107");
  assert.equal(secid(A_SHARE), "0.000001");
});

test("quote clock resolves the trade date in the market timezone", () => {
  const epoch = 1795568028;
  assert.equal(quoteClock(epoch, "CN_A").tradeDate, "2026-11-25");
  assert.equal(quoteClock(epoch, "US").tradeDate, "2026-11-24");
  assert.match(quoteClock(epoch, "HK").asOf, /^2026-11-/u);
});

test("mapped quote keeps OHLC legal and derives market cap", () => {
  const mapped = mapQuote(
    A_SHARE,
    {
      f2: 12.34,
      f3: 1.23,
      f4: 0.15,
      f5: 12345678,
      f6: 152000000,
      f8: 0.56,
      f9: 5.6,
      f12: "000001",
      f13: 0,
      f15: 12.5,
      f16: 12.1,
      f17: 12.2,
      f18: 12.19,
      f20: 239000000000,
      f21: 238000000000,
      f23: 0.5,
      f124: 1795568028,
    },
    "2026-11-25",
  );
  assert.equal(mapped.skipped, null);
  assert.equal(mapped.snapshot.lastPriceMinor, "1234");
  assert.equal(mapped.snapshot.changeBps, 123);
  assert.equal(mapped.snapshot.peTtmBps, 56000);
  assert.equal(mapped.snapshot.totalMarketCapMinor, "23900000000000");
  assert.ok(
    Number(mapped.snapshot.highMinor) >= Number(mapped.snapshot.openMinor) &&
      Number(mapped.snapshot.highMinor) >= Number(mapped.snapshot.lastPriceMinor),
  );
  assert.ok(
    Number(mapped.snapshot.lowMinor) <= Number(mapped.snapshot.openMinor) &&
      Number(mapped.snapshot.lowMinor) <= Number(mapped.snapshot.lastPriceMinor),
  );
  assert.equal(mapped.daily.tradeDate, "2026-11-25");
  assert.ok(Number(mapped.marketCap.sharesTotal) > 0);
});

test("quotes without a last price are skipped, never invented", () => {
  const mapped = mapQuote(
    A_SHARE,
    { f2: "-", f3: "-", f12: "000001", f13: 0, f18: 12, f124: 1795568028 },
    "2026-11-25",
  );
  assert.equal(mapped.snapshot, null);
  assert.equal(mapped.skipped, "no last price");
});

test("a ticker mismatch is rejected instead of mapping the wrong company", () => {
  const mapped = mapQuote(
    A_SHARE,
    { f2: 12.34, f12: "600519", f13: 1, f124: 1795568028 },
    "2026-11-25",
  );
  assert.equal(mapped.skipped, "ticker mismatch");
});
