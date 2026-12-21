import DiscoverList from '@app/components/Discover/DiscoverList';
import { sliderTitles } from '@app/components/Discover/constants';
import type { SimilarArtists } from '@app/types/discover';
import type { NextPage } from 'next';
import { useIntl } from 'react-intl';

const DiscoverSimilarPage: NextPage = () => {
  const intl = useIntl();
  return (
    <DiscoverList<Pick<SimilarArtists, 'basedOn'>>
      title={(first) =>
        first?.basedOn
          ? intl.formatMessage(sliderTitles.similarArtists, {
              name: first.basedOn.name,
            })
          : intl.formatMessage(sliderTitles.similarArtistsPlain)
      }
      endpoint="/api/v1/discover/artists/similar"
      kind="artists"
    />
  );
};

export default DiscoverSimilarPage;
