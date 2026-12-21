import { sliderNotes } from '@app/components/Discover/constants';
import SliderHeader from '@app/components/Discover/SliderHeader';
import GenreCard from '@app/components/GenreCard';
import Slider from '@app/components/Slider';
import type { DiscoverGenre, LastfmTag } from '@app/types/discover';
import { useIntl } from 'react-intl';
import useSWR from 'swr';

interface GenreSliderProps {
  sliderKey: string;
  title: string;
  /** Genres or Last.fm tags */
  kind: 'genres' | 'tags';
  editing?: boolean;
}

export const genreUrl = (genre: DiscoverGenre) =>
  `/discover/genres/${genre.id}`;
export const tagUrl = (tag: LastfmTag) =>
  `/discover/tags/${encodeURIComponent(tag.name)}`;

/** Cards for genres or Last.fm tags, each a link to its page. */
const GenreSlider = ({
  sliderKey,
  title,
  kind,
  editing = false,
}: GenreSliderProps) => {
  const intl = useIntl();
  const { data, error } = useSWR<(DiscoverGenre | LastfmTag)[]>(
    kind === 'genres'
      ? '/api/v1/discover/genres'
      : '/api/v1/discover/lastfm/tags',
    { revalidateOnFocus: false }
  );
  const isEmpty = (!!data && data.length === 0) || (!data && !!error);

  if (!editing && isEmpty) {
    return null;
  }

  return (
    <section aria-label={title}>
      <SliderHeader
        title={title}
        linkUrl={kind === 'genres' ? '/discover/genres' : '/discover/tags'}
      />
      <Slider
        sliderKey={sliderKey}
        isLoading={!data && !error}
        isEmpty={isEmpty}
        emptyMessage={
          <span className="block whitespace-normal px-4 text-base">
            {intl.formatMessage(sliderNotes.emptyEditing)}
          </span>
        }
        items={(data ?? []).map((item) =>
          'id' in item ? (
            <GenreCard
              key={item.id}
              name={item.name}
              image={item.image}
              url={genreUrl(item)}
            />
          ) : (
            <GenreCard key={item.name} name={item.name} url={tagUrl(item)} />
          )
        )}
        placeholder={<GenreCard.Placeholder />}
      />
    </section>
  );
};

export default GenreSlider;
