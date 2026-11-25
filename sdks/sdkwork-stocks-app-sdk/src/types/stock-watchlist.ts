export interface StockWatchlist {
  id: string;
  name: string;
  description?: string | null;
  isDefault: boolean;
  visibility: 'private' | 'shared';
  itemCount: number;
  createdAt: string;
  updatedAt: string;
}
