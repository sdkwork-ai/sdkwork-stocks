import { createClient } from "sdkwork-stocks-open-sdk-generated-typescript";

const configuredBaseUrl = import.meta.env.VITE_SDKWORK_STOCKS_APPLICATION_PUBLIC_HTTP_URL;
const baseUrl =
  typeof configuredBaseUrl === "string" && configuredBaseUrl.trim()
    ? configuredBaseUrl.trim()
    : "http://127.0.0.1:18083";

export const stocksClient = createClient({ baseUrl });

export type MarketCode = "CN_A" | "HK" | "US";

export interface MarketRow {
  id: string;
  ticker: string;
  marketCode: string;
  boardCode: string;
  currencyCode: string;
  lastPriceMinor: string | null;
  changeBps: number | null;
  changeMinor: string | null;
  totalMarketCapMinor: string | null;
  asOf: string | null;
}

export interface BarPoint {
  tradeDate: string;
  closeMinor: string;
}

function text(value: unknown): string {
  return typeof value === "string" ? value : "";
}

function integer(value: unknown): number | null {
  return typeof value === "number" && Number.isFinite(value) ? value : null;
}

export async function loadMarket(marketCode?: MarketCode, query?: string): Promise<MarketRow[]> {
  const page = await stocksClient.stocks.instruments.list({
    marketCode,
    q: query?.trim() || undefined,
    page: 1,
    pageSize: 50,
  });
  const instruments = page.items ?? [];
  const ids = instruments.map((item) => text(item.id)).filter(Boolean);
  const snapshots = ids.length
    ? await stocksClient.stocks.quotes.snapshots.list({ instrumentIds: ids.join(",") })
    : { items: [] as Record<string, unknown>[] };
  const byInstrument = new Map(
    (snapshots.items ?? []).map((item) => [text(item.instrumentId), item]),
  );
  return instruments.map((instrument) => {
    const id = text(instrument.id);
    const snapshot = byInstrument.get(id);
    return {
      id,
      ticker: text(instrument.ticker),
      marketCode: text(instrument.marketCode),
      boardCode: text(instrument.boardCode),
      currencyCode: text(instrument.currencyCode),
      lastPriceMinor: snapshot ? text(snapshot.lastPriceMinor) || null : null,
      changeBps: snapshot ? integer(snapshot.changeBps) : null,
      changeMinor: snapshot ? text(snapshot.changeMinor) || null : null,
      totalMarketCapMinor: snapshot ? text(snapshot.totalMarketCapMinor) || null : null,
      asOf: snapshot ? text(snapshot.asOf) || null : null,
    };
  });
}

export async function loadBars(instrumentId: string): Promise<BarPoint[]> {
  const page = await stocksClient.stocks.quotes.daily.list(instrumentId, { pageSize: 90 });
  return (page.items ?? [])
    .map((item) => ({
      tradeDate: text(item.tradeDate),
      closeMinor: text(item.closeMinor),
    }))
    .filter((item) => item.tradeDate && item.closeMinor)
    .reverse();
}

const currencyFormatter = new Intl.NumberFormat("zh-CN", { maximumFractionDigits: 0 });

const CURRENCY_SYMBOL: Record<string, string> = {
  CNY: "¥",
  USD: "$",
  HKD: "HK$",
};

export function formatMinor(
  value: string | null,
  currencyCode = "CNY",
  empty = "—",
): string {
  if (!value) return empty;
  try {
    const minor = BigInt(value);
    const major = minor / 100n;
    const cents = (minor % 100n).toString().padStart(2, "0");
    return `${CURRENCY_SYMBOL[currencyCode] ?? currencyCode}${currencyFormatter.format(major)}.${cents}`;
  } catch {
    return empty;
  }
}

export function formatCompactMinor(value: string | null): string {
  if (!value) return "—";
  try {
    const minor = BigInt(value);
    const major = Number(minor / 100n);
    if (!Number.isFinite(major)) return "—";
    const units = [
      { limit: 1e12, suffix: "万亿" },
      { limit: 1e8, suffix: "亿" },
      { limit: 1e4, suffix: "万" },
    ];
    const unit = units.find((entry) => Math.abs(major) >= entry.limit);
    return unit ? `${(major / unit.limit).toFixed(2)}${unit.suffix}` : String(major);
  } catch {
    return "—";
  }
}

export function formatBps(value: number | null): string {
  if (value === null) return "—";
  return `${(value / 100).toFixed(2)}%`;
}
