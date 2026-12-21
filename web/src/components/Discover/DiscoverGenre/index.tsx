import DiscoverList from '@app/components/Discover/DiscoverList';
import DiscoverTabs from '@app/components/Discover/DiscoverTabs';
import type { DiscoverGenre as Genre } from '@app/types/discover';
import defineMessages from '@app/utils/defineMessages';
import { useRouter } from 'next/router';
import { useIntl } from 'react-intl';
import useSWR from 'swr';

const messages = defineMessages('components.Discover.DiscoverGenre', {
  artists: 'Artists',
  albums: 'Albums',
});

/** One genre: its artists and its albums. */
const DiscoverGenre = () => {
  const intl = useIntl();
  const router = useRouter();
  const genreId = router.query.genreId as string;
  const isAlbums = router.query.tab === 'albums';
  const { data: genres } = useSWR<Genre[]>('/api/v1/discover/genres');
  const name = genres?.find((genre) => String(genre.id) === genreId)?.name;
  const base = `/discover/genres/${genreId}`;

  return (
    <DiscoverList
      key={isAlbums ? 'albums' : 'artists'}
      title={name ?? ''}
      endpoint={`/api/v1/discover/${isAlbums ? 'albums' : 'artists'}/popular`}
      options={{ genre: genreId }}
      kind={isAlbums ? 'albums' : 'artists'}
    >
      <DiscoverTabs
        tabs={[
          {
            href: base,
            label: intl.formatMessage(messages.artists),
            active: !isAlbums,
          },
          {
            href: `${base}?tab=albums`,
            label: intl.formatMessage(messages.albums),
            active: isAlbums,
          },
        ]}
      />
    </DiscoverList>
  );
};

export default DiscoverGenre;
