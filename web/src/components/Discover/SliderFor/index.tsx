import CardSlider from '@app/components/Discover/CardSlider';
import { sliderTitle, sliderTitles } from '@app/components/Discover/constants';
import GenreSlider from '@app/components/Discover/GenreSlider';
import RecentRequestsSlider from '@app/components/Discover/RecentRequestsSlider';
import { encodeURIExtraParams } from '@app/hooks/useDiscover';
import {
  SliderType,
  type DiscoverSlider,
  type SimilarArtists,
} from '@app/types/discover';
import { useIntl } from 'react-intl';

interface SliderForProps {
  slider: Pick<DiscoverSlider, 'id' | 'type' | 'title' | 'data'>;
  /** An admin customizing, who sees sliders that are empty too */
  editing?: boolean;
}

/** The slider a Discover entry stands for. */
const SliderFor = ({ slider, editing = false }: SliderForProps) => {
  const intl = useIntl();
  const title = sliderTitle(intl, slider);
  const sliderKey = `slider-${slider.id}`;
  const data = encodeURIExtraParams(slider.data ?? '');

  switch (slider.type) {
    case SliderType.RECENTLY_ADDED:
      return (
        <CardSlider
          sliderKey={sliderKey}
          title={title}
          url="/api/v1/discover/albums/recent"
          linkUrl="/discover/recent"
          kind="albums"
          editing={editing}
        />
      );
    case SliderType.RECENT_REQUESTS:
      return <RecentRequestsSlider editing={editing} />;
    case SliderType.POPULAR_ALBUMS:
      return (
        <CardSlider
          sliderKey={sliderKey}
          title={title}
          url="/api/v1/discover/albums/popular"
          linkUrl="/discover/albums"
          kind="albums"
          editing={editing}
        />
      );
    case SliderType.NEW_RELEASES:
      return (
        <CardSlider
          sliderKey={sliderKey}
          title={title}
          url="/api/v1/discover/albums/new"
          linkUrl="/discover/albums?tab=new"
          kind="albums"
          editing={editing}
        />
      );
    case SliderType.POPULAR_ARTISTS:
      return (
        <CardSlider
          sliderKey={sliderKey}
          title={title}
          url="/api/v1/discover/artists/popular"
          linkUrl="/discover/artists"
          kind="artists"
          editing={editing}
        />
      );
    case SliderType.SIMILAR_ARTISTS:
      return (
        <CardSlider<SimilarArtists>
          sliderKey={sliderKey}
          title={title}
          getTitle={(page) =>
            page.basedOn
              ? intl.formatMessage(sliderTitles.similarArtists, {
                  name: page.basedOn.name,
                })
              : null
          }
          url="/api/v1/discover/artists/similar"
          linkUrl="/discover/similar"
          kind="artists"
          editing={editing}
        />
      );
    case SliderType.GENRES:
      return (
        <GenreSlider
          sliderKey={sliderKey}
          title={title}
          kind="genres"
          editing={editing}
        />
      );
    case SliderType.LASTFM_ARTISTS:
      return (
        <CardSlider
          sliderKey={sliderKey}
          title={title}
          url="/api/v1/discover/lastfm/artists"
          linkUrl="/discover/lastfm"
          kind="artists"
          editing={editing}
        />
      );
    case SliderType.LASTFM_TAGS:
      return (
        <GenreSlider
          sliderKey={sliderKey}
          title={title}
          kind="tags"
          editing={editing}
        />
      );
    case SliderType.GENRE_ALBUMS:
      return (
        <CardSlider
          sliderKey={sliderKey}
          title={title}
          url={`/api/v1/discover/albums/popular?genre=${data}`}
          linkUrl={`/discover/albums?genre=${data}`}
          kind="albums"
          editing={editing}
        />
      );
    case SliderType.GENRE_ARTISTS:
      return (
        <CardSlider
          sliderKey={sliderKey}
          title={title}
          url={`/api/v1/discover/artists/popular?genre=${data}`}
          linkUrl={`/discover/artists?genre=${data}`}
          kind="artists"
          editing={editing}
        />
      );
    case SliderType.LASTFM_TAG:
      return (
        <CardSlider
          sliderKey={sliderKey}
          title={title}
          url={`/api/v1/discover/tag/${data}/artists`}
          linkUrl={`/discover/tags/${data}`}
          kind="artists"
          editing={editing}
        />
      );
    case SliderType.SEARCH:
      return (
        <CardSlider
          sliderKey={sliderKey}
          title={title}
          url={`/api/v1/search?query=${data}`}
          linkUrl={`/search?query=${data}`}
          kind="mixed"
          editing={editing}
        />
      );
    default:
      return null;
  }
};

export default SliderFor;
