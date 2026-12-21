import Header from '@app/components/Common/Header';
import LoadingSpinner from '@app/components/Common/LoadingSpinner';
import PageTitle from '@app/components/Common/PageTitle';
import { genreUrl, tagUrl } from '@app/components/Discover/GenreSlider';
import { sliderTitles } from '@app/components/Discover/constants';
import GenreCard from '@app/components/GenreCard';
import ErrorPage from '@app/pages/_error';
import type { DiscoverGenre, LastfmTag } from '@app/types/discover';
import { useIntl } from 'react-intl';
import useSWR from 'swr';

/** All genres, or all Last.fm tags, as cards. */
const NameList = ({ kind }: { kind: 'genres' | 'tags' }) => {
  const intl = useIntl();
  const { data, error } = useSWR<(DiscoverGenre | LastfmTag)[]>(
    kind === 'genres'
      ? '/api/v1/discover/genres'
      : '/api/v1/discover/lastfm/tags'
  );
  const title = intl.formatMessage(
    kind === 'genres' ? sliderTitles.genres : sliderTitles.lastfmTags
  );

  if (!data && !error) {
    return <LoadingSpinner />;
  }

  if (!data) {
    return <ErrorPage statusCode={error?.response?.status ?? 500} />;
  }

  return (
    <>
      <PageTitle title={title} />
      <div className="mb-5 mt-1">
        <Header>{title}</Header>
      </div>
      <ul className="cards-horizontal">
        {data.map((item) => (
          <li key={'id' in item ? item.id : item.name}>
            {'id' in item ? (
              <GenreCard
                name={item.name}
                image={item.image}
                url={genreUrl(item)}
                canExpand
              />
            ) : (
              <GenreCard name={item.name} url={tagUrl(item)} canExpand />
            )}
          </li>
        ))}
      </ul>
    </>
  );
};

export default NameList;
