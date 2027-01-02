export interface StockDailyBar {
  instrumentId: string;
  tradeDate: string;
  openMinor: string;
  highMinor: string;
  lowMinor: string;
  closeMinor: string;
  prevCloseMinor?: string | null;
  changeMinor?: string | null;
  changeBps?: number | null;
  volume?: string;
  amountMinor?: string;
  turnoverBps?: number | null;
  vwapMinor?: string | null;
  isAdjusted?: boolean;
  source: string;
  ingestedAt?: string;
}
