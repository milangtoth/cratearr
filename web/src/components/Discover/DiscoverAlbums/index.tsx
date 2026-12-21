import DiscoverList from '@app/components/Discover/DiscoverList';
import DiscoverTabs from '@app/components/Discover/DiscoverTabs';
import GenreSelect from '@app/components/Discover/GenreSelect';
import { sliderTitles } from '@app/components/Discover/constants';
import { useUpdateQueryParams } from '@app/hooks/useUpdateQueryParams';
import { useRouter } from 'next/router';
import { useIntl } from 'react-intl';

/** Popular albums, with a choice of genre, and new releases. */
const DiscoverAlbums = () => {
  const intl = useIntl();
  const router = useRouter();
  const updateQueryParams = useUpdateQueryParams({});
  const isNew = router.query.tab === 'new';
  const genre = (router.query.genre as string | undefined) ?? '';

  return (
    <DiscoverList
      key={isNew ? 'new' : 'popular'}
      title={intl.formatMessage(
        isNew ? sliderTitles.newReleases : sliderTitles.popularAlbums
      )}
      endpoint={
        isNew
          ? '/api/v1/discover/albums/new'
          : '/api/v1/discover/albums/popular'
      }
      options={isNew || !genre ? undefined : { genre }}
      kind="albums"
    >
      <DiscoverTabs
        tabs={[
          {
            href: '/discover/albums',
            label: intl.formatMessage(sliderTitles.popularAlbums),
            active: !isNew,
          },
          {
            href: '/discover/albums?tab=new',
            label: intl.formatMessage(sliderTitles.newReleases),
            active: isNew,
          },
        ]}
      />
      {!isNew && (
        <div className="mb-4">
          <GenreSelect
            value={genre}
            onChange={(value) => updateQueryParams('genre', value)}
          />
        </div>
      )}
    </DiscoverList>
  );
};

export default DiscoverAlbums;
