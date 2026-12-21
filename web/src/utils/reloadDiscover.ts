import { mutate } from 'swr';

/** Ask for every Discover list again, after the region changed. */
export const reloadDiscover = (): Promise<unknown> =>
  mutate(
    (key) => typeof key === 'string' && key.includes('/api/v1/discover/'),
    undefined,
    { revalidate: true }
  );
