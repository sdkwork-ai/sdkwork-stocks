export interface StockQuoteSnapshot {
  instrumentId: string;
  lastPriceMinor: string;
  openMinor?: string | null;
  highMinor?: string | null;
  lowMinor?: string | null;
  prevCloseMinor?: string | null;
  changeMinor?: string | null;
  changeBps?: number | null;
  amplitudeBps?: number | null;
  volume?: string;
  amountMinor?: string;
  turnoverBps?: number | null;
  totalMarketCapMinor?: string | null;
  floatMarketCapMinor?: string | null;
  peTtmBps?: number | null;
  pbBps?: number | null;
  dividendYieldBps?: number | null;
  week52HighMinor?: string | null;
  week52LowMinor?: string | null;
  asOf: string;
  source: string;
}
