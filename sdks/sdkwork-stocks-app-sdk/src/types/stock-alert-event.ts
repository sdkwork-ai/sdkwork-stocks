export interface StockAlertEvent {
  id: string;
  ruleId: string;
  instrumentId: string;
  ruleType: string;
  thresholdBps?: number | null;
  thresholdMinor?: string | null;
  observedPriceMinor?: string | null;
  observedChangeBps?: number | null;
  observedVolume?: string | null;
  message: string;
  channel: 'inbox' | 'email';
  status: 'pending' | 'delivered' | 'failed';
  deliveryAttempts?: number;
  lastError?: string | null;
  triggeredAt: string;
  deliveredAt?: string | null;
}
