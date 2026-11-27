#!/usr/bin/env node
/**
 * Eastmoney quote snapshot importer for sdkwork-stocks.
 *
 * The instrument master is seeded from the sdkwork-company listing directory.
 * This tool refreshes the market side of that master from the public Eastmoney
 * quote endpoint and emits deterministic SQL for:
 *
 * - `stock_quote_snapshot`   one latest quote per instrument (lists/watchlists)
 * - `stock_quote_daily`      one OHLC bar per instrument and trade date
 * - `stock_market_cap_daily` total/float market cap per instrument and date
 * - `stock_ingest_checkpoint` success/failure cursor for the quote feed
 *
 * The SQL is idempotent (upsert on the natural keys). It is not committed:
 * quotes are runtime data. Apply it with `--apply` (Postgres) or hand it to the
 * database lifecycle runner.
 *
 * Conventions:
 * - Money is stored as a decimal string in currency minor units (`*_minor`);
 *   Eastmoney reports major units, so every amount is multiplied by 100.
 * - Percent fields become basis points (`percent * 100`).
 * - PE/PB are dimensionless ratios, stored as ratio * 10000 (`1.0 = 10000`).
 * - `trade_date` is the quote timestamp resolved in the market's timezone.
 *
 * Usage:
 *   node tools/stock_quote_import.mjs --check
 *   node tools/stock_quote_import.mjs --fetch --emit-sql .cache/stock-quotes.sql
 *   node tools/stock_quote_import.mjs --apply --limit 50
 *   node tools/stock_quote_import.mjs --fixture tests/fixtures/eastmoney-quotes.json --emit-sql .cache/quotes.sql
 */

import { readFileSync, writeFileSync } from "node:fs";
import path from "node:path";
import { fileURLToPath, pathToFileURL } from "node:url";
import { createRequire } from "node:module";

const TOOL_DIR = path.dirname(fileURLToPath(import.meta.url));
const REPO_ROOT = path.resolve(TOOL_DIR, "..");
const INSTRUMENT_SEED = path.join(
  REPO_ROOT,
  "database",
  "seeds",
  "common",
  "003_stock_instruments.sql",
);
const CACHE_DIR = path.join(REPO_ROOT, ".cache");
const QUOTE_ENDPOINT = "https://push2.eastmoney.com/api/qt/ulist.np/get";
const QUOTE_FIELDS = "f2,f3,f4,f5,f6,f8,f9,f12,f13,f14,f15,f16,f17,f18,f20,f21,f23,f124";
const SOURCE = "eastmoney:ulist";
const TENANT_ID = "100001";
const BATCH_SIZE = 80;
const MARKET_TIMEZONE = {
  CN_A: "Asia/Shanghai",
  HK: "Asia/Hong_Kong",
  US: "America/New_York",
};

/**
 * Bars dropped because the source published an inconsistent intraday range.
 * Reported so an upstream data-quality regression is visible instead of silent.
 * @type {string[]}
 */
const inconsistentBars = [];

/** @typedef {{ id: string, tenantId: string, marketCode: string, exchangeCode: string, ticker: string, currencyCode: string }} Instrument */

function parseArgs(argv) {
  const options = {
    fetch: false,
    check: false,
    apply: false,
    fixture: "",
    emitSql: "",
    cache: path.join(CACHE_DIR, "eastmoney-quotes.json"),
    limit: 0,
    tradeDate: "",
  };
  for (let index = 0; index < argv.length; index += 1) {
    const token = argv[index];
    if (token === "--fetch") options.fetch = true;
    else if (token === "--check") options.check = true;
    else if (token === "--apply") options.apply = true;
    else if (token === "--fixture") options.fixture = argv[++index] ?? "";
    else if (token === "--emit-sql") options.emitSql = argv[++index] ?? "";
    else if (token === "--cache") options.cache = argv[++index] ?? "";
    else if (token === "--limit") options.limit = Number(argv[++index] ?? 0);
    else if (token === "--trade-date") options.tradeDate = argv[++index] ?? "";
  }
  return options;
}

