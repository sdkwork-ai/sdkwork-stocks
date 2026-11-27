#!/usr/bin/env node
/**
 * Benchmark index constituent importer for sdkwork-stocks.
 *
 * `stock_index` shipped with 13 benchmark indices and no members, so an index
 * screen or an index-weighted market overview had nothing to read. This tool
 * resolves the constituent list of every index whose membership is published on
 * the public index-constituent endpoint and emits `005_stock_index_members.sql`.
 *
 * Membership is aligned to the instrument master rather than to raw tickers: a
 * member resolves to `stock_instrument` by `(market, ticker)`, so a constituent
 * that is not a tradable instrument in this library is skipped and reported
 * instead of being written as a dangling reference.
 *
 * Coverage today is the A-share index family (`SSE`, `SZSE`, `CSI` codes). The
 * Hang Seng and US index families are recorded as uncovered in the generated
 * header when the endpoint does not publish them, so the gap stays visible.
 *
 * Usage:
 *   node tools/stock_index_member_import.mjs             # fetch + write
 *   node tools/stock_index_member_import.mjs --offline   # reuse cache
 *   node tools/stock_index_member_import.mjs --check     # verify seed
 */

import { createHash } from "node:crypto";
import { existsSync, mkdirSync, readFileSync, writeFileSync } from "node:fs";
import path from "node:path";
import { fileURLToPath } from "node:url";

const ROOT = path.resolve(path.dirname(fileURLToPath(import.meta.url)), "..");
const SEED_DIR = path.join(ROOT, "database", "seeds", "common");
const INDEX_SEED = path.join(SEED_DIR, "002_stock_indices.sql");
const INSTRUMENT_SEED = path.join(SEED_DIR, "003_stock_instruments.sql");
const OUTPUT = path.join(SEED_DIR, "005_stock_index_members.sql");
const CACHE_DIR = path.join(ROOT, ".cache", "stock-index-members");
const MANIFEST = path.join(
  ROOT,
  "database",
  "imports",
  "stock-index-members",
  "source.manifest.json",
);

const TENANT = "100001";
const SNAPSHOT = "2026-11-27T00:00:00Z";
const SOURCE = "eastmoney:index-component";
const ENDPOINT = "https://datacenter-web.eastmoney.com/api/data/v1/get";
const HEADERS = {
  "User-Agent": "Mozilla/5.0 (compatible; SDKWorkCompanyDirectory/1.0)",
  Referer: "https://data.eastmoney.com/",
};
const PAGE_SIZE = 500;
const MAX_ATTEMPTS = 4;

function parseArgs(argv) {
  const options = { offline: false, check: false, refresh: false };
  for (const token of argv) {
    if (token === "--offline") options.offline = true;
    else if (token === "--check") options.check = true;
    else if (token === "--refresh") options.refresh = true;
  }
  return options;
}

function sleep(ms) {
  return new Promise((resolve) => setTimeout(resolve, ms));
}

function sqlText(value) {
  return `'${String(value ?? "").replace(/'/gu, "''")}'`;
}

function sqlNullableInt(value) {
  return value === null || value === undefined || !Number.isFinite(Number(value))
    ? "NULL"
    : String(Math.round(Number(value)));
}

function hash(value) {
  return createHash("sha1").update(String(value)).digest("hex").slice(0, 16);
}

/** Index codes published by the constituent endpoint, read from the index seed. */
function readIndices() {
  const text = readFileSync(INDEX_SEED, "utf8");
  const indices = [];
  const pattern =
    /\(\s*'(?<id>stock-index-[^']+)',\s*'[^']*',\s*'(?<market>CN_A|HK|US)',\s*'(?<code>[^']+)',\s*'(?<name>(?:[^']|'')*)'/gu;
  for (const match of text.matchAll(pattern)) {
    indices.push({
      id: match.groups.id,
      market: match.groups.market,
      code: match.groups.code,
      name: match.groups.name.replaceAll("''", "'"),
    });
  }
  return indices;
}

/** market + ticker -> instrument id, from the instrument master. */
function readInstrumentIndex() {
  const text = readFileSync(INSTRUMENT_SEED, "utf8");
  const byMarketTicker = new Map();
  const pattern =
    /\(\s*'(?<id>stock-instrument-[^']+)',\s*'[^']*',\s*'[^']*',\s*'[^']*',\s*'(?<market>CN_A|HK|US)',\s*'[^']*',\s*(?:NULL|'[^']*'),\s*'(?<ticker>[^']+)'/gu;
  for (const match of text.matchAll(pattern)) {
    byMarketTicker.set(`${match.groups.market}|${match.groups.ticker}`, match.groups.id);
  }
  return byMarketTicker;
}

