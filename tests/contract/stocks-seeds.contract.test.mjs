import { test } from 'node:test';
import assert from 'node:assert/strict';
import fs from 'node:fs';
import path from 'node:path';
import { fileURLToPath } from 'node:url';
import { execFileSync } from 'node:child_process';

const REPO_ROOT = path.resolve(path.dirname(fileURLToPath(import.meta.url)), '../..');

function read(relativePath) {
  return fs.readFileSync(path.join(REPO_ROOT, relativePath), 'utf8');
}

test('instrument seed matches the company listed directory snapshot', () => {
  const output = execFileSync(
    process.execPath,
    [path.join(REPO_ROOT, 'tools/stock_instrument_seed_import.mjs'), '--check'],
    { encoding: 'utf8' },
  );
  // The instrument count follows the company directory snapshot, so the contract
  // is "the seed reproduces from the directory and every instrument is named",
  // not a frozen total.
  const match = output.match(
    /(\d+) instruments \(CN_A=(\d+), HK=(\d+), US=(\d+)\), (\d+) with a company name/u,
  );
  assert.ok(match, `unexpected check output: ${output}`);
  const [, total, cnA, hk, us, named] = match.map(Number);
  assert.ok(total > 0, 'instrument seed must not be empty');
  assert.equal(cnA + hk + us, total, 'market totals must add up to the instrument count');
  assert.equal(named, total, 'every instrument must carry a company name');
});

test('instrument rows are unique and carry company identity', () => {
  const sql = read('database/seeds/common/003_stock_instruments.sql');
  const ids = new Set();
  const marketTickers = new Set();
  let rows = 0;
  for (const line of sql.split(/\r?\n/u)) {
    const match = line.match(
      /^\s*\('([^']+)', '([^']+)', '([^']+)', '([^']+)', '([^']+)', '[^']+', (?:NULL|'[^']*'), '([^']+)', (?:NULL|'[^']*'), '((?:[^']|'')*)',/u,
    );
    if (!match) {
      continue;
    }
    rows += 1;
    assert.equal(ids.has(match[1]), false, `duplicate instrument id ${match[1]}`);
    ids.add(match[1]);
    assert.ok(match[3].startsWith('company-listed-'), `missing company id for ${match[1]}`);
    assert.ok(match[4].startsWith('company-listing-'), `missing listing id for ${match[1]}`);
    assert.ok(match[7].length > 0, `missing company name for ${match[1]}`);
    const key = `${match[5]}|${match[6]}`;
    assert.equal(marketTickers.has(key), false, `duplicate instrument key ${key}`);
    marketTickers.add(key);
  }
  assert.ok(rows > 0, 'instrument seed must not be empty');
});

test('instrument translation seed covers every instrument in en-US', () => {
  const instruments = read('database/seeds/common/003_stock_instruments.sql');
  const translations = read('database/seeds/common/004_stock_instrument_translations.sql');
  const instrumentIds = new Set();
  for (const line of instruments.split(/\r?\n/u)) {
    const match = line.match(/^\s*\('(stock-instrument-[^']+)',/u);
    if (match) instrumentIds.add(match[1]);
  }
  const translated = new Set();
  for (const line of translations.split(/\r?\n/u)) {
    const match = line.match(/^\s*\('stock-instrument-translation-[^']+', '[^']+', '(stock-instrument-[^']+)', 'en-US', 'name',/u);
    if (match) translated.add(match[1]);
  }
  assert.ok(instrumentIds.size > 0, 'instrument seed must not be empty');
  assert.equal(
    translated.size,
    instrumentIds.size,
    'every instrument needs an en-US display name',
  );
});

test('seed manifest loads sources, indices, instruments and their names in dependency order', () => {
  const manifest = JSON.parse(read('database/seeds/seed.manifest.json'));
  for (const profile of ['minimal', 'standard']) {
    assert.deepEqual(manifest.profiles[profile].common, [
      'common/001_stock_quote_sources.sql',
      'common/002_stock_indices.sql',
      'common/003_stock_instruments.sql',
      'common/004_stock_instrument_translations.sql',
      'common/005_stock_index_members.sql',
    ]);
  }
});

test('index members resolve to instruments and cover the published indices', () => {
  const instruments = read('database/seeds/common/003_stock_instruments.sql');
  const indices = read('database/seeds/common/002_stock_indices.sql');
  const members = read('database/seeds/common/005_stock_index_members.sql');

  const instrumentIds = new Set();
  for (const line of instruments.split(/\r?\n/u)) {
    const match = line.match(/^\s*\('(stock-instrument-[^']+)',/u);
    if (match) instrumentIds.add(match[1]);
  }
  const indexIds = new Set();
  for (const line of indices.split(/\r?\n/u)) {
    const match = line.match(/^\s*\('(stock-index-[^']+)',/u);
    if (match) indexIds.add(match[1]);
  }

  const seen = new Set();
  const memberIndexes = new Set();
  let rows = 0;
  for (const line of members.split(/\r?\n/u)) {
    const match = line.match(
      /^\s*\('(stock-index-member-[0-9a-f]{16})', '[^']+', '(stock-index-[^']+)', '(stock-instrument-[^']+)',/u,
    );
    if (!match) continue;
    rows += 1;
    assert.equal(seen.has(match[1]), false, `duplicate index member id ${match[1]}`);
    seen.add(match[1]);
    assert.ok(indexIds.has(match[2]), `member references unknown index ${match[2]}`);
    assert.ok(instrumentIds.has(match[3]), `member references unknown instrument ${match[3]}`);
    memberIndexes.add(match[2]);
  }
  assert.ok(rows > 0, 'index member seed must not be empty');
  // The benchmark family must be covered across all three markets, not just A-shares.
  assert.ok(memberIndexes.size >= 6, `expected at least 6 covered indices, got ${memberIndexes.size}`);
  const coveredCodes = new Set();
  for (const line of indices.split(/\r?\n/u)) {
    const code = line.match(/^\s*\('(stock-index-[^']+)', '[^']+', '(?:CN_A|HK|US)', '([^']+)'/u);
    if (code && memberIndexes.has(code[1])) coveredCodes.add(code[2]);
  }
  for (const expected of ['000300', 'HSI', 'HSCEI', 'SPX', 'DJI']) {
    assert.ok(coveredCodes.has(expected), `index ${expected} must carry constituents`);
  }
});

test('database contract exposes the market-data tables', () => {
  const contract = read('database/contract/schema.yaml');
  for (const table of [
    'stock_instrument',
    'stock_quote_daily',
    'stock_quote_snapshot',
    'stock_market_cap_daily',
    'stock_corporate_action',
    'stock_adjustment_factor',
    'stock_index',
    'stock_index_member',
    'stock_watchlist',
    'stock_watchlist_item',
    'stock_alert_rule',
    'stock_quote_source',
    'stock_fx_rate',
    'stock_ingest_checkpoint',
  ]) {
    assert.match(contract, new RegExp(`- name: ${table}\\b`, 'u'), `missing ${table} in contract`);
  }
});
