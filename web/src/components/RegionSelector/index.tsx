// Copied and adapted from Seerr (https://github.com/seerr-team/seerr) src/components/RegionSelector/index.tsx
// Copyright (c) 2020 sct and Seerr contributors. MIT License. See THIRD_PARTY_LICENSES.md.

import useSettings from '@app/hooks/useSettings';
import type { DiscoverRegion } from '@app/types/discover';
import defineMessages from '@app/utils/defineMessages';
import { useIntl } from 'react-intl';
import useSWR from 'swr';

const messages = defineMessages('components.RegionSelector', {
  worldwide: 'Worldwide',
  regionServerDefault: 'Default ({region})',
});

/** What a user picks to see the worldwide charts while the server has a country. */
export const WORLDWIDE = 'all';

interface RegionSelectorProps {
  id: string;
  value: string;
  name: string;
  describedBy?: string;
  /** A user's own choice, which can be left at the server's */
  isUserSetting?: boolean;
  onChange: (fieldName: string, region: string) => void;
}

/** The countries that have a chart of their own, as a plain select. */
const RegionSelector = ({
  id,
  name,
  value,
  describedBy,
  isUserSetting = false,
  onChange,
}: RegionSelectorProps) => {
  const intl = useIntl();
  const { currentSettings } = useSettings();
  const { data: regions } = useSWR<DiscoverRegion[]>(
    '/api/v1/discover/regions'
  );

  const nameOf = (code: string) =>
    intl.formatDisplayName(code, { type: 'region', fallback: 'none' }) ??
    regions?.find((region) => region.code === code)?.name ??
    code;
  const sorted = [...(regions ?? [])]
    .map((region) => ({ code: region.code, name: nameOf(region.code) }))
    .sort((a, b) => a.name.localeCompare(b.name, intl.locale));
  const worldwide = intl.formatMessage(messages.worldwide);
  const serverRegion = currentSettings.discoverRegion;

  return (
    <select
      id={id}
      name={name}
      value={value}
      aria-describedby={describedBy}
      onChange={(e) => onChange(name, e.target.value)}
    >
      {isUserSetting ? (
        <>
          <option value="">
            {intl.formatMessage(messages.regionServerDefault, {
              region:
                serverRegion && serverRegion !== WORLDWIDE
                  ? nameOf(serverRegion)
                  : worldwide,
            })}
          </option>
          <option value={WORLDWIDE}>{worldwide}</option>
        </>
      ) : (
        <option value="">{worldwide}</option>
      )}
      {sorted.map((region) => (
        <option key={region.code} value={region.code}>
          {region.name}
        </option>
      ))}
    </select>
  );
};

export default RegionSelector;
