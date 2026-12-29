#!/usr/bin/env node
/**
 * Build the `stock_instrument` seed from the sdkwork-company listed directory.
 *
 * The company module owns company identity and exchange listings; the stocks
 * module owns the tradable instrument universe. This importer keeps the two
 * aligned without a database-level foreign key: every instrument carries the
 * stable `company_id` / `listing_id` values and derives its own deterministic
 * `stock-instrument-*` id from the listing id.
 *
 * Usage:
 *   node tools/stock_instrument_seed_import.mjs
 *   node tools/stock_instrument_seed_import.mjs --check
 *   node tools/stock_instrument_seed_import.mjs --source ../sdkwork-company/database/seeds/common/009_listed_company_listings.sql
 */
import fs from 'node:fs';
import path from 'node:path';
import crypto from 'node:crypto';
import { fileURLToPath } from 'node:url';

const TOOL_DIR = path.dirname(fileURLToPath(import.meta.url));
const REPO_ROOT = path.resolve(TOOL_DIR, '..');
const DEFAULT_SOURCE = path.resolve(
  REPO_ROOT,
  '../sdkwork-company/database/seeds/common/009_listed_company_listings.sql',
);
const OUTPUT_PATH = path.join(REPO_ROOT, 'database/seeds/common/003_stock_instruments.sql');
const TRANSLATION_OUTPUT_PATH = path.join(
  REPO_ROOT,
  'database/seeds/common/004_stock_instrument_translations.sql',
);
const MANIFEST_PATH = path.join(REPO_ROOT, 'database/imports/stock-instruments/source.manifest.json');

const TENANT_ID = '100001';

