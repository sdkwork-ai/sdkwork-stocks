export interface StockAlertRulePatchCommand {
  enabled?: boolean;
  thresholdBps?: number;
  thresholdMinor?: string;
  cooldownSeconds?: number;
}
