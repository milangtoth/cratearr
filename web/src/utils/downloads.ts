import type { Download } from '@app/types/music';
import { MediaStatus } from '@server/constants/media';

/** How often pages ask again while something is on its way. */
export const BUSY_REFRESH = 15000;

type Item = { status?: MediaStatus; download?: Download | null };

/** Music that can be requested (again). */
export const isOpen = ({ status }: Item): boolean =>
  status === undefined ||
  status === MediaStatus.UNKNOWN ||
  status === MediaStatus.DELETED;

const isBusyItem = (item: Item): boolean =>
  !!item.download || item.status === MediaStatus.PROCESSING;

/** Whether an answer (an item, a list, search or request results) has music that is downloading or on its way. */
export const hasBusy = (data: unknown): boolean => {
  if (!data || typeof data !== 'object') return false;
  if (Array.isArray(data)) return data.some(hasBusy);
  const record = data as Record<string, unknown>;
  if (Array.isArray(record.results)) return record.results.some(hasBusy);
  if (record.artist && record.albums) {
    // A request: its music
    return [record.artist, ...(record.albums as unknown[])].some((media) =>
      isBusyItem(media as Item)
    );
  }
  return isBusyItem(record as Item);
};

/** For SWR's `refreshInterval`. */
export const refreshWhileBusy = (data: unknown): number =>
  hasBusy(data) ? BUSY_REFRESH : 0;
