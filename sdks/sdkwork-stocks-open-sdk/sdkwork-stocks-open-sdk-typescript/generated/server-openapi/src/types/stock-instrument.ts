export interface StockInstrument {
  id: string;
  tenantId?: string;
  companyId: string;
  listingId: string;
  marketCode: string;
  exchangeCode: string;
  boardCode?: string | null;
  ticker: string;
  /** Company display name resolved in the request locale (Accept-Language), falling back to the zh-CN projection. */
  name: string;
  isin?: string | null;
  securityType: string;
  shareClass: string;
  currencyCode: string;
  lotSize: number;
  listedAt?: string | null;
  delistedAt?: string | null;
  isTradable: boolean;
  status: string;
  source?: string;
}