function sqlText(value) {
  if (value === null || value === undefined) return "NULL";
  return `'${String(value).replaceAll("'", "''")}'`;
}

function sqlNumber(value) {
  if (value === null || value === undefined || !Number.isFinite(Number(value))) return "NULL";
  return String(Math.trunc(Number(value)));
}

function readInstruments() {
  const text = readFileSync(INSTRUMENT_SEED, "utf8");
  const rows = [];
  let index = 0;
  while (index < text.length) {
    if (text[index] !== "(") {
      index += 1;
      continue;
    }
    let cursor = index + 1;
    while (cursor < text.length && /\s/u.test(text[cursor])) cursor += 1;
    if (text[cursor] !== "'") {
      index += 1;
      continue;
    }
    const fields = [];
    let field = "";
    let inQuote = false;
    let closed = false;
    for (let scan = cursor; scan < text.length; scan += 1) {
      const character = text[scan];
      if (inQuote) {
        if (character === "'") {
          if (text[scan + 1] === "'") {
            field += "'";
            scan += 1;
          } else inQuote = false;
        } else field += character;
      } else if (character === "'") {
        inQuote = true;
      } else if (character === ",") {
        fields.push(field.trim());
        field = "";
      } else if (character === ")") {
        fields.push(field.trim());
        rows.push(fields);
        index = scan;
        closed = true;
        break;
      } else field += character;
    }
    if (!closed) break;
    index += 1;
  }
  const instruments = [];
  for (const fields of rows) {
    if (!fields[0]?.startsWith("stock-instrument-")) continue;
    instruments.push({
      id: fields[0],
      tenantId: fields[1],
      companyId: fields[2],
      listingId: fields[3],
      marketCode: fields[4],
      exchangeCode: fields[5],
      boardCode: fields[6] === "NULL" ? null : fields[6],
      ticker: fields[7],
      isin: fields[8] === "NULL" ? null : fields[8],
      securityType: fields[9],
      shareClass: fields[10],
      currencyCode: fields[11],
      lotSize: Number(fields[12]),
    });
  }
  return instruments;
}

/**
 * @param {string} marketCode
 * @param {string} exchangeCode
 * @returns {string}
 */
export function eastmoneyMarketPrefix(marketCode, exchangeCode) {
  if (marketCode === "CN_A") {
    return exchangeCode === "SSE" ? "1" : "0";
  }
  if (marketCode === "HK") return "116";
  if (marketCode === "US") {
    if (exchangeCode === "NYSE") return "106";
    if (exchangeCode === "NYSE_AMERICAN") return "107";
    if (exchangeCode === "NYSE_TEXAS") return "106";
    return "105";
  }
  return "0";
}

/**
 * @param {Instrument} instrument
 * @returns {string}
 */
export function secid(instrument) {
  return `${eastmoneyMarketPrefix(instrument.marketCode, instrument.exchangeCode)}.${instrument.ticker}`;
}

/**
 * Convert an Eastmoney major-unit amount to a minor-unit decimal string.
 * @param {unknown} value
 * @returns {string | null}
 */
export function toMinor(value) {
  if (value === null || value === undefined || value === "" || value === "-") return null;
  const number = Number(value);
  if (!Number.isFinite(number)) return null;
  return String(Math.round(number * 100));
}

/**
 * @param {unknown} value
 * @returns {string | null}
 */
export function toIntegerString(value) {
  if (value === null || value === undefined || value === "" || value === "-") return null;
  const number = Number(value);
  if (!Number.isFinite(number)) return null;
  return String(Math.round(number));
}

/**
 * Largest value the `*_bps INTEGER` columns can hold.
 *
 * `change_bps`, `amplitude_bps`, `turnover_bps`, `pe_ttm_bps`, `pb_bps` and
 * `dividend_yield_bps` are 32-bit integers, so a ratio above ~214,748 cannot be
 * represented. A PE that high is not a real valuation (it comes from a
 * near-zero EPS on a penny stock), and writing a clamped number would claim a
 * value the source never published. Such a reading is recorded as `NULL`
 * ("not meaningful") instead, which is what a market terminal shows too.
 */
