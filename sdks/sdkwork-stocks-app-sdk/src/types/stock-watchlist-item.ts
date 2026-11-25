export interface StockWatchlistItem {
  id: string;
  instrumentId: string;
  ticker: string;
  marketCode: string;
  note?: string | null;
  alertEnabled: boolean;
  sortOrder: number;
  addedAt: string;
}
