import type { SdkWorkPageData } from './sdk-work-page-data';

export interface SdkWorkListResponse {
  code: 0;
  data: unknown & SdkWorkPageData;
  traceId: string;
}
