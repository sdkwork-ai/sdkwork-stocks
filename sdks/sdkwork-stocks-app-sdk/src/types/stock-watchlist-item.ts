export interface StockWatchlistItem {
  id: string;
  instrumentId: string;
  ticker: string;
  /** Company display name resolved in the request locale (Accept-Language), falling back to the zh-CN projection. */
  name: string;
  marketCode: string;
  note?: string | null;
  alertEnabled: boolean;
  sortOrder: number;
  addedAt: string;
}
