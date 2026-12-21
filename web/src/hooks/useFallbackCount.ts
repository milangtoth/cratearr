import useSettings from '@app/hooks/useSettings';
import { Permission, useUser } from '@app/hooks/useUser';
import type { FallbackCount } from '@app/types/fallback';
import useSWR from 'swr';

/**
 * How many fallback jobs wait for a manager's review, or `null` when nobody
 * should see the fallback: it is off, or the viewer does not manage requests.
 */
const useFallbackCount = (): number | null => {
  const { currentSettings } = useSettings();
  const { hasPermission } = useUser();
  const show =
    currentSettings.fallbackEnabled &&
    hasPermission(Permission.MANAGE_REQUESTS);
  const { data } = useSWR<FallbackCount>(
    show ? '/api/v1/fallback/count' : null,
    { refreshInterval: 30000 }
  );
  return show ? (data?.review ?? 0) : null;
};

export default useFallbackCount;
