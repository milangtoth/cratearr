import DiscoverList from '@app/components/Discover/DiscoverList';
import { sliderTitles } from '@app/components/Discover/constants';
import type { NextPage } from 'next';
import { useIntl } from 'react-intl';

const DiscoverRecentPage: NextPage = () => {
  const intl = useIntl();
  return (
    <DiscoverList
      title={intl.formatMessage(sliderTitles.recentlyAdded)}
      endpoint="/api/v1/discover/albums/recent"
      kind="albums"
    />
  );
};

export default DiscoverRecentPage;