const BPS_MAX = 2_147_483_647;

/**
 * @param {number | null} value
 * @returns {number | null}
 */
function boundedBps(value) {
  if (value === null) return null;
  if (!Number.isFinite(value)) return null;
  if (Math.abs(value) > BPS_MAX) return null;
  return value;
}

/**
 * Percent -> basis points.
 * @param {unknown} value
 * @returns {number | null}
 */
export function percentToBps(value) {
  if (value === null || value === undefined || value === "" || value === "-") return null;
  const number = Number(value);
  if (!Number.isFinite(number)) return null;
  return boundedBps(Math.round(number * 100));
}

/**
 * Dimensionless ratio -> basis points (1.0 => 10000).
 * @param {unknown} value
 * @returns {number | null}
 */
export function ratioToBps(value) {
  if (value === null || value === undefined || value === "" || value === "-") return null;
  const number = Number(value);
  if (!Number.isFinite(number)) return null;
  return boundedBps(Math.round(number * 10000));
}

/**
 * @param {number} epochSeconds
 * @param {string} marketCode
 * @returns {{ asOf: string, tradeDate: string }}
 */
export function quoteClock(epochSeconds, marketCode) {
  const instant = new Date(epochSeconds * 1000);
  const timeZone = MARKET_TIMEZONE[marketCode] ?? "UTC";
  const tradeDate = new Intl.DateTimeFormat("en-CA", {
    timeZone,
    year: "numeric",
    month: "2-digit",
    day: "2-digit",
  }).format(instant);
  return { asOf: instant.toISOString(), tradeDate };
}

/**
 * @param {Instrument} instrument
 * @param {Record<string, unknown>} quote
 * @param {string} fallbackTradeDate
 * @returns {{ snapshot: Record<string, unknown> | null, daily: Record<string, unknown> | null, marketCap: Record<string, unknown> | null, skipped: string | null }}
 */
