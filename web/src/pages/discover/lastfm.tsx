import DiscoverList from '@app/components/Discover/DiscoverList';
import { sliderTitles } from '@app/components/Discover/constants';
import type { NextPage } from 'next';
import { useIntl } from 'react-intl';

const DiscoverLastfmPage: NextPage = () => {
  const intl = useIntl();
  return (
    <DiscoverList
      title={intl.formatMessage(sliderTitles.lastfmArtists)}
      endpoint="/api/v1/discover/lastfm/artists"
      kind="artists"
    />
  );
};

export default DiscoverLastfmPage;
