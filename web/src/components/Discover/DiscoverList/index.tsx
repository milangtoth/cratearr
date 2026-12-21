// Copied and adapted from Seerr (https://github.com/seerr-team/seerr) src/components/Discover/DiscoverMovies/index.tsx
// Copyright (c) 2020 sct and Seerr contributors. MIT License. See THIRD_PARTY_LICENSES.md.

import Header from '@app/components/Common/Header';
import PageTitle from '@app/components/Common/PageTitle';
import {
  AlbumCard,
  ArtistCard,
  PlaceholderCard,
} from '@app/components/MusicCard';
import useDiscover, { type BaseSearchResult } from '@app/hooks/useDiscover';
import useVerticalScroll from '@app/hooks/useVerticalScroll';
import globalMessages from '@app/i18n/globalMessages';
import ErrorPage from '@app/pages/_error';
import type { AlbumSummary, ArtistSummary } from '@app/types/music';
import type { ReactNode } from 'react';
import { useIntl } from 'react-intl';

interface DiscoverListProps<S> {
  /** A function for a title that comes with the answer, like "Because you requested X". */
  title:
    | string
    | ((first: (BaseSearchResult<unknown> & S) | undefined) => string);
  /** Under the title: tabs, a genre choice */
  children?: ReactNode;
  endpoint: string;
  options?: Record<string, unknown>;
  kind: 'albums' | 'artists';
  /** Shown when the list is empty */
  emptyText?: string;
}

/** A page of cards that goes on as you scroll. */
const DiscoverList = <S = Record<string, never>,>({
  title,
  children,
  endpoint,
  options,
  kind,
  emptyText,
}: DiscoverListProps<S>) => {
  const intl = useIntl();
  const {
    isEmpty,
    isLoadingMore,
    isReachingEnd,
    titles,
    fetchMore,
    error,
    firstResultData,
  } = useDiscover<AlbumSummary | ArtistSummary, S>(endpoint, options);
  useVerticalScroll(fetchMore, !isLoadingMore && !isEmpty && !isReachingEnd);

  const heading = typeof title === 'function' ? title(firstResultData) : title;

  if (error) {
    return <ErrorPage statusCode={error.response?.status ?? 500} />;
  }

  return (
    <>
      <PageTitle title={heading} />
      <div className="mb-5 mt-1">
        <Header>{heading}</Header>
      </div>
      {children}
      {isEmpty && (
        <div className="mt-24 w-full text-center text-2xl text-gray-400">
          {emptyText ?? intl.formatMessage(globalMessages.noresults)}
        </div>
      )}
      <ul className="cards-vertical">
        {titles.map((item) => (
          <li key={item.id}>
            {kind === 'artists' ? (
              <ArtistCard artist={item as ArtistSummary} canExpand />
            ) : (
              <AlbumCard album={item as AlbumSummary} showArtist canExpand />
            )}
          </li>
        ))}
        {isLoadingMore &&
          [...Array(20)].map((_item, i) => (
            <li key={`placeholder-${i}`}>
              <PlaceholderCard />
            </li>
          ))}
      </ul>
    </>
  );
};

export default DiscoverList;