export function mapQuote(instrument, quote, fallbackTradeDate) {
  if (!quote || quote.f12 === undefined) {
    return { snapshot: null, daily: null, marketCap: null, skipped: "missing quote" };
  }
  if (String(quote.f12).toUpperCase() !== instrument.ticker.toUpperCase()) {
    return { snapshot: null, daily: null, marketCap: null, skipped: "ticker mismatch" };
  }
  const lastPriceMinor = toMinor(quote.f2);
  if (lastPriceMinor === null) {
    return { snapshot: null, daily: null, marketCap: null, skipped: "no last price" };
  }
  const epoch = Number(quote.f124);
  const clock = Number.isFinite(epoch) && epoch > 0
    ? quoteClock(epoch, instrument.marketCode)
    : { asOf: new Date().toISOString(), tradeDate: fallbackTradeDate };
  const openMinor = toMinor(quote.f17);
  const highMinor = toMinor(quote.f15);
  const lowMinor = toMinor(quote.f16);
  const prevCloseMinor = toMinor(quote.f18);
  const changeMinor = toMinor(quote.f4);
  const changeBps = percentToBps(quote.f3);
  const amplitudeBps =
    highMinor !== null && lowMinor !== null && prevCloseMinor !== null && Number(prevCloseMinor) !== 0
      ? boundedBps(
          Math.round(
            ((Number(highMinor) - Number(lowMinor)) / Number(prevCloseMinor)) * 10000,
          ),
        )
      : null;
  const totalMarketCapMinor = toMinor(quote.f20);
  const floatMarketCapMinor = toMinor(quote.f21);
  const snapshot = {
    instrumentId: instrument.id,
    lastPriceMinor,
    openMinor,
    highMinor,
    lowMinor,
    prevCloseMinor,
    changeMinor,
    changeBps,
    amplitudeBps,
    // `stock_quote_snapshot.volume` / `amount_minor` are NOT NULL: the feed
    // reports `-` for a counter that has not traded today, which means zero
    // traded value, not unknown.
    volume: toIntegerString(quote.f5) ?? "0",
    amountMinor: toMinor(quote.f6) ?? "0",
    turnoverBps: percentToBps(quote.f8),
    totalMarketCapMinor,
    floatMarketCapMinor,
    peTtmBps: ratioToBps(quote.f9),
    pbBps: ratioToBps(quote.f23),
    asOf: clock.asOf,
  };
  // A daily bar must satisfy `high >= max(open, close)` and
  // `low <= min(open, close)`. The feed occasionally publishes an inconsistent
  // intraday range (for example an open above the day's high when the open is
  // stale). Which field is wrong is unknowable, so the bar is dropped rather than
  // persisted with an invented value: G12 requires every stored OHLC bar to be
  // internally consistent, and a missing bar is honest where a patched one is not.
  const ohlcConsistent =
    openMinor !== null &&
    highMinor !== null &&
    lowMinor !== null &&
    Number(highMinor) >= Number(openMinor) &&
    Number(highMinor) >= Number(lastPriceMinor ?? openMinor) &&
    Number(lowMinor) <= Number(openMinor) &&
    Number(lowMinor) <= Number(lastPriceMinor ?? openMinor);
  if (
    openMinor !== null &&
    highMinor !== null &&
    lowMinor !== null &&
    !ohlcConsistent
  ) {
    inconsistentBars.push(
      `${instrument.marketCode}:${instrument.ticker} open=${openMinor} high=${highMinor} low=${lowMinor} close=${lastPriceMinor}`,
    );
  }
  const daily = ohlcConsistent
    ? {
        instrumentId: instrument.id,
        tradeDate: clock.tradeDate ?? fallbackTradeDate,
        openMinor,
        highMinor,
        lowMinor,
        closeMinor: lastPriceMinor,
        prevCloseMinor,
        changeMinor,
        changeBps,
        volume: toIntegerString(quote.f5) ?? "0",
        amountMinor: toMinor(quote.f6) ?? "0",
        turnoverBps: percentToBps(quote.f8),
      }
    : null;
  const rejectedBar = daily
    ? null
    : {
        instrumentId: instrument.id,
        tradeDate: clock.tradeDate ?? fallbackTradeDate,
      };
  let marketCap = null;
  if (totalMarketCapMinor !== null && Number(lastPriceMinor) > 0) {
    const sharesTotal = Math.round(Number(totalMarketCapMinor) / Number(lastPriceMinor));
    const sharesFloat =
      floatMarketCapMinor !== null
        ? Math.round(Number(floatMarketCapMinor) / Number(lastPriceMinor))
        : sharesTotal;
    marketCap = {
      instrumentId: instrument.id,
      tradeDate: clock.tradeDate ?? fallbackTradeDate,
      sharesTotal: String(sharesTotal),
      sharesFloat: String(sharesFloat),
      totalMarketCapMinor,
      floatMarketCapMinor: floatMarketCapMinor ?? totalMarketCapMinor,
    };
  }
  return { snapshot, daily, marketCap, rejectedBar, skipped: null };
}

async function fetchQuotes(secids, attempt = 0) {
  const url = `${QUOTE_ENDPOINT}?fltt=2&invt=2&fields=${QUOTE_FIELDS}&secids=${encodeURIComponent(secids.join(","))}`;
  try {
    const response = await fetch(url, {
      headers: {
        Referer: "https://quote.eastmoney.com/",
        "User-Agent": "Mozilla/5.0 (compatible; SDKWorkStocksQuote/1.0)",
      },
      signal: AbortSignal.timeout(15000),
    });
    if (!response.ok) {
      throw new Error(`HTTP ${response.status}`);
    }
    const payload = await response.json();
    const rows = payload?.data?.diff;
    if (!Array.isArray(rows)) {
      throw new Error("quote payload missing data.diff");
    }
    return rows;
  } catch (error) {
    if (attempt >= 2) {
      throw error;
    }
    const delay = 500 * (attempt + 1);
    await new Promise((resolve) => setTimeout(resolve, delay));
    return fetchQuotes(secids, attempt + 1);
  }
}

function chunks(items, size) {
  const result = [];
  for (let index = 0; index < items.length; index += size) {
    result.push(items.slice(index, index + size));
  }
  return result;
}

