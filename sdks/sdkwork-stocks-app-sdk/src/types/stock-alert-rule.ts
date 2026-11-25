export interface StockAlertRule {
  id: string;
  watchlistItemId: string;
  instrumentId?: string;
  ticker?: string;
  marketCode?: string;
  ruleType: 'price_above' | 'price_below' | 'change_above' | 'change_below' | 'volume_spike';
  thresholdBps?: number | null;
  thresholdMinor?: string | null;
  channel: 'inbox' | 'email';
  cooldownSeconds: number;
  enabled: boolean;
  lastTriggeredAt?: string | null;
  createdAt: string;
  updatedAt: string;
}
