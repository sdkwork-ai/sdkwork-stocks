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
  assert.match(output, /13989 instruments/u);
  assert.match(output, /CN_A=5580/u);
  assert.match(output, /HK=2780/u);
  assert.match(output, /US=5629/u);
});

test('instrument rows are unique and carry company identity', () => {
  const sql = read('database/seeds/common/003_stock_instruments.sql');
  const ids = new Set();
  let rows = 0;
  for (const line of sql.split(/\r?\n/u)) {
    const match = line.match(/^\s*\('([^']+)', '([^']+)', '([^']+)', '([^']+)',/u);
    if (!match) {
      continue;
    }
    rows += 1;
    assert.equal(ids.has(match[1]), false, `duplicate instrument id ${match[1]}`);
    ids.add(match[1]);
    assert.ok(match[3].startsWith('company-listed-'), `missing company id for ${match[1]}`);
    assert.ok(match[4].startsWith('company-listing-'), `missing listing id for ${match[1]}`);
  }
  assert.equal(rows, 13989);
});

test('seed manifest loads sources, indices and instruments in dependency order', () => {
  const manifest = JSON.parse(read('database/seeds/seed.manifest.json'));
  for (const profile of ['minimal', 'standard']) {
    assert.deepEqual(manifest.profiles[profile].common, [
      'common/001_stock_quote_sources.sql',
      'common/002_stock_indices.sql',
      'common/003_stock_instruments.sql',
    ]);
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