/**
 * @param {Instrument[]} instruments
 * @param {string} fixturePath
 * @returns {Promise<Map<string, Record<string, unknown>>>}
 */
async function loadQuotes(instruments, fixturePath) {
  if (fixturePath) {
    const fixture = JSON.parse(readFileSync(path.resolve(REPO_ROOT, fixturePath), "utf8"));
    const map = new Map();
    for (const row of fixture.diff ?? fixture) {
      map.set(`${row.f13}.${row.f12}`, row);
    }
    return map;
  }
  const map = new Map();
  const groups = new Map();
  for (const instrument of instruments) {
    const prefix = eastmoneyMarketPrefix(instrument.marketCode, instrument.exchangeCode);
    if (!groups.has(prefix)) groups.set(prefix, []);
    groups.get(prefix).push(instrument);
  }
  for (const [prefix, group] of groups) {
    for (const batch of chunks(group, BATCH_SIZE)) {
      const rows = await fetchQuotes(batch.map((instrument) => `${prefix}.${instrument.ticker}`));
      for (const row of rows) {
        map.set(`${row.f13}.${row.f12}`, row);
      }
      process.stderr.write(
        `[stock_quote_import] fetched ${batch.length} instruments for market prefix ${prefix}\n`,
      );
    }
  }
  return map;
}

