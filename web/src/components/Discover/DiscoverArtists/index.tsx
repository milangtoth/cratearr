import DiscoverList from '@app/components/Discover/DiscoverList';
import GenreSelect from '@app/components/Discover/GenreSelect';
import { sliderTitles } from '@app/components/Discover/constants';
import { useUpdateQueryParams } from '@app/hooks/useUpdateQueryParams';
import { useRouter } from 'next/router';
import { useIntl } from 'react-intl';

/** Popular artists, with a choice of genre. */
const DiscoverArtists = () => {
  const intl = useIntl();
  const router = useRouter();
  const updateQueryParams = useUpdateQueryParams({});
  const genre = (router.query.genre as string | undefined) ?? '';

  return (
    <DiscoverList
      title={intl.formatMessage(sliderTitles.popularArtists)}
      endpoint="/api/v1/discover/artists/popular"
      options={genre ? { genre } : undefined}
      kind="artists"
    >
      <div className="mb-4">
        <GenreSelect
          value={genre}
          onChange={(value) => updateQueryParams('genre', value)}
        />
      </div>
    </DiscoverList>
  );
};

export default DiscoverArtists;
