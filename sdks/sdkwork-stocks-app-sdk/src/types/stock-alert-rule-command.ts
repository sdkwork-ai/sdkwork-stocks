export interface StockAlertRuleCommand {
  watchlistItemId: string;
  ruleType: 'price_above' | 'price_below' | 'change_above' | 'change_below' | 'volume_spike';
  thresholdBps?: number;
  thresholdMinor?: string;
  channel?: 'inbox' | 'email';
  cooldownSeconds?: number;
}