function buildSql(instruments, quotes, tradeDate) {
  const now = new Date().toISOString();
  const currencyById = new Map(instruments.map((instrument) => [instrument.id, instrument.currencyCode]));
  const snapshots = [];
  const dailies = [];
  const marketCaps = [];
  const skipped = [];
  /** Bars dropped by `mapQuote` because the source OHLC range was inconsistent. */
  const inconsistentBarKeys = [];
  for (const instrument of instruments) {
    const key = `${eastmoneyMarketPrefix(instrument.marketCode, instrument.exchangeCode)}.${instrument.ticker}`;
    const quote = quotes.get(key);
    const mapped = mapQuote(instrument, quote, tradeDate);
    if (mapped.skipped) {
      skipped.push({ instrumentId: instrument.id, reason: mapped.skipped });
      continue;
    }
    snapshots.push(mapped.snapshot);
    if (mapped.daily) {
      dailies.push(mapped.daily);
    } else if (mapped.rejectedBar) {
      // The instrument produced a quote but its OHLC range was inconsistent, so
      // no bar is written and any previously stored bar for that day is removed.
      inconsistentBarKeys.push(mapped.rejectedBar);
    }
    if (mapped.marketCap) marketCaps.push(mapped.marketCap);
  }
  const lines = [
    "-- Stock quote snapshot refresh generated by tools/stock_quote_import.mjs.",
    `-- source: ${SOURCE}`,
    `-- generated_at: ${now}`,
    `-- instruments: ${instruments.length}, snapshots: ${snapshots.length}, daily: ${dailies.length}, market_caps: ${marketCaps.length}, skipped: ${skipped.length}`,
    "",
  ];
  if (snapshots.length > 0) {
    lines.push(
      "INSERT INTO stock_quote_snapshot (",
      "    id, tenant_id, instrument_id, last_price_minor, open_minor, high_minor,",
      "    low_minor, prev_close_minor, change_minor, change_bps, amplitude_bps,",
      "    volume, amount_minor, turnover_bps, total_market_cap_minor,",
      "    float_market_cap_minor, pe_ttm_bps, pb_bps, as_of, source, created_at, updated_at",
      ")",
      "VALUES",
      snapshots
        .map(
          (row) =>
            `    (${sqlText(`stock-quote-snapshot-${row.instrumentId.replace(/^stock-instrument-/u, "")}`)}, ${sqlText(TENANT_ID)}, ${sqlText(row.instrumentId)}, ${sqlText(row.lastPriceMinor)}, ${sqlText(row.openMinor)}, ${sqlText(row.highMinor)}, ${sqlText(row.lowMinor)}, ${sqlText(row.prevCloseMinor)}, ${sqlText(row.changeMinor)}, ${sqlNumber(row.changeBps)}, ${sqlNumber(row.amplitudeBps)}, ${sqlText(row.volume)}, ${sqlText(row.amountMinor)}, ${sqlNumber(row.turnoverBps)}, ${sqlText(row.totalMarketCapMinor)}, ${sqlText(row.floatMarketCapMinor)}, ${sqlNumber(row.peTtmBps)}, ${sqlNumber(row.pbBps)}, ${sqlText(row.asOf)}, ${sqlText(SOURCE)}, ${sqlText(now)}, ${sqlText(now)})`,
        )
        .join(",\n"),
      "ON CONFLICT (tenant_id, instrument_id) DO UPDATE SET",
      "    last_price_minor = EXCLUDED.last_price_minor,",
      "    open_minor = EXCLUDED.open_minor,",
      "    high_minor = EXCLUDED.high_minor,",
      "    low_minor = EXCLUDED.low_minor,",
      "    prev_close_minor = EXCLUDED.prev_close_minor,",
      "    change_minor = EXCLUDED.change_minor,",
      "    change_bps = EXCLUDED.change_bps,",
      "    amplitude_bps = EXCLUDED.amplitude_bps,",
      "    volume = EXCLUDED.volume,",
      "    amount_minor = EXCLUDED.amount_minor,",
      "    turnover_bps = EXCLUDED.turnover_bps,",
      "    total_market_cap_minor = EXCLUDED.total_market_cap_minor,",
      "    float_market_cap_minor = EXCLUDED.float_market_cap_minor,",
      "    pe_ttm_bps = EXCLUDED.pe_ttm_bps,",
      "    pb_bps = EXCLUDED.pb_bps,",
      "    as_of = EXCLUDED.as_of,",
      "    source = EXCLUDED.source,",
      "    updated_at = EXCLUDED.updated_at;",
      "",
    );
  }
  if (dailies.length > 0) {
    lines.push(
      "INSERT INTO stock_quote_daily (",
      "    id, tenant_id, instrument_id, trade_date, open_minor, high_minor,",
      "    low_minor, close_minor, prev_close_minor, change_minor, change_bps,",
      "    volume, amount_minor, turnover_bps, is_adjusted, source, ingested_at,",
      "    created_at, updated_at",
      ")",
      "VALUES",
      dailies
        .map(
          (row) =>
            `    (${sqlText(`stock-quote-daily-${row.instrumentId.replace(/^stock-instrument-/u, "")}-${row.tradeDate}`)}, ${sqlText(TENANT_ID)}, ${sqlText(row.instrumentId)}, ${sqlText(row.tradeDate)}, ${sqlText(row.openMinor)}, ${sqlText(row.highMinor)}, ${sqlText(row.lowMinor)}, ${sqlText(row.closeMinor)}, ${sqlText(row.prevCloseMinor)}, ${sqlText(row.changeMinor)}, ${sqlNumber(row.changeBps)}, ${sqlText(row.volume)}, ${sqlText(row.amountMinor)}, ${sqlNumber(row.turnoverBps)}, FALSE, ${sqlText(SOURCE)}, ${sqlText(now)}, ${sqlText(now)}, ${sqlText(now)})`,
        )
        .join(",\n"),
      "ON CONFLICT (tenant_id, instrument_id, trade_date) DO UPDATE SET",
      "    open_minor = EXCLUDED.open_minor,",
      "    high_minor = EXCLUDED.high_minor,",
      "    low_minor = EXCLUDED.low_minor,",
      "    close_minor = EXCLUDED.close_minor,",
      "    prev_close_minor = EXCLUDED.prev_close_minor,",
      "    change_minor = EXCLUDED.change_minor,",
      "    change_bps = EXCLUDED.change_bps,",
      "    volume = EXCLUDED.volume,",
      "    amount_minor = EXCLUDED.amount_minor,",
      "    turnover_bps = EXCLUDED.turnover_bps,",
      "    source = EXCLUDED.source,",
      "    ingested_at = EXCLUDED.ingested_at,",
      "    updated_at = EXCLUDED.updated_at;",
      "",
    );
  }
  if (marketCaps.length > 0) {
    lines.push(
      "INSERT INTO stock_market_cap_daily (",
      "    id, tenant_id, instrument_id, trade_date, shares_total, shares_float,",
      "    total_market_cap_minor, float_market_cap_minor, currency_code, source,",
      "    created_at, updated_at",
      ")",
      "VALUES",
      marketCaps
        .map(
          (row) =>
            `    (${sqlText(`stock-market-cap-daily-${row.instrumentId.replace(/^stock-instrument-/u, "")}-${row.tradeDate}`)}, ${sqlText(TENANT_ID)}, ${sqlText(row.instrumentId)}, ${sqlText(row.tradeDate)}, ${sqlText(row.sharesTotal)}, ${sqlText(row.sharesFloat)}, ${sqlText(row.totalMarketCapMinor)}, ${sqlText(row.floatMarketCapMinor)}, ${sqlText(currencyById.get(row.instrumentId) ?? "CNY")}, ${sqlText(`${SOURCE}:derived-shares`)}, ${sqlText(now)}, ${sqlText(now)})`,
        )
        .join(",\n"),
      "ON CONFLICT (tenant_id, instrument_id, trade_date) DO UPDATE SET",
      "    shares_total = EXCLUDED.shares_total,",
      "    shares_float = EXCLUDED.shares_float,",
      "    total_market_cap_minor = EXCLUDED.total_market_cap_minor,",
      "    float_market_cap_minor = EXCLUDED.float_market_cap_minor,",
      "    source = EXCLUDED.source,",
      "    updated_at = EXCLUDED.updated_at;",
      "",
    );
  }
  // A bar this run rejects must not survive from an earlier run. The daily table
  // is keyed (tenant, instrument, trade_date), so the rejected rows are deleted
  // explicitly; otherwise a stale inconsistent bar would sit next to a correct
  // snapshot and break the G12 OHLC invariant indefinitely.
  if (inconsistentBarKeys.length > 0) {
    const values = inconsistentBarKeys
      .map(
        (row) =>
          `    (${sqlText(TENANT_ID)}, ${sqlText(row.instrumentId)}, ${sqlText(row.tradeDate)})`,
      )
      .join(",\n");
    lines.push(
      "DELETE FROM stock_quote_daily d",
      "USING (VALUES",
      values,
      ") AS v(tenant_id, instrument_id, trade_date)",
      "WHERE d.tenant_id = v.tenant_id",
      "  AND d.instrument_id = v.instrument_id",
      "  AND d.trade_date = v.trade_date;",
      "",
    );
  }
  lines.push(
    "INSERT INTO stock_ingest_checkpoint (",
    "    id, tenant_id, source_id, dataset, cursor, last_success_at, status,",
    "    error_message, created_at, updated_at",
    ")",
    "VALUES",
    `    (${sqlText("stock-ingest-checkpoint-eastmoney-quotes")}, ${sqlText(TENANT_ID)}, ${sqlText(SOURCE)}, 'quotes', ${sqlText(now)}, ${sqlText(now)}, 'idle', NULL, ${sqlText(now)}, ${sqlText(now)})`,
    "ON CONFLICT (tenant_id, source_id, dataset) DO UPDATE SET",
    "    cursor = EXCLUDED.cursor,",
    "    last_success_at = EXCLUDED.last_success_at,",
    "    status = EXCLUDED.status,",
    "    error_message = EXCLUDED.error_message,",
    "    updated_at = EXCLUDED.updated_at;",
    "",
  );
  return { sql: lines.join("\n"), snapshots, dailies, marketCaps, skipped };
}

