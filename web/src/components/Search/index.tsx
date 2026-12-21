// Copied and adapted from Seerr (https://github.com/seerr-team/seerr) src/components/Search/index.tsx
// Copyright (c) 2020 sct and Seerr contributors. MIT License. See THIRD_PARTY_LICENSES.md.

import Header from '@app/components/Common/Header';
import PageTitle from '@app/components/Common/PageTitle';
import {
  AlbumCard,
  ArtistCard,
  PlaceholderCard,
} from '@app/components/MusicCard';
import useDiscover from '@app/hooks/useDiscover';
import useVerticalScroll from '@app/hooks/useVerticalScroll';
import globalMessages from '@app/i18n/globalMessages';
import ErrorPage from '@app/pages/_error';
import {
  sourceNames,
  type MusicSource,
  type SearchResult,
} from '@app/types/music';
import defineMessages from '@app/utils/defineMessages';
import { useRouter } from 'next/router';
import { useIntl } from 'react-intl';

const messages = defineMessages('components.Search', {
  search: 'Search',
  searchresults: 'Search Results',
  source: 'Results from {source}',
});

const Search = () => {
  const intl = useIntl();
  const router = useRouter();
  const query = (router.query.query as string | undefined)?.trim();

  const {
    isLoadingInitialData,
    isEmpty,
    isLoadingMore,
    isReachingEnd,
    titles,
    fetchMore,
    error,
    firstResultData,
  } = useDiscover<SearchResult, { source: MusicSource }>(
    query ? '/api/v1/search' : null,
    { query },
    { hideAvailable: false, hideBlocklisted: false, hideRequested: false }
  );
  const isLoading = !!query && (isLoadingInitialData || isLoadingMore);
  useVerticalScroll(fetchMore, !isLoading && !isEmpty && !isReachingEnd);

  if (error) {
    return <ErrorPage statusCode={error.response?.status ?? 500} />;
  }

  return (
    <>
      <PageTitle title={intl.formatMessage(messages.search)} />
      <div className="mb-5 mt-1">
        <Header
          subtext={
            firstResultData &&
            intl.formatMessage(messages.source, {
              source: sourceNames[firstResultData.source],
            })
          }
        >
          {intl.formatMessage(messages.searchresults)}
        </Header>
      </div>
      {isEmpty && (
        <div className="mt-64 w-full text-center text-2xl text-gray-400">
          {intl.formatMessage(globalMessages.noresults)}
        </div>
      )}
      <ul className="cards-vertical">
        {titles.map((title) => (
          <li key={`${title.mediaType}-${title.id}`}>
            {title.mediaType === 'artist' ? (
              <ArtistCard artist={title} canExpand />
            ) : (
              <AlbumCard album={title} showArtist canExpand />
            )}
          </li>
        ))}
        {isLoading &&
          [...Array(20)].map((_item, i) => (
            <li key={`placeholder-${i}`}>
              <PlaceholderCard />
            </li>
          ))}
      </ul>
    </>
  );
};

export default Search;
