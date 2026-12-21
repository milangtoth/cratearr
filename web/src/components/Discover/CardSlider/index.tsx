import { sliderNotes } from '@app/components/Discover/constants';
import SliderHeader from '@app/components/Discover/SliderHeader';
import { AlbumCard, ArtistCard } from '@app/components/MusicCard';
import Slider, { SliderPlaceholder } from '@app/components/Slider';
import type { BaseSearchResult } from '@app/hooks/useDiscover';
import type {
  AlbumSummary,
  ArtistSummary,
  SearchResult,
} from '@app/types/music';
import defineMessages from '@app/utils/defineMessages';
import { refreshWhileBusy } from '@app/utils/downloads';
import { ArrowRightCircleIcon } from '@heroicons/react/24/solid';
import Link from 'next/link';
import { useIntl } from 'react-intl';
import useSWR from 'swr';

const messages = defineMessages('components.Discover.CardSlider', {
  seemore: 'See More',
});

type Item = AlbumSummary | ArtistSummary | SearchResult;

interface CardSliderProps<R extends BaseSearchResult<Item>> {
  sliderKey: string;
  title: string;
  /** A title that depends on the answer. `null` falls back to `title`. */
  getTitle?: (page: R) => string | null;
  /** The list's first page */
  url: string;
  linkUrl?: string;
  /** `mixed` goes by each result's `mediaType`, as the search does. */
  kind: 'albums' | 'artists' | 'mixed';
  /** An admin customizing sees slider that would be hidden. */
  editing?: boolean;
}

const cardOf = (item: Item, kind: CardSliderProps<never>['kind']) => {
  const isArtist =
    kind === 'artists' ||
    (kind === 'mixed' && (item as SearchResult).mediaType === 'artist');
  return isArtist ? (
    <ArtistCard artist={item as ArtistSummary} />
  ) : (
    <AlbumCard album={item as AlbumSummary} showArtist />
  );
};

export const SeeMoreCard = ({ url }: { url: string }) => {
  const intl = useIntl();
  return (
    <Link
      href={url}
      className="flex aspect-square w-36 flex-col items-center justify-center rounded-xl bg-gray-800 p-2 text-white shadow ring-1 ring-gray-700 transition duration-150 hover:bg-gray-700 hover:ring-gray-500 focus-visible:bg-gray-700 focus-visible:ring-gray-500 md:w-44"
    >
      <ArrowRightCircleIcon className="w-14" />
      <span className="mt-2 font-extrabold">
        {intl.formatMessage(messages.seemore)}
      </span>
    </Link>
  );
};

const CardSlider = <R extends BaseSearchResult<Item>>({
  sliderKey,
  title,
  getTitle,
  url,
  linkUrl,
  kind,
  editing = false,
}: CardSliderProps<R>) => {
  const intl = useIntl();
  const { data, error } = useSWR<R>(
    `${url}${url.includes('?') ? '&' : '?'}page=1`,
    {
      refreshInterval: refreshWhileBusy,
      revalidateOnFocus: false,
    }
  );
  const results = data?.results ?? [];
  const isEmpty = !!data && results.length === 0;
  const failed = !data && !!error;

  // Nobody misses a slider that has nothing to show
  if (!editing && (isEmpty || failed)) {
    return null;
  }

  const shownTitle = (data && getTitle?.(data)) || title;
  const items = results.map((item) => cardOf(item, kind));
  if (linkUrl && data && data.totalResults > results.length) {
    items.push(<SeeMoreCard key="more" url={linkUrl} />);
  }

  return (
    <section aria-label={shownTitle}>
      <SliderHeader title={shownTitle} linkUrl={linkUrl} />
      <Slider
        sliderKey={sliderKey}
        isLoading={!data && !error}
        isEmpty={isEmpty || failed}
        emptyMessage={
          <span className="block whitespace-normal px-4 text-base">
            {intl.formatMessage(
              failed ? sliderNotes.failedEditing : sliderNotes.emptyEditing
            )}
          </span>
        }
        items={items}
        placeholder={<SliderPlaceholder />}
      />
    </section>
  );
};

export default CardSlider;