async function applySql(sql) {
  let pg;
  try {
    pg = createRequire(import.meta.url)("pg");
  } catch {
    try {
      pg = createRequire(import.meta.url)(
        path.join(REPO_ROOT, "..", "sdkwork-company", ".cache", "pg-client", "node_modules", "pg"),
      );
    } catch {
      throw new Error("--apply requires the pg module; install it or use --emit-sql");
    }
  }
  const client = new pg.Client({
    host: process.env.SDKWORK_DATABASE_HOST ?? "127.0.0.1",
    port: Number(process.env.SDKWORK_DATABASE_PORT ?? 5432),
    database: process.env.SDKWORK_DATABASE_NAME ?? "sdkwork_ai_dev",
    user: process.env.SDKWORK_DATABASE_USERNAME ?? "sdkwork_ai_dev",
    password: process.env.SDKWORK_DATABASE_PASSWORD ?? "",
  });
  await client.connect();
  try {
    const schema = process.env.SDKWORK_DATABASE_SCHEMA;
    if (schema) {
      await client.query(`SET search_path TO ${schema.replaceAll(/[^a-zA-Z0-9_]/gu, "")}, public`);
    }
    await client.query(sql);
  } finally {
    await client.end();
  }
}

function defaultTradeDate() {
  return new Intl.DateTimeFormat("en-CA", {
    timeZone: "Asia/Shanghai",
    year: "numeric",
    month: "2-digit",
    day: "2-digit",
  }).format(new Date());
}