/**
 * Fetch every constituent page for one index code.
 *
 * @returns {Promise<{rows: Array<object>, published: boolean}>} `published` is
 *   false when the endpoint does not carry this index family, which is a coverage
 *   gap rather than an error.
 */
async function fetchMembers(indexCode, options) {
  const cachePath = path.join(CACHE_DIR, `${indexCode}.json`);
  if (!options.refresh && existsSync(cachePath)) {
    try {
      const cached = JSON.parse(readFileSync(cachePath, "utf8"));
      return { rows: cached.rows ?? [], published: cached.published ?? true };
    } catch {
      // fall through
    }
  }
  if (options.offline) return { rows: [], published: false };

  const collected = [];
  let published = false;
  for (let page = 1; page <= 40; page += 1) {
    const url =
      `${ENDPOINT}?reportName=RPT_INDEX_COMPONENT&columns=ALL` +
      `&pageSize=${PAGE_SIZE}&pageNumber=${page}&sortColumns=SECURITY_CODE&sortTypes=1` +
      `&filter=` +
      encodeURIComponent(`(INDEX_CODE="${indexCode}")`);
    let payload = null;
    let lastError = null;
    for (let attempt = 1; attempt <= MAX_ATTEMPTS; attempt += 1) {
      try {
        const response = await fetch(url, { headers: HEADERS });
        if (!response.ok) throw new Error(`HTTP ${response.status}`);
        payload = await response.json();
        lastError = null;
        break;
      } catch (error) {
        lastError = error;
        if (attempt < MAX_ATTEMPTS) await sleep(400 * 2 ** (attempt - 1));
      }
    }
    if (lastError) throw new Error(`${indexCode} page ${page}: ${lastError.message}`);
    if (!payload.success) {
      // "返回数据为空" means this index is not published here.
      if (/数据为空/u.test(String(payload.message ?? ""))) break;
      throw new Error(`${indexCode}: ${payload.message ?? "unsuccessful payload"}`);
    }
    published = true;
    const rows = payload.result?.data ?? [];
    collected.push(...rows);
    const pages = Number(payload.result?.pages ?? 1);
    if (page >= pages || rows.length === 0) break;
  }

  mkdirSync(CACHE_DIR, { recursive: true });
  writeFileSync(cachePath, `${JSON.stringify({ rows: collected, published })}\n`);
  return { rows: collected, published };
}

function render(indexMembers, coverage) {
  const lines = [
    "-- Benchmark index constituents, resolved against the instrument master.",
    "-- Generated by tools/stock_index_member_import.mjs. Do not hand-edit.",
    `-- snapshot: ${SNAPSHOT}`,
    `-- source: ${SOURCE}`,
    `-- rows: ${indexMembers.length}`,
    "--",
    "-- Covered: " + (coverage.covered.map((c) => `${c.code}=${c.members}`).join(", ") || "none"),
    "-- Not published by the source (no members written): " +
      (coverage.uncovered.map((c) => c.code).join(", ") || "none"),
    "",
  ];
  if (indexMembers.length === 0) return lines.join("\n");
  const values = indexMembers.map(
    (row) =>
      `    (${sqlText(row.id)}, ${sqlText(TENANT)}, ${sqlText(row.indexId)}, ${sqlText(row.instrumentId)}, ${sqlNullableInt(row.weightBps)}, ${sqlText(SNAPSHOT)}, NULL, ${sqlText(SOURCE)}, ${sqlText(SNAPSHOT)}, ${sqlText(SNAPSHOT)})`,
  );
  lines.push(
    "INSERT INTO stock_index_member (",
    "    id, tenant_id, index_id, instrument_id, weight_bps, effective_from,",
    "    effective_to, source, created_at, updated_at",
    ")",
    "VALUES",
    `${values.join(",\n")}`,
    "ON CONFLICT (tenant_id, index_id, instrument_id, effective_from) DO UPDATE SET",
    "    weight_bps = EXCLUDED.weight_bps,",
    "    effective_to = EXCLUDED.effective_to,",
    "    source = EXCLUDED.source,",
    "    updated_at = EXCLUDED.updated_at;",
    "",
  );
  return lines.join("\n");
}