const LISTING_PATTERN = /^\s*\('([^']*)',\s*'([^']*)',\s*'([^']*)',\s*'([^']*)',\s*'([^']*)',\s*'([^']*)',\s*(NULL|'[^']*'),\s*'([^']*)',\s*(NULL|'[^']*'),\s*(NULL|'[^']*'),\s*(NULL|'[^']*'),\s*'([^']*)'/u;

const LOT_SIZE_BY_MARKET = { CN_A: 100, HK: 100, US: 1 };
const LOT_SIZE_DEFAULT = 1;

function parseArgs(argv) {
  const options = { source: DEFAULT_SOURCE, check: false };
  for (let index = 0; index < argv.length; index += 1) {
    const token = argv[index];
    if (token === '--source') {
      options.source = path.resolve(argv[index + 1] ?? '');
      index += 1;
    } else if (token === '--check') {
      options.check = true;
    }
  }
  return options;
}

function unquote(value) {
  return value === 'NULL' ? null : value.replace(/^'|'$/gu, '');
}

function sqlLiteral(value) {
  if (value === null || value === undefined) {
    return 'NULL';
  }
  return `'${String(value).replace(/'/gu, "''")}'`;
}

function readSource(sourcePath) {
  if (!fs.existsSync(sourcePath)) {
    throw new Error(`listed directory seed not found: ${sourcePath}`);
  }
  const text = fs.readFileSync(sourcePath, 'utf8');
  const snapshotMatch = text.match(/^-- snapshot: (.+)$/mu);
  const rows = [];
  for (const line of text.split(/\r?\n/u)) {
    const match = line.match(LISTING_PATTERN);
    if (!match) {
      continue;
    }
    rows.push({
      listingId: match[1],
      tenantId: match[2],
      companyId: match[4],
      marketCode: match[5],
      exchangeCode: match[6],
      boardCode: unquote(match[7]) ?? '',
      ticker: match[8],
      isin: unquote(match[9]),
      currencyCode: unquote(match[10]),
      listingDate: unquote(match[11]),
      listingStatus: match[12],
    });
  }
  return { rows, snapshot: snapshotMatch?.[1]?.trim() ?? null };
}

/**
 * Read the company display names the instrument read model projects.
 *
 * The stocks module has no cross-schema join, so the instrument carries the
 * company name itself. Both the default-locale projection and the other locales
 * come from the company i18n seeds, which keeps one source of truth: renaming a
 * company updates one file in sdkwork-company and this seed follows.
 *
 * @param {string} companyCommonDir
 * @returns {{ zh: Map<string,string>, byLocale: Map<string, Map<string,string>> }}
 */
function readCompanyNames(companyCommonDir) {
  const zh = new Map();
  const byLocale = new Map();
  const read = (file) => {
    const absolute = path.join(companyCommonDir, file);
    return fs.existsSync(absolute) ? fs.readFileSync(absolute, 'utf8') : null;
  };

  // The base profile seed is the zh-CN projection.
  const profilesText = read('008_listed_company_profiles.sql');
  if (profilesText) {
    const pattern = /^\s*\('([^']*)',\s*'[^']*',\s*'[^']*',\s*'((?:[^']|'')*)'/gmu;
    for (const match of profilesText.matchAll(pattern)) {
      const id = match[1];
      if (!id.startsWith('company-listed-')) continue;
      zh.set(id, match[2].replaceAll("''", "'"));
    }
  }

  // The translation seed carries every other locale.
  const translationsText = read('033_company_profile_translations.sql');
  if (translationsText) {
    const pattern =
      /'company-profile-translation-[^']+', '100001', '[^']*', '((?:company-listed-[^']+))', '([a-zA-Z-]+)', 'display_name', '((?:[^']|'')*)'/gu;
    for (const match of translationsText.matchAll(pattern)) {
      const companyId = match[1];
      const locale = match[2];
      const value = match[3].replaceAll("''", "'");
      if (!companyId || !locale || !value) continue;
      if (!byLocale.has(locale)) byLocale.set(locale, new Map());
      byLocale.get(locale).set(companyId, value);
    }
  }
  return { zh, byLocale };
}


function toInstrument(row, companyNames) {
  const slug = row.listingId.replace(/^company-listing-/u, '');
  const lotSize = LOT_SIZE_BY_MARKET[row.marketCode] ?? LOT_SIZE_DEFAULT;
  const listed = row.listingStatus === 'listed';
  return {
    id: `stock-instrument-${slug}`,
    tenantId: row.tenantId,
    companyId: row.companyId,
    listingId: row.listingId,
    marketCode: row.marketCode,
    exchangeCode: row.exchangeCode,
    boardCode: row.boardCode,
    ticker: row.ticker,
    isin: row.isin,
    companyName: companyNames?.get(row.companyId) ?? '',
    securityType: 'common_stock',
    shareClass: 'ordinary',
    currencyCode: row.currencyCode ?? 'CNY',
    lotSize,
    priceTickMinor: '1',
    listedAt: row.listingDate,
    delistedAt: listed ? null : row.listingDate,
    isTradable: listed,
    status: listed ? 'active' : 'delisted',
  };
}

function buildSql(instruments, snapshot, sourcePath) {
  const createdAt = snapshot ?? '1970-01-01T00:00:00Z';
  const lines = [
    '-- Tradable instrument master derived from the sdkwork-company listed directory.',
    '-- Generated by tools/stock_instrument_seed_import.mjs.',
    '-- Do not hand-edit; rerun the importer after the company directory snapshot changes.',
    `-- source: ${path.relative(REPO_ROOT, sourcePath).replace(/\\/gu, '/')}`,
    `-- snapshot: ${createdAt}`,
    `-- rows: ${instruments.length}`,
    '',
    'INSERT INTO stock_instrument (',
    '    id, tenant_id, company_id, listing_id, market_code, exchange_code,',
    '    board_code, ticker, isin, company_name, security_type, share_class,',
    '    currency_code, lot_size, price_tick_minor, listed_at, delisted_at,',
    '    is_tradable, status, source, created_at, updated_at',
    ')',
    'VALUES',
  ];
  const tuples = instruments.map((instrument) => {
    const values = [
      sqlLiteral(instrument.id),
      sqlLiteral(instrument.tenantId),
      sqlLiteral(instrument.companyId),
      sqlLiteral(instrument.listingId),
      sqlLiteral(instrument.marketCode),
      sqlLiteral(instrument.exchangeCode),
      sqlLiteral(instrument.boardCode || null),
      sqlLiteral(instrument.ticker),
      sqlLiteral(instrument.isin),
      sqlLiteral(instrument.companyName),
      sqlLiteral(instrument.securityType),
      sqlLiteral(instrument.shareClass),
      sqlLiteral(instrument.currencyCode),
      String(instrument.lotSize),
      sqlLiteral(instrument.priceTickMinor),
      sqlLiteral(instrument.listedAt),
      sqlLiteral(instrument.delistedAt),
      instrument.isTradable ? 'TRUE' : 'FALSE',
      sqlLiteral(instrument.status),
      sqlLiteral('company:listed-directory'),
      sqlLiteral(createdAt),
      sqlLiteral(createdAt),
    ];
    return `    (${values.join(', ')})`;
  });
  return `${lines.join('\n')}\n${tuples.join(',\n')}\nON CONFLICT (id) DO UPDATE SET
    tenant_id = EXCLUDED.tenant_id,
    company_id = EXCLUDED.company_id,
    listing_id = EXCLUDED.listing_id,
    market_code = EXCLUDED.market_code,
    exchange_code = EXCLUDED.exchange_code,
    board_code = EXCLUDED.board_code,
    ticker = EXCLUDED.ticker,
    isin = EXCLUDED.isin,
    company_name = EXCLUDED.company_name,
    security_type = EXCLUDED.security_type,
    share_class = EXCLUDED.share_class,
    currency_code = EXCLUDED.currency_code,
    lot_size = EXCLUDED.lot_size,
    price_tick_minor = EXCLUDED.price_tick_minor,
    listed_at = EXCLUDED.listed_at,
    delisted_at = EXCLUDED.delisted_at,
    is_tradable = EXCLUDED.is_tradable,
    status = EXCLUDED.status,
    source = EXCLUDED.source,
    updated_at = EXCLUDED.updated_at;
`;
}

/**
 * Render the localized instrument-name seed.
 *
 * `stock_instrument.company_name` already carries the zh-CN projection, so only
 * the other locales need rows. A locale with no translated name is skipped
 * rather than written as an empty string: a missing row makes the read path fall
 * back to the projection, which is the documented behaviour.
 *
 * @param {Array<object>} instruments
 * @param {Map<string, Map<string, string>>} byLocale companyId -> locale -> name
 * @param {string} createdAt
 */
function buildTranslationSql(instruments, byLocale, createdAt) {
  const companyOfInstrument = new Map(
    instruments.map((instrument) => [instrument.id, instrument.companyId]),
  );
  const rows = [];
  for (const [locale, names] of [...byLocale.entries()].sort()) {
    if (locale === 'zh-CN') continue;
    for (const instrument of instruments) {
      const value = names.get(companyOfInstrument.get(instrument.id) ?? '');
      if (!value) continue;
      rows.push({
        id: `stock-instrument-translation-${instrument.id.replace(/^stock-instrument-/u, '')}-${locale}`,
        instrumentId: instrument.id,
        locale,
        value,
      });
    }
  }
  const header = [
    '-- Localized instrument display names derived from the sdkwork-company i18n seeds.',
    '-- Generated by tools/stock_instrument_seed_import.mjs. Do not hand-edit.',
    `-- snapshot: ${createdAt}`,
    `-- rows: ${rows.length}`,
    '',
  ];
  if (rows.length === 0) return `${header.join('\n')}`;
  const values = rows.map(
    (row) =>
      `    (${sqlLiteral(row.id)}, ${sqlLiteral(TENANT_ID)}, ${sqlLiteral(row.instrumentId)}, ${sqlLiteral(row.locale)}, 'name', ${sqlLiteral(row.value)}, 'company:listed-directory', 'active', 1, ${sqlLiteral(createdAt)}, ${sqlLiteral(createdAt)})`,
  );
  return `${header.join('\n')}INSERT INTO stock_instrument_translation (\n    id, tenant_id, instrument_id, locale, field_name, value, source,\n    status, version, created_at, updated_at\n)\nVALUES\n${values.join(',\n')}\nON CONFLICT (tenant_id, instrument_id, locale, field_name) DO UPDATE SET\n    value = EXCLUDED.value,\n    source = EXCLUDED.source,\n    status = EXCLUDED.status,\n    updated_at = EXCLUDED.updated_at;\n`;
}

function assertUnique(instruments) {
  const ids = new Set();
  const marketTickers = new Set();
  for (const instrument of instruments) {
    if (ids.has(instrument.id)) {
      throw new Error(`duplicate instrument id: ${instrument.id}`);
    }
    ids.add(instrument.id);
    const key = `${instrument.marketCode}|${instrument.ticker}|${instrument.shareClass}`;
    if (marketTickers.has(key)) {
      throw new Error(`duplicate instrument key: ${key}`);
    }
    marketTickers.add(key);
    if (!instrument.companyId || !instrument.listingId) {
      throw new Error(`instrument ${instrument.id} is missing company/listing identity`);
    }
  }
}

function main() {
  const options = parseArgs(process.argv.slice(2));
  const { rows, snapshot } = readSource(options.source);
  // The instrument read model projects the company display name, so the company
  // i18n seeds are read next to the listing directory they accompany.
  const companyNames = readCompanyNames(path.dirname(options.source));
  const instruments = rows.map((row) => toInstrument(row, companyNames.zh));
  assertUnique(instruments);
  const sql = buildSql(instruments, snapshot, options.source);
  const translationSql = buildTranslationSql(
    instruments,
    companyNames.byLocale,
    snapshot ?? '1970-01-01T00:00:00Z',
  );
  const checksum = `sha256:${crypto.createHash('sha256').update(sql, 'utf8').digest('hex')}`;
  const translationChecksum = `sha256:${crypto.createHash('sha256').update(translationSql, 'utf8').digest('hex')}`;

  const byMarket = {};
  for (const instrument of instruments) {
    byMarket[instrument.marketCode] = (byMarket[instrument.marketCode] ?? 0) + 1;
  }
  const named = instruments.filter((instrument) => instrument.companyName).length;

  if (options.check) {
    if (!fs.existsSync(OUTPUT_PATH)) {
      throw new Error(`generated seed missing: ${OUTPUT_PATH}`);
    }
    const existing = fs.readFileSync(OUTPUT_PATH, 'utf8');
    const existingChecksum = `sha256:${crypto.createHash('sha256').update(existing, 'utf8').digest('hex')}`;
    if (existingChecksum !== checksum) {
      throw new Error('stock instrument seed is stale; rerun without --check');
    }
    if (!fs.existsSync(TRANSLATION_OUTPUT_PATH)) {
      throw new Error(`generated seed missing: ${TRANSLATION_OUTPUT_PATH}`);
    }
    const existingTranslation = fs.readFileSync(TRANSLATION_OUTPUT_PATH, 'utf8');
    const existingTranslationChecksum = `sha256:${crypto.createHash('sha256').update(existingTranslation, 'utf8').digest('hex')}`;
    if (existingTranslationChecksum !== translationChecksum) {
      throw new Error('stock instrument translation seed is stale; rerun without --check');
    }
    process.stdout.write(
      `stock instrument seed check: ${instruments.length} instruments (${Object.entries(byMarket)
        .map(([market, count]) => `${market}=${count}`)
        .join(', ')}), ${named} with a company name\n`,
    );
    return;
  }

  fs.mkdirSync(path.dirname(OUTPUT_PATH), { recursive: true });
  fs.writeFileSync(OUTPUT_PATH, sql, 'utf8');
  fs.writeFileSync(TRANSLATION_OUTPUT_PATH, translationSql, 'utf8');
  fs.mkdirSync(path.dirname(MANIFEST_PATH), { recursive: true });
  fs.writeFileSync(
    MANIFEST_PATH,
    `${JSON.stringify(
      {
        schemaVersion: 1,
        kind: 'sdkwork.stocks.instrument-import',
        source: path.relative(REPO_ROOT, options.source).replace(/\\/gu, '/'),
        snapshot,
        instruments: instruments.length,
        byMarket,
        checksum,
        generatedAt: new Date().toISOString(),
      },
      null,
      2,
    )}\n`,
    'utf8',
  );
  process.stdout.write(
    `stock instrument seed written: ${instruments.length} instruments (${Object.entries(byMarket)
      .map(([market, count]) => `${market}=${count}`)
      .join(', ')})\n`,
  );
}

main();