async function checkFixture() {
  const instruments = readInstruments();
  if (instruments.length === 0) {
    throw new Error("instrument seed produced no rows");
  }
  const fixturePath = path.join(REPO_ROOT, "tests", "fixtures", "eastmoney-quotes.json");
  const quotes = await loadQuotes(instruments.slice(0, 4), fixturePath);
  const sample = instruments.slice(0, 4);
  let mapped = 0;
  for (const instrument of sample) {
    const key = `${eastmoneyMarketPrefix(instrument.marketCode, instrument.exchangeCode)}.${instrument.ticker}`;
    const result = mapQuote(instrument, quotes.get(key), defaultTradeDate());
    if (!result.skipped) mapped += 1;
  }
  process.stdout.write(
    `[stock_quote_import] check ok instruments=${instruments.length} fixture_mapped=${mapped}/${sample.length}\n`,
  );
}

async function main() {
  const options = parseArgs(process.argv.slice(2));
  if (options.check) {
    await checkFixture();
    return;
  }
  const instruments = options.limit > 0 ? readInstruments().slice(0, options.limit) : readInstruments();
  const quotes = options.fixture
    ? await loadQuotes(instruments, options.fixture)
    : await loadQuotes(instruments, "");
  if (!options.fixture) {
    const { mkdirSync } = await import("node:fs");
    mkdirSync(path.dirname(path.resolve(REPO_ROOT, options.cache)), { recursive: true });
    writeFileSync(path.resolve(REPO_ROOT, options.cache), `${JSON.stringify({ generatedAt: new Date().toISOString(), diff: [...quotes.values()] })}\n`, "utf8");
  }
  const { sql, snapshots, dailies, marketCaps, skipped } = buildSql(
    instruments,
    quotes,
    options.tradeDate || defaultTradeDate(),
  );
  if (options.emitSql) {
    const output = path.resolve(REPO_ROOT, options.emitSql);
    const { mkdirSync } = await import("node:fs");
    mkdirSync(path.dirname(output), { recursive: true });
    writeFileSync(output, sql, "utf8");
    process.stderr.write(`[stock_quote_import] wrote ${path.relative(REPO_ROOT, output)}\n`);
  }
  if (options.apply) {
    await applySql(sql);
  }
  process.stdout.write(
    `[stock_quote_import] instruments=${instruments.length} snapshots=${snapshots.length} daily=${dailies.length} market_caps=${marketCaps.length} skipped=${skipped.length}\n`,
  );
  if (inconsistentBars.length > 0) {
    process.stderr.write(
      `[stock_quote_import] WARNING: dropped ${inconsistentBars.length} inconsistent OHLC bar(s); ` +
        `the source published high < open/close or low > open/close: ` +
        `${inconsistentBars.slice(0, 5).join("; ")}${inconsistentBars.length > 5 ? "; …" : ""}\n`,
    );
  }
}

if (process.argv[1] && import.meta.url === pathToFileURL(process.argv[1]).href) {
  await main();
}