async function main() {
  const options = parseArgs(process.argv.slice(2));

  if (options.check) {
    if (!existsSync(OUTPUT)) throw new Error(`generated seed missing: ${OUTPUT}`);
    const seed = readFileSync(OUTPUT, "utf8");
    const declared = Number(/-- rows: (\d+)/u.exec(seed)?.[1] ?? 0);
    const tuples = (seed.match(/\('stock-index-member-[0-9a-f]{16}'/gu) ?? []).length;
    if (declared !== tuples) {
      throw new Error(`index member count drift declared=${declared} tuples=${tuples}`);
    }
    process.stdout.write(`[stock_index_members] check ok rows=${declared}\n`);
    return;
  }

  const indices = readIndices();
  const instrumentIndex = readInstrumentIndex();
  const indexMembers = [];
  const coverage = { covered: [], uncovered: [] };
  let unresolved = 0;

  for (const index of indices) {
    const { rows, published } = await fetchMembers(index.code, options);
    if (!published) {
      coverage.uncovered.push(index);
      continue;
    }
    let members = 0;
    for (const row of rows) {
      const ticker = String(row.SECURITY_CODE ?? "").trim();
      if (!ticker) continue;
      const instrumentId = instrumentIndex.get(`${index.market}|${ticker}`);
      if (!instrumentId) {
        unresolved += 1;
        continue;
      }
      const key = `${index.id}|${instrumentId}|${SNAPSHOT}`;
      indexMembers.push({
        id: `stock-index-member-${hash(key)}`,
        indexId: index.id,
        instrumentId,
        weightBps: null,
      });
      members += 1;
    }
    coverage.covered.push({ code: index.code, members });
  }

  // One row per (index, instrument, effective_from).
  const unique = new Map();
  for (const row of indexMembers) unique.set(row.id, row);
  const sql = render([...unique.values()].sort((l, r) => l.id.localeCompare(r.id)), coverage);
  writeFileSync(OUTPUT, sql, "utf8");

  mkdirSync(path.dirname(MANIFEST), { recursive: true });
  writeFileSync(
    MANIFEST,
    `${JSON.stringify(
      {
        schemaVersion: 1,
        kind: "sdkwork.stocks.index-member-source",
        generatedAt: SNAPSHOT,
        tenantId: TENANT,
        source: SOURCE,
        url: ENDPOINT,
        indices: indices.length,
        covered: coverage.covered,
        uncovered: coverage.uncovered.map((index) => index.code),
        unresolvedMembers: unresolved,
        members: unique.size,
        seedFile: path.relative(ROOT, OUTPUT).replaceAll(path.sep, "/"),
        seedChecksum: `sha256:${createHash("sha256").update(sql).digest("hex")}`,
      },
      null,
      2,
    )}\n`,
  );
  process.stdout.write(
    `[stock_index_members] wrote ${unique.size} members across ${coverage.covered.length} indices ` +
      `(unresolved=${unresolved}, unpublished=${coverage.uncovered.length}) ` +
      `${JSON.stringify(coverage.covered)}\n`,
  );
}

main().catch((error) => {
  process.stderr.write(`[stock_index_members] ${error.message}\n`);
  process.exitCode = 1;
});
